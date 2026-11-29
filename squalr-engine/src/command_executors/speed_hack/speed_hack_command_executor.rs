use crate::command_executors::privileged_command_executor::PrivilegedCommandExecutor;
use crate::engine_privileged_state::EnginePrivilegedState;
use squalr_engine_api::commands::privileged_command_response::{PrivilegedCommandResponse, TypedPrivilegedCommandResponse};
use squalr_engine_api::commands::speed_hack::get_multiplier::speed_hack_get_multiplier_response::SpeedHackGetMultiplierResponse;
use squalr_engine_api::commands::speed_hack::inject_payload::speed_hack_inject_payload_response::SpeedHackInjectPayloadResponse;
use squalr_engine_api::commands::speed_hack::set_multiplier::speed_hack_set_multiplier_response::SpeedHackSetMultiplierResponse;
use squalr_engine_api::commands::speed_hack::speed_hack_command::SpeedHackCommand;
use std::sync::Arc;

const MINIMUM_MULTIPLIER: f64 = 0.0;
const MAXIMUM_MULTIPLIER: f64 = 10_000.0;

impl PrivilegedCommandExecutor for SpeedHackCommand {
    type ResponseType = PrivilegedCommandResponse;

    fn execute(
        &self,
        engine_privileged_state: &Arc<EnginePrivilegedState>,
    ) -> <Self as PrivilegedCommandExecutor>::ResponseType {
        let process_manager = engine_privileged_state.get_process_manager();
        let Some(opened_process) = process_manager.get_opened_process() else {
            return match self {
                SpeedHackCommand::GetMultiplier { .. } => SpeedHackGetMultiplierResponse {
                    result: Err("No process is currently selected.".to_string()),
                }
                .to_engine_response(),
                SpeedHackCommand::InjectPayload { .. } => SpeedHackInjectPayloadResponse {
                    result: Err("No process is currently selected.".to_string()),
                }
                .to_engine_response(),
                SpeedHackCommand::SetMultiplier { .. } => SpeedHackSetMultiplierResponse {
                    result: Err("No process is currently selected.".to_string()),
                }
                .to_engine_response(),
            };
        };
        let speed_hack_provider = &engine_privileged_state.get_os_providers().speed_hack;

        match self {
            SpeedHackCommand::GetMultiplier { .. } => SpeedHackGetMultiplierResponse {
                result: speed_hack_provider.get_multiplier(&opened_process),
            }
            .to_engine_response(),
            SpeedHackCommand::InjectPayload { .. } => {
                let result = speed_hack_provider.inject_payload(&opened_process);
                SpeedHackInjectPayloadResponse { result }.to_engine_response()
            }
            SpeedHackCommand::SetMultiplier {
                speed_hack_set_multiplier_request,
            } => {
                let multiplier = speed_hack_set_multiplier_request.multiplier;
                let result = if multiplier.is_finite() && (MINIMUM_MULTIPLIER..=MAXIMUM_MULTIPLIER).contains(&multiplier) {
                    speed_hack_provider.set_multiplier(&opened_process, multiplier)
                } else {
                    Err(format!(
                        "Multiplier must be a finite value between {MINIMUM_MULTIPLIER} and {MAXIMUM_MULTIPLIER}."
                    ))
                };

                SpeedHackSetMultiplierResponse { result }.to_engine_response()
            }
        }
    }
}
