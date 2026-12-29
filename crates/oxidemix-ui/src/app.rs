//! Lightweight native `egui + wgpu` shell following vMix operator ergonomics.
//!
//! All controls dispatch strict [`CommandEnvelope`] messages through
//! [`SwitcherStateMachine`] — no UI widget mutates switcher state directly.
//! Operator safety guards (Padlock, FTB banner, Alerts, Safe Areas) live purely
//! in local UI state so JSON Schema v1.0.0 remains strictly frozen.

use std::collections::HashSet;
use std::time::Duration;

use eframe::egui;
use oxidemix_core::{
    padlock_allows_action, AlertKind, AlertQueue, AudioBusId, CommandEnvelope, CommandType,
    OverlayMode, PadlockAction, SwitcherState, SwitcherStateMachine, TallyConvention,
    TransitionType, SCHEMA_VERSION,
};
use serde_json::{json, Map, Value};

const COLOR_BG: egui::Color32 = egui::Color32::from_rgb(13, 15, 19);
const COLOR_PANEL: egui::Color32 = egui::Color32::from_rgb(20, 23, 29);
const COLOR_SURFACE: egui::Color32 = egui::Color32::from_rgb(27, 31, 39);
const COLOR_BORDER: egui::Color32 = egui::Color32::from_rgb(44, 50, 62);
const COLOR_TEXT: egui::Color32 = egui::Color32::from_rgb(232, 238, 245);
const COLOR_MUTED: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);
const COLOR_AMBER: egui::Color32 = egui::Color32::from_rgb(217, 119, 6);
const COLOR_EMERALD: egui::Color32 = egui::Color32::from_rgb(22, 163, 74);
const COLOR_RED: egui::Color32 = egui::Color32::from_rgb(220, 38, 38);
const COLOR_BLUE: egui::Color32 = egui::Color32::from_rgb(37, 99, 235);

const COLOR_CYAN: egui::Color32 = egui::Color32::from_rgb(14, 165, 233);
const COLOR_MUTED_BLUE: egui::Color32 = egui::Color32::from_rgb(56, 130, 210);

const INPUT_CARD_EXPANDED_W: f32 = 204.0;
const INPUT_CARD_COLLAPSED_W: f32 = 64.0;
const INPUT_CARD_GAP: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct TransitionSlot {
    effect: TransitionType,
    duration_ms: f64,
}

const fn transition_type_str(tr: TransitionType) -> &'static str {
    match tr {
        TransitionType::Cut => "cut",
        TransitionType::Fade => "fade",
        TransitionType::Merge => "merge",
        TransitionType::Wipe => "wipe",
        TransitionType::Stinger => "stinger",
    }
}

const fn transition_type_label(tr: TransitionType) -> &'static str {
    match tr {
        TransitionType::Cut => "Cut",
        TransitionType::Fade => "Fade",
        TransitionType::Merge => "Merge",
        TransitionType::Wipe => "Wipe",
        TransitionType::Stinger => "Stinger",
    }
}

/// Native OxideMix application shell driven strictly by [`SwitcherStateMachine`].
#[derive(Debug)]
pub struct OxideMixApp {
    machine: SwitcherStateMachine,
    command_seq: u64,
    show_audio_mixer: bool,
    audio_mixer_detached: bool,
    show_extended_buses: bool,
    padlock_locked: bool,
    ftb_active: bool,
    ftb_includes_audio: bool,
    transition_slots: [TransitionSlot; 4],
    safe_areas_enabled: bool,
    recording_active: bool,
    low_volume_alert_enabled: bool,
    alerts: AlertQueue,
    collapsed_inputs: HashSet<String>,
    live_paused_inputs: HashSet<String>,
    last_feedback: String,
    last_feedback_is_error: bool,
}

impl Default for OxideMixApp {
    fn default() -> Self {
        Self::new()
    }
}

impl OxideMixApp {
    #[must_use]
    pub fn new() -> Self {
        let machine = match SwitcherStateMachine::new(SwitcherState::default_minimal()) {
            Ok(m) => m,
            Err(_) => unreachable_default_state(),
        };
        Self {
            machine,
            command_seq: 1,
            show_audio_mixer: true,
            audio_mixer_detached: false,
            show_extended_buses: false,
            padlock_locked: false,
            ftb_active: false,
            ftb_includes_audio: true,
            transition_slots: [
                TransitionSlot {
                    effect: TransitionType::Fade,
                    duration_ms: 500.0,
                },
                TransitionSlot {
                    effect: TransitionType::Merge,
                    duration_ms: 500.0,
                },
                TransitionSlot {
                    effect: TransitionType::Wipe,
                    duration_ms: 500.0,
                },
                TransitionSlot {
                    effect: TransitionType::Stinger,
                    duration_ms: 1000.0,
                },
            ],
            safe_areas_enabled: false,
            recording_active: false,
            low_volume_alert_enabled: false,
            alerts: AlertQueue::default(),
            collapsed_inputs: HashSet::new(),
            live_paused_inputs: HashSet::new(),
            last_feedback: "Contract v1.0.0 ready".to_owned(),
            last_feedback_is_error: false,
        }
    }

