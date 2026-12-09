use crate::{
    app_context::AppContext,
    ui::{
        theme::Theme,
        widgets::controls::{button::Button as ThemeButton, slider::Slider},
    },
    views::process_selector::view_data::process_selector_view_data::ProcessSelectorViewData,
};
use eframe::egui::{Align, Align2, Key, Layout, Response, RichText, Sense, TextEdit, Ui, UiBuilder, Widget};
use epaint::{CornerRadius, Margin, Stroke, StrokeKind, vec2};
use squalr_engine_api::{dependency_injection::dependency::Dependency, structures::processes::opened_process_info::OpenedProcessInfo};
use std::sync::{Arc, RwLock};

use super::speed_hack_backend::SpeedHackBackend;

const PRESET_MULTIPLIERS: [f64; 12] = [0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0, 10.0, 25.0, 50.0, 100.0];
const MINIMUM_MULTIPLIER: f64 = 0.0;
const MAXIMUM_MULTIPLIER: f64 = 10_000.0;
const VIEW_CONTENT_PADDING: f32 = 12.0;
const SPEED_CONTROL_COLUMN_WIDTH: f32 = 112.0;
const SPEED_CONTROL_INPUT_MARGIN: Margin = Margin::symmetric(4, 2);

#[derive(Clone)]
pub struct SpeedHackView {
    app_context: Arc<AppContext>,
    process_selector_view_data: Dependency<ProcessSelectorViewData>,
    backend: SpeedHackBackend,
    view_state: Arc<RwLock<SpeedHackViewState>>,
}

impl SpeedHackView {
    pub const WINDOW_ID: &'static str = "window_speed_hack";

    pub fn new(app_context: Arc<AppContext>) -> Self {
        let process_selector_view_data = app_context
            .dependency_container
            .get_dependency::<ProcessSelectorViewData>();

        Self {
            backend: SpeedHackBackend::new(app_context.engine_unprivileged_state.clone()),
            app_context,
            process_selector_view_data,
            view_state: Arc::new(RwLock::new(SpeedHackViewState::default())),
        }
    }
}

struct SpeedHackViewState {
    active_process_key: Option<(u32, u64)>,
    current_multiplier: f64,
    preset_index: usize,
    custom_multiplier_text: String,
    payload_loaded: bool,
    payload_injection_pending: bool,
    status_message: Option<String>,
}

impl Default for SpeedHackViewState {
    fn default() -> Self {
        Self {
            active_process_key: None,
            current_multiplier: 1.0,
            preset_index: 3,
            custom_multiplier_text: "1".to_string(),
            payload_loaded: false,
            payload_injection_pending: false,
            status_message: None,
        }
    }
}

impl SpeedHackViewState {
    fn sync_process(
        &mut self,
        opened_process: &OpenedProcessInfo,
    ) -> bool {
        let process_key = (opened_process.get_process_id_raw(), opened_process.get_handle());
        if self.active_process_key == Some(process_key) {
            return false;
        }

        self.active_process_key = Some(process_key);
        self.update_display_multiplier(1.0);
        self.payload_loaded = false;
        self.payload_injection_pending = false;
        self.status_message = Some("Reading the selected process speed state.".to_string());
        true
    }

    fn apply_multiplier(
        &mut self,
        multiplier: f64,
    ) -> bool {
        if !Self::is_valid_multiplier(multiplier) {
            self.status_message = Some(format!(
                "Multiplier must be a finite value between {MINIMUM_MULTIPLIER} and {MAXIMUM_MULTIPLIER}."
            ));
            return false;
        }

        self.status_message = Some("Updating the selected process speed state.".to_string());
        true
    }

    fn update_display_multiplier(
        &mut self,
        multiplier: f64,
    ) {
        self.current_multiplier = multiplier;
        self.custom_multiplier_text = multiplier.to_string();
        self.preset_index = Self::nearest_preset_index(multiplier);
    }

    fn nearest_preset_index(multiplier: f64) -> usize {
        let mut closest_preset_index = 0;
        for candidate_preset_index in 1..PRESET_MULTIPLIERS.len() {
            if (PRESET_MULTIPLIERS[candidate_preset_index] - multiplier).abs() < (PRESET_MULTIPLIERS[closest_preset_index] - multiplier).abs() {
                closest_preset_index = candidate_preset_index;
            }
        }

        closest_preset_index
    }

