use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

#[cfg(feature = "schema-gen")]
use schemars::JsonSchema;

/// Frozen contract version enforced by `schemas/v1.0.0/switcher.schema.json`.
pub const SCHEMA_VERSION: &str = "1.0.0";

/// Total number of locked audio buses (Master + A..G).
pub const AUDIO_BUS_COUNT: usize = 8;

/// Total number of locked overlay channels in contract v1.0.0.
pub const OVERLAY_SLOT_COUNT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum RuntimeMode {
    Simulated,
    Native,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Camera,
    NdiSrt,
    VideoList,
    Image,
    ColorBlank,
    Title,
    Multiview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TransitionType {
    Cut,
    Fade,
    Merge,
    Wipe,
    Stinger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    Fullscreen,
    Pip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum OverlayEffect {
    Cut,
    Fade,
    Zoom,
    Slide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
pub enum AudioBusId {
    M,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
}

impl AudioBusId {
    pub const ALL: [AudioBusId; AUDIO_BUS_COUNT] = [
        AudioBusId::M,
        AudioBusId::A,
        AudioBusId::B,
        AudioBusId::C,
        AudioBusId::D,
        AudioBusId::E,
        AudioBusId::F,
        AudioBusId::G,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            AudioBusId::M => "M",
            AudioBusId::A => "A",
            AudioBusId::B => "B",
            AudioBusId::C => "C",
            AudioBusId::D => "D",
            AudioBusId::E => "E",
            AudioBusId::F => "F",
            AudioBusId::G => "G",
        }
    }
}

/// Canonical tally convention in contract v1.0.0 (`vmix` | `conventional`).
///
/// Deserialization accepts the legacy Phase 1 simulator value `"broadcast"` and
/// normalizes it to [`TallyConvention::Conventional`]. Serialization always emits
/// canonical v1.0.0 values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TallyConvention {
    Vmix,
    Conventional,
}

impl TallyConvention {
    /// Parses a tally convention string, reporting whether legacy alias normalization occurred.
    pub fn parse_normalized(value: &str) -> Result<(Self, bool), &'static str> {
        match value {
            "vmix" => Ok((Self::Vmix, false)),
            "conventional" => Ok((Self::Conventional, false)),
            "broadcast" => Ok((Self::Conventional, true)),
            _ => Err("tallyConvention must be 'vmix', 'conventional', or legacy alias 'broadcast'"),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vmix => "vmix",
            Self::Conventional => "conventional",
        }
    }
}

impl Serialize for TallyConvention {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for TallyConvention {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse_normalized(&raw)
            .map(|(conv, _used_alias)| conv)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema-gen")]
impl JsonSchema for TallyConvention {
    fn schema_name() -> String {
        "TallyConvention".to_owned()
    }

    fn json_schema(_gen: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
        let mut obj = schemars::schema::SchemaObject {
            instance_type: Some(schemars::schema::InstanceType::String.into()),
            ..Default::default()
        };
        obj.enum_values = Some(vec![Value::from("vmix"), Value::from("conventional")]);
        schemars::schema::Schema::Object(obj)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColorKeyConfig {
    pub enabled: bool,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 360.0)))]
    pub hue: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 100.0)))]
    pub tolerance: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 100.0)))]
    pub spill: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BorderConfig {
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub width: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub radius: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MultiViewLayer {
    pub id: String,
    pub input_id: String,
    pub x: f64,
    pub y: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub scale: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub crop: f64,
    pub z_index: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputAudioConfig {
    pub has_audio: bool,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = -60.0, max = 12.0)))]
    pub gain_db: f64,
    pub muted: bool,
    pub solo: bool,
    pub follow_video: bool,
    pub routing_buses: Vec<AudioBusId>,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = -120.0, max = 12.0)))]
    pub base_level_db: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputTrigger {
    pub id: String,
    pub event: String,
    pub action: String,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub delay_ms: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputItem {
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub id: String,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 1)))]
    pub index: u32,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub name: String,
    pub kind: InputKind,
    pub source_ref: String,
    pub resolution: String,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 1.0, max = 240.0)))]
    pub fps: f64,
    pub accent_color: String,
    pub color_key: ColorKeyConfig,
    pub border: BorderConfig,
    pub layers: Vec<MultiViewLayer>,
    pub audio: InputAudioConfig,
    pub triggers: Vec<InputTrigger>,
    pub simulated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipRect {
    pub x: f64,
    pub y: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub w: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayChannel {
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 1, max = 4)))]
    pub channel: u8,
    pub input_id: Option<String>,
    pub mode: OverlayMode,
    pub pip_rect: PipRect,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 1.0)))]
    pub alpha: f64,
    pub border: BorderConfig,
    pub effect_in_out: OverlayEffect,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 5000.0)))]
    pub duration_ms: f64,
    pub active: bool,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 1.0)))]
    pub progress: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioBusState {
    pub id: AudioBusId,
    pub label: String,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = -60.0, max = 12.0)))]
    pub gain_db: f64,
    pub muted: bool,
    pub solo: bool,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = -120.0, max = 12.0)))]
    pub peak_db: f64,
    pub clipping: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AudioBuses {
    #[serde(rename = "M")]
    pub m: AudioBusState,
    #[serde(rename = "A")]
    pub a: AudioBusState,
    #[serde(rename = "B")]
    pub b: AudioBusState,
    #[serde(rename = "C")]
    pub c: AudioBusState,
    #[serde(rename = "D")]
    pub d: AudioBusState,
    #[serde(rename = "E")]
    pub e: AudioBusState,
    #[serde(rename = "F")]
    pub f: AudioBusState,
    #[serde(rename = "G")]
    pub g: AudioBusState,
}