    fn check_padlock(&mut self, action: PadlockAction, label: &str) -> bool {
        if padlock_allows_action(self.padlock_locked, action) {
            return true;
        }
        self.last_feedback = format!("Padlock active: {label} is locked");
        self.last_feedback_is_error = true;
        false
    }

    fn sync_alerts(&mut self) {
        let master = self.machine.state().audio_buses.get(AudioBusId::M);
        self.alerts.set(AlertKind::FadeToBlack, self.ftb_active);
        self.alerts.set(AlertKind::NoRecording, false);
        self.alerts.set(
            AlertKind::LowVolume,
            self.low_volume_alert_enabled && !master.muted && master.peak_db < -20.0,
        );
    }

    fn dispatch(&mut self, command_type: CommandType, payload_value: Value) {
        let payload: Map<String, Value> = match payload_value {
            Value::Object(map) => map,
            _ => {
                self.last_feedback = "Internal payload must be a JSON object".to_owned();
                self.last_feedback_is_error = true;
                return;
            }
        };

        let request_id = format!("ui-{:06}", self.command_seq);
        self.command_seq = self.command_seq.saturating_add(1);

        let envelope = CommandEnvelope {
            schema_version: SCHEMA_VERSION.to_owned(),
            request_id,
            timestamp: "2026-12-28T00:00:00Z".to_owned(),
            command_type,
            payload,
        };

        let result = self.machine.dispatch(envelope);
        if result.ok {
            if let Some(warning) = result.warnings.first() {
                self.last_feedback = warning.clone();
            } else {
                self.last_feedback = format!("{command_type:?} committed");
            }
            self.last_feedback_is_error = false;
        } else {
            self.last_feedback = result
                .error
                .unwrap_or_else(|| "Command rejected".to_owned());
            self.last_feedback_is_error = true;
        }
    }

