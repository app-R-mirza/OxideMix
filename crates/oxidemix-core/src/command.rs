use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::{SwitcherState, TallySnapshot, TransitionType};

/// All command types supported by contract v1.0.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandType {
    PreviewSelect,
    TransitionExecute,
    TBarScrub,
    TBarCommit,
    SetTransitionDuration,
    SetAutoButton,
    OverlayToggle,
    OverlayConfigure,
    AudioUpdateInput,
    AudioUpdateBus,
    InputAdd,
    InputRemove,
    InputUpdateSettings,
    MultiViewUpdateLayers,
    OutputToggle,
    TallyConventionSet,
    ShortcutUpdate,
    PresetLoad,
}

/// Incoming command envelope validated strictly against contract v1.0.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandEnvelope {
    pub schema_version: String,
    pub request_id: String,
    pub timestamp: String,
    pub command_type: CommandType,
    pub payload: Map<String, Value>,
}

/// Structured invariant violation returned when a state or command violates contract rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvariantViolation {
    pub code: String,
    pub field: String,
    pub message: String,
}

impl InvariantViolation {
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        field: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            field: field.into(),
            message: message.into(),
        }
    }
}

/// Real-time events emitted by [`crate::SwitcherStateMachine`] to subscribers (UI, WS, Tally).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "eventType", rename_all = "camelCase")]
pub enum EventMessage {
    StateSnapshot {
        state: Box<SwitcherState>,
    },
    TallyChanged {
        tally: TallySnapshot,
    },
    TransitionChanged {
        #[serde(rename = "transitionType")]
        transition_type: TransitionType,
        #[serde(rename = "durationMs")]
        duration_ms: f64,
        progress: f64,
        #[serde(rename = "inFlight")]
        in_flight: bool,
        #[serde(rename = "tBarLocked")]
        t_bar_locked: bool,
    },
    OverlayChanged {
        channel: u8,
        #[serde(rename = "inputId")]
        input_id: Option<String>,
        active: bool,
    },
    AudioChanged {
        scope: String,
        #[serde(rename = "targetId")]
        target_id: String,
    },
    Warning {
        code: String,
        message: String,
    },
    InvariantFailed {
        #[serde(rename = "requestId")]
        request_id: String,
        violations: Vec<InvariantViolation>,
    },
}

/// Result returned by atomic command dispatch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub ok: bool,
    pub request_id: String,
    pub warnings: Vec<String>,
    pub invariant_violations: Vec<InvariantViolation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl CommandResult {
    #[must_use]
    pub fn ok(request_id: String, warnings: Vec<String>, events: Vec<EventMessage>) -> Self {
        Self {
            ok: true,
            request_id,
            warnings,
            invariant_violations: Vec::new(),
            events,
            error: None,
        }
    }

    #[must_use]
    pub fn rejected(
        request_id: String,
        error: impl Into<String>,
        violations: Vec<InvariantViolation>,
    ) -> Self {
        let error_text = error.into();
        let events = if violations.is_empty() {
            Vec::new()
        } else {
            vec![EventMessage::InvariantFailed {
                request_id: request_id.clone(),
                violations: violations.clone(),
            }]
        };
        Self {
            ok: false,
            request_id,
            warnings: Vec::new(),
            invariant_violations: violations,
            events,
            error: Some(error_text),
        }
    }
}
