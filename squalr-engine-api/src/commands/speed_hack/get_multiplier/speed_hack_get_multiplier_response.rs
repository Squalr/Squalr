use crate::commands::privileged_command_response::{PrivilegedCommandResponse, TypedPrivilegedCommandResponse};
use crate::commands::speed_hack::speed_hack_response::SpeedHackResponse;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeedHackGetMultiplierResponse {
    pub result: Result<f64, String>,
}

impl TypedPrivilegedCommandResponse for SpeedHackGetMultiplierResponse {
    fn to_engine_response(&self) -> PrivilegedCommandResponse {
        PrivilegedCommandResponse::SpeedHack(SpeedHackResponse::GetMultiplier {
            speed_hack_get_multiplier_response: self.clone(),
        })
    }

    fn from_engine_response(response: PrivilegedCommandResponse) -> Result<Self, PrivilegedCommandResponse> {
        if let PrivilegedCommandResponse::SpeedHack(SpeedHackResponse::GetMultiplier {
            speed_hack_get_multiplier_response,
        }) = response
        {
            Ok(speed_hack_get_multiplier_response)
        } else {
            Err(response)
        }
    }
}
