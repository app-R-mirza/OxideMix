use std::collections::{HashMap, HashSet};

use crate::command::InvariantViolation;
use crate::runtime::{MAX_LAYER_DEPTH, MAX_TRIGGER_DELAY_MS};
use crate::schema::{
    AudioBusId, InputItem, SwitcherState, AUDIO_BUS_COUNT, OVERLAY_SLOT_COUNT, SCHEMA_VERSION,
};

fn is_finite_in(value: f64, min: f64, max: f64) -> bool {
    value.is_finite() && value >= min && value <= max
}

/// Validates all locked contract v1.0.0 invariants on a [`SwitcherState`].
#[must_use]
pub fn check_invariants(state: &SwitcherState) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();

    if state.schema_version != SCHEMA_VERSION {
        violations.push(InvariantViolation::new(
            "SCHEMA_VERSION_MISMATCH",
            "schemaVersion",
            format!(
                "expected '{}', found '{}'",
                SCHEMA_VERSION, state.schema_version
            ),
        ));
    }

    if !is_finite_in(state.default_duration_ms, 50.0, 10_000.0) {
        violations.push(InvariantViolation::new(
            "DURATION_OUT_OF_RANGE",
            "defaultDurationMs",
            "defaultDurationMs must be finite and within 50..=10000 ms",
        ));
    }

    if state.inputs.is_empty() {
        violations.push(InvariantViolation::new(
            "INPUTS_EMPTY",
            "inputs",
            "inputs must contain at least one item",
        ));
    }

    let mut input_map: HashMap<&str, &InputItem> = HashMap::with_capacity(state.inputs.len());
    for (idx, item) in state.inputs.iter().enumerate() {
        let prefix = format!("inputs[{idx}]");
        if item.id.trim().is_empty() {
            violations.push(InvariantViolation::new(
                "INPUT_ID_EMPTY",
                format!("{prefix}.id"),
                "input id cannot be empty",
            ));
        } else if input_map.insert(item.id.as_str(), item).is_some() {
            violations.push(InvariantViolation::new(
                "INPUT_ID_DUPLICATE",
                format!("{prefix}.id"),
                format!("duplicate input id '{}'", item.id),
            ));
        }

        if item.name.trim().is_empty() {
            violations.push(InvariantViolation::new(
                "INPUT_NAME_EMPTY",
                format!("{prefix}.name"),
                "input name cannot be empty",
            ));
        }
        if item.index < 1 {
            violations.push(InvariantViolation::new(
                "INPUT_INDEX_INVALID",
                format!("{prefix}.index"),
                "input index must be >= 1",
            ));
        }
        if !is_finite_in(item.fps, 1.0, 240.0) {
            violations.push(InvariantViolation::new(
                "INPUT_FPS_OUT_OF_RANGE",
                format!("{prefix}.fps"),
                "input fps must be within 1..=240",
            ));
        }
        if !is_finite_in(item.color_key.hue, 0.0, 360.0)
            || !is_finite_in(item.color_key.tolerance, 0.0, 100.0)
            || !is_finite_in(item.color_key.spill, 0.0, 100.0)
        {
            violations.push(InvariantViolation::new(
                "COLOR_KEY_OUT_OF_RANGE",
                format!("{prefix}.colorKey"),
                "colorKey must satisfy hue 0..=360, tolerance 0..=100, spill 0..=100",
            ));
        }
        if !is_finite_in(item.border.width, 0.0, f64::MAX)
            || !is_finite_in(item.border.radius, 0.0, f64::MAX)
        {
            violations.push(InvariantViolation::new(
                "BORDER_INVALID",
                format!("{prefix}.border"),
                "border width and radius must be non-negative finite numbers",
            ));
        }
        if !is_finite_in(item.audio.gain_db, -60.0, 12.0) {
            violations.push(InvariantViolation::new(
                "INPUT_GAIN_OUT_OF_RANGE",
                format!("{prefix}.audio.gainDb"),
                "input gainDb must be within -60..=12",
            ));
        }
        if !is_finite_in(item.audio.base_level_db, -120.0, 12.0) {
            violations.push(InvariantViolation::new(
                "INPUT_BASE_LEVEL_OUT_OF_RANGE",
                format!("{prefix}.audio.baseLevelDb"),
                "input baseLevelDb must be within -120..=12",
            ));
        }
        for (lidx, layer) in item.layers.iter().enumerate() {
            if !layer.x.is_finite()
                || !layer.y.is_finite()
                || !is_finite_in(layer.scale, 0.0, f64::MAX)
                || !is_finite_in(layer.crop, 0.0, f64::MAX)
            {
                violations.push(InvariantViolation::new(
                    "LAYER_BOUNDS_INVALID",
                    format!("{prefix}.layers[{lidx}]"),
                    "layer coordinates must be finite and scale/crop must be >= 0",
                ));
            }
            if layer.input_id == item.id {
                violations.push(InvariantViolation::new(
                    "LAYER_SELF_CYCLE",
                    format!("{prefix}.layers[{lidx}].inputId"),
                    format!("input '{}' cannot reference itself as a layer", item.id),
                ));
            }
        }
        for (tidx, trigger) in item.triggers.iter().enumerate() {
            if !is_finite_in(trigger.delay_ms, 0.0, MAX_TRIGGER_DELAY_MS) {
                violations.push(InvariantViolation::new(
                    "TRIGGER_DELAY_INVALID",
                    format!("{prefix}.triggers[{tidx}].delayMs"),
                    "trigger delayMs must be finite and within 0..=30000 ms",
                ));
            }
        }
    }

    // Validate layer references, cycles, and explicit max depth (PDF p. 93).
    let mut reported_cycle = HashSet::new();
    let mut reported_depth = HashSet::new();
    for item in &state.inputs {
        for layer in &item.layers {
            if !input_map.contains_key(layer.input_id.as_str()) {
                violations.push(InvariantViolation::new(
                    "LAYER_INPUT_MISSING",
                    format!("inputs[{}].layers", item.id),
                    format!("layer references unknown inputId '{}'", layer.input_id),
                ));
            }
        }
        match inspect_layer_graph(item.id.as_str(), &input_map) {
            LayerGraphIssue::None => {}
            LayerGraphIssue::Cycle => {
                if reported_cycle.insert(item.id.as_str()) {
                    violations.push(InvariantViolation::new(
                        "LAYER_CYCLE_DETECTED",
                        format!("inputs[{}].layers", item.id),
                        format!("layer recursion cycle detected involving '{}'", item.id),
                    ));
                }
            }
            LayerGraphIssue::DepthExceeded => {
                if reported_depth.insert(item.id.as_str()) {
                    violations.push(InvariantViolation::new(
                        "LAYER_DEPTH_EXCEEDED",
                        format!("inputs[{}].layers", item.id),
                        format!(
                            "layer nesting for '{}' exceeds max depth of {}",
                            item.id, MAX_LAYER_DEPTH
                        ),
                    ));
                }
            }
        }
    }

    if !input_map.contains_key(state.preview_input_id.as_str()) {
        violations.push(InvariantViolation::new(
            "PREVIEW_INPUT_INVALID",
            "previewInputId",
            format!("previewInputId '{}' does not exist", state.preview_input_id),
        ));
    }
    if !input_map.contains_key(state.program_input_id.as_str()) {
        violations.push(InvariantViolation::new(
            "PROGRAM_INPUT_INVALID",
            "programInputId",
            format!("programInputId '{}' does not exist", state.program_input_id),
        ));
    }

    let tr = &state.active_transition;
    if !is_finite_in(tr.duration_ms, 0.0, 10_000.0) {
        violations.push(InvariantViolation::new(
            "TRANSITION_DURATION_INVALID",
            "activeTransition.durationMs",
            "activeTransition.durationMs must be within 0..=10000 ms",
        ));
    }
    if !is_finite_in(tr.progress, 0.0, 1.0) {
        violations.push(InvariantViolation::new(
            "TRANSITION_PROGRESS_INVALID",
            "activeTransition.progress",
            "activeTransition.progress must be within 0.0..=1.0",
        ));
    }
    if !input_map.contains_key(tr.from_input_id.as_str()) {
        violations.push(InvariantViolation::new(
            "TRANSITION_FROM_INVALID",
            "activeTransition.fromInputId",
            format!("fromInputId '{}' does not exist", tr.from_input_id),
        ));
    }
    if !input_map.contains_key(tr.to_input_id.as_str()) {
        violations.push(InvariantViolation::new(
            "TRANSITION_TO_INVALID",
            "activeTransition.toInputId",
            format!("toInputId '{}' does not exist", tr.to_input_id),
        ));
    }

    // Overlays locked to exact 4 unique slots (1..=4).
    let mut seen_channels = HashSet::with_capacity(OVERLAY_SLOT_COUNT);
    for (idx, ov) in state.overlays.iter().enumerate() {
        let prefix = format!("overlays[{idx}]");
        if !(1..=4).contains(&ov.channel) {
            violations.push(InvariantViolation::new(
                "OVERLAY_CHANNEL_INVALID",
                format!("{prefix}.channel"),
                format!("overlay channel {} out of locked range 1..=4", ov.channel),
            ));
        } else if !seen_channels.insert(ov.channel) {
            violations.push(InvariantViolation::new(
                "OVERLAY_CHANNEL_DUPLICATE",
                format!("{prefix}.channel"),
                format!("duplicate overlay channel {}", ov.channel),
            ));
        }
        if let Some(id) = &ov.input_id {
            if !input_map.contains_key(id.as_str()) {
                violations.push(InvariantViolation::new(
                    "OVERLAY_INPUT_INVALID",
                    format!("{prefix}.inputId"),
                    format!("overlay {} references unknown inputId '{id}'", ov.channel),
                ));
            }
        }
        if !is_finite_in(ov.alpha, 0.0, 1.0) {
            violations.push(InvariantViolation::new(
                "OVERLAY_ALPHA_INVALID",
                format!("{prefix}.alpha"),
                "overlay alpha must be within 0.0..=1.0",
            ));
        }
        if !is_finite_in(ov.duration_ms, 0.0, 5_000.0) {
            violations.push(InvariantViolation::new(
                "OVERLAY_DURATION_INVALID",
                format!("{prefix}.durationMs"),
                "overlay durationMs must be within 0..=5000 ms",
            ));
        }
        if !is_finite_in(ov.progress, 0.0, 1.0) {
            violations.push(InvariantViolation::new(
                "OVERLAY_PROGRESS_INVALID",
                format!("{prefix}.progress"),
                "overlay progress must be within 0.0..=1.0",
            ));
        }
        if !ov.pip_rect.x.is_finite()
            || !ov.pip_rect.y.is_finite()
            || !is_finite_in(ov.pip_rect.w, 0.0, f64::MAX)
            || !is_finite_in(ov.pip_rect.h, 0.0, f64::MAX)
        {
            violations.push(InvariantViolation::new(
                "OVERLAY_PIP_INVALID",
                format!("{prefix}.pipRect"),
                "overlay pipRect must be finite with non-negative w and h",
            ));
        }
        if !is_finite_in(ov.border.width, 0.0, f64::MAX)
            || !is_finite_in(ov.border.radius, 0.0, f64::MAX)
        {
            violations.push(InvariantViolation::new(
                "OVERLAY_BORDER_INVALID",
                format!("{prefix}.border"),
                "overlay border width and radius must be non-negative finite numbers",
            ));
        }
    }
    if seen_channels.len() != OVERLAY_SLOT_COUNT {
        violations.push(InvariantViolation::new(
            "OVERLAY_SLOTS_INCOMPLETE",
            "overlays",
            "overlays must define all 4 unique channels 1..=4",
        ));
    }

    // Audio buses locked to M, A..G.
    let buses = state.audio_buses.as_array();
    debug_assert_eq!(buses.len(), AUDIO_BUS_COUNT);
    for (expected_id, bus) in buses {
        let key = expected_id.as_str();
        if bus.id != expected_id {
            violations.push(InvariantViolation::new(
                "AUDIO_BUS_ID_MISMATCH",
                format!("audioBuses.{key}.id"),
                format!("expected bus id '{key}', found '{}'", bus.id.as_str()),
            ));
        }
        if !is_finite_in(bus.gain_db, -60.0, 12.0) {
            violations.push(InvariantViolation::new(
                "AUDIO_BUS_GAIN_INVALID",
                format!("audioBuses.{key}.gainDb"),
                "bus gainDb must be within -60..=12",
            ));
        }
        if !is_finite_in(bus.peak_db, -120.0, 12.0) {
            violations.push(InvariantViolation::new(
                "AUDIO_BUS_PEAK_INVALID",
                format!("audioBuses.{key}.peakDb"),
                "bus peakDb must be within -120..=12",
            ));
        }
    }

    if !is_finite_in(state.outputs.record_elapsed_sec, 0.0, f64::MAX) {
        violations.push(InvariantViolation::new(
            "OUTPUT_RECORD_ELAPSED_INVALID",
            "outputs.recordElapsedSec",
            "recordElapsedSec must be a non-negative finite number",
        ));
    }

    violations
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayerGraphIssue {
    None,
    Cycle,
    DepthExceeded,
}