impl AudioBuses {
    #[must_use]
    pub fn get(&self, id: AudioBusId) -> &AudioBusState {
        match id {
            AudioBusId::M => &self.m,
            AudioBusId::A => &self.a,
            AudioBusId::B => &self.b,
            AudioBusId::C => &self.c,
            AudioBusId::D => &self.d,
            AudioBusId::E => &self.e,
            AudioBusId::F => &self.f,
            AudioBusId::G => &self.g,
        }
    }

    pub fn get_mut(&mut self, id: AudioBusId) -> &mut AudioBusState {
        match id {
            AudioBusId::M => &mut self.m,
            AudioBusId::A => &mut self.a,
            AudioBusId::B => &mut self.b,
            AudioBusId::C => &mut self.c,
            AudioBusId::D => &mut self.d,
            AudioBusId::E => &mut self.e,
            AudioBusId::F => &mut self.f,
            AudioBusId::G => &mut self.g,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> [(AudioBusId, &AudioBusState); AUDIO_BUS_COUNT] {
        [
            (AudioBusId::M, &self.m),
            (AudioBusId::A, &self.a),
            (AudioBusId::B, &self.b),
            (AudioBusId::C, &self.c),
            (AudioBusId::D, &self.d),
            (AudioBusId::E, &self.e),
            (AudioBusId::F, &self.f),
            (AudioBusId::G, &self.g),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActiveTransition {
    #[serde(rename = "type")]
    pub transition_type: TransitionType,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 10000.0)))]
    pub duration_ms: f64,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0, max = 1.0)))]
    pub progress: f64,
    pub in_flight: bool,
    pub t_bar_locked: bool,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub from_input_id: String,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub to_input_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutputChannelState {
    pub preview_display: bool,
    pub program_display: bool,
    pub recording: bool,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 0.0)))]
    pub record_elapsed_sec: f64,
    pub streaming_rtmp: bool,
    pub streaming_srt: bool,
    pub external_ndi: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutBinding {
    pub id: String,
    pub key: String,
    pub label: String,
    pub command_type: String,
    pub payload_summary: String,
    pub payload: Map<String, Value>,
}

/// Root switcher contract corresponding to `schemas/v1.0.0/switcher.schema.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema-gen", derive(JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SwitcherState {
    pub schema_version: String,
    pub runtime_mode: RuntimeMode,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub preview_input_id: String,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub program_input_id: String,
    #[cfg_attr(feature = "schema-gen", schemars(range(min = 50.0, max = 10000.0)))]
    pub default_duration_ms: f64,
    pub auto_buttons: [TransitionType; 2],
    pub active_transition: ActiveTransition,
    #[cfg_attr(feature = "schema-gen", schemars(length(min = 1)))]
    pub inputs: Vec<InputItem>,
    pub overlays: [OverlayChannel; OVERLAY_SLOT_COUNT],
    pub audio_buses: AudioBuses,
    pub outputs: OutputChannelState,
    pub shortcuts: Vec<ShortcutBinding>,
    pub tally_convention: TallyConvention,
    pub active_preset_name: String,
}

