use oxidemix_core::{
    check_invariants, CommandEnvelope, CommandType, SwitcherState, SwitcherStateMachine,
    TallyConvention, SCHEMA_VERSION,
};
use serde_json::{json, Map, Value};

const DEFAULT_FIXTURE_JSON: &str =
    include_str!("../../../fixtures/oxidemix-default-studio-layout.json");

fn envelope(command_type: CommandType, payload: Value) -> CommandEnvelope {
    let map = match payload {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    CommandEnvelope {
        schema_version: SCHEMA_VERSION.to_owned(),
        request_id: "req-test-01".to_owned(),
        timestamp: "2026-12-28T00:00:00Z".to_owned(),
        command_type,
        payload: map,
    }
}

#[test]
fn loads_frozen_default_studio_fixture_and_round_trips() -> Result<(), Box<dyn std::error::Error>> {
    let machine = SwitcherStateMachine::from_json_str(DEFAULT_FIXTURE_JSON)?;
    assert_eq!(machine.state().schema_version, "1.0.0");
    assert_eq!(machine.state().inputs.len(), 9);
    assert_eq!(machine.state().overlays.len(), 4);
    assert_eq!(machine.state().tally_convention, TallyConvention::Vmix);

    let reserialized = serde_json::to_string(machine.state())?;
    let reparsed = SwitcherStateMachine::from_json_str(&reserialized)?;
    assert_eq!(machine.state(), reparsed.state());
    assert!(check_invariants(reparsed.state()).is_empty());
    Ok(())
}

#[test]
fn normalizes_legacy_broadcast_tally_convention_to_conventional(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut raw: Value = serde_json::from_str(DEFAULT_FIXTURE_JSON)?;
    raw["tallyConvention"] = Value::String("broadcast".to_owned());

    let state: SwitcherState = serde_json::from_value(raw)?;
    assert_eq!(state.tally_convention, TallyConvention::Conventional);

    let emitted = serde_json::to_value(state.tally_convention)?;
    assert_eq!(emitted, Value::String("conventional".to_owned()));

    let mut machine = SwitcherStateMachine::from_json_str(DEFAULT_FIXTURE_JSON)?;
    let res = machine.dispatch(envelope(
        CommandType::TallyConventionSet,
        json!({ "convention": "broadcast" }),
    ));
    assert!(res.ok);
    assert_eq!(
        machine.state().tally_convention,
        TallyConvention::Conventional
    );
    assert!(!res.warnings.is_empty());
    Ok(())
}

#[test]
fn rejects_unknown_root_field_strictly() -> Result<(), Box<dyn std::error::Error>> {
    let mut raw: Value = serde_json::from_str(DEFAULT_FIXTURE_JSON)?;
    raw["unexpectedField"] = Value::Bool(true);
    let parsed = serde_json::from_value::<SwitcherState>(raw);
    assert!(parsed.is_err());
    Ok(())
}

#[test]
fn rejects_invalid_overlay_channel_and_isolates_slots() -> Result<(), Box<dyn std::error::Error>> {
    let mut machine = SwitcherStateMachine::from_json_str(DEFAULT_FIXTURE_JSON)?;
    let before_overlays = machine.state().overlays.clone();

    let bad = machine.dispatch(envelope(
        CommandType::OverlayToggle,
        json!({ "channel": 5, "inputId": "inp-title-1" }),
    ));
    assert!(!bad.ok);
    assert_eq!(machine.state().overlays, before_overlays);

    let good = machine.dispatch(envelope(
        CommandType::OverlayToggle,
        json!({ "channel": 1, "inputId": "inp-title-1" }),
    ));
    assert!(good.ok);
    assert!(machine.state().overlays[0].active);
    assert_eq!(machine.state().overlays[1], before_overlays[1]);
    assert_eq!(machine.state().overlays[2], before_overlays[2]);
    assert_eq!(machine.state().overlays[3], before_overlays[3]);
    Ok(())
}

#[test]
fn preserves_audio_state_across_transitions_and_tbar_commit(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut machine = SwitcherStateMachine::from_json_str(DEFAULT_FIXTURE_JSON)?;
    let initial_program = machine.state().program_input_id.clone();
    let initial_preview = machine.state().preview_input_id.clone();
    let initial_buses = machine.state().audio_buses.clone();

    let res = machine.dispatch(envelope(
        CommandType::TransitionExecute,
        json!({ "type": "fade", "durationMs": 450 }),
    ));
    assert!(res.ok);
    assert_eq!(machine.state().program_input_id, initial_preview);
    assert_eq!(machine.state().preview_input_id, initial_program);
    assert_eq!(machine.state().audio_buses, initial_buses);

    let scrub = machine.dispatch(envelope(CommandType::TBarScrub, json!({ "progress": 0.5 })));
    assert!(scrub.ok);
    assert!(machine.state().active_transition.t_bar_locked);

    let commit = machine.dispatch(envelope(CommandType::TBarCommit, json!({})));
    assert!(commit.ok);
    assert!(!machine.state().active_transition.t_bar_locked);
    assert_eq!(machine.state().program_input_id, initial_program);
    assert_eq!(machine.state().audio_buses, initial_buses);
    Ok(())
}

#[cfg(feature = "schema-gen")]
#[test]
fn generated_schema_keeps_canonical_tally_enum() -> Result<(), Box<dyn std::error::Error>> {
    let root = oxidemix_core::generate_switcher_json_schema();
    let json = serde_json::to_value(root)?;
    let tally_enum = json
        .pointer("/definitions/TallyConvention/enum")
        .and_then(Value::as_array);
    assert_eq!(
        tally_enum,
        Some(&vec![
            Value::String("vmix".to_owned()),
            Value::String("conventional".to_owned())
        ])
    );
    Ok(())
}

#[test]
fn rejects_trigger_delay_above_30000_ms() -> Result<(), Box<dyn std::error::Error>> {
    let mut state: SwitcherState = serde_json::from_str(DEFAULT_FIXTURE_JSON)?;
    state.inputs[0].triggers.push(oxidemix_core::InputTrigger {
        id: "trg-over-limit".to_owned(),
        event: "OnTransitionIn".to_owned(),
        action: "OverlayInput1In".to_owned(),
        delay_ms: 30_001.0,
        enabled: true,
    });
    let violations = check_invariants(&state);
    assert!(violations.iter().any(|v| v.code == "TRIGGER_DELAY_INVALID"));
    Ok(())
}

#[test]
fn detects_layer_depth_exceeded_and_cycle() -> Result<(), Box<dyn std::error::Error>> {
    let mut state: SwitcherState = serde_json::from_str(DEFAULT_FIXTURE_JSON)?;
    let make_layer = |id: &str| oxidemix_core::MultiViewLayer {
        id: format!("layer-{id}"),
        input_id: id.to_owned(),
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        crop: 0.0,
        z_index: 0,
    };

    // Build depth 3 chain using existing inputs: 0 -> 1 -> 2 -> 3.
    let id1 = state.inputs[1].id.clone();
    let id2 = state.inputs[2].id.clone();
    let id3 = state.inputs[3].id.clone();
    state.inputs[0].layers = vec![make_layer(&id1)];
    state.inputs[1].layers = vec![make_layer(&id2)];
    state.inputs[2].layers = vec![make_layer(&id3)];
    let depth_violations = check_invariants(&state);
    assert!(depth_violations
        .iter()
        .any(|v| v.code == "LAYER_DEPTH_EXCEEDED"));

    // Close a cycle 0 -> 1 -> 2 -> 0.
    let id0 = state.inputs[0].id.clone();
    state.inputs[2].layers = vec![make_layer(&id0)];
    let cycle_violations = check_invariants(&state);
    assert!(cycle_violations
        .iter()
        .any(|v| v.code == "LAYER_CYCLE_DETECTED"));
    Ok(())
}

#[test]
fn runtime_guards_enforce_pdf_safety_rules() {
    use oxidemix_core::{
        compute_clock_adjustment_ms, is_transition_allowed_in_trigger, mix_reentrancy_delay_frames,
        padlock_allows_action, AlertKind, AlertQueue, CaptureExclusion, PadlockAction,
    };

    assert!(!is_transition_allowed_in_trigger("OnTransitionIn"));
    assert!(!is_transition_allowed_in_trigger("onTransitionOut"));
    assert!(is_transition_allowed_in_trigger("OnCompletion"));

    assert_eq!(mix_reentrancy_delay_frames(3, 4), 0);
    assert_eq!(mix_reentrancy_delay_frames(4, 2), 1);

    assert!(padlock_allows_action(true, PadlockAction::SwitchOrOverlay));
    assert!(padlock_allows_action(true, PadlockAction::AdjustAudio));
    assert!(!padlock_allows_action(true, PadlockAction::StopRecording));
    assert!(!padlock_allows_action(true, PadlockAction::FadeToBlack));
    assert!(padlock_allows_action(false, PadlockAction::StopRecording));

    let mut alerts = AlertQueue::default();
    assert_eq!(alerts.active_alert(), None);
    alerts.set(AlertKind::LowVolume, true);
    assert_eq!(alerts.active_alert(), Some(AlertKind::LowVolume));
    alerts.set(AlertKind::NoRecording, true);
    assert_eq!(alerts.active_alert(), Some(AlertKind::NoRecording));
    alerts.set(AlertKind::FadeToBlack, true);
    assert_eq!(alerts.active_alert(), Some(AlertKind::FadeToBlack));
    alerts.set(AlertKind::FadeToBlack, false);
    assert_eq!(alerts.active_alert(), Some(AlertKind::NoRecording));

    let slow = compute_clock_adjustment_ms(5, 0, 0, 29.97);
    assert!(slow.is_some_and(|ms| (ms + 166.833).abs() < 0.2));
    let fast = compute_clock_adjustment_ms(0, 0, 5, 29.97);
    assert!(fast.is_some_and(|ms| (ms - 166.833).abs() < 0.2));
    assert_eq!(compute_clock_adjustment_ms(2, 1, 0, 29.97), None);
    assert_eq!(compute_clock_adjustment_ms(2, 0, 1, 29.97), None);

    let mut capture = CaptureExclusion::default();
    assert!(capture.try_enter(CaptureExclusion::MultiCorder).is_ok());
    assert!(capture.try_enter(CaptureExclusion::InstantReplay).is_err());
    assert!(capture.try_enter(CaptureExclusion::Idle).is_ok());
    assert!(capture.try_enter(CaptureExclusion::InstantReplay).is_ok());
}
