use serde_json::{Map, Value};

use crate::command::{
    CommandEnvelope, CommandResult, CommandType, EventMessage, InvariantViolation,
};
use crate::invariants::{check_audio_preserved, check_invariants, check_overlay_isolation};
use crate::schema::{
    AudioBusId, BorderConfig, ColorKeyConfig, InputAudioConfig, InputItem, InputKind,
    MultiViewLayer, OverlayEffect, OverlayMode, ShortcutBinding, SwitcherState, TallyConvention,
    TallySnapshot, TransitionType, SCHEMA_VERSION,
};

/// Errors produced when initializing or deserializing a [`SwitcherStateMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    Json(String),
    InvalidState(Vec<InvariantViolation>),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(msg) => write!(f, "JSON error: {msg}"),
            Self::InvalidState(v) => write!(f, "state violates {} invariant(s)", v.len()),
        }
    }
}

impl std::error::Error for CoreError {}

/// Pure, deterministic, panic-free state machine enforcing OxideMix contract v1.0.0.
#[derive(Debug, Clone)]
pub struct SwitcherStateMachine {
    state: SwitcherState,
}

impl SwitcherStateMachine {
    /// Creates a new state machine after verifying all v1.0.0 invariants.
    pub fn new(state: SwitcherState) -> Result<Self, Vec<InvariantViolation>> {
        let violations = check_invariants(&state);
        if !violations.is_empty() {
            return Err(violations);
        }
        Ok(Self { state })
    }

    /// Initializes the state machine from a JSON string conforming to contract v1.0.0.
    pub fn from_json_str(json: &str) -> Result<Self, CoreError> {
        let state: SwitcherState =
            serde_json::from_str(json).map_err(|err| CoreError::Json(err.to_string()))?;
        Self::new(state).map_err(CoreError::InvalidState)
    }

    /// Returns a read-only reference to the current validated state.
    #[must_use]
    pub fn state(&self) -> &SwitcherState {
        &self.state
    }

    /// Returns the current tally snapshot derived directly from live state.
    #[must_use]
    pub fn tally_snapshot(&self) -> TallySnapshot {
        self.state.tally_snapshot()
    }

