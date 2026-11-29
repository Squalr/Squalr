pub mod config;
pub mod memory_queryer;
pub mod memory_reader;
pub mod memory_writer;
pub mod process;
pub mod process_query;
pub mod speed_hack_controller;
#[cfg(target_os = "windows")]
mod speed_hack_payload_injector;
