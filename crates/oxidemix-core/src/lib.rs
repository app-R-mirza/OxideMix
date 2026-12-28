//! Core deterministic state machine, invariant checker, and v1.0.0 contract types for OxideMix.

pub mod command;
pub mod invariants;
pub mod machine;
pub mod schema;

pub use command::{
    CommandEnvelope, CommandResult, CommandType, EventMessage, InvariantViolation,
};
pub use invariants::{check_audio_preserved, check_invariants, check_overlay_isolation};
pub use machine::{CoreError, SwitcherStateMachine};
pub use schema::{
    ActiveTransition, AudioBusId, AudioBusState, AudioBuses, BorderConfig, ColorKeyConfig,
    InputAudioConfig, InputItem, InputKind, InputTrigger, MultiViewLayer, OutputChannelState,
    OverlayChannel, OverlayEffect, OverlayMode, OverlayTallyEntry, PipRect, RuntimeMode,
    ShortcutBinding, SwitcherState, TallyConvention, TallySnapshot, TransitionType,
    AUDIO_BUS_COUNT, OVERLAY_SLOT_COUNT, SCHEMA_VERSION,
};

#[cfg(feature = "schema-gen")]
pub use schema::generate_switcher_json_schema;