    /// Dispatches a command envelope atomically. If validation or invariant checks fail,
    /// the previous state remains untouched (fail-safe rollback).
    pub fn dispatch(&mut self, envelope: CommandEnvelope) -> CommandResult {
        let req_id = envelope.request_id.clone();

        if envelope.schema_version != SCHEMA_VERSION {
            let v = InvariantViolation::new(
                "SCHEMA_VERSION_MISMATCH",
                "schemaVersion",
                format!(
                    "expected '{}', received '{}'",
                    SCHEMA_VERSION, envelope.schema_version
                ),
            );
            return CommandResult::rejected(req_id, "unsupported schemaVersion", vec![v]);
        }
        if req_id.trim().len() < 2 {
            let v = InvariantViolation::new(
                "REQUEST_ID_INVALID",
                "requestId",
                "requestId must be at least 2 characters",
            );
            return CommandResult::rejected(req_id, "invalid requestId", vec![v]);
        }
        if envelope.timestamp.trim().is_empty() {
            let v = InvariantViolation::new(
                "TIMESTAMP_MISSING",
                "timestamp",
                "timestamp must be a non-empty ISO-8601 string",
            );
            return CommandResult::rejected(req_id, "missing timestamp", vec![v]);
        }

        let before = self.state.clone();
        let mut next = self.state.clone();
        let mut warnings = Vec::new();
        let mut events = Vec::new();
        let mut check_audio_switch = false;
        let mut overlay_target: Option<u8> = None;

        let apply_result = match envelope.command_type {
            CommandType::PreviewSelect => {
                apply_preview_select(&mut next, &envelope.payload, &mut events)
            }
            CommandType::TransitionExecute => {
                check_audio_switch = true;
                apply_transition_execute(&mut next, &envelope.payload, &mut events)
            }
            CommandType::TBarScrub => apply_tbar_scrub(&mut next, &envelope.payload, &mut events),
            CommandType::TBarCommit => {
                check_audio_switch = true;
                apply_tbar_commit(&mut next, &mut events)
            }
            CommandType::SetTransitionDuration => {
                apply_set_transition_duration(&mut next, &envelope.payload)
            }
            CommandType::SetAutoButton => apply_set_auto_button(&mut next, &envelope.payload),
            CommandType::OverlayToggle => {
                let ch = read_overlay_channel(&envelope.payload);
                overlay_target = ch.ok();
                apply_overlay_toggle(&mut next, &envelope.payload, &mut events)
            }
            CommandType::OverlayConfigure => {
                let ch = read_overlay_channel(&envelope.payload);
                overlay_target = ch.ok();
                apply_overlay_configure(&mut next, &envelope.payload, &mut events)
            }
            CommandType::AudioUpdateInput => {
                apply_audio_update_input(&mut next, &envelope.payload, &mut events)
            }
            CommandType::AudioUpdateBus => {
                apply_audio_update_bus(&mut next, &envelope.payload, &mut events)
            }
            CommandType::InputAdd => apply_input_add(&mut next, &envelope.payload),
            CommandType::InputRemove => apply_input_remove(&mut next, &envelope.payload),
            CommandType::InputUpdateSettings => {
                apply_input_update_settings(&mut next, &envelope.payload)
            }
            CommandType::MultiViewUpdateLayers => {
                apply_multiview_update_layers(&mut next, &envelope.payload)
            }
            CommandType::OutputToggle => apply_output_toggle(&mut next, &envelope.payload),
            CommandType::TallyConventionSet => {
                apply_tally_convention(&mut next, &envelope.payload, &mut warnings, &mut events)
            }
            CommandType::ShortcutUpdate => apply_shortcut_update(&mut next, &envelope.payload),
            CommandType::PresetLoad => apply_preset_load(&mut next, &envelope.payload, &mut events),
        };

        if let Err(msg) = apply_result {
            return CommandResult::rejected(req_id, msg, Vec::new());
        }

        let mut violations = check_invariants(&next);
        if check_audio_switch {
            violations.extend(check_audio_preserved(&before, &next));
        }
        if let Some(ch) = overlay_target {
            violations.extend(check_overlay_isolation(&before, &next, ch));
        }

        if !violations.is_empty() {
            return CommandResult::rejected(
                req_id,
                "command rejected by contract invariant check",
                violations,
            );
        }

        // Atomic commit.
        self.state = next;

        for w in &warnings {
            events.push(EventMessage::Warning {
                code: "LEGACY_ALIAS".to_owned(),
                message: w.clone(),
            });
        }

        if self.state.preview_input_id != before.preview_input_id
            || self.state.program_input_id != before.program_input_id
            || self.state.tally_convention != before.tally_convention
        {
            events.push(EventMessage::TallyChanged {
                tally: self.state.tally_snapshot(),
            });
        }

        CommandResult::ok(req_id, warnings, events)
    }
}

fn read_str<'a>(payload: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("payload.{key} must be a non-empty string"))
}

fn read_f64(payload: &Map<String, Value>, key: &str) -> Result<f64, String> {
    payload
        .get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("payload.{key} must be a finite number"))
}

fn read_overlay_channel(payload: &Map<String, Value>) -> Result<u8, String> {
    let raw = payload
        .get("channel")
        .and_then(Value::as_u64)
        .ok_or_else(|| "payload.channel must be an integer 1..=4".to_owned())?;
    if !(1..=4).contains(&raw) {
        return Err(format!(
            "payload.channel must be 1..=4 (received {raw}); overlay slots are locked to 4 channels"
        ));
    }
    u8::try_from(raw).map_err(|_| "payload.channel overflow".to_owned())
}

fn parse_enum<T: serde::de::DeserializeOwned>(value: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|err| format!("invalid {name}: {err}"))
}

fn apply_preview_select(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    _events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let input_id = read_str(payload, "inputId")?;
    if !state.inputs.iter().any(|i| i.id == input_id) {
        return Err(format!("unknown inputId '{input_id}'"));
    }
    state.preview_input_id = input_id.to_owned();
    Ok(())
}

