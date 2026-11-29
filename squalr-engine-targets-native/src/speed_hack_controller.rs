use squalr_engine_api::structures::processes::opened_process_info::OpenedProcessInfo;
use squalr_engine_targets::SpeedHackProvider;

#[derive(Default)]
pub struct SpeedHackController;

impl SpeedHackProvider for SpeedHackController {
    fn inject_payload(
        &self,
        process_info: &OpenedProcessInfo,
    ) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            super::speed_hack_payload_injector::inject_payload(process_info)
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = process_info;
            Err("Speed Hack payload injection is only available on Windows.".to_string())
        }
    }

    fn get_multiplier(
        &self,
        process_info: &OpenedProcessInfo,
    ) -> Result<f64, String> {
        #[cfg(target_os = "windows")]
        {
            squalr_speed_hack::read_multiplier(process_info.get_process_id_raw())
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = process_info;
            Err("Speed Hack is only available on Windows.".to_string())
        }
    }

    fn set_multiplier(
        &self,
        process_info: &OpenedProcessInfo,
        multiplier: f64,
    ) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            squalr_speed_hack::set_multiplier(process_info.get_process_id_raw(), multiplier)
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (process_info, multiplier);
            Err("Speed Hack is only available on Windows.".to_string())
        }
    }
}
