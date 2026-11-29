use crate::commands::privileged_command::PrivilegedCommand;
use crate::commands::privileged_command_request::PrivilegedCommandRequest;
use crate::commands::speed_hack::speed_hack_command::SpeedHackCommand;
use crate::commands::speed_hack::get_multiplier::speed_hack_get_multiplier_response::SpeedHackGetMultiplierResponse;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeedHackGetMultiplierRequest {}

impl PrivilegedCommandRequest for SpeedHackGetMultiplierRequest {
    type ResponseType = SpeedHackGetMultiplierResponse;

    fn to_engine_command(&self) -> PrivilegedCommand {
        PrivilegedCommand::SpeedHack(SpeedHackCommand::GetMultiplier {
            speed_hack_get_multiplier_request: self.clone(),
        })
    }
}
