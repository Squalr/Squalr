use squalr_engine_api::structures::processes::opened_process_info::OpenedProcessInfo;
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, FALSE, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Diagnostics::{
            Debug::WriteProcessMemory,
            ToolHelp::{CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32},
        },
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx},
        Threading::{CreateRemoteThread, GetCurrentProcessId, LPTHREAD_START_ROUTINE, WaitForSingleObject},
    },
};

const PAYLOAD_FILE_NAME: &str = "squalr_speed_hack.dll";
const REMOTE_LOAD_TIMEOUT: u32 = 30_000;
const PAYLOAD_INITIALIZATION_TIMEOUT: Duration = Duration::from_secs(8);
const PAYLOAD_INITIALIZATION_POLL_INTERVAL: Duration = Duration::from_millis(100);

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if unsafe { CloseHandle(self.0) } == FALSE {
            log::warn!("Failed to close a Speed Hack loader handle: {}", std::io::Error::last_os_error());
        }
    }
}

struct RemoteAllocation {
    process_handle: HANDLE,
    address: *mut c_void,
}

impl Drop for RemoteAllocation {
    fn drop(&mut self) {
        if unsafe { VirtualFreeEx(self.process_handle, self.address, 0, MEM_RELEASE) } == FALSE {
            log::warn!("Failed to release remote Speed Hack loader memory: {}", std::io::Error::last_os_error());
        }
    }
}

struct ProcessModules {
    payload_loaded: bool,
    modules: Vec<ProcessModule>,
}

struct ProcessModule {
    name: String,
    base_address: usize,
    image_size: usize,
}

pub fn inject_payload(process_info: &OpenedProcessInfo) -> Result<(), String> {
    if process_info.get_target_architecture().get_instruction_set_id() != "x64" {
        return Err(format!(
            "The Squalr Speed Hack payload requires an x64 process; the selected process uses {}.",
            process_info.get_target_architecture().get_instruction_set_id()
        ));
    }

    let process_id = process_info.get_process_id_raw();
    let process_handle = process_info.get_handle() as HANDLE;
    if process_handle.is_null() {
        return Err("The selected process handle is invalid.".to_string());
    }

    let process_modules = get_process_modules(process_id)?;
    if process_modules.payload_loaded {
        return wait_for_payload_ready(process_id);
    }

    let payload_path = resolve_payload_path()?;
    let mut payload_path_wide: Vec<u16> = payload_path.as_os_str().encode_wide().collect();
    payload_path_wide.push(0);
    let payload_path_size = payload_path_wide.len() * std::mem::size_of::<u16>();

    // SAFETY: process_handle is the selected process handle, and payload_path_size is nonzero.
    // Windows returns an allocation owned by that process.
    let remote_path_address = unsafe { VirtualAllocEx(process_handle, std::ptr::null(), payload_path_size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
    if remote_path_address.is_null() {
        return Err(format!(
            "Unable to allocate loader memory in process {process_id}: {}",
            std::io::Error::last_os_error()
        ));
    }
    let remote_path_allocation = RemoteAllocation {
        process_handle,
        address: remote_path_address,
    };

    let mut bytes_written = 0usize;
    // SAFETY: the source slice is valid for payload_path_size bytes, and remote_path_address
    // points to an allocation of that size in process_handle.
    let write_succeeded = unsafe {
        WriteProcessMemory(
            process_handle,
            remote_path_address,
            payload_path_wide.as_ptr().cast::<c_void>(),
            payload_path_size,
            &mut bytes_written,
        )
    };
    if write_succeeded == FALSE {
        return Err(format!(
            "Unable to write the payload path into process {process_id}: {}",
            std::io::Error::last_os_error()
        ));
    }
    if bytes_written != payload_path_size {
        return Err(format!(
            "Only {bytes_written} of {payload_path_size} payload-path bytes were written into process {process_id}."
        ));
    }

    let local_process_modules = get_process_modules(unsafe { GetCurrentProcessId() })?;
    let load_library_start = get_remote_load_library_address(&local_process_modules, &process_modules)?;
    let load_thread_handle = unsafe {
        CreateRemoteThread(
            process_handle,
            std::ptr::null(),
            0,
            load_library_start,
            remote_path_address,
            0,
            std::ptr::null_mut(),
        )
    };
    if load_thread_handle.is_null() {
        return Err(format!(
            "Unable to start the Squalr payload loader in process {process_id}: {}",
            std::io::Error::last_os_error()
        ));
    }
    let load_thread_handle = OwnedHandle(load_thread_handle);

    match unsafe { WaitForSingleObject(load_thread_handle.0, REMOTE_LOAD_TIMEOUT) } {
        WAIT_OBJECT_0 => {}
        WAIT_TIMEOUT => {
            std::mem::forget(remote_path_allocation);
            return Err(format!(
                "Timed out waiting for the payload loader in process {process_id}; its remote path buffer was retained because the loader may still be using it."
            ));
        }
        _ => {
            let error = std::io::Error::last_os_error();
            std::mem::forget(remote_path_allocation);
            return Err(format!(
                "Unable to wait for the payload loader in process {process_id}: {error}. Its remote path buffer was retained because the loader may still be using it."
            ));
        }
    }

    drop(load_thread_handle);
    drop(remote_path_allocation);

    if !get_process_modules(process_id)?.payload_loaded {
        return Err(format!(
            "Windows could not load {PAYLOAD_FILE_NAME} into process {process_id}. Verify the payload matches the target's x64 architecture."
        ));
    }

    wait_for_payload_ready(process_id)
}

fn resolve_payload_path() -> Result<PathBuf, String> {
    let executable_path = std::env::current_exe().map_err(|error| format!("Unable to locate the Squalr executable: {error}"))?;
    let executable_directory = executable_path
        .parent()
        .ok_or_else(|| "Unable to locate the Squalr executable directory.".to_string())?;
    let payload_path = executable_directory.join(PAYLOAD_FILE_NAME);
    if !payload_path.is_file() {
        return Err(format!("The Squalr payload was not found beside the application: {}", payload_path.display()));
    }

    Ok(payload_path)
}

fn get_process_modules(process_id: u32) -> Result<ProcessModules, String> {
    let snapshot_handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, process_id) };
    if snapshot_handle.is_null() || snapshot_handle == INVALID_HANDLE_VALUE {
        return Err(format!(
            "Unable to inspect modules in process {process_id}: {}",
            std::io::Error::last_os_error()
        ));
    }
    let snapshot_handle = OwnedHandle(snapshot_handle);

    let mut module_entry = MODULEENTRY32W {
        dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Module32FirstW(snapshot_handle.0, &mut module_entry) } == FALSE {
        return Err(format!(
            "Unable to enumerate modules in process {process_id}: {}",
            std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
        ));
    }

    let mut payload_loaded = false;
    let mut modules = Vec::new();
    loop {
        let module_name_length = module_entry
            .szModule
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(module_entry.szModule.len());
        let module_name = String::from_utf16_lossy(&module_entry.szModule[..module_name_length]);
        if module_name.eq_ignore_ascii_case(PAYLOAD_FILE_NAME) {
            payload_loaded = true;
        }
        modules.push(ProcessModule {
            name: module_name,
            base_address: module_entry.modBaseAddr as usize,
            image_size: module_entry.modBaseSize as usize,
        });

        if unsafe { Module32NextW(snapshot_handle.0, &mut module_entry) } == FALSE {
            let error = unsafe { GetLastError() };
            if error == ERROR_NO_MORE_FILES {
                break;
            }
            return Err(format!(
                "Unable to continue enumerating modules in process {process_id}: {}",
                std::io::Error::from_raw_os_error(error as i32)
            ));
        }
    }

    Ok(ProcessModules { payload_loaded, modules })
}