fn apply_transition_execute(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let tr_val = payload
        .get("type")
        .ok_or_else(|| "payload.type is required".to_owned())?;
    let transition_type: TransitionType = parse_enum(tr_val, "transition type")?;
    let duration_ms = match payload.get("durationMs") {
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite() && (0.0..=10_000.0).contains(n))
            .ok_or_else(|| "payload.durationMs must be within 0..=10000 ms".to_owned())?,
        None => {
            if transition_type == TransitionType::Cut {
                0.0
            } else {
                state.default_duration_ms
            }
        }
    };

    let from_id = state.program_input_id.clone();
    let to_id = state.preview_input_id.clone();

    // Deterministic swap of Program and Preview buses; reset T-Bar lock.
    state.program_input_id = to_id.clone();
    state.preview_input_id = from_id.clone();
    state.active_transition.transition_type = transition_type;
    state.active_transition.duration_ms = duration_ms;
    state.active_transition.from_input_id = from_id;
    state.active_transition.to_input_id = to_id;
    state.active_transition.in_flight = false;
    state.active_transition.t_bar_locked = false;
    state.active_transition.progress = 0.0;

    events.push(EventMessage::TransitionChanged {
        transition_type,
        duration_ms,
        progress: 0.0,
        in_flight: false,
        t_bar_locked: false,
    });
    Ok(())
}

fn apply_tbar_scrub(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let progress = read_f64(payload, "progress")?;
    if !(0.0..=1.0).contains(&progress) {
        return Err("payload.progress must be within 0.0..=1.0".to_owned());
    }
    state.active_transition.transition_type = state.auto_buttons[0];
    state.active_transition.from_input_id = state.program_input_id.clone();
    state.active_transition.to_input_id = state.preview_input_id.clone();
    state.active_transition.progress = progress;
    state.active_transition.in_flight = progress > 0.0 && progress < 1.0;
    state.active_transition.t_bar_locked = progress > 0.0 && progress < 1.0;

    events.push(EventMessage::TransitionChanged {
        transition_type: state.active_transition.transition_type,
        duration_ms: state.active_transition.duration_ms,
        progress,
        in_flight: state.active_transition.in_flight,
        t_bar_locked: state.active_transition.t_bar_locked,
    });
    Ok(())
}

fn apply_tbar_commit(
    state: &mut SwitcherState,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let from_id = state.program_input_id.clone();
    let to_id = state.preview_input_id.clone();
    state.program_input_id = to_id.clone();
    state.preview_input_id = from_id.clone();
    state.active_transition.from_input_id = from_id;
    state.active_transition.to_input_id = to_id;
    state.active_transition.progress = 0.0;
    state.active_transition.in_flight = false;
    // Edge case #16: committing T-Bar must always clear tBarLocked.
    state.active_transition.t_bar_locked = false;

    events.push(EventMessage::TransitionChanged {
        transition_type: state.active_transition.transition_type,
        duration_ms: state.active_transition.duration_ms,
        progress: 0.0,
        in_flight: false,
        t_bar_locked: false,
    });
    Ok(())
}

fn apply_set_transition_duration(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let duration_ms = read_f64(payload, "durationMs")?;
    if !(50.0..=10_000.0).contains(&duration_ms) {
        return Err("payload.durationMs must be within 50..=10000 ms".to_owned());
    }
    state.default_duration_ms = duration_ms;
    state.active_transition.duration_ms = duration_ms;
    Ok(())
}

fn apply_set_auto_button(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let slot = payload
        .get("slot")
        .and_then(Value::as_u64)
        .ok_or_else(|| "payload.slot must be 0 or 1".to_owned())?;
    if slot > 1 {
        return Err("payload.slot must be 0 or 1".to_owned());
    }
    let tr_val = payload
        .get("type")
        .ok_or_else(|| "payload.type is required".to_owned())?;
    let transition_type: TransitionType = parse_enum(tr_val, "transition type")?;
    if let Some(target) = state.auto_buttons.get_mut(slot as usize) {
        *target = transition_type;
    }
    Ok(())
}

