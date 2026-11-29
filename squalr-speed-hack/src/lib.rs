#![deny(unsafe_op_in_unsafe_fn)]

use std::sync::atomic::{AtomicU32, AtomicU64};

pub const INITIALIZATION_PENDING: u32 = 0;
pub const INITIALIZATION_READY: u32 = 1;
pub const INITIALIZATION_FAILED: u32 = 2;

#[repr(C, align(8))]
pub struct SharedSpeedState {
    pub multiplier_bits: AtomicU64,
    pub initialization_status: AtomicU32,
}

impl SharedSpeedState {
    pub fn new(multiplier: f64) -> Self {
        Self {
            multiplier_bits: AtomicU64::new(multiplier.to_bits()),
            initialization_status: AtomicU32::new(INITIALIZATION_PENDING),
        }
    }

    pub fn multiplier(&self) -> f64 {
        f64::from_bits(self.multiplier_bits.load(std::sync::atomic::Ordering::Acquire))
    }

    pub fn read_multiplier(&self) -> Result<f64, String> {
        match self
            .initialization_status
            .load(std::sync::atomic::Ordering::Acquire)
        {
            INITIALIZATION_READY => {
                let multiplier = self.multiplier();
                if is_valid_multiplier(multiplier) {
                    Ok(multiplier)
                } else {
                    Err("The shared speed state contains an invalid multiplier.".to_string())
                }
            }
            INITIALIZATION_PENDING => Err("The Speed Hack payload is still initializing.".to_string()),
            INITIALIZATION_FAILED => Err("The Speed Hack payload failed to initialize.".to_string()),
            _ => Err("The Speed Hack payload reported an unknown initialization state.".to_string()),
        }
    }

    pub fn set_multiplier(
        &self,
        multiplier: f64,
    ) -> Result<(), String> {
        if !is_valid_multiplier(multiplier) {
            return Err("Multiplier must be a finite value between 0 and 10000.".to_string());
        }
        if self
            .initialization_status
            .load(std::sync::atomic::Ordering::Acquire)
            != INITIALIZATION_READY
        {
            return self.read_multiplier().map(|_| ());
        }

        self.multiplier_bits
            .store(multiplier.to_bits(), std::sync::atomic::Ordering::Release);
        Ok(())
    }
}

fn is_valid_multiplier(multiplier: f64) -> bool {
    multiplier.is_finite() && (0.0..=10_000.0).contains(&multiplier)
}

pub fn shared_state_mapping_name(process_id: u32) -> String {
    format!("Local\\SqualrSpeedHack_{}", process_id)
}

#[cfg(target_os = "windows")]
struct MappedSpeedState {
    mapping_handle: windows::Win32::Foundation::HANDLE,
    mapped_view: windows::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS,
}

#[cfg(target_os = "windows")]
impl MappedSpeedState {
    fn from_owned_handle(
        mapping_handle: windows::Win32::Foundation::HANDLE,
        process_id: u32,
    ) -> Result<Self, String> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Memory::{FILE_MAP_ALL_ACCESS, MapViewOfFile};

        let mapped_view = unsafe { MapViewOfFile(mapping_handle, FILE_MAP_ALL_ACCESS, 0, 0, std::mem::size_of::<SharedSpeedState>()) };
        if mapped_view.Value.is_null() {
            return match unsafe { CloseHandle(mapping_handle) } {
                Ok(()) => Err(format!("Failed to map the Speed Hack state for process {process_id}.")),
                Err(close_error) => Err(format!(
                    "Failed to map the Speed Hack state for process {process_id}; closing its mapping handle also failed: {close_error}"
                )),
            };
        }

