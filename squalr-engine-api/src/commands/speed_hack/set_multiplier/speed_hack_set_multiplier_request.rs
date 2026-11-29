use crate::commands::privileged_command::PrivilegedCommand;
use crate::commands::privileged_command_request::PrivilegedCommandRequest;
use crate::commands::speed_hack::speed_hack_command::SpeedHackCommand;
use crate::commands::speed_hack::set_multiplier::speed_hack_set_multiplier_response::SpeedHackSetMultiplierResponse;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeedHackSetMultiplierRequest {
    pub multiplier: f64,
}

impl PrivilegedCommandRequest for SpeedHackSetMultiplierRequest {
    type ResponseType = SpeedHackSetMultiplierResponse;

    fn to_engine_command(&self) -> PrivilegedCommand {
        PrivilegedCommand::SpeedHack(SpeedHackCommand::SetMultiplier {
            speed_hack_set_multiplier_request: self.clone(),
        })
    }
}