    fn tally_colors(&self) -> (egui::Color32, egui::Color32) {
        match self.machine.state().tally_convention {
            TallyConvention::Vmix => (COLOR_AMBER, COLOR_EMERALD),
            TallyConvention::Conventional => (COLOR_EMERALD, COLOR_RED),
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("oxidemix_top_bar")
            .frame(
                egui::Frame::new()
                    .fill(COLOR_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(egui::Stroke::new(1.0_f32, COLOR_BORDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("OXIDEMIX")
                            .strong()
                            .size(15.0)
                            .color(COLOR_TEXT),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(self.machine.state().active_preset_name.as_str())
                            .color(COLOR_MUTED),
                    );
                    ui.separator();

                    let convention = self.machine.state().tally_convention;
                    let conv_label = match convention {
                        TallyConvention::Vmix => "Tally: vMix (Amber/Green)",
                        TallyConvention::Conventional => "Tally: Conventional (Green/Red)",
                    };
                    if ui.button(conv_label).clicked() {
                        let next = match convention {
                            TallyConvention::Vmix => "conventional",
                            TallyConvention::Conventional => "vmix",
                        };
                        self.dispatch(
                            CommandType::TallyConventionSet,
                            json!({ "convention": next }),
                        );
                    }

                    let mixer_btn = if self.show_audio_mixer {
                        "Hide Audio Mixer"
                    } else {
                        "Show Audio Mixer"
                    };
                    if ui.button(mixer_btn).clicked() {
                        self.show_audio_mixer = !self.show_audio_mixer;
                    }

                    let rec_label = if self.recording_active {
                        "Stop Rec"
                    } else {
                        "Rec"
                    };
                    let rec_fill = if self.recording_active {
                        COLOR_RED
                    } else {
                        COLOR_SURFACE
                    };
                    let rec_btn = egui::Button::new(
                        egui::RichText::new(rec_label).size(12.0).color(COLOR_TEXT),
                    )
                    .fill(rec_fill);
                    if ui.add(rec_btn).clicked() {
                        if self.recording_active {
                            if self.check_padlock(PadlockAction::StopRecording, "Stop Recording") {
                                self.recording_active = false;
                                self.last_feedback = "Recording stopped".to_owned();
                                self.last_feedback_is_error = false;
                            }
                        } else {
                            self.recording_active = true;
                            self.last_feedback = "Recording armed (UI state)".to_owned();
                            self.last_feedback_is_error = false;
                        }
                    }

                    let lock_resp = draw_padlock_button(ui, self.padlock_locked);
                    if lock_resp.clicked() {
                        self.padlock_locked = !self.padlock_locked;
                        self.last_feedback = if self.padlock_locked {
                            "Padlock ON: destructive actions blocked".to_owned()
                        } else {
                            "Padlock OFF: all actions unlocked".to_owned()
                        };
                        self.last_feedback_is_error = false;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let msg_color = if self.last_feedback_is_error {
                            COLOR_RED
                        } else {
                            COLOR_MUTED
                        };
                        ui.label(
                            egui::RichText::new(self.last_feedback.as_str())
                                .size(12.0)
                                .color(msg_color),
                        );
                    });
                });
            });
    }

    fn render_audio_mixer(&mut self, ctx: &egui::Context) {
        if !self.show_audio_mixer {
            return;
        }
        if self.audio_mixer_detached {
            egui::Window::new("Audio Mixer")
                .default_width(268.0)
                .min_width(210.0)
                .resizable(true)
                .frame(
                    egui::Frame::new()
                        .fill(COLOR_PANEL)
                        .inner_margin(egui::Margin::symmetric(10, 10))
                        .stroke(egui::Stroke::new(1.0_f32, COLOR_BORDER)),
                )
                .show(ctx, |ui| {
                    self.render_audio_mixer_contents(ui);
                });
        } else {
            egui::SidePanel::right("oxidemix_audio_mixer")
                .resizable(true)
                .default_width(268.0)
                .min_width(210.0)
                .frame(
                    egui::Frame::new()
                        .fill(COLOR_PANEL)
                        .inner_margin(egui::Margin::symmetric(10, 10))
                        .stroke(egui::Stroke::new(1.0_f32, COLOR_BORDER)),
                )
                .show(ctx, |ui| {
                    self.render_audio_mixer_contents(ui);
                });
        }
    }

    fn render_audio_mixer_contents(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Audio Mixer")
                    .strong()
                    .color(COLOR_TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dock_label = if self.audio_mixer_detached {
                    "Dock"
                } else {
                    "Pin"
                };
                if ui
                    .small_button(dock_label)
                    .on_hover_text("Detach or dock Audio Mixer window")
                    .clicked()
                {
                    self.audio_mixer_detached = !self.audio_mixer_detached;
                }
                let label = if self.show_extended_buses {
                    "M/A/B"
                } else {
                    "Show A-G"
                };
                if ui.small_button(label).clicked() {
                    self.show_extended_buses = !self.show_extended_buses;
                }
            });
        });
        ui.separator();

        let mut pending_commands: Vec<(CommandType, Value)> = Vec::new();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(
                egui::RichText::new("BUSES (dBFS)")
                    .size(11.0)
                    .strong()
                    .color(COLOR_MUTED),
            );
            ui.checkbox(&mut self.low_volume_alert_enabled, "Low Vol Alert (-20 dB)");

            for bus_id in AudioBusId::ALL {
                if !self.show_extended_buses
                    && !matches!(bus_id, AudioBusId::M | AudioBusId::A | AudioBusId::B)
                {
                    continue;
                }
                let bus = self.machine.state().audio_buses.get(bus_id);
                let mut gain_db = bus.gain_db;
                let muted = bus.muted;
                let solo = bus.solo;
                let peak_db = bus.peak_db;
                let clipping = bus.clipping || peak_db >= -0.1;
                let label = bus.label.clone();

                egui::Frame::new()
                    .fill(COLOR_SURFACE)
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(label).strong().color(COLOR_TEXT));
                            let (led_rect, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            draw_clip_led(ui.painter(), led_rect.center(), clipping);
                            if clipping {
                                ui.label(
                                    egui::RichText::new("CLIP")
                                        .size(10.0)
                                        .strong()
                                        .color(COLOR_RED),
                                );
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if draw_mute_button(ui, muted).clicked() {
                                        pending_commands.push((
                                            CommandType::AudioUpdateBus,
                                            json!({
                                                "busId": bus_id.as_str(),
                                                "toggleMute": true
                                            }),
                                        ));
                                    }
                                    let solo_fill = if solo { COLOR_AMBER } else { COLOR_BORDER };
                                    let solo_resp = ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("S")
                                                    .size(11.0)
                                                    .color(COLOR_TEXT),
                                            )
                                            .fill(solo_fill),
                                        )
                                        .on_hover_text(
                                            "Non-destructive Solo (Headphones \
                                             AFL/PFL only; Master bus is unaffected)",
                                        );
                                    if solo_resp.clicked() {
                                        pending_commands.push((
                                            CommandType::AudioUpdateBus,
                                            json!({
                                                "busId": bus_id.as_str(),
                                                "solo": !solo
                                            }),
                                        ));
                                    }
                                },
                            );
                        });
                        ui.add_space(3.0);
                        draw_dbfs_meter_bar(ui, peak_db, muted, clipping);
                        ui.add_space(2.0);
                        let changed = ui
                            .add(egui::Slider::new(&mut gain_db, -60.0..=12.0).suffix(" dB"))
                            .changed();
                        if changed {
                            pending_commands.push((
                                CommandType::AudioUpdateBus,
                                json!({
                                    "busId": bus_id.as_str(),
                                    "gainDb": gain_db
                                }),
                            ));
                        }
                    });
                ui.add_space(4.0);
            }
        });

        for (cmd, payload) in pending_commands {
            self.dispatch(cmd, payload);
        }
    }

    fn render_input_bar(&mut self, ctx: &egui::Context) {
        let (preview_color, program_color) = self.tally_colors();
        let state = self.machine.state();
        let preview_id = state.preview_input_id.clone();
        let program_id = state.program_input_id.clone();
        let inputs: Vec<(String, u32, String, bool, bool)> = state
            .inputs
            .iter()
            .map(|i| {
                (
                    i.id.clone(),
                    i.index,
                    i.name.clone(),
                    i.audio.muted,
                    i.audio.follow_video,
                )
            })
            .collect();
        let overlay_active_for: Vec<Vec<u8>> = inputs
            .iter()
            .map(|(id, _, _, _, _)| {
                state
                    .overlays
                    .iter()
                    .filter(|ov| ov.active && ov.input_id.as_deref() == Some(id.as_str()))
                    .map(|ov| ov.channel)
                    .collect()
            })
            .collect();

        let mut pending: Vec<(CommandType, Value)> = Vec::new();
        let mut toggle_collapse: Option<String> = None;
        let mut toggle_pause: Option<String> = None;

        egui::TopBottomPanel::bottom("oxidemix_input_bar")
            .resizable(true)
            .default_height(158.0)
            .min_height(96.0)
            .frame(
                egui::Frame::new()
                    .fill(COLOR_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(egui::Stroke::new(1.0_f32, COLOR_BORDER)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("INPUTS")
                        .size(11.0)
                        .strong()
                        .color(COLOR_MUTED),
                );
                ui.add_space(4.0);
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    let view_clip = ui.clip_rect().expand(64.0);
                    ui.horizontal(|ui| {
                        for (idx, (id, input_index, name, muted, follow_video)) in
                            inputs.iter().enumerate()
                        {
                            let is_collapsed = self.collapsed_inputs.contains(id);
                            let is_paused = self.live_paused_inputs.contains(id);
                            let card_w = if is_collapsed {
                                INPUT_CARD_COLLAPSED_W
                            } else {
                                INPUT_CARD_EXPANDED_W
                            };
                            let card_h = 112.0_f32;
                            let next_min = ui.cursor().min;
                            let est_rect =
                                egui::Rect::from_min_size(next_min, egui::vec2(card_w, card_h));

                            if !view_clip.intersects(est_rect) {
                                ui.allocate_space(egui::vec2(card_w + INPUT_CARD_GAP, card_h));
                                continue;
                            }

                            let is_program = *id == program_id;
                            let is_preview = *id == preview_id;
                            let border_color = if is_program {
                                program_color
                            } else if is_preview {
                                preview_color
                            } else {
                                COLOR_BORDER
                            };

                            egui::Frame::new()
                                .fill(COLOR_SURFACE)
                                .corner_radius(egui::CornerRadius::same(4))
                                .stroke(egui::Stroke::new(2.0_f32, border_color))
                                .inner_margin(egui::Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_width(card_w - 16.0);
                                    ui.horizontal(|ui| {
                                        if draw_chevron_button(ui, is_collapsed)
                                            .on_hover_text("Collapse/Expand input card")
                                            .clicked()
                                        {
                                            toggle_collapse = Some(id.clone());
                                        }
                                        if is_collapsed {
                                            ui.label(
                                                egui::RichText::new(format!("{input_index}"))
                                                    .strong()
                                                    .color(COLOR_TEXT),
                                            );
                                        } else {
                                            let badge = if is_program {
                                                ("PGM", program_color)
                                            } else if is_preview {
                                                ("PRV", preview_color)
                                            } else {
                                                ("IDLE", COLOR_MUTED)
                                            };
                                            ui.colored_label(badge.1, badge.0);
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{input_index} {name}"
                                                ))
                                                .strong()
                                                .color(COLOR_TEXT),
                                            );
                                        }
                                    });

                                    if is_collapsed {
                                        ui.add_space(4.0);
                                        if ui.small_button("PRV").clicked() {
                                            pending.push((
                                                CommandType::PreviewSelect,
                                                json!({ "inputId": id }),
                                            ));
                                        }
                                        if ui.small_button("CUT").clicked() {
                                            pending.push((
                                                CommandType::PreviewSelect,
                                                json!({ "inputId": id }),
                                            ));
                                            pending.push((
                                                CommandType::TransitionExecute,
                                                json!({ "type": "cut", "durationMs": 0 }),
                                            ));
                                        }
                                        return;
                                    }

                                    ui.add_space(4.0);
                                    let (thumb_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(card_w - 20.0, 26.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        thumb_rect,
                                        egui::CornerRadius::same(2),
                                        COLOR_BG,
                                    );
                                    ui.painter().text(
                                        thumb_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        if is_paused { "LIVE PAUSED" } else { "FEED" },
                                        egui::FontId::proportional(10.0),
                                        if is_paused { COLOR_AMBER } else { COLOR_MUTED },
                                    );
                                    ui.add_space(4.0);

                                    ui.horizontal(|ui| {
                                        if ui.small_button("PRV").clicked() {
                                            pending.push((
                                                CommandType::PreviewSelect,
                                                json!({ "inputId": id }),
                                            ));
                                        }
                                        if ui.small_button("Cut").clicked() {
                                            pending.push((
                                                CommandType::PreviewSelect,
                                                json!({ "inputId": id }),
                                            ));
                                            pending.push((
                                                CommandType::TransitionExecute,
                                                json!({ "type": "cut", "durationMs": 0 }),
                                            ));
                                        }
                                        if draw_mute_button(ui, *muted).clicked() {
                                            pending.push((
                                                CommandType::AudioUpdateInput,
                                                json!({ "inputId": id, "toggleMute": true }),
                                            ));
                                        }
                                        if draw_pause_button(ui, is_paused)
                                            .on_hover_text(
                                                "Live Pause (freezes preview only; \
                                                 audio & MultiCorder unaffected)",
                                            )
                                            .clicked()
                                        {
                                            toggle_pause = Some(id.clone());
                                        }
                                        let afv_fill = if *follow_video {
                                            COLOR_EMERALD
                                        } else {
                                            COLOR_BORDER
                                        };
                                        let afv_btn = egui::Button::new(
                                            egui::RichText::new("AFV").size(10.0).color(COLOR_TEXT),
                                        )
                                        .fill(afv_fill);
                                        if ui
                                            .add(afv_btn)
                                            .on_hover_text("Audio Follow Video")
                                            .clicked()
                                        {
                                            pending.push((
                                                CommandType::AudioUpdateInput,
                                                json!({
                                                    "inputId": id,
                                                    "followVideo": !follow_video
                                                }),
                                            ));
                                        }
                                    });
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        let active_list = overlay_active_for
                                            .get(idx)
                                            .map(Vec::as_slice)
                                            .unwrap_or(&[]);
                                        for ch in 1_u8..=4 {
                                            let is_on = active_list.contains(&ch);
                                            let fill =
                                                if is_on { COLOR_BLUE } else { COLOR_BORDER };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(format!("{ch}"))
                                                            .size(11.0)
                                                            .color(COLOR_TEXT),
                                                    )
                                                    .fill(fill),
                                                )
                                                .clicked()
                                            {
                                                pending.push((
                                                    CommandType::OverlayToggle,
                                                    json!({ "channel": ch, "inputId": id }),
                                                ));
                                            }
                                        }
                                    });
                                });
                            ui.add_space(INPUT_CARD_GAP);
                        }
                    });
                });
            });

        if let Some(id) = toggle_collapse {
            if !self.collapsed_inputs.remove(&id) {
                self.collapsed_inputs.insert(id);
            }
        }
        if let Some(id) = toggle_pause {
            if !self.live_paused_inputs.remove(&id) {
                self.live_paused_inputs.insert(id);
                self.last_feedback = "Live Pause active (audio & capture continue)".to_owned();
            } else {
                self.last_feedback = "Live Pause released".to_owned();
            }
            self.last_feedback_is_error = false;
        }
        for (cmd, payload) in pending {
            self.dispatch(cmd, payload);
        }
    }

    fn render_center_workspace(&mut self, ctx: &egui::Context) {
        let (preview_color, program_color) = self.tally_colors();
        let state = self.machine.state();
        let preview_name = state
            .inputs
            .iter()
            .find(|i| i.id == state.preview_input_id)
            .map(|i| format!("{} · {}", i.index, i.name))
            .unwrap_or_else(|| state.preview_input_id.clone());
        let program_name = state
            .inputs
            .iter()
            .find(|i| i.id == state.program_input_id)
            .map(|i| format!("{} · {}", i.index, i.name))
            .unwrap_or_else(|| state.program_input_id.clone());
        let mut tbar_progress = state.active_transition.progress;
        let tbar_locked = state.active_transition.t_bar_locked;
        let overlays_summary: Vec<(u8, bool, String, &'static str, u32, u32)> = state
            .overlays
            .iter()
            .map(|ov| {
                let target = ov
                    .input_id
                    .as_deref()
                    .and_then(|id| state.inputs.iter().find(|i| i.id == id))
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Unassigned".to_owned());
                let mode = match ov.mode {
                    OverlayMode::Fullscreen => "FS",
                    OverlayMode::Pip => "PIP",
                };
                let alpha_pct = (ov.alpha.clamp(0.0, 1.0) * 100.0).round() as u32;
                let dur_ms = ov.duration_ms.max(0.0).round() as u32;
                (ov.channel, ov.active, target, mode, alpha_pct, dur_ms)
            })
            .collect();

        let active_alert = self.alerts.active_alert();
        let ftb_active = self.ftb_active;
        let mut ftb_includes_audio = self.ftb_includes_audio;
        let mut slots = self.transition_slots;
        let safe_areas = self.safe_areas_enabled;
        let mut pending: Vec<(CommandType, Value)> = Vec::new();
        let mut toggle_ftb = false;
        let mut toggle_safe_areas = false;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(COLOR_BG)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                if let Some(alert) = active_alert {
                    let banner_fill = match alert {
                        AlertKind::FadeToBlack => COLOR_RED,
                        AlertKind::NoRecording => COLOR_AMBER,
                        AlertKind::LowVolume => COLOR_BLUE,
                    };
                    egui::Frame::new()
                        .fill(banner_fill)
                        .corner_radius(egui::CornerRadius::same(3))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    egui::RichText::new(alert.banner_text())
                                        .strong()
                                        .size(13.0)
                                        .color(egui::Color32::WHITE),
                                );
                            });
                        });
                    ui.add_space(6.0);
                }

                let total_w = ui.available_width().max(320.0);
                let center_w = 212.0_f32;
                let monitor_w = ((total_w - center_w - 24.0) * 0.5).max(160.0);
                let monitor_h = (monitor_w * 9.0 / 16.0).clamp(160.0, 380.0);

                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        render_monitor(
                            ui,
                            "PREVIEW",
                            &preview_name,
                            preview_color,
                            monitor_w,
                            monitor_h,
                            safe_areas,
                            false,
                        );
                        ui.add_space(4.0);
                        if draw_safe_area_button(ui, safe_areas)
                            .on_hover_text("Toggle EBU/SMPTE Safe Areas guide on Preview")
                            .clicked()
                        {
                            toggle_safe_areas = true;
                        }
                    });
                    ui.add_space(12.0);

                    ui.vertical(|ui| {
                        ui.set_width(center_w);
                        ui.label(
                            egui::RichText::new("TRANSITIONS")
                                .size(11.0)
                                .strong()
                                .color(COLOR_MUTED),
                        );
                        ui.add_space(4.0);

                        let quick_play_btn = egui::Button::new(
                            egui::RichText::new("Quick Play").strong().color(COLOR_TEXT),
                        )
                        .min_size(egui::vec2(center_w - 8.0, 26.0))
                        .fill(COLOR_BLUE);
                        if ui
                            .add(quick_play_btn)
                            .on_hover_text("500 ms Fade transition from Preview to Program")
                            .clicked()
                        {
                            pending.push((
                                CommandType::TransitionExecute,
                                json!({ "type": "fade", "durationMs": 500.0 }),
                            ));
                        }
                        ui.add_space(3.0);

                        let cut_btn = egui::Button::new(
                            egui::RichText::new("Cut").strong().color(COLOR_TEXT),
                        )
                        .min_size(egui::vec2(center_w - 8.0, 26.0))
                        .fill(COLOR_SURFACE);
                        if ui.add(cut_btn).clicked() {
                            pending.push((
                                CommandType::TransitionExecute,
                                json!({ "type": "cut", "durationMs": 0.0 }),
                            ));
                        }
                        ui.add_space(3.0);

                        let slot_effects = [
                            TransitionType::Fade,
                            TransitionType::Merge,
                            TransitionType::Wipe,
                            TransitionType::Stinger,
                        ];
                        let slot_durations = [250.0_f64, 500.0, 1000.0, 1500.0, 2000.0];
                        for (idx, slot) in slots.iter_mut().enumerate() {
                            let prev_fx = slot.effect;
                            let prev_dur = slot.duration_ms;
                            ui.horizontal(|ui| {
                                let label = transition_type_label(slot.effect);
                                let btn = egui::Button::new(
                                    egui::RichText::new(label).strong().color(COLOR_TEXT),
                                )
                                .min_size(egui::vec2(66.0, 24.0))
                                .fill(COLOR_SURFACE);
                                if ui.add(btn).clicked() {
                                    let tr_str = transition_type_str(slot.effect);
                                    pending.push((
                                        CommandType::TransitionExecute,
                                        json!({
                                            "type": tr_str,
                                            "durationMs": slot.duration_ms
                                        }),
                                    ));
                                }
                                egui::ComboBox::from_id_salt(("tr_slot_fx", idx))
                                    .width(60.0)
                                    .selected_text(label)
                                    .show_ui(ui, |ui| {
                                        for fx in slot_effects {
                                            ui.selectable_value(
                                                &mut slot.effect,
                                                fx,
                                                transition_type_label(fx),
                                            );
                                        }
                                    });
                                let dur_label = format!("{}ms", slot.duration_ms.round() as u32);
                                egui::ComboBox::from_id_salt(("tr_slot_dur", idx))
                                    .width(56.0)
                                    .selected_text(dur_label)
                                    .show_ui(ui, |ui| {
                                        for dur in slot_durations {
                                            ui.selectable_value(
                                                &mut slot.duration_ms,
                                                dur,
                                                format!("{}ms", dur.round() as u32),
                                            );
                                        }
                                    });
                            });
                            if idx == 0 && slot.effect != prev_fx {
                                pending.push((
                                    CommandType::SetAutoButton,
                                    json!({
                                        "slot": 0,
                                        "type": transition_type_str(slot.effect)
                                    }),
                                ));
                            }
                            if idx == 0 && (slot.duration_ms - prev_dur).abs() > f64::EPSILON {
                                pending.push((
                                    CommandType::SetTransitionDuration,
                                    json!({ "durationMs": slot.duration_ms }),
                                ));
                            }
                            ui.add_space(2.0);
                        }

                        let ftb_fill = if ftb_active { COLOR_RED } else { COLOR_SURFACE };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("FTB").strong().color(COLOR_TEXT),
                                )
                                .min_size(egui::vec2(center_w - 8.0, 26.0))
                                .fill(ftb_fill),
                            )
                            .on_hover_text(
                                "Fade To Black (Program monitor remains visible for queuing)",
                            )
                            .clicked()
                        {
                            toggle_ftb = true;
                        }
                        ui.checkbox(&mut ftb_includes_audio, "FTB includes audio");

                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(if tbar_locked {
                                "T-Bar (Locked)"
                            } else {
                                "T-Bar"
                            })
                            .size(11.0)
                            .color(if tbar_locked {
                                COLOR_AMBER
                            } else {
                                COLOR_MUTED
                            }),
                        );
                        ui.spacing_mut().slider_width = center_w - 16.0;
                        if ui
                            .add(egui::Slider::new(&mut tbar_progress, 0.0..=1.0).show_value(true))
                            .changed()
                        {
                            pending.push((
                                CommandType::TBarScrub,
                                json!({ "progress": tbar_progress }),
                            ));
                        }
                        if ui
                            .add_sized([center_w - 8.0, 24.0], egui::Button::new("Commit T-Bar"))
                            .clicked()
                        {
                            pending.push((CommandType::TBarCommit, json!({})));
                        }

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("OVERLAYS 1-4")
                                .size(11.0)
                                .strong()
                                .color(COLOR_MUTED),
                        );
                        for (ch, active, target, mode, alpha_pct, dur_ms) in &overlays_summary {
                            let fill = if *active { COLOR_BLUE } else { COLOR_SURFACE };
                            let text = format!("OV{ch} {mode} {alpha_pct}% {dur_ms}ms · {target}");
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(text).size(10.5).color(COLOR_TEXT),
                                    )
                                    .min_size(egui::vec2(center_w - 8.0, 22.0))
                                    .fill(fill),
                                )
                                .clicked()
                            {
                                pending
                                    .push((CommandType::OverlayToggle, json!({ "channel": ch })));
                            }
                        }
                    });

                    ui.add_space(12.0);
                    render_monitor(
                        ui,
                        "PROGRAM",
                        &program_name,
                        program_color,
                        monitor_w,
                        monitor_h,
                        false,
                        ftb_active,
                    );
                });
            });

        self.transition_slots = slots;
        self.ftb_includes_audio = ftb_includes_audio;
        if toggle_safe_areas {
            self.safe_areas_enabled = !self.safe_areas_enabled;
        }
        if toggle_ftb && self.check_padlock(PadlockAction::FadeToBlack, "Fade To Black") {
            self.ftb_active = !self.ftb_active;
            self.last_feedback = if self.ftb_active {
                "FTB active: outputs faded; Program monitor kept live".to_owned()
            } else {
                "FTB released".to_owned()
            };
            self.last_feedback_is_error = false;
        }
        for (cmd, payload) in pending {
            self.dispatch(cmd, payload);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_monitor(
    ui: &mut egui::Ui,
    bus_label: &str,
    input_label: &str,
    tally_color: egui::Color32,
    width: f32,
    height: f32,
    show_safe_areas: bool,
    ftb_warning: bool,
) {
    let (rect, _response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(4), egui::Color32::BLACK);

    let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(width, 26.0));
    painter.rect_filled(header_rect, egui::CornerRadius::same(2), tally_color);
    painter.text(
        egui::pos2(header_rect.left() + 8.0, header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{bus_label} - {input_label}"),
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
    );

    if show_safe_areas {
        draw_safe_areas_overlay(painter, rect.shrink2(egui::vec2(4.0, 28.0)));
    }

    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "wgpu compositor pipeline (Phase 3)",
        egui::FontId::proportional(12.0),
        COLOR_MUTED,
    );

    if ftb_warning {
        let strip = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 2.0, rect.bottom() - 26.0),
            egui::pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        );
        painter.rect_filled(strip, egui::CornerRadius::same(2), COLOR_RED);
        painter.text(
            strip.center(),
            egui::Align2::CENTER_CENTER,
            "FTB ACTIVE - OUTPUTS BLACK (MONITOR VISIBLE)",
            egui::FontId::proportional(11.0),
            egui::Color32::WHITE,
        );
    }

    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(4),
        egui::Stroke::new(2.0_f32, tally_color),
        egui::StrokeKind::Inside,
    );
}

