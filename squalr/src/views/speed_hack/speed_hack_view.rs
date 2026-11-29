use crate::app_context::AppContext;
use crate::ui::widgets::controls::groupbox::GroupBox;
use eframe::egui::{Align, Layout, Response, Ui, Widget};
use std::sync::Arc;

#[derive(Clone)]
pub struct SpeedHackView {
    app_context: Arc<AppContext>,
}

impl SpeedHackView {
    pub const WINDOW_ID: &'static str = "window_speed_hack";

    pub fn new(app_context: Arc<AppContext>) -> Self {
        Self { app_context }
    }

    fn status_message() -> &'static str {
        #[cfg(target_os = "windows")]
        {
            "The Windows backend is not available yet."
        }

        #[cfg(not(target_os = "windows"))]
        {
            "Speed Hack is unsupported on this platform."
        }
    }
}

impl Widget for SpeedHackView {
    fn ui(
        self,
        user_interface: &mut Ui,
    ) -> Response {
        let theme = self.app_context.theme.clone();
        let available_width = user_interface.available_width();

        user_interface
            .allocate_ui_with_layout(user_interface.available_size(), Layout::top_down(Align::Min), |user_interface| {
                user_interface.add(
                    GroupBox::new_from_theme(&theme, "Speed Hack", |user_interface| {
                        user_interface.label(Self::status_message());
                        user_interface.label("No target-process changes are available from this window.");
                    })
                    .desired_width(available_width),
                );
            })
            .response
    }
}
