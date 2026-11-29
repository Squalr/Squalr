use crate::commands::speed_hack::{
    get_multiplier::speed_hack_get_multiplier_request::SpeedHackGetMultiplierRequest,
    inject_payload::speed_hack_inject_payload_request::SpeedHackInjectPayloadRequest,
    set_multiplier::speed_hack_set_multiplier_request::SpeedHackSetMultiplierRequest,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SpeedHackCommand {
    GetMultiplier {
        speed_hack_get_multiplier_request: SpeedHackGetMultiplierRequest,
    },
    InjectPayload {
        speed_hack_inject_payload_request: SpeedHackInjectPayloadRequest,
    },
    SetMultiplier {
        speed_hack_set_multiplier_request: SpeedHackSetMultiplierRequest,
    },
}