fn draw_safe_areas_overlay(painter: &egui::Painter, bounds: egui::Rect) {
    let action = bounds.shrink2(bounds.size() * 0.05_f32);
    let title = bounds.shrink2(bounds.size() * 0.10_f32);
    let guide_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(120));
    painter.rect_stroke(
        action,
        egui::CornerRadius::ZERO,
        guide_stroke,
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        title,
        egui::CornerRadius::ZERO,
        guide_stroke,
        egui::StrokeKind::Inside,
    );
    let c = bounds.center();
    let cross = 8.0_f32;
    painter.line_segment(
        [egui::pos2(c.x - cross, c.y), egui::pos2(c.x + cross, c.y)],
        guide_stroke,
    );
    painter.line_segment(
        [egui::pos2(c.x, c.y - cross), egui::pos2(c.x, c.y + cross)],
        guide_stroke,
    );
}

fn draw_clip_led(painter: &egui::Painter, center: egui::Pos2, clipping: bool) {
    let fill = if clipping {
        COLOR_RED
    } else {
        egui::Color32::from_rgb(38, 44, 56)
    };
    painter.circle_filled(center, 3.5_f32, fill);
    painter.circle_stroke(center, 3.5_f32, egui::Stroke::new(1.0_f32, COLOR_BORDER));
}