    fn is_valid_multiplier(multiplier: f64) -> bool {
        multiplier.is_finite() && (MINIMUM_MULTIPLIER..=MAXIMUM_MULTIPLIER).contains(&multiplier)
    }
}

fn add_text_button(
    user_interface: &mut Ui,
    theme: &Theme,
    label: &str,
    width: f32,
) -> Response {
    let response = user_interface.add_sized(
        vec2(width, 28.0),
        ThemeButton::new_from_theme(theme)
            .background_color(theme.background_control)
            .border_width(1.0)
            .border_color(theme.submenu_border),
    );
    user_interface.painter().text(
        response.rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme.font_library.font_noto_sans.font_normal.clone(),
        theme.foreground,
    );

    response
}

impl Widget for SpeedHackView {
    fn ui(
        self,
        user_interface: &mut Ui,
    ) -> Response {
        let Some(process_selector_view_data) = self
            .process_selector_view_data
            .read("Speed hack view selected process")
        else {
            return user_interface.allocate_response(vec2(0.0, 0.0), Sense::hover());
        };
        let Some(opened_process) = process_selector_view_data.opened_process.clone() else {
            return user_interface.allocate_response(vec2(0.0, 0.0), Sense::hover());
        };
        drop(process_selector_view_data);

        let mut view_state = match self.view_state.write() {
            Ok(view_state) => view_state,
            Err(error) => {
                log::error!("Failed to update Speed Hack view state: {error}");
                return user_interface.allocate_response(vec2(0.0, 0.0), Sense::hover());
            }
        };
        let should_read_multiplier = view_state.sync_process(&opened_process);
        let process_key = (opened_process.get_process_id_raw(), opened_process.get_handle());

        let theme = self.app_context.theme.as_ref();
        let (allocated_rectangle, response) = user_interface.allocate_exact_size(user_interface.available_size(), Sense::empty());
        let mut content_user_interface = user_interface.new_child(
            UiBuilder::new()
                .max_rect(allocated_rectangle.shrink(VIEW_CONTENT_PADDING))
                .layout(Layout::top_down(Align::Min)),
        );

        content_user_interface.label(
            RichText::new(format!("{} (PID: {})", opened_process.get_name(), opened_process.get_process_id_raw()))
                .font(theme.font_library.font_noto_sans.font_normal.clone())
                .color(theme.foreground),
        );
        content_user_interface.label(
            RichText::new("Speed hack requires DLL injection into the process code. Be sure to save your game first in case of issues.")
                .font(theme.font_library.font_noto_sans.font_normal.clone())
                .color(theme.foreground_preview),
        );
        let mut inject_payload_requested = false;
        content_user_interface.horizontal(|user_interface| {
            let injection_is_enabled = !view_state.payload_injection_pending;
            inject_payload_requested = user_interface
                .add_enabled_ui(injection_is_enabled, |user_interface| {
                    add_text_button(user_interface, theme, "Inject DLL", SPEED_CONTROL_COLUMN_WIDTH).clicked()
                })
                .inner;
            if view_state.payload_loaded {
                user_interface.add_space(8.0);
                user_interface.label(
                    RichText::new("Payload loaded.")
                        .font(theme.font_library.font_noto_sans.font_normal.clone())
                        .color(theme.foreground_preview),
                );
            }
        });
        if inject_payload_requested {
            view_state.payload_injection_pending = true;
            view_state.status_message = Some("Loading the Squalr Speed Hack payload.".to_string());
        }
        content_user_interface.add_space(4.0);
        content_user_interface.label(
            RichText::new(format!("Current Multiplier: {}x", view_state.current_multiplier))
                .font(theme.font_library.font_noto_sans.font_normal.clone())
                .color(theme.foreground),
        );
        content_user_interface.add_space(4.0);

        let mut requested_multiplier = None;
        content_user_interface.horizontal(|user_interface| {
            let mut preset_slider_value = view_state.preset_index as i64;
            let preset_slider = Slider::new_from_theme(theme)
                .current_value(&mut preset_slider_value)
                .minimum_value(0)
                .maximum_value(PRESET_MULTIPLIERS.len() as i64 - 1)
                .with_tooltip_text("Select a speed multiplier preset.");
            if user_interface.add(preset_slider).changed() {
                requested_multiplier = Some(PRESET_MULTIPLIERS[preset_slider_value as usize]);
            }
            user_interface.add_space(8.0);
            user_interface.allocate_ui_with_layout(
                vec2(40.0, user_interface.available_height()),
                Layout::right_to_left(Align::Center),
                |user_interface| {
                    user_interface.label(
                        RichText::new(format!("{}x", PRESET_MULTIPLIERS[preset_slider_value as usize]))
                            .font(theme.font_library.font_noto_sans.font_normal.clone())
                            .color(theme.foreground),
                    );
                },
            );
            user_interface.add_space(8.0);
            user_interface.label(
                RichText::new("Preset")
                    .font(theme.font_library.font_noto_sans.font_normal.clone())
                    .color(theme.foreground),
            );
        });
        content_user_interface.add_space(8.0);
        content_user_interface.label(
            RichText::new("Custom (0 - 10000):")
                .font(theme.font_library.font_noto_sans.font_normal.clone())
                .color(theme.foreground),
        );
        content_user_interface.add_space(4.0);

        content_user_interface.horizontal(|user_interface| {
            let custom_input_response = user_interface.add(
                TextEdit::singleline(&mut view_state.custom_multiplier_text)
                    .desired_width(SPEED_CONTROL_COLUMN_WIDTH - SPEED_CONTROL_INPUT_MARGIN.sum().x)
                    .min_size(vec2(SPEED_CONTROL_COLUMN_WIDTH, 28.0))
                    .margin(SPEED_CONTROL_INPUT_MARGIN)
                    .horizontal_align(Align::Center)
                    .vertical_align(Align::Center)
                    .font(theme.font_library.font_noto_sans.font_normal.clone())
                    .background_color(theme.background_primary)
                    .text_color(theme.foreground)
                    .frame(true),
            );
            user_interface.painter().rect_stroke(
                custom_input_response.rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, theme.submenu_border),
                StrokeKind::Inside,
            );
            user_interface.add_space(8.0);
            let apply_custom_multiplier = add_text_button(user_interface, theme, "Apply", SPEED_CONTROL_COLUMN_WIDTH).clicked()
                || (custom_input_response.lost_focus() && user_interface.input(|input_state| input_state.key_pressed(Key::Enter)));

            if apply_custom_multiplier {
                match view_state.custom_multiplier_text.trim().parse::<f64>() {
                    Ok(multiplier) if SpeedHackViewState::is_valid_multiplier(multiplier) => {
                        requested_multiplier = Some(multiplier);
                    }
                    _ => {
                        view_state.status_message = Some(format!("Enter a finite multiplier between {MINIMUM_MULTIPLIER} and {MAXIMUM_MULTIPLIER}."));
                    }
                }
            }
        });
        content_user_interface.add_space(8.0);
        content_user_interface.horizontal(|user_interface| {
            if add_text_button(user_interface, theme, "Pause (0x)", SPEED_CONTROL_COLUMN_WIDTH).clicked() {
                requested_multiplier = Some(0.0);
            }
            user_interface.add_space(8.0);
            if add_text_button(user_interface, theme, "Reset (1x)", SPEED_CONTROL_COLUMN_WIDTH).clicked() {
                requested_multiplier = Some(1.0);
            }
        });

