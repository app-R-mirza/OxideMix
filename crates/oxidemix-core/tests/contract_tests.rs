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