fn draw_dbfs_meter_bar(ui: &mut egui::Ui, peak_db: f64, muted: bool, clipping: bool) {
    let width = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 8.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(2), COLOR_BG);

    let normalized = ((peak_db + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
    let bands: [(f32, f32, egui::Color32); 5] = [
        (0.00_f32, 0.40_f32, COLOR_EMERALD),
        (0.40_f32, 0.70_f32, COLOR_EMERALD),
        (0.70_f32, 0.90_f32, COLOR_EMERALD),
        (0.90_f32, 0.98_f32, COLOR_AMBER),
        (0.98_f32, 1.00_f32, COLOR_RED),
    ];
    for (start, end, active_col) in bands {
        if normalized <= start {
            continue;
        }
        let seg_end = normalized.min(end);
        let x0 = rect.left() + width * start;
        let x1 = rect.left() + width * seg_end;
        let color = if muted {
            COLOR_MUTED_BLUE
        } else if clipping && end >= 0.98_f32 {
            COLOR_RED
        } else {
            active_col
        };
        let seg = egui::Rect::from_min_max(
            egui::pos2(x0, rect.top() + 1.0),
            egui::pos2(x1, rect.bottom() - 1.0),
        );
        painter.rect_filled(seg, egui::CornerRadius::ZERO, color);
    }
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(2),
        egui::Stroke::new(1.0_f32, COLOR_BORDER),
        egui::StrokeKind::Inside,
    );
}

