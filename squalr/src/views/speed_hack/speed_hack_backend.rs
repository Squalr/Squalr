use squalr_engine_api::commands::{
    privileged_command_request::PrivilegedCommandRequest,
    privileged_command_response::PrivilegedCommandResponse,
    speed_hack::{
        get_multiplier::speed_hack_get_multiplier_request::SpeedHackGetMultiplierRequest,
        inject_payload::speed_hack_inject_payload_request::SpeedHackInjectPayloadRequest,
        set_multiplier::speed_hack_set_multiplier_request::SpeedHackSetMultiplierRequest,
    },
};
use squalr_engine_session::engine_unprivileged_state::EngineUnprivilegedState;
use std::sync::Arc;

#[derive(Clone)]
pub struct SpeedHackBackend {
    engine_unprivileged_state: Arc<EngineUnprivilegedState>,
}

impl SpeedHackBackend {
    pub fn new(engine_unprivileged_state: Arc<EngineUnprivilegedState>) -> Self {
        Self { engine_unprivileged_state }
    }

    pub fn get_multiplier<F>(
        &self,
        callback: F,
    ) -> bool
    where
        F: FnOnce(Result<f64, String>) + Send + Sync + 'static,
    {
        SpeedHackGetMultiplierRequest {}.send_with_result(&self.engine_unprivileged_state, move |result| {
            callback(match result {
                Ok(response) => response.result,
                Err(response) => Err(command_failure(response)),
            });
        })
    }

    pub fn inject_payload<F>(
        &self,
        callback: F,
    ) -> bool
    where
        F: FnOnce(Result<(), String>) + Send + Sync + 'static,
    {
        SpeedHackInjectPayloadRequest {}.send_with_result(&self.engine_unprivileged_state, move |result| {
            callback(match result {
                Ok(response) => response.result,
                Err(response) => Err(command_failure(response)),
            });
        })
    }

    pub fn set_multiplier<F>(
        &self,
        multiplier: f64,
        callback: F,
    ) -> bool
    where
        F: FnOnce(Result<(), String>) + Send + Sync + 'static,
    {
        SpeedHackSetMultiplierRequest { multiplier }.send_with_result(&self.engine_unprivileged_state, move |result| {
            callback(match result {
                Ok(response) => response.result,
                Err(response) => Err(command_failure(response)),
            });
        })
    }
}

fn command_failure(response: PrivilegedCommandResponse) -> String {
    response
        .failure_message()
        .map(str::to_string)
        .unwrap_or_else(|| format!("Speed Hack command failed: {response:?}"))
}