        Ok(Self { mapping_handle, mapped_view })
    }

    fn state(&self) -> &SharedSpeedState {
        // SAFETY: Windows maps this view at an allocation-granularity-aligned address, and it
        // covers the requested SharedSpeedState size. Its atomic fields are zero-initialized by
        // Windows and thereafter accessed atomically; the view outlives this borrow.
        unsafe { &*self.mapped_view.Value.cast::<SharedSpeedState>() }
    }

    fn close(
        mut self,
        process_id: u32,
    ) -> Result<(), String> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Memory::UnmapViewOfFile;

        let unmap_result = unsafe { UnmapViewOfFile(self.mapped_view) };
        self.mapped_view.Value = std::ptr::null_mut();
        let close_result = unsafe { CloseHandle(self.mapping_handle) };
        self.mapping_handle = windows::Win32::Foundation::HANDLE(std::ptr::null_mut());

        if let Err(error) = unmap_result {
            return Err(format!("Failed to unmap the Speed Hack state for process {process_id}: {error}"));
        }
        if let Err(error) = close_result {
            return Err(format!("Failed to close the Speed Hack mapping handle for process {process_id}: {error}"));
        }

        Ok(())
    }
}

#[cfg(target_os = "windows")]
impl Drop for MappedSpeedState {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::Debug::OutputDebugStringA;
        use windows::Win32::System::Memory::UnmapViewOfFile;
        use windows::core::PCSTR;

        if !self.mapped_view.Value.is_null()
            && let Err(error) = unsafe { UnmapViewOfFile(self.mapped_view) }
        {
            let message = format!("Failed to unmap a Speed Hack state view: {error}\0");
            // SAFETY: message is NUL-terminated and remains alive for the duration of the call.
            unsafe { OutputDebugStringA(PCSTR(message.as_ptr())) };
        }
        if !self.mapping_handle.0.is_null()
            && let Err(error) = unsafe { CloseHandle(self.mapping_handle) }
        {
            let message = format!("Failed to close a Speed Hack state mapping handle: {error}\0");
            // SAFETY: message is NUL-terminated and remains alive for the duration of the call.
            unsafe { OutputDebugStringA(PCSTR(message.as_ptr())) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{INITIALIZATION_READY, SharedSpeedState, shared_state_mapping_name};
    use std::sync::atomic::Ordering;

    #[test]
    fn shared_state_rejects_access_until_payload_is_ready() {
        let shared_state = SharedSpeedState::new(1.0);

        assert!(shared_state.read_multiplier().is_err());
        assert!(shared_state.set_multiplier(5.0).is_err());
    }

    #[test]
    fn shared_state_reads_and_updates_a_valid_multiplier() {
        let shared_state = SharedSpeedState::new(1.0);
        shared_state
            .initialization_status
            .store(INITIALIZATION_READY, Ordering::Release);

        assert_eq!(shared_state.read_multiplier(), Ok(1.0));
        assert_eq!(shared_state.set_multiplier(5.0), Ok(()));
        assert_eq!(shared_state.read_multiplier(), Ok(5.0));
        assert!(shared_state.set_multiplier(f64::INFINITY).is_err());
        assert_eq!(shared_state.read_multiplier(), Ok(5.0));
    }

    #[test]
    fn shared_state_mapping_name_is_process_scoped() {
        assert_eq!(shared_state_mapping_name(17), "Local\\SqualrSpeedHack_17");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn shared_mapping_controller_reads_and_writes_the_current_process_state() -> Result<(), Box<dyn std::error::Error>> {
        use super::{INITIALIZATION_READY, read_multiplier, set_multiplier, shared_state_mapping_name};
        use std::sync::atomic::Ordering;
        use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows::Win32::System::Memory::{CreateFileMappingW, PAGE_READWRITE};
        use windows::core::PCWSTR;

        let process_id = std::process::id();
        let mapping_name = shared_state_mapping_name(process_id);
        let mapping_name: Vec<u16> = mapping_name.encode_utf16().chain(std::iter::once(0)).collect();
        let mapping_handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                std::mem::size_of::<SharedSpeedState>() as u32,
                PCWSTR(mapping_name.as_ptr()),
            )?
        };
        let mapping = super::MappedSpeedState::from_owned_handle(mapping_handle, process_id)?;
        let shared_state = mapping.state();
        shared_state
            .multiplier_bits
            .store(1.0_f64.to_bits(), Ordering::Relaxed);
        shared_state
            .initialization_status
            .store(INITIALIZATION_READY, Ordering::Release);

        let read_result = read_multiplier(process_id)?;
        assert_eq!(read_result, 1.0);
        set_multiplier(process_id, 5.0)?;
        assert_eq!(shared_state.multiplier(), 5.0);

        mapping.close(process_id)?;

        Ok(())
    }
}

#[cfg(target_os = "windows")]
pub fn read_multiplier(process_id: u32) -> Result<f64, String> {
    with_shared_speed_state(process_id, SharedSpeedState::read_multiplier)
}

#[cfg(target_os = "windows")]
pub fn set_multiplier(
    process_id: u32,
    multiplier: f64,
) -> Result<(), String> {
    if !is_valid_multiplier(multiplier) {
        return Err("Multiplier must be a finite value between 0 and 10000.".to_string());
    }

    with_shared_speed_state(process_id, |shared_state| shared_state.set_multiplier(multiplier))
}

#[cfg(target_os = "windows")]
fn with_shared_speed_state<T>(
    process_id: u32,
    operation: impl FnOnce(&SharedSpeedState) -> Result<T, String>,
) -> Result<T, String> {
    use windows::Win32::System::Memory::{FILE_MAP_ALL_ACCESS, OpenFileMappingW};
    use windows::core::PCWSTR;

    let mapping_name = shared_state_mapping_name(process_id);
    let mapping_name: Vec<u16> = mapping_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mapping_handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, PCWSTR(mapping_name.as_ptr())) }
        .map_err(|error| format!("Speed Hack payload mapping for process {process_id} is unavailable: {error}"))?;
    let mapping = MappedSpeedState::from_owned_handle(mapping_handle, process_id)?;
    let operation_result = operation(mapping.state());
    mapping.close(process_id)?;
    operation_result
}