fn inspect_layer_graph(start_id: &str, inputs: &HashMap<&str, &InputItem>) -> LayerGraphIssue {
    let mut visited = HashSet::new();
    let mut stack = vec![(start_id, 0usize)];
    let mut depth_exceeded = false;
    while let Some((node, depth)) = stack.pop() {
        if depth > 0 && node == start_id {
            return LayerGraphIssue::Cycle;
        }
        if depth > MAX_LAYER_DEPTH {
            depth_exceeded = true;
            continue;
        }
        if !visited.insert((node, depth)) {
            continue;
        }
        if let Some(item) = inputs.get(node) {
            for layer in &item.layers {
                stack.push((layer.input_id.as_str(), depth + 1));
            }
        }
    }
    if depth_exceeded {
        LayerGraphIssue::DepthExceeded
    } else {
        LayerGraphIssue::None
    }
}

/// Ensures switching transitions never accidentally modify input or bus audio state.
#[must_use]
pub fn check_audio_preserved(
    before: &SwitcherState,
    after: &SwitcherState,
) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();
    for id in AudioBusId::ALL {
        let b = before.audio_buses.get(id);
        let a = after.audio_buses.get(id);
        if b.gain_db != a.gain_db || b.muted != a.muted || b.solo != a.solo {
            violations.push(InvariantViolation::new(
                "AUDIO_BUS_MUTATED_BY_SWITCH",
                format!("audioBuses.{}", id.as_str()),
                "transition must preserve audio bus gain, mute, and solo state",
            ));
        }
    }
    for before_in in &before.inputs {
        if let Some(after_in) = after.inputs.iter().find(|i| i.id == before_in.id) {
            if before_in.audio.gain_db != after_in.audio.gain_db
                || before_in.audio.muted != after_in.audio.muted
                || before_in.audio.solo != after_in.audio.solo
                || before_in.audio.routing_buses != after_in.audio.routing_buses
            {
                violations.push(InvariantViolation::new(
                    "AUDIO_INPUT_MUTATED_BY_SWITCH",
                    format!("inputs[{}].audio", before_in.id),
                    "transition must preserve input audio gain, mute, solo, and bus routing",
                ));
            }
        }
    }
    violations
}

/// Ensures updating one overlay slot never mutates any of the other 3 overlay slots.
#[must_use]
pub fn check_overlay_isolation(
    before: &SwitcherState,
    after: &SwitcherState,
    target_channel: u8,
) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();
    for (b, a) in before.overlays.iter().zip(after.overlays.iter()) {
        if b.channel != target_channel && b != a {
            violations.push(InvariantViolation::new(
                "OVERLAY_SLOT_LEAK",
                format!("overlays[channel={}]", b.channel),
                format!(
                    "modifying overlay {} unexpectedly mutated overlay {}",
                    target_channel, b.channel
                ),
            ));
        }
    }
    violations
}
