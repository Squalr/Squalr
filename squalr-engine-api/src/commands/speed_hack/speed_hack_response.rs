use crate::commands::speed_hack::{
    get_multiplier::speed_hack_get_multiplier_response::SpeedHackGetMultiplierResponse,
    inject_payload::speed_hack_inject_payload_response::SpeedHackInjectPayloadResponse,
    set_multiplier::speed_hack_set_multiplier_response::SpeedHackSetMultiplierResponse,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SpeedHackResponse {
    GetMultiplier {
        speed_hack_get_multiplier_response: SpeedHackGetMultiplierResponse,
    },
    InjectPayload {
        speed_hack_inject_payload_response: SpeedHackInjectPayloadResponse,
    },
    SetMultiplier {
        speed_hack_set_multiplier_response: SpeedHackSetMultiplierResponse,
    },
}

impl SpeedHackResponse {
    pub fn failure_message(&self) -> Option<&str> {
        match self {
            Self::GetMultiplier {
                speed_hack_get_multiplier_response,
            } => speed_hack_get_multiplier_response
                .result
                .as_ref()
                .err()
                .map(String::as_str),
            Self::InjectPayload {
                speed_hack_inject_payload_response,
            } => speed_hack_inject_payload_response
                .result
                .as_ref()
                .err()
                .map(String::as_str),
            Self::SetMultiplier {
                speed_hack_set_multiplier_response,
            } => speed_hack_set_multiplier_response
                .result
                .as_ref()
                .err()
                .map(String::as_str),
        }
    }
}
