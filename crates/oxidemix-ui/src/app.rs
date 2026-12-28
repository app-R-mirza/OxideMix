//! Minimal native `egui + wgpu` shell following vMix operator ergonomics.
//!
//! All controls dispatch strict [`CommandEnvelope`] messages through
//! [`SwitcherStateMachine`] — no UI widget mutates switcher state directly.

use eframe::egui;
use oxidemix_core::{
    AudioBusId, CommandEnvelope, CommandType, SwitcherState, SwitcherStateMachine, TallyConvention,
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

/// Native OxideMix application shell driven strictly by [`SwitcherStateMachine`].
#[derive(Debug)]
pub struct OxideMixApp {
    machine: SwitcherStateMachine,
    command_seq: u64,
    show_audio_mixer: bool,
    show_extended_buses: bool,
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
            show_extended_buses: false,
            last_feedback: "Contract v1.0.0 ready".to_owned(),
            last_feedback_is_error: false,
        }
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
        egui::SidePanel::right("oxidemix_audio_mixer")
            .resizable(true)
            .default_width(248.0)
            .min_width(196.0)
            .frame(
                egui::Frame::new()
                    .fill(COLOR_PANEL)
                    .inner_margin(egui::Margin::symmetric(10, 10))
                    .stroke(egui::Stroke::new(1.0_f32, COLOR_BORDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Audio Mixer")
                            .strong()
                            .color(COLOR_TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.show_extended_buses {
                            "M/A/B"
                        } else {
                            "Show C-G"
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
                        egui::RichText::new("BUSES")
                            .size(11.0)
                            .strong()
                            .color(COLOR_MUTED),
                    );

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
                        let label = bus.label.clone();

                        egui::Frame::new()
                            .fill(COLOR_SURFACE)
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(label).strong().color(COLOR_TEXT));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let mute_fill =
                                                if muted { COLOR_RED } else { COLOR_BORDER };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("M")
                                                            .size(11.0)
                                                            .color(COLOR_TEXT),
                                                    )
                                                    .fill(mute_fill),
                                                )
                                                .clicked()
                                            {
                                                pending_commands.push((
                                                    CommandType::AudioUpdateBus,
                                                    json!({
                                                        "busId": bus_id.as_str(),
                                                        "toggleMute": true
                                                    }),
                                                ));
                                            }
                                            let solo_fill =
                                                if solo { COLOR_AMBER } else { COLOR_BORDER };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("S")
                                                            .size(11.0)
                                                            .color(COLOR_TEXT),
                                                    )
                                                    .fill(solo_fill),
                                                )
                                                .clicked()
                                            {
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
                                let changed = ui
                                    .add(
                                        egui::Slider::new(&mut gain_db, -60.0..=12.0).suffix(" dB"),
                                    )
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
            });
    }

    fn render_input_bar(&mut self, ctx: &egui::Context) {
        let (preview_color, program_color) = self.tally_colors();
        let state = self.machine.state();
        let preview_id = state.preview_input_id.clone();
        let program_id = state.program_input_id.clone();
        let inputs: Vec<(String, u32, String, bool)> = state
            .inputs
            .iter()
            .map(|i| (i.id.clone(), i.index, i.name.clone(), i.audio.muted))
            .collect();
        let overlay_active_for: Vec<Vec<u8>> = inputs
            .iter()
            .map(|(id, _, _, _)| {
                state
                    .overlays
                    .iter()
                    .filter(|ov| ov.active && ov.input_id.as_deref() == Some(id.as_str()))
                    .map(|ov| ov.channel)
                    .collect()
            })
            .collect();

        let mut pending: Vec<(CommandType, Value)> = Vec::new();

        egui::TopBottomPanel::bottom("oxidemix_input_bar")
            .resizable(true)
            .default_height(152.0)
            .min_height(118.0)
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
                    ui.horizontal(|ui| {
                        for (idx, (id, input_index, name, muted)) in inputs.iter().enumerate() {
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
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(190.0);
                                    ui.horizontal(|ui| {
                                        let badge = if is_program {
                                            ("PGM", program_color)
                                        } else if is_preview {
                                            ("PRV", preview_color)
                                        } else {
                                            ("IDLE", COLOR_BORDER)
                                        };
                                        ui.colored_label(badge.1, badge.0);
                                        ui.label(
                                            egui::RichText::new(format!("{input_index} {name}"))
                                                .strong()
                                                .color(COLOR_TEXT),
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Preview").clicked() {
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
                                        let audio_text = if *muted { "Muted" } else { "Audio" };
                                        if ui.small_button(audio_text).clicked() {
                                            pending.push((
                                                CommandType::AudioUpdateInput,
                                                json!({ "inputId": id, "toggleMute": true }),
                                            ));
                                        }
                                    });
                                    ui.add_space(4.0);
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
                            ui.add_space(8.0);
                        }
                    });
                });
            });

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
        let default_duration = state.default_duration_ms;
        let mut tbar_progress = state.active_transition.progress;
        let tbar_locked = state.active_transition.t_bar_locked;
        let overlays_summary: Vec<(u8, bool, String)> = state
            .overlays
            .iter()
            .map(|ov| {
                let target = ov
                    .input_id
                    .as_deref()
                    .and_then(|id| state.inputs.iter().find(|i| i.id == id))
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Unassigned".to_owned());
                (ov.channel, ov.active, target)
            })
            .collect();

        let mut pending: Vec<(CommandType, Value)> = Vec::new();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(COLOR_BG)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                let total_w = ui.available_width().max(320.0);
                let center_w = 152.0_f32;
                let monitor_w = ((total_w - center_w - 24.0) * 0.5).max(160.0);
                let monitor_h = (monitor_w * 9.0 / 16.0).clamp(160.0, 380.0);

                ui.horizontal_top(|ui| {
                    render_monitor(
                        ui,
                        "PREVIEW",
                        &preview_name,
                        preview_color,
                        monitor_w,
                        monitor_h,
                    );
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

                        for (label, tr_type) in [
                            ("Cut", TransitionType::Cut),
                            ("Fade", TransitionType::Fade),
                            ("Merge", TransitionType::Merge),
                            ("Wipe", TransitionType::Wipe),
                            ("Stinger", TransitionType::Stinger),
                        ] {
                            let tr_str = match tr_type {
                                TransitionType::Cut => "cut",
                                TransitionType::Fade => "fade",
                                TransitionType::Merge => "merge",
                                TransitionType::Wipe => "wipe",
                                TransitionType::Stinger => "stinger",
                            };
                            let duration = if tr_type == TransitionType::Cut {
                                0.0
                            } else {
                                default_duration
                            };
                            let btn = egui::Button::new(
                                egui::RichText::new(label).strong().color(COLOR_TEXT),
                            )
                            .min_size(egui::vec2(center_w - 8.0, 28.0))
                            .fill(COLOR_SURFACE);
                            if ui.add(btn).clicked() {
                                pending.push((
                                    CommandType::TransitionExecute,
                                    json!({ "type": tr_str, "durationMs": duration }),
                                ));
                            }
                            ui.add_space(4.0);
                        }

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

                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("OVERLAYS 1–4")
                                .size(11.0)
                                .strong()
                                .color(COLOR_MUTED),
                        );
                        for (ch, active, target) in &overlays_summary {
                            let fill = if *active { COLOR_BLUE } else { COLOR_SURFACE };
                            let text = if *active {
                                format!("OV{ch} ON · {target}")
                            } else {
                                format!("OV{ch} · {target}")
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(text).size(11.0).color(COLOR_TEXT),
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
                    );
                });
            });

        for (cmd, payload) in pending {
            self.dispatch(cmd, payload);
        }
    }
}

fn render_monitor(
    ui: &mut egui::Ui,
    bus_label: &str,
    input_label: &str,
    tally_color: egui::Color32,
    width: f32,
    height: f32,
) {
    let (rect, _response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(4), egui::Color32::BLACK);

    let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(width, 26.0));
    painter.rect_filled(header_rect, egui::CornerRadius::same(2), tally_color);
    painter.text(
        egui::pos2(header_rect.left() + 8.0, header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{bus_label} — {input_label}"),
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
    );

    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "wgpu compositor stub (Phase 2)",
        egui::FontId::proportional(12.0),
        COLOR_MUTED,
    );

    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(4),
        egui::Stroke::new(2.0_f32, tally_color),
        egui::StrokeKind::Inside,
    );
}

fn unreachable_default_state() -> SwitcherStateMachine {
    panic!("SwitcherState::default_minimal() violated core invariants");
}

impl eframe::App for OxideMixApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_top_bar(ctx);
        self.render_audio_mixer(ctx);
        self.render_input_bar(ctx);
        self.render_center_workspace(ctx);
    }
}