        let multiplier_to_apply = requested_multiplier.filter(|multiplier| view_state.apply_multiplier(*multiplier));

        if let Some(status_message) = &view_state.status_message {
            content_user_interface.add_space(8.0);
            content_user_interface.label(
                RichText::new(status_message)
                    .font(theme.font_library.font_noto_sans.font_normal.clone())
                    .color(theme.foreground_preview),
            );
        }

        drop(view_state);

        if should_read_multiplier && multiplier_to_apply.is_none() && !inject_payload_requested {
            let view_state_for_callback = self.view_state.clone();
            let read_was_dispatched = self.backend.get_multiplier(move |result| {
                update_view_state_for_process(&view_state_for_callback, process_key, move |view_state| match result {
                    Ok(multiplier) if SpeedHackViewState::is_valid_multiplier(multiplier) => {
                        view_state.update_display_multiplier(multiplier);
                        view_state.payload_loaded = true;
                        view_state.status_message = None;
                    }
                    Ok(_) => {
                        view_state.status_message = Some("The payload returned an invalid multiplier.".to_string());
                    }
                    Err(error) => {
                        if !view_state.payload_loaded && !view_state.payload_injection_pending {
                            view_state.status_message = Some("Status: Click the [Inject DLL] button to enable speed hack.".to_string());
                        } else {
                            view_state.status_message = Some(format!("Unable to read speed state: {error}"));
                        }
                    }
                });
            });
            if !read_was_dispatched {
                update_view_state_for_process(&self.view_state, process_key, |view_state| {
                    view_state.status_message = Some("Unable to dispatch the speed state read request.".to_string());
                });
            }
        }