fn apply_overlay_toggle(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let channel = read_overlay_channel(payload)?;
    let requested_input = match payload.get("inputId") {
        Some(Value::Null) | None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err("payload.inputId must be string or null".to_owned()),
    };

    if let Some(ref id) = requested_input {
        if !state.inputs.iter().any(|i| i.id == *id) {
            return Err(format!("unknown overlay inputId '{id}'"));
        }
    }

    let slot = state
        .overlays
        .iter_mut()
        .find(|ov| ov.channel == channel)
        .ok_or_else(|| format!("overlay channel {channel} not found"))?;

    match requested_input {
        Some(id) => {
            if slot.active && slot.input_id.as_deref() == Some(id.as_str()) {
                slot.active = false;
                slot.progress = 0.0;
            } else {
                slot.input_id = Some(id);
                slot.active = true;
                slot.progress = 1.0;
            }
        }
        None => {
            if !slot.active && slot.input_id.is_none() {
                return Err(format!("overlay channel {channel} has no assigned inputId"));
            }
            slot.active = !slot.active;
            slot.progress = if slot.active { 1.0 } else { 0.0 };
        }
    }

    events.push(EventMessage::OverlayChanged {
        channel: slot.channel,
        input_id: slot.input_id.clone(),
        active: slot.active,
    });
    Ok(())
}

fn apply_overlay_configure(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let channel = read_overlay_channel(payload)?;
    let valid_input_ids: Vec<String> = state.inputs.iter().map(|i| i.id.clone()).collect();

    let slot = state
        .overlays
        .iter_mut()
        .find(|ov| ov.channel == channel)
        .ok_or_else(|| format!("overlay channel {channel} not found"))?;

    if let Some(v) = payload.get("inputId") {
        match v {
            Value::Null => slot.input_id = None,
            Value::String(id) => {
                if !valid_input_ids.iter().any(|x| x == id) {
                    return Err(format!("unknown overlay inputId '{id}'"));
                }
                slot.input_id = Some(id.clone());
            }
            _ => return Err("payload.inputId must be string or null".to_owned()),
        }
    }
    if let Some(v) = payload.get("mode") {
        slot.mode = parse_enum::<OverlayMode>(v, "overlay mode")?;
    }
    if let Some(v) = payload.get("effectInOut") {
        slot.effect_in_out = parse_enum::<OverlayEffect>(v, "overlay effectInOut")?;
    }
    if let Some(v) = payload.get("alpha") {
        slot.alpha = v
            .as_f64()
            .filter(|n| n.is_finite() && (0.0..=1.0).contains(n))
            .ok_or_else(|| "payload.alpha must be within 0.0..=1.0".to_owned())?;
    }
    if let Some(v) = payload.get("durationMs") {
        slot.duration_ms = v
            .as_f64()
            .filter(|n| n.is_finite() && (0.0..=5_000.0).contains(n))
            .ok_or_else(|| "payload.durationMs must be within 0..=5000 ms".to_owned())?;
    }
    if let Some(v) = payload.get("pipRect") {
        slot.pip_rect = parse_enum(v, "pipRect")?;
    }
    if let Some(v) = payload.get("border") {
        slot.border = parse_enum::<BorderConfig>(v, "border")?;
    }

    events.push(EventMessage::OverlayChanged {
        channel: slot.channel,
        input_id: slot.input_id.clone(),
        active: slot.active,
    });
    Ok(())
}

fn apply_audio_update_input(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let input_id = read_str(payload, "inputId")?;
    let input = state
        .inputs
        .iter_mut()
        .find(|i| i.id == input_id)
        .ok_or_else(|| format!("unknown inputId '{input_id}'"))?;

    if let Some(v) = payload.get("gainDb") {
        input.audio.gain_db = v
            .as_f64()
            .filter(|n| n.is_finite() && (-60.0..=12.0).contains(n))
            .ok_or_else(|| "payload.gainDb must be within -60..=12".to_owned())?;
    }
    if let Some(v) = payload.get("muted") {
        input.audio.muted = v
            .as_bool()
            .ok_or_else(|| "payload.muted must be boolean".to_owned())?;
    }
    if payload.get("toggleMute").and_then(Value::as_bool) == Some(true) {
        input.audio.muted = !input.audio.muted;
    }
    if let Some(v) = payload.get("solo") {
        input.audio.solo = v
            .as_bool()
            .ok_or_else(|| "payload.solo must be boolean".to_owned())?;
    }
    if let Some(v) = payload.get("followVideo") {
        input.audio.follow_video = v
            .as_bool()
            .ok_or_else(|| "payload.followVideo must be boolean".to_owned())?;
    }
    if let Some(v) = payload.get("routingBuses") {
        input.audio.routing_buses = parse_enum::<Vec<AudioBusId>>(v, "routingBuses")?;
    }

    events.push(EventMessage::AudioChanged {
        scope: "input".to_owned(),
        target_id: input_id.to_owned(),
    });
    Ok(())
}

