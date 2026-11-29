use crate::commands::privileged_command_response::{PrivilegedCommandResponse, TypedPrivilegedCommandResponse};
use crate::commands::speed_hack::speed_hack_response::SpeedHackResponse;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeedHackInjectPayloadResponse {
    pub result: Result<(), String>,
}

impl TypedPrivilegedCommandResponse for SpeedHackInjectPayloadResponse {
    fn to_engine_response(&self) -> PrivilegedCommandResponse {
        PrivilegedCommandResponse::SpeedHack(SpeedHackResponse::InjectPayload {
            speed_hack_inject_payload_response: self.clone(),
        })
    }

    fn from_engine_response(response: PrivilegedCommandResponse) -> Result<Self, PrivilegedCommandResponse> {
        if let PrivilegedCommandResponse::SpeedHack(SpeedHackResponse::InjectPayload {
            speed_hack_inject_payload_response,
        }) = response
        {
            Ok(speed_hack_inject_payload_response)
        } else {
            Err(response)
        }
    }
}