        if inject_payload_requested {
            let view_state_for_callback = self.view_state.clone();
            let backend_for_callback = self.backend.clone();
            let injection_was_dispatched = self.backend.inject_payload(move |result| match result {
                Ok(()) => {
                    update_view_state_for_process(&view_state_for_callback, process_key, |view_state| {
                        view_state.payload_loaded = true;
                        view_state.payload_injection_pending = false;
                        view_state.status_message = Some("Payload loaded; refreshing the multiplier.".to_string());
                    });

                    let view_state_for_read_callback = view_state_for_callback.clone();
                    let read_was_dispatched = backend_for_callback.get_multiplier(move |result| {
                        update_view_state_for_process(&view_state_for_read_callback, process_key, move |view_state| match result {
                            Ok(multiplier) if SpeedHackViewState::is_valid_multiplier(multiplier) => {
                                view_state.update_display_multiplier(multiplier);
                                view_state.payload_loaded = true;
                                view_state.status_message = Some("Squalr Speed Hack payload loaded.".to_string());
                            }
                            Ok(_) => {
                                view_state.status_message = Some("The payload returned an invalid multiplier.".to_string());
                            }
                            Err(error) => {
                                view_state.status_message = Some(format!("Payload loaded, but unable to read speed state: {error}"));
                            }
                        });
                    });
                    if !read_was_dispatched {
                        update_view_state_for_process(&view_state_for_callback, process_key, |view_state| {
                            view_state.status_message = Some("Payload loaded, but unable to dispatch the multiplier read request.".to_string());
                        });
                    }
                }
                Err(error) => {
                    update_view_state_for_process(&view_state_for_callback, process_key, move |view_state| {
                        view_state.payload_injection_pending = false;
                        view_state.status_message = Some(format!("Unable to load Squalr Speed Hack payload: {error}"));
                    });
                }
            });
            if !injection_was_dispatched {
                update_view_state_for_process(&self.view_state, process_key, |view_state| {
                    view_state.payload_injection_pending = false;
                    view_state.status_message = Some("Unable to dispatch the payload load request.".to_string());
                });
            }
        }

        if let Some(multiplier) = multiplier_to_apply {
            let view_state_for_callback = self.view_state.clone();
            let update_was_dispatched = self.backend.set_multiplier(multiplier, move |result| {
                update_view_state_for_process(&view_state_for_callback, process_key, move |view_state| match result {
                    Ok(()) => {
                        view_state.update_display_multiplier(multiplier);
                        view_state.status_message = Some("Speed multiplier updated.".to_string());
                    }
                    Err(error) => {
                        view_state.status_message = Some(format!("Unable to update speed state: {error}"));
                    }
                });
            });
            if !update_was_dispatched {
                update_view_state_for_process(&self.view_state, process_key, |view_state| {
                    view_state.status_message = Some("Unable to dispatch the speed state update request.".to_string());
                });
            }
        }

        response
    }
}

fn update_view_state_for_process(
    view_state: &Arc<RwLock<SpeedHackViewState>>,
    process_key: (u32, u64),
    update: impl FnOnce(&mut SpeedHackViewState),
) {
    match view_state.write() {
        Ok(mut view_state) if view_state.active_process_key == Some(process_key) => update(&mut view_state),
        Ok(_) => {}
        Err(error) => log::error!("Failed to update Speed Hack view state: {error}"),
    }
}