fn draw_padlock_button(ui: &mut egui::Ui, locked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
    let bg = if locked { COLOR_AMBER } else { COLOR_SURFACE };
    let fg = if locked { COLOR_BG } else { COLOR_TEXT };
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(3), bg);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(3),
        egui::Stroke::new(1.0_f32, COLOR_BORDER),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let body = egui::Rect::from_center_size(egui::pos2(c.x, c.y + 3.0), egui::vec2(10.0, 7.0));
    painter.rect_filled(body, egui::CornerRadius::same(1), fg);
    let shackle_shift = if locked { 0.0_f32 } else { 2.0_f32 };
    painter.circle_stroke(
        egui::pos2(c.x + shackle_shift, c.y - 2.0),
        3.2_f32,
        egui::Stroke::new(1.5_f32, fg),
    );
    resp.on_hover_text(if locked {
        "Padlock ON (blocks destructive stops)"
    } else {
        "Padlock OFF (click to lock destructive actions)"
    })
}

fn draw_mute_button(ui: &mut egui::Ui, muted: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
    let bg = if muted { COLOR_RED } else { COLOR_BORDER };
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(3), bg);
    let c = rect.center();
    let speaker = vec![
        egui::pos2(c.x - 5.0, c.y - 2.5),
        egui::pos2(c.x - 2.0, c.y - 2.5),
        egui::pos2(c.x + 2.0, c.y - 5.5),
        egui::pos2(c.x + 2.0, c.y + 5.5),
        egui::pos2(c.x - 2.0, c.y + 2.5),
        egui::pos2(c.x - 5.0, c.y + 2.5),
    ];
    painter.add(egui::Shape::convex_polygon(
        speaker,
        COLOR_TEXT,
        egui::Stroke::NONE,
    ));
    if muted {
        painter.line_segment(
            [
                egui::pos2(c.x - 6.0, c.y + 6.0),
                egui::pos2(c.x + 6.0, c.y - 6.0),
            ],
            egui::Stroke::new(1.5_f32, egui::Color32::WHITE),
        );
    }
    resp.on_hover_text(if muted { "Unmute" } else { "Mute" })
}

