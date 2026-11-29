use crate::commands::privileged_command::PrivilegedCommand;
use crate::commands::privileged_command_request::PrivilegedCommandRequest;
use crate::commands::speed_hack::inject_payload::speed_hack_inject_payload_response::SpeedHackInjectPayloadResponse;
use crate::commands::speed_hack::speed_hack_command::SpeedHackCommand;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeedHackInjectPayloadRequest {}

impl PrivilegedCommandRequest for SpeedHackInjectPayloadRequest {
    type ResponseType = SpeedHackInjectPayloadResponse;

    fn to_engine_command(&self) -> PrivilegedCommand {
        PrivilegedCommand::SpeedHack(SpeedHackCommand::InjectPayload {
            speed_hack_inject_payload_request: self.clone(),
        })
    }
}