#[cfg(not(target_os = "windows"))]
pub fn read_multiplier(_process_id: u32) -> Result<f64, String> {
    Err("Speed Hack is only available on Windows.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn set_multiplier(
    _process_id: u32,
    _multiplier: f64,
) -> Result<(), String> {
    Err("Speed Hack is only available on Windows.".to_string())
}

#[cfg(target_os = "windows")]
mod windows_payload {
    use super::{INITIALIZATION_FAILED, INITIALIZATION_READY, SharedSpeedState, shared_state_mapping_name};
    use minhook::MinHook;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, GetLastError, HANDLE, HINSTANCE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Diagnostics::Debug::OutputDebugStringA;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE};
    use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
    use windows::Win32::System::Threading::{CreateThread, GetCurrentProcessId, PTIMERAPCROUTINE, REASON_CONTEXT, THREAD_CREATION_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::TIMERPROC;
    use windows::core::{BOOL, PCSTR, PCWSTR, s, w};

    static SHARED_PTR: AtomicU64 = AtomicU64::new(0);
    static SHARED_MAPPING_HANDLE: AtomicU64 = AtomicU64::new(0);

    struct VirtualClock {
        initialized: AtomicU64,
        last_speed_bits: AtomicU64,
        base_real: AtomicI64,
        base_virtual: AtomicI64,
    }

    impl VirtualClock {
        const fn new() -> Self {
            Self {
                initialized: AtomicU64::new(0),
                last_speed_bits: AtomicU64::new(1.0_f64.to_bits()),
                base_real: AtomicI64::new(0),
                base_virtual: AtomicI64::new(0),
            }
        }

        fn scale(
            &self,
            real_now: i64,
        ) -> i64 {
            if self.initialized.swap(1, Ordering::AcqRel) == 0 {
                self.base_real.store(real_now, Ordering::Relaxed);
                self.base_virtual.store(real_now, Ordering::Relaxed);
                return real_now;
            }

            let current_speed = read_target_speed();
            let last_bits = self.last_speed_bits.load(Ordering::Relaxed);
            let new_bits = current_speed.to_bits();
            let mut base_real = self.base_real.load(Ordering::Relaxed);
            let mut base_virtual = self.base_virtual.load(Ordering::Relaxed);

            if last_bits != new_bits {
                let old_speed = f64::from_bits(last_bits);
                base_virtual = base_virtual.wrapping_add(((real_now.wrapping_sub(base_real)) as f64 * old_speed) as i64);
                base_real = real_now;
                self.base_real.store(base_real, Ordering::Relaxed);
                self.base_virtual.store(base_virtual, Ordering::Relaxed);
                self.last_speed_bits.store(new_bits, Ordering::Relaxed);
            }

            let delta = real_now.wrapping_sub(base_real) as f64;
            base_virtual.wrapping_add((delta * current_speed) as i64)
        }
    }

    static CLOCK_QPC: VirtualClock = VirtualClock::new();
    static CLOCK_GTC64: VirtualClock = VirtualClock::new();
    static CLOCK_GTC32: VirtualClock = VirtualClock::new();
    static CLOCK_TGT: VirtualClock = VirtualClock::new();
    static CLOCK_FILETIME: VirtualClock = VirtualClock::new();
    static CLOCK_PRECISE_FT: VirtualClock = VirtualClock::new();

    static ORIG_QPC: AtomicU64 = AtomicU64::new(0);
    static ORIG_GTC64: AtomicU64 = AtomicU64::new(0);
    static ORIG_GTC32: AtomicU64 = AtomicU64::new(0);
    static ORIG_TGT: AtomicU64 = AtomicU64::new(0);
    static ORIG_FT: AtomicU64 = AtomicU64::new(0);
    static ORIG_PRECISE_FT: AtomicU64 = AtomicU64::new(0);
    static ORIG_SLEEP: AtomicU64 = AtomicU64::new(0);
    static ORIG_SET_TIMER: AtomicU64 = AtomicU64::new(0);
    static ORIG_WAIT_TIMER: AtomicU64 = AtomicU64::new(0);
    static ORIG_WAIT_TIMER_EX: AtomicU64 = AtomicU64::new(0);

    fn shared_state() -> Option<&'static SharedSpeedState> {
        let shared_state_address = SHARED_PTR.load(Ordering::Acquire);
        if shared_state_address == 0 {
            return None;
        }

        // SAFETY: setup_speedhack publishes this pointer only after mapping the state, and the
        // mapping remains alive for the lifetime of the loaded payload.
        Some(unsafe { &*(shared_state_address as *const SharedSpeedState) })
    }

    fn read_target_speed() -> f64 {
        let Some(shared_state) = shared_state() else {
            return 1.0;
        };
        let speed = shared_state.multiplier();
        if speed.is_finite() && (0.0..=10_000.0).contains(&speed) { speed } else { 1.0 }
    }

    fn scale_duration_ms(milliseconds: u32) -> u32 {
        if milliseconds == 0 || milliseconds == u32::MAX {
            return milliseconds;
        }
        let speed = read_target_speed();
        if speed <= 0.001 {
            milliseconds.max(10)
        } else {
            ((milliseconds as f64) / speed).round().max(1.0) as u32
        }
    }

    fn filetime_to_i64(file_time: FILETIME) -> i64 {
        ((file_time.dwHighDateTime as i64) << 32) | (file_time.dwLowDateTime as u32 as i64)
    }

    fn i64_to_filetime(value: i64) -> FILETIME {
        FILETIME {
            dwLowDateTime: value as u32,
            dwHighDateTime: (value >> 32) as u32,
        }
    }

    unsafe extern "system" fn hooked_qpc(performance_count: *mut i64) -> BOOL {
        type QueryPerformanceCounter = unsafe extern "system" fn(*mut i64) -> BOOL;
        let mut real_now = 0;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: QueryPerformanceCounter = unsafe { std::mem::transmute(ORIG_QPC.load(Ordering::Relaxed) as *const c_void) };
        let result = unsafe { original(&mut real_now) };
        if result.as_bool() && !performance_count.is_null() {
            // SAFETY: the Windows API requires a non-null output pointer to be writable.
            unsafe { *performance_count = CLOCK_QPC.scale(real_now) };
        }
        result
    }

    unsafe extern "system" fn hooked_gtc64() -> u64 {
        type GetTickCount64 = unsafe extern "system" fn() -> u64;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: GetTickCount64 = unsafe { std::mem::transmute(ORIG_GTC64.load(Ordering::Relaxed) as *const c_void) };
        CLOCK_GTC64.scale(unsafe { original() } as i64) as u64
    }

    unsafe extern "system" fn hooked_gtc32() -> u32 {
        type GetTickCount = unsafe extern "system" fn() -> u32;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: GetTickCount = unsafe { std::mem::transmute(ORIG_GTC32.load(Ordering::Relaxed) as *const c_void) };
        CLOCK_GTC32.scale(unsafe { original() } as i64) as u32
    }

    unsafe extern "system" fn hooked_tgt() -> u32 {
        type TimeGetTime = unsafe extern "system" fn() -> u32;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: TimeGetTime = unsafe { std::mem::transmute(ORIG_TGT.load(Ordering::Relaxed) as *const c_void) };
        CLOCK_TGT.scale(unsafe { original() } as i64) as u32
    }

    unsafe extern "system" fn hooked_ft(file_time: *mut FILETIME) {
        type GetSystemTimeAsFileTime = unsafe extern "system" fn(*mut FILETIME);
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: GetSystemTimeAsFileTime = unsafe { std::mem::transmute(ORIG_FT.load(Ordering::Relaxed) as *const c_void) };
        let mut real_file_time = FILETIME::default();
        unsafe { original(&mut real_file_time) };
        if !file_time.is_null() {
            // SAFETY: the Windows API requires a non-null output pointer to be writable.
            unsafe { *file_time = i64_to_filetime(CLOCK_FILETIME.scale(filetime_to_i64(real_file_time))) };
        }
    }

    unsafe extern "system" fn hooked_precise_ft(file_time: *mut FILETIME) {
        type GetSystemTimePreciseAsFileTime = unsafe extern "system" fn(*mut FILETIME);
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: GetSystemTimePreciseAsFileTime = unsafe { std::mem::transmute(ORIG_PRECISE_FT.load(Ordering::Relaxed) as *const c_void) };
        let mut real_file_time = FILETIME::default();
        unsafe { original(&mut real_file_time) };
        if !file_time.is_null() {
            // SAFETY: the Windows API requires a non-null output pointer to be writable.
            unsafe { *file_time = i64_to_filetime(CLOCK_PRECISE_FT.scale(filetime_to_i64(real_file_time))) };
        }
    }

    unsafe extern "system" fn hooked_sleep(milliseconds: u32) {
        type Sleep = unsafe extern "system" fn(u32);
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: Sleep = unsafe { std::mem::transmute(ORIG_SLEEP.load(Ordering::Relaxed) as *const c_void) };
        unsafe { original(scale_duration_ms(milliseconds)) };
    }

    unsafe extern "system" fn hooked_set_timer(
        window: windows::Win32::Foundation::HWND,
        event_id: usize,
        elapse: u32,
        timer_proc: TIMERPROC,
    ) -> usize {
        type SetTimer = unsafe extern "system" fn(windows::Win32::Foundation::HWND, usize, u32, TIMERPROC) -> usize;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: SetTimer = unsafe { std::mem::transmute(ORIG_SET_TIMER.load(Ordering::Relaxed) as *const c_void) };
        unsafe { original(window, event_id, scale_duration_ms(elapse), timer_proc) }
    }

    unsafe extern "system" fn hooked_wait_timer(
        timer: HANDLE,
        due_time: *const i64,
        period: i32,
        completion: PTIMERAPCROUTINE,
        argument: *const c_void,
        resume: BOOL,
    ) -> BOOL {
        type SetWaitableTimer = unsafe extern "system" fn(HANDLE, *const i64, i32, PTIMERAPCROUTINE, *const c_void, BOOL) -> BOOL;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: SetWaitableTimer = unsafe { std::mem::transmute(ORIG_WAIT_TIMER.load(Ordering::Relaxed) as *const c_void) };
        let speed = read_target_speed().max(0.001);
        let scaled_due_time = if due_time.is_null() {
            None
        } else {
            // SAFETY: the Windows API requires a readable due-time pointer when it is non-null.
            let raw_due_time = unsafe { *due_time };
            Some(if raw_due_time < 0 {
                ((raw_due_time as f64) / speed) as i64
            } else {
                raw_due_time
            })
        };
        let due_time_pointer = scaled_due_time
            .as_ref()
            .map_or(std::ptr::null(), |value| value as *const i64);
        let scaled_period = if period > 0 {
            ((period as f64) / speed).round().max(1.0) as i32
        } else {
            period
        };
        unsafe { original(timer, due_time_pointer, scaled_period, completion, argument, resume) }
    }

    unsafe extern "system" fn hooked_wait_timer_ex(
        timer: HANDLE,
        due_time: *const i64,
        period: i32,
        completion: PTIMERAPCROUTINE,
        argument: *const c_void,
        wake_context: *const REASON_CONTEXT,
        tolerable_delay: u32,
    ) -> BOOL {
        type SetWaitableTimerEx = unsafe extern "system" fn(HANDLE, *const i64, i32, PTIMERAPCROUTINE, *const c_void, *const REASON_CONTEXT, u32) -> BOOL;
        // SAFETY: setup_speedhack stores this matching trampoline before enabling the hook.
        let original: SetWaitableTimerEx = unsafe { std::mem::transmute(ORIG_WAIT_TIMER_EX.load(Ordering::Relaxed) as *const c_void) };
        let speed = read_target_speed().max(0.001);
        let scaled_due_time = if due_time.is_null() {
            None
        } else {
            // SAFETY: the Windows API requires a readable due-time pointer when it is non-null.
            let raw_due_time = unsafe { *due_time };
            Some(if raw_due_time < 0 {
                ((raw_due_time as f64) / speed) as i64
            } else {
                raw_due_time
            })
        };
        let due_time_pointer = scaled_due_time
            .as_ref()
            .map_or(std::ptr::null(), |value| value as *const i64);
        let scaled_period = if period > 0 {
            ((period as f64) / speed).round().max(1.0) as i32
        } else {
            period
        };
        unsafe { original(timer, due_time_pointer, scaled_period, completion, argument, wake_context, tolerable_delay) }
    }

    fn hook_export(
        module: PCWSTR,
        procedure: PCSTR,
        detour: *mut c_void,
        original_slot: &AtomicU64,
    ) -> Result<(), String> {
        let module_handle =
            unsafe { GetModuleHandleW(module).or_else(|_| LoadLibraryW(module)) }.map_err(|error| format!("Failed to load a timing API module: {error}"))?;
        let target_address =
            unsafe { GetProcAddress(module_handle, procedure) }.ok_or_else(|| format!("Failed to resolve a timing API export: {:?}", procedure))?;
        let trampoline =
            unsafe { MinHook::create_hook(target_address as *mut c_void, detour) }.map_err(|error| format!("Failed to create a timing API hook: {error:?}"))?;
        original_slot.store(trampoline as u64, Ordering::Release);
        Ok(())
    }

    fn setup_speedhack() -> Result<(), String> {
        let process_id = unsafe { GetCurrentProcessId() };
        let mapping_name = shared_state_mapping_name(process_id);
        let mapping_name: Vec<u16> = mapping_name.encode_utf16().chain(std::iter::once(0)).collect();
        let mapping_handle_result = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                std::mem::size_of::<SharedSpeedState>() as u32,
                PCWSTR(mapping_name.as_ptr()),
            )
        };
        let mapping_already_exists = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        let mapping_handle = mapping_handle_result.map_err(|error| format!("Failed to create speed state mapping: {error}"))?;
        let mapping_view = unsafe { MapViewOfFile(mapping_handle, FILE_MAP_ALL_ACCESS, 0, 0, std::mem::size_of::<SharedSpeedState>()) };
        if mapping_view.Value.is_null() {
            if let Err(error) = unsafe { CloseHandle(mapping_handle) } {
                return Err(format!("Failed to close the speed state mapping handle: {error}"));
            }
            return Err("Failed to map shared speed state.".to_string());
        }

        // SAFETY: MapViewOfFile returns an aligned view covering SharedSpeedState. Windows
        // zero-initializes new file mappings, so the atomic integer fields start valid.
        let shared_speed_state = unsafe { &*mapping_view.Value.cast::<SharedSpeedState>() };
        if !mapping_already_exists {
            shared_speed_state
                .initialization_status
                .store(super::INITIALIZATION_PENDING, Ordering::Relaxed);
            shared_speed_state
                .multiplier_bits
                .store(1.0_f64.to_bits(), Ordering::Relaxed);
        }
        SHARED_MAPPING_HANDLE.store(mapping_handle.0 as u64, Ordering::Release);
        SHARED_PTR.store(mapping_view.Value as u64, Ordering::Release);

        let hook_result = (|| {
            let kernel32 = w!("kernel32.dll");
            let user32 = w!("user32.dll");
            let winmm = w!("winmm.dll");
            hook_export(kernel32, s!("QueryPerformanceCounter"), hooked_qpc as *mut c_void, &ORIG_QPC)?;
            hook_export(kernel32, s!("GetTickCount64"), hooked_gtc64 as *mut c_void, &ORIG_GTC64)?;
            hook_export(kernel32, s!("GetTickCount"), hooked_gtc32 as *mut c_void, &ORIG_GTC32)?;
            hook_export(winmm, s!("timeGetTime"), hooked_tgt as *mut c_void, &ORIG_TGT)?;
            hook_export(kernel32, s!("GetSystemTimeAsFileTime"), hooked_ft as *mut c_void, &ORIG_FT)?;
            hook_export(
                kernel32,
                s!("GetSystemTimePreciseAsFileTime"),
                hooked_precise_ft as *mut c_void,
                &ORIG_PRECISE_FT,
            )?;
            hook_export(kernel32, s!("Sleep"), hooked_sleep as *mut c_void, &ORIG_SLEEP)?;
            hook_export(user32, s!("SetTimer"), hooked_set_timer as *mut c_void, &ORIG_SET_TIMER)?;
            hook_export(kernel32, s!("SetWaitableTimer"), hooked_wait_timer as *mut c_void, &ORIG_WAIT_TIMER)?;
            hook_export(kernel32, s!("SetWaitableTimerEx"), hooked_wait_timer_ex as *mut c_void, &ORIG_WAIT_TIMER_EX)?;
            unsafe { MinHook::enable_all_hooks() }.map_err(|error| format!("Failed to enable timing API hooks: {error:?}"))?;
            Ok(())
        })();

        if hook_result.is_ok() {
            shared_speed_state
                .initialization_status
                .store(INITIALIZATION_READY, Ordering::Release);
        } else {
            unsafe {
                let _ = MinHook::disable_all_hooks();
            }
            shared_speed_state
                .initialization_status
                .store(INITIALIZATION_FAILED, Ordering::Release);
        }

        hook_result
    }

    unsafe extern "system" fn initialize_speedhack_thread(_parameter: *mut c_void) -> u32 {
        if let Err(error) = setup_speedhack() {
            let message = format!("Squalr Speed Hack initialization failed: {error}\0");
            unsafe {
                OutputDebugStringA(PCSTR(message.as_ptr()));
            }
        }
        0
    }

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub unsafe extern "system" fn DllMain(
        _module: HINSTANCE,
        reason: u32,
        _reserved: *mut c_void,
    ) -> BOOL {
        match reason {
            DLL_PROCESS_ATTACH => {
                let thread_handle = unsafe { CreateThread(None, 0, Some(initialize_speedhack_thread), None, THREAD_CREATION_FLAGS(0), None) };
                match thread_handle {
                    Ok(thread_handle) => {
                        let _ = unsafe { CloseHandle(thread_handle) };
                    }
                    Err(error) => {
                        let message = format!("Squalr Speed Hack initialization thread failed: {error}\0");
                        unsafe {
                            OutputDebugStringA(PCSTR(message.as_ptr()));
                        }
                    }
                }
            }
            DLL_PROCESS_DETACH => unsafe {
                let _ = MinHook::disable_all_hooks();
            },
            _ => {}
        }

        BOOL(1)
    }
}