fn apply_audio_update_bus(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let bus_val = payload
        .get("busId")
        .ok_or_else(|| "payload.busId is required".to_owned())?;
    let bus_id: AudioBusId = parse_enum(bus_val, "busId")?;
    let bus = state.audio_buses.get_mut(bus_id);

    if let Some(v) = payload.get("gainDb") {
        bus.gain_db = v
            .as_f64()
            .filter(|n| n.is_finite() && (-60.0..=12.0).contains(n))
            .ok_or_else(|| "payload.gainDb must be within -60..=12".to_owned())?;
    }
    if let Some(v) = payload.get("muted") {
        bus.muted = v
            .as_bool()
            .ok_or_else(|| "payload.muted must be boolean".to_owned())?;
    }
    if payload.get("toggleMute").and_then(Value::as_bool) == Some(true) {
        bus.muted = !bus.muted;
    }
    if let Some(v) = payload.get("solo") {
        bus.solo = v
            .as_bool()
            .ok_or_else(|| "payload.solo must be boolean".to_owned())?;
    }

    events.push(EventMessage::AudioChanged {
        scope: "bus".to_owned(),
        target_id: bus_id.as_str().to_owned(),
    });
    Ok(())
}

fn apply_input_add(state: &mut SwitcherState, payload: &Map<String, Value>) -> Result<(), String> {
    let name = read_str(payload, "name")?;
    let kind_val = payload
        .get("kind")
        .ok_or_else(|| "payload.kind is required".to_owned())?;
    let kind: InputKind = parse_enum(kind_val, "input kind")?;

    let next_index = state
        .inputs
        .iter()
        .map(|i| i.index)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let id = payload
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map_or_else(|| format!("inp-custom-{next_index}"), ToOwned::to_owned);

    let source_ref = payload
        .get("sourceRef")
        .and_then(Value::as_str)
        .unwrap_or("stub://input")
        .to_owned();

    state.inputs.push(InputItem {
        id,
        index: next_index,
        name: name.to_owned(),
        kind,
        source_ref,
        resolution: "1920x1080".to_owned(),
        fps: 60.0,
        accent_color: "#3B82F6".to_owned(),
        color_key: ColorKeyConfig {
            enabled: false,
            hue: 120.0,
            tolerance: 35.0,
            spill: 20.0,
        },
        border: BorderConfig {
            width: 0.0,
            radius: 0.0,
            color: "#E8EEF5".to_owned(),
        },
        layers: Vec::new(),
        audio: InputAudioConfig {
            has_audio: true,
            gain_db: 0.0,
            muted: false,
            solo: false,
            follow_video: false,
            routing_buses: vec![AudioBusId::M],
            base_level_db: -18.0,
        },
        triggers: Vec::new(),
        simulated: true,
        title_text: None,
        subtitle_text: None,
    });
    Ok(())
}

fn apply_input_remove(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let input_id = read_str(payload, "inputId")?;
    if state.inputs.len() <= 1 {
        return Err("cannot remove the last remaining input".to_owned());
    }
    if state.program_input_id == input_id || state.preview_input_id == input_id {
        return Err("cannot remove input currently assigned to Program or Preview".to_owned());
    }
    let before_len = state.inputs.len();
    state.inputs.retain(|i| i.id != input_id);
    if state.inputs.len() == before_len {
        return Err(format!("unknown inputId '{input_id}'"));
    }
    for ov in &mut state.overlays {
        if ov.input_id.as_deref() == Some(input_id) {
            ov.input_id = None;
            ov.active = false;
            ov.progress = 0.0;
        }
    }
    for inp in &mut state.inputs {
        inp.layers.retain(|l| l.input_id != input_id);
    }
    Ok(())
}