fn get_remote_load_library_address(
    local_process_modules: &ProcessModules,
    remote_process_modules: &ProcessModules,
) -> Result<LPTHREAD_START_ROUTINE, String> {
    let mut kernel32_name: Vec<u16> = "kernel32.dll".encode_utf16().collect();
    kernel32_name.push(0);
    let local_kernel32_handle = unsafe { GetModuleHandleW(kernel32_name.as_ptr()) };
    if local_kernel32_handle.is_null() {
        return Err(format!("Unable to locate the local kernel32.dll loader: {}", std::io::Error::last_os_error()));
    }

    let load_library_address = unsafe { GetProcAddress(local_kernel32_handle, b"LoadLibraryW\0".as_ptr()) }
        .ok_or_else(|| format!("Unable to locate LoadLibraryW: {}", std::io::Error::last_os_error()))? as usize;
    let local_loader_module = local_process_modules
        .modules
        .iter()
        .find(|module| load_library_address >= module.base_address && load_library_address - module.base_address < module.image_size)
        .ok_or_else(|| "Unable to identify the local module containing LoadLibraryW.".to_string())?;
    let remote_loader_module = remote_process_modules
        .modules
        .iter()
        .find(|module| module.name.eq_ignore_ascii_case(&local_loader_module.name))
        .ok_or_else(|| format!("Unable to locate {} in the target process.", local_loader_module.name))?;
    let load_library_offset = load_library_address - local_loader_module.base_address;
    let remote_load_library_address = remote_loader_module
        .base_address
        .checked_add(load_library_offset)
        .ok_or_else(|| "The remote LoadLibraryW address overflowed the target address space.".to_string())?;

    // SAFETY: the x64 target has the same system ABI and matching LoadLibraryW module offset.
    // Both functions receive one pointer; the remote thread's 32-bit exit code is ignored.
    let load_library_start = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(*mut c_void) -> u32>(remote_load_library_address) };
    Ok(Some(load_library_start))
}

fn wait_for_payload_ready(process_id: u32) -> Result<(), String> {
    let started_at = Instant::now();
    loop {
        match squalr_speed_hack::read_multiplier(process_id) {
            Ok(_) => return Ok(()),
            Err(error) if error.contains("failed to initialize") => return Err(error),
            Err(error) => {
                if started_at.elapsed() >= PAYLOAD_INITIALIZATION_TIMEOUT {
                    return Err(format!("The Squalr payload did not become ready in process {process_id}: {error}"));
                }
            }
        }
        thread::sleep(PAYLOAD_INITIALIZATION_POLL_INTERVAL);
    }
}