fn draw_pause_button(ui: &mut egui::Ui, paused: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let bg = if paused { COLOR_AMBER } else { COLOR_BORDER };
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(3), bg);
    let c = rect.center();
    let left_bar = egui::Rect::from_center_size(egui::pos2(c.x - 2.5, c.y), egui::vec2(2.2, 8.5));
    let right_bar = egui::Rect::from_center_size(egui::pos2(c.x + 2.5, c.y), egui::vec2(2.2, 8.5));
    painter.rect_filled(left_bar, egui::CornerRadius::ZERO, COLOR_TEXT);
    painter.rect_filled(right_bar, egui::CornerRadius::ZERO, COLOR_TEXT);
    resp
}

fn draw_safe_area_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(86.0, 20.0), egui::Sense::click());
    let bg = if active { COLOR_CYAN } else { COLOR_SURFACE };
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(3), bg);
    let icon = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 6.0, rect.top() + 5.0),
        egui::vec2(12.0, 10.0),
    );
    let stroke = egui::Stroke::new(1.0_f32, COLOR_TEXT);
    painter.rect_stroke(
        icon,
        egui::CornerRadius::ZERO,
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        icon.shrink(2.5_f32),
        egui::CornerRadius::ZERO,
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(rect.left() + 23.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Safe Areas",
        egui::FontId::proportional(11.0),
        COLOR_TEXT,
    );
    resp
}

fn draw_chevron_button(ui: &mut egui::Ui, collapsed: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
    let c = rect.center();
    let pts = if collapsed {
        vec![
            egui::pos2(c.x - 2.5, c.y - 4.0),
            egui::pos2(c.x + 3.0, c.y),
            egui::pos2(c.x - 2.5, c.y + 4.0),
        ]
    } else {
        vec![
            egui::pos2(c.x - 4.0, c.y - 2.5),
            egui::pos2(c.x + 4.0, c.y - 2.5),
            egui::pos2(c.x, c.y + 3.0),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        pts,
        COLOR_MUTED,
        egui::Stroke::NONE,
    ));
    resp
}

fn unreachable_default_state() -> SwitcherStateMachine {
    panic!("SwitcherState::default_minimal() violated core invariants");
}

impl eframe::App for OxideMixApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_alerts();
        self.render_top_bar(ctx);
        self.render_audio_mixer(ctx);
        self.render_input_bar(ctx);
        self.render_center_workspace(ctx);

        // Reactive redraw: schedule frames only when a transition is actively animating.
        if self.machine.state().active_transition.in_flight {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}