fn apply_input_update_settings(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let input_id = read_str(payload, "inputId")?;
    let input = state
        .inputs
        .iter_mut()
        .find(|i| i.id == input_id)
        .ok_or_else(|| format!("unknown inputId '{input_id}'"))?;

    if let Some(v) = payload.get("name").and_then(Value::as_str) {
        if v.trim().is_empty() {
            return Err("payload.name cannot be empty".to_owned());
        }
        input.name = v.to_owned();
    }
    if let Some(v) = payload.get("colorKey") {
        input.color_key = parse_enum::<ColorKeyConfig>(v, "colorKey")?;
    }
    if let Some(v) = payload.get("border") {
        input.border = parse_enum::<BorderConfig>(v, "border")?;
    }
    if let Some(v) = payload.get("titleText").and_then(Value::as_str) {
        input.title_text = Some(v.to_owned());
    }
    if let Some(v) = payload.get("subtitleText").and_then(Value::as_str) {
        input.subtitle_text = Some(v.to_owned());
    }
    Ok(())
}

fn apply_multiview_update_layers(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let input_id = read_str(payload, "inputId")?;
    let layers_val = payload
        .get("layers")
        .ok_or_else(|| "payload.layers is required".to_owned())?;
    let layers: Vec<MultiViewLayer> = parse_enum(layers_val, "layers")?;
    let input = state
        .inputs
        .iter_mut()
        .find(|i| i.id == input_id)
        .ok_or_else(|| format!("unknown inputId '{input_id}'"))?;
    input.layers = layers;
    Ok(())
}

fn apply_output_toggle(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let field = read_str(payload, "output")?;
    let explicit = payload.get("enabled").and_then(Value::as_bool);
    let target = match field {
        "previewDisplay" => &mut state.outputs.preview_display,
        "programDisplay" => &mut state.outputs.program_display,
        "recording" => &mut state.outputs.recording,
        "streamingRtmp" => &mut state.outputs.streaming_rtmp,
        "streamingSrt" => &mut state.outputs.streaming_srt,
        "externalNdi" => &mut state.outputs.external_ndi,
        _ => return Err(format!("unknown output channel '{field}'")),
    };
    *target = explicit.unwrap_or(!*target);
    if field == "recording" && !state.outputs.recording {
        state.outputs.record_elapsed_sec = 0.0;
    }
    Ok(())
}

fn apply_tally_convention(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    warnings: &mut Vec<String>,
    _events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let raw = read_str(payload, "convention")?;
    let (conv, used_alias) = TallyConvention::parse_normalized(raw).map_err(str::to_owned)?;
    if used_alias {
        warnings.push(
            "tallyConvention 'broadcast' is a legacy alias and was normalized to 'conventional'"
                .to_owned(),
        );
    }
    state.tally_convention = conv;
    Ok(())
}

fn apply_shortcut_update(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let shortcut_val = payload
        .get("shortcut")
        .ok_or_else(|| "payload.shortcut is required".to_owned())?;
    let binding: ShortcutBinding = parse_enum(shortcut_val, "shortcut")?;
    if let Some(existing) = state.shortcuts.iter_mut().find(|s| s.id == binding.id) {
        *existing = binding;
    } else {
        state.shortcuts.push(binding);
    }
    Ok(())
}

fn apply_preset_load(
    state: &mut SwitcherState,
    payload: &Map<String, Value>,
    events: &mut Vec<EventMessage>,
) -> Result<(), String> {
    let preset_val = payload
        .get("state")
        .ok_or_else(|| "payload.state is required".to_owned())?;
    let loaded: SwitcherState = parse_enum(preset_val, "preset state")?;
    events.push(EventMessage::StateSnapshot {
        state: Box::new(loaded.clone()),
    });
    *state = loaded;
    Ok(())
}