impl SwitcherState {
    /// Returns a compact, default native state when starting without an external preset.
    #[must_use]
    pub fn default_minimal() -> Self {
        let bus = |id: AudioBusId, label: &str| AudioBusState {
            id,
            label: label.to_owned(),
            gain_db: 0.0,
            muted: false,
            solo: false,
            peak_db: -60.0,
            clipping: false,
        };

        let make_input = |id: &str, index: u32, name: &str, kind: InputKind, accent: &str| {
            InputItem {
                id: id.to_owned(),
                index,
                name: name.to_owned(),
                kind,
                source_ref: format!("stub://{id}"),
                resolution: "1920x1080".to_owned(),
                fps: 60.0,
                accent_color: accent.to_owned(),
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
            }
        };

        let make_overlay = |channel: u8| OverlayChannel {
            channel,
            input_id: None,
            mode: OverlayMode::Pip,
            pip_rect: PipRect {
                x: 64.0,
                y: 58.0,
                w: 32.0,
                h: 32.0,
            },
            alpha: 1.0,
            border: BorderConfig {
                width: 0.0,
                radius: 0.0,
                color: "#E8EEF5".to_owned(),
            },
            effect_in_out: OverlayEffect::Fade,
            duration_ms: 300.0,
            active: false,
            progress: 0.0,
        };

        Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            runtime_mode: RuntimeMode::Native,
            preview_input_id: "inp-2".to_owned(),
            program_input_id: "inp-1".to_owned(),
            default_duration_ms: 500.0,
            auto_buttons: [TransitionType::Fade, TransitionType::Wipe],
            active_transition: ActiveTransition {
                transition_type: TransitionType::Fade,
                duration_ms: 500.0,
                progress: 0.0,
                in_flight: false,
                t_bar_locked: false,
                from_input_id: "inp-1".to_owned(),
                to_input_id: "inp-2".to_owned(),
            },
            inputs: vec![
                make_input("inp-1", 1, "Blank 1", InputKind::ColorBlank, "#3B82F6"),
                make_input("inp-2", 2, "Blank 2", InputKind::ColorBlank, "#0EA5E9"),
                make_input("inp-3", 3, "Lower Third", InputKind::Title, "#2563EB"),
            ],
            overlays: [
                make_overlay(1),
                make_overlay(2),
                make_overlay(3),
                make_overlay(4),
            ],
            audio_buses: AudioBuses {
                m: bus(AudioBusId::M, "Master"),
                a: bus(AudioBusId::A, "Bus A"),
                b: bus(AudioBusId::B, "Bus B"),
                c: bus(AudioBusId::C, "Bus C"),
                d: bus(AudioBusId::D, "Bus D"),
                e: bus(AudioBusId::E, "Bus E"),
                f: bus(AudioBusId::F, "Bus F"),
                g: bus(AudioBusId::G, "Bus G"),
            },
            outputs: OutputChannelState {
                preview_display: true,
                program_display: true,
                recording: false,
                record_elapsed_sec: 0.0,
                streaming_rtmp: false,
                streaming_srt: false,
                external_ndi: false,
            },
            shortcuts: Vec::new(),
            tally_convention: TallyConvention::Vmix,
            active_preset_name: "Minimal Native Session".to_owned(),
        }
    }

    /// Computes the current tally snapshot for REST/WebSocket clients.
    #[must_use]
    pub fn tally_snapshot(&self) -> TallySnapshot {
        let mut active_overlay_inputs = Vec::new();
        for ov in &self.overlays {
            if ov.active {
                if let Some(id) = &ov.input_id {
                    active_overlay_inputs.push(OverlayTallyEntry {
                        channel: ov.channel,
                        input_id: id.clone(),
                    });
                }
            }
        }
        TallySnapshot {
            schema_version: self.schema_version.clone(),
            convention: self.tally_convention,
            program_input_id: self.program_input_id.clone(),
            preview_input_id: self.preview_input_id.clone(),
            active_overlays: active_overlay_inputs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayTallyEntry {
    pub channel: u8,
    pub input_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TallySnapshot {
    pub schema_version: String,
    pub convention: TallyConvention,
    pub program_input_id: String,
    pub preview_input_id: String,
    pub active_overlays: Vec<OverlayTallyEntry>,
}

/// Generates the JSON Schema for [`SwitcherState`] when `schema-gen` is enabled.
#[cfg(feature = "schema-gen")]
#[must_use]
pub fn generate_switcher_json_schema() -> schemars::schema::RootSchema {
    schemars::schema_for!(SwitcherState)
}
