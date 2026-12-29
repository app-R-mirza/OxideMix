//! Safe vMix-compatible XML state renderer and HTTP/TCP function dispatcher.
//!
//! Zero external dependencies beyond `oxidemix-core` and `serde_json` so unit
//! tests always run under `--no-default-features`. Implements enhanced security
//! defaults mirroring vMix PDF p. 165 by blocking dynamic scripting, filesystem,
//! preset, snapshot, browser navigation, and synthetic keystroke commands.

use std::fmt::{self, Write as _};

use oxidemix_core::{
    AudioBusId, CommandEnvelope, CommandType, InputItem, InputKind, SwitcherState, TransitionType,
    SCHEMA_VERSION,
};
use serde_json::{Map, Value};

use crate::{AppState, ControlError};

/// Maximum accepted raw query string length in bytes.
pub const MAX_QUERY_BYTES: usize = 4096;

/// Maximum accepted number of key/value parameters in a single query string.
pub const MAX_QUERY_PARAMS: usize = 32;

/// Request counter prefix for generated internal command envelopes.
const REQUEST_ID_PREFIX: &str = "vmix-api";

/// Errors returned by vMix XML rendering or query/function dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmixApiError {
    InvalidQuery(&'static str),
    ForbiddenFunction(String),
    UnsupportedFunction(String),
    InputNotFound(String),
    InvalidParam(String),
    Rejected(String),
    StateUnavailable,
}

impl fmt::Display for VmixApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidQuery(msg) => write!(f, "invalid query: {msg}"),
            Self::ForbiddenFunction(name) => write!(f, "forbidden function: {name}"),
            Self::UnsupportedFunction(name) => write!(f, "unsupported function: {name}"),
            Self::InputNotFound(input) => write!(f, "input not found: {input}"),
            Self::InvalidParam(msg) => write!(f, "invalid parameter: {msg}"),
            Self::Rejected(msg) => write!(f, "command rejected: {msg}"),
            Self::StateUnavailable => f.write_str("switcher state unavailable"),
        }
    }
}

impl std::error::Error for VmixApiError {}

impl From<ControlError> for VmixApiError {
    fn from(_: ControlError) -> Self {
        Self::StateUnavailable
    }
}

/// Escapes special XML characters in text nodes and double-quoted attributes.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Parses and percent-decodes a query string with strict byte, count, UTF-8,
/// and control-character checks.
pub fn parse_query_pairs(raw: &str) -> Result<Vec<(String, String)>, VmixApiError> {
    if raw.len() > MAX_QUERY_BYTES {
        return Err(VmixApiError::InvalidQuery("query exceeds 4096 bytes"));
    }
    if raw.is_empty() {
        return Ok(Vec::new());
    }

    let mut pairs = Vec::new();
    for segment in raw.split('&') {
        if segment.is_empty() {
            continue;
        }
        if pairs.len() >= MAX_QUERY_PARAMS {
            return Err(VmixApiError::InvalidQuery("too many query parameters"));
        }
        let (raw_key, raw_val) = match segment.split_once('=') {
            Some((k, v)) => (k, v),
            None => (segment, ""),
        };
        let key = decode_query_component(raw_key)?;
        if key.is_empty() {
            return Err(VmixApiError::InvalidQuery("empty parameter key"));
        }
        let val = decode_query_component(raw_val)?;
        pairs.push((key, val));
    }
    Ok(pairs)
}

/// Looks up the first matching query parameter key case-insensitively.
#[must_use]
pub fn find_param<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn decode_query_component(input: &str) -> Result<String, VmixApiError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;

    while idx < bytes.len() {
        let byte = bytes[idx];
        let decoded = if byte == b'+' {
            idx += 1;
            b' '
        } else if byte == b'%' {
            if idx + 2 >= bytes.len() {
                return Err(VmixApiError::InvalidQuery("truncated percent escape"));
            }
            let hi = hex_digit(bytes[idx + 1])
                .ok_or(VmixApiError::InvalidQuery("invalid percent escape"))?;
            let lo = hex_digit(bytes[idx + 2])
                .ok_or(VmixApiError::InvalidQuery("invalid percent escape"))?;
            idx += 3;
            (hi << 4) | lo
        } else {
            idx += 1;
            byte
        };

        if decoded < 0x20 || decoded == 0x7f {
            return Err(VmixApiError::InvalidQuery("control character rejected"));
        }
        out.push(decoded);
    }

    String::from_utf8(out).map_err(|_| VmixApiError::InvalidQuery("invalid UTF-8 in query"))
}

const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Renders a vMix-compatible XML state document from a frozen v1.0.0 snapshot.
#[must_use]
pub fn render_state_xml(state: &SwitcherState) -> String {
    let mut xml = String::with_capacity(1024);
    xml.push_str("<vmix><version>");
    xml.push_str(&escape_xml(&state.schema_version));
    xml.push_str("</version><inputs>");

    for input in &state.inputs {
        append_input_xml(&mut xml, input, &state.program_input_id);
    }

    xml.push_str("</inputs><overlays>");
    for ov in &state.overlays {
        let num = ov.channel;
        if ov.active {
            if let Some(id) = &ov.input_id {
                let ov_num = state
                    .inputs
                    .iter()
                    .find(|i| i.id == *id)
                    .map_or(0, |i| i.index);
                if ov_num > 0 {
                    let _ = write!(xml, "<overlay number=\"{num}\">{ov_num}</overlay>");
                    continue;
                }
            }
        }
        let _ = write!(xml, "<overlay number=\"{num}\"/>");
    }
    xml.push_str("</overlays>");

    let preview = input_index_by_id(state, &state.preview_input_id);
    let active = input_index_by_id(state, &state.program_input_id);
    let _ = write!(
        xml,
        "<preview>{preview}</preview><active>{active}</active>\
         <fadeToBlack>False</fadeToBlack><transitions>"
    );

    let slots = [
        (state.auto_buttons[0], state.default_duration_ms.round()),
        (state.auto_buttons[1], state.default_duration_ms.round()),
        (TransitionType::Merge, 500.0),
        (TransitionType::Stinger, 1000.0),
    ];
    for (idx, (kind, dur)) in slots.iter().enumerate() {
        let slot_num = idx + 1;
        let effect = transition_xml_name(*kind);
        let dur_ms = (*dur).clamp(0.0, 10_000.0) as u32;
        let _ = write!(
            xml,
            "<transition number=\"{slot_num}\" effect=\"{effect}\" duration=\"{dur_ms}\"/>"
        );
    }

    let rec = xml_bool(state.outputs.recording);
    let ext = xml_bool(state.outputs.external_ndi);
    let stream = xml_bool(state.outputs.streaming_rtmp || state.outputs.streaming_srt);
    let _ = write!(
        xml,
        "</transitions><recording>{rec}</recording><external>{ext}</external>\
         <streaming>{stream}</streaming><playList>False</playList>\
         <multiCorder>False</multiCorder></vmix>\r\n"
    );
    xml
}

fn append_input_xml(xml: &mut String, input: &InputItem, program_id: &str) {
    let key = escape_xml(&input.id);
    let title = escape_xml(&input.name);
    let kind = input_kind_xml_name(input.kind);
    let run_state = if input.id == program_id {
        "Running"
    } else {
        "Paused"
    };
    let muted = xml_bool(input.audio.muted);
    let num = input.index;
    let _ = write!(
        xml,
        "<input key=\"{key}\" number=\"{num}\" type=\"{kind}\" title=\"{title}\" \
         state=\"{run_state}\" position=\"0\" duration=\"0\" muted=\"{muted}\" \
         loop=\"False\" selectedIndex=\"0\">{title}</input>"
    );
}

fn input_index_by_id(state: &SwitcherState, id: &str) -> u32 {
    state
        .inputs
        .iter()
        .find(|i| i.id == id)
        .map_or(0, |i| i.index)
}

const fn xml_bool(val: bool) -> &'static str {
    if val {
        "True"
    } else {
        "False"
    }
}

const fn input_kind_xml_name(kind: InputKind) -> &'static str {
    match kind {
        InputKind::Camera => "Capture",
        InputKind::NdiSrt => "NDI",
        InputKind::VideoList => "VideoList",
        InputKind::Image => "Image",
        InputKind::ColorBlank => "Colour",
        InputKind::Title => "GT",
        InputKind::Multiview => "Virtual",
    }
}

const fn transition_xml_name(kind: TransitionType) -> &'static str {
    match kind {
        TransitionType::Cut => "Cut",
        TransitionType::Fade => "Fade",
        TransitionType::Merge => "Merge",
        TransitionType::Wipe => "Wipe",
        TransitionType::Stinger => "Stinger",
    }
}

const fn transition_cmd_str(kind: TransitionType) -> &'static str {
    match kind {
        TransitionType::Cut => "cut",
        TransitionType::Fade => "fade",
        TransitionType::Merge => "merge",
        TransitionType::Wipe => "wipe",
        TransitionType::Stinger => "stinger",
    }
}

fn is_forbidden_function(lower: &str) -> bool {
    matches!(
        lower,
        "scriptstartdynamic"
            | "scriptstart"
            | "scriptstop"
            | "scriptstopall"
            | "scriptstopdynamic"
            | "addinput"
            | "openpreset"
            | "savepreset"
            | "snapshot"
            | "snapshotinput"
            | "listadd"
            | "listexport"
            | "replayexportlastevent"
            | "browsernavigate"
            | "sendkeys"
            | "keypress"
    )
}

/// Dispatches a vMix-compatible function against [`AppState`].
pub fn dispatch_vmix_function(
    state: &AppState,
    name: &str,
    query: &str,
) -> Result<String, VmixApiError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(VmixApiError::InvalidQuery("invalid function name"));
    }

    let lower = trimmed.to_ascii_lowercase();
    if is_forbidden_function(&lower) {
        return Err(VmixApiError::ForbiddenFunction(trimmed.to_owned()));
    }
    if lower == "fadetoblack" {
        return Err(VmixApiError::UnsupportedFunction(
            "FadeToBlack is not part of contract v1.0.0".to_owned(),
        ));
    }

    let pairs = parse_query_pairs(query)?;
    let snap = state.state_snapshot()?;

    match lower.as_str() {
        "previewinput" => {
            let id = resolve_required_input(&snap, &pairs)?;
            let mut p = Map::new();
            p.insert("inputId".to_owned(), Value::String(id));
            dispatch_checked(state, CommandType::PreviewSelect, p, "preview")
        }
        "cut" => execute_transition(state, &snap, &pairs, TransitionType::Cut),
        "fade" => execute_transition(state, &snap, &pairs, TransitionType::Fade),
        "merge" => execute_transition(state, &snap, &pairs, TransitionType::Merge),
        "wipe" => execute_transition(state, &snap, &pairs, TransitionType::Wipe),
        "stinger" => execute_transition(state, &snap, &pairs, TransitionType::Stinger),
        "transition1" => execute_transition(state, &snap, &pairs, snap.auto_buttons[0]),
        "transition2" => execute_transition(state, &snap, &pairs, snap.auto_buttons[1]),
        "transition3" => execute_transition(state, &snap, &pairs, TransitionType::Merge),
        "transition4" => execute_transition(state, &snap, &pairs, TransitionType::Stinger),
        "setfader" => {
            let raw = find_param(&pairs, "value")
                .ok_or_else(|| VmixApiError::InvalidParam("missing Value".to_owned()))?;
            let val: u8 = raw
                .parse()
                .map_err(|_| VmixApiError::InvalidParam("Value must be 0..=255".to_owned()))?;
            if val == u8::MAX {
                dispatch_checked(state, CommandType::TBarCommit, Map::new(), "tbar-commit")
            } else {
                let mut p = Map::new();
                p.insert("progress".to_owned(), Value::from(f64::from(val) / 255.0));
                dispatch_checked(state, CommandType::TBarScrub, p, "tbar-scrub")
            }
        }
        "audio" => update_input_mute(state, &snap, &pairs, None),
        "audioon" => update_input_mute(state, &snap, &pairs, Some(false)),
        "audiooff" => update_input_mute(state, &snap, &pairs, Some(true)),
        "audiobus" => update_input_bus(state, &snap, &pairs, BusOp::Toggle),
        "audiobuson" => update_input_bus(state, &snap, &pairs, BusOp::On),
        "audiobusoff" => update_input_bus(state, &snap, &pairs, BusOp::Off),
        "masteraudio" => update_bus_mute(state, "M", None),
        "masteraudioon" => update_bus_mute(state, "M", Some(false)),
        "masteraudiooff" => update_bus_mute(state, "M", Some(true)),
        "busxaudio" => update_bus_x_mute(state, &pairs, None),
        "busxaudioon" => update_bus_x_mute(state, &pairs, Some(false)),
        "busxaudiooff" => update_bus_x_mute(state, &pairs, Some(true)),
        "startrecording" => toggle_output(state, "recording", Some(true)),
        "stoprecording" => toggle_output(state, "recording", Some(false)),
        "startstoprecording" => toggle_output(state, "recording", None),
        "startstreaming" => toggle_output(state, "streamingRtmp", Some(true)),
        "stopstreaming" => toggle_output(state, "streamingRtmp", Some(false)),
        "startstopstreaming" => toggle_output(state, "streamingRtmp", None),
        "startexternal" => toggle_output(state, "externalNdi", Some(true)),
        "stopexternal" => toggle_output(state, "externalNdi", Some(false)),
        "startstopexternal" => toggle_output(state, "externalNdi", None),
        _ => {
            if let Some((channel, mode)) = parse_overlay_function(&lower) {
                execute_overlay(state, &snap, &pairs, channel, mode)
            } else {
                Err(VmixApiError::UnsupportedFunction(trimmed.to_owned()))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BusOp {
    Toggle,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayAction {
    Toggle,
    In,
    Out,
    Off,
}

fn parse_overlay_function(lower: &str) -> Option<(u8, OverlayAction)> {
    let rest = lower.strip_prefix("overlayinput")?;
    let mut chars = rest.chars();
    let ch = chars.next()?;
    let channel = match ch {
        '1' => 1,
        '2' => 2,
        '3' => 3,
        '4' => 4,
        _ => return None,
    };
    let action = match chars.as_str() {
        "" => OverlayAction::Toggle,
        "in" => OverlayAction::In,
        "out" => OverlayAction::Out,
        "off" => OverlayAction::Off,
        _ => return None,
    };
    Some((channel, action))
}

fn execute_overlay(
    state: &AppState,
    snap: &SwitcherState,
    pairs: &[(String, String)],
    channel: u8,
    action: OverlayAction,
) -> Result<String, VmixApiError> {
    let idx = usize::from(channel.saturating_sub(1));
    let Some(ov) = snap.overlays.get(idx) else {
        return Err(VmixApiError::InvalidParam(
            "overlay channel out of range".to_owned(),
        ));
    };

    let input_id = if find_param(pairs, "input").is_some() {
        Some(resolve_required_input(snap, pairs)?)
    } else {
        None
    };

    match action {
        OverlayAction::Out | OverlayAction::Off => {
            if !ov.active {
                return Ok("Completed".to_owned());
            }
        }
        OverlayAction::In => {
            if ov.active && (input_id.is_none() || ov.input_id == input_id) {
                return Ok("Completed".to_owned());
            }
        }
        OverlayAction::Toggle => {}
    }

    let mut payload = Map::new();
    payload.insert("channel".to_owned(), Value::from(channel));
    if matches!(action, OverlayAction::Toggle | OverlayAction::In) {
        if let Some(id) = input_id {
            payload.insert("inputId".to_owned(), Value::String(id));
        }
    }
    dispatch_checked(state, CommandType::OverlayToggle, payload, "overlay")
}

fn execute_transition(
    state: &AppState,
    snap: &SwitcherState,
    pairs: &[(String, String)],
    kind: TransitionType,
) -> Result<String, VmixApiError> {
    if find_param(pairs, "input").is_some() {
        let target_id = resolve_required_input(snap, pairs)?;
        if target_id != snap.preview_input_id {
            let mut p = Map::new();
            p.insert("inputId".to_owned(), Value::String(target_id));
            dispatch_checked(state, CommandType::PreviewSelect, p, "preview-pre")?;
        }
    }

    let mut payload = Map::new();
    payload.insert(
        "type".to_owned(),
        Value::String(transition_cmd_str(kind).to_owned()),
    );
    if let Some(raw_dur) = find_param(pairs, "duration") {
        let dur: f64 = raw_dur
            .parse()
            .map_err(|_| VmixApiError::InvalidParam("Duration must be a number".to_owned()))?;
        if !dur.is_finite() || !(0.0..=10_000.0).contains(&dur) {
            return Err(VmixApiError::InvalidParam(
                "Duration must be between 0 and 10000 ms".to_owned(),
            ));
        }
        payload.insert("durationMs".to_owned(), Value::from(dur));
    }
    dispatch_checked(state, CommandType::TransitionExecute, payload, "transition")
}

fn resolve_required_input(
    snap: &SwitcherState,
    pairs: &[(String, String)],
) -> Result<String, VmixApiError> {
    let raw = find_param(pairs, "input")
        .ok_or_else(|| VmixApiError::InvalidParam("missing Input parameter".to_owned()))?;
    if raw == "0" {
        return Ok(snap.preview_input_id.clone());
    }
    if raw == "-1" {
        return Ok(snap.program_input_id.clone());
    }
    if let Ok(num) = raw.parse::<u32>() {
        if let Some(found) = snap.inputs.iter().find(|i| i.index == num) {
            return Ok(found.id.clone());
        }
    }
    if let Some(found) = snap.inputs.iter().find(|i| i.id == raw) {
        return Ok(found.id.clone());
    }
    // Name lookup is case-sensitive per vMix HTTP Web API PDF p. 232.
    if let Some(found) = snap.inputs.iter().find(|i| i.name == raw) {
        return Ok(found.id.clone());
    }
    Err(VmixApiError::InputNotFound(raw.to_owned()))
}

fn parse_bus_id(raw: &str) -> Result<AudioBusId, VmixApiError> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "M" => Ok(AudioBusId::M),
        "A" => Ok(AudioBusId::A),
        "B" => Ok(AudioBusId::B),
        "C" => Ok(AudioBusId::C),
        "D" => Ok(AudioBusId::D),
        "E" => Ok(AudioBusId::E),
        "F" => Ok(AudioBusId::F),
        "G" => Ok(AudioBusId::G),
        _ => Err(VmixApiError::InvalidParam(
            "bus must be one of M, A, B, C, D, E, F, G".to_owned(),
        )),
    }
}

fn update_input_mute(
    state: &AppState,
    snap: &SwitcherState,
    pairs: &[(String, String)],
    muted: Option<bool>,
) -> Result<String, VmixApiError> {
    let input_id = resolve_required_input(snap, pairs)?;
    let mut payload = Map::new();
    payload.insert("inputId".to_owned(), Value::String(input_id));
    match muted {
        Some(flag) => {
            payload.insert("muted".to_owned(), Value::Bool(flag));
        }
        None => {
            payload.insert("toggleMute".to_owned(), Value::Bool(true));
        }
    }
    dispatch_checked(state, CommandType::AudioUpdateInput, payload, "audio-mute")
}

fn update_input_bus(
    state: &AppState,
    snap: &SwitcherState,
    pairs: &[(String, String)],
    op: BusOp,
) -> Result<String, VmixApiError> {
    let input_id = resolve_required_input(snap, pairs)?;
    let bus_raw = find_param(pairs, "value")
        .ok_or_else(|| VmixApiError::InvalidParam("missing Value bus".to_owned()))?;
    let bus = parse_bus_id(bus_raw)?;
    let input = snap
        .inputs
        .iter()
        .find(|i| i.id == input_id)
        .ok_or_else(|| VmixApiError::InputNotFound(input_id.clone()))?;

    let mut buses = input.audio.routing_buses.clone();
    let present = buses.contains(&bus);
    match op {
        BusOp::On if !present => buses.push(bus),
        BusOp::Off => buses.retain(|b| *b != bus),
        BusOp::Toggle => {
            if present {
                buses.retain(|b| *b != bus);
            } else {
                buses.push(bus);
            }
        }
        BusOp::On => {}
    }

    let bus_values: Vec<Value> = buses
        .into_iter()
        .map(|b| Value::String(b.as_str().to_owned()))
        .collect();
    let mut payload = Map::new();
    payload.insert("inputId".to_owned(), Value::String(input_id));
    payload.insert("routingBuses".to_owned(), Value::Array(bus_values));
    dispatch_checked(state, CommandType::AudioUpdateInput, payload, "audio-bus")
}

fn update_bus_x_mute(
    state: &AppState,
    pairs: &[(String, String)],
    muted: Option<bool>,
) -> Result<String, VmixApiError> {
    let bus_raw = find_param(pairs, "value")
        .ok_or_else(|| VmixApiError::InvalidParam("missing Value bus".to_owned()))?;
    let bus = parse_bus_id(bus_raw)?;
    update_bus_mute(state, bus.as_str(), muted)
}

fn update_bus_mute(
    state: &AppState,
    bus_id: &str,
    muted: Option<bool>,
) -> Result<String, VmixApiError> {
    let mut payload = Map::new();
    payload.insert("busId".to_owned(), Value::String(bus_id.to_owned()));
    match muted {
        Some(flag) => {
            payload.insert("muted".to_owned(), Value::Bool(flag));
        }
        None => {
            payload.insert("toggleMute".to_owned(), Value::Bool(true));
        }
    }
    dispatch_checked(state, CommandType::AudioUpdateBus, payload, "bus-mute")
}

fn toggle_output(
    state: &AppState,
    output: &str,
    enabled: Option<bool>,
) -> Result<String, VmixApiError> {
    let mut payload = Map::new();
    payload.insert("output".to_owned(), Value::String(output.to_owned()));
    if let Some(flag) = enabled {
        payload.insert("enabled".to_owned(), Value::Bool(flag));
    }
    dispatch_checked(state, CommandType::OutputToggle, payload, "output")
}

fn dispatch_checked(
    state: &AppState,
    command_type: CommandType,
    payload: Map<String, Value>,
    tag: &str,
) -> Result<String, VmixApiError> {
    let envelope = CommandEnvelope {
        schema_version: SCHEMA_VERSION.to_owned(),
        request_id: format!("{REQUEST_ID_PREFIX}-{tag}"),
        timestamp: "1970-01-01T00:00:00Z".to_owned(),
        command_type,
        payload,
    };
    let result = state.dispatch_command(envelope)?;
    if result.ok {
        Ok("Completed".to_owned())
    } else {
        Err(VmixApiError::Rejected(
            result
                .error
                .unwrap_or_else(|| "invariant check failed".to_owned()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parser_decodes_valid_and_rejects_malicious_inputs() {
        let pairs = parse_query_pairs("Function=SetFader&Input=Blank+1&Value=128");
        assert!(pairs.is_ok());
        if let Ok(parsed) = pairs {
            assert_eq!(find_param(&parsed, "function"), Some("SetFader"));
            assert_eq!(find_param(&parsed, "INPUT"), Some("Blank 1"));
            assert_eq!(find_param(&parsed, "Value"), Some("128"));
        }

        let too_big = "a=".to_owned() + &"x".repeat(MAX_QUERY_BYTES);
        assert!(matches!(
            parse_query_pairs(&too_big),
            Err(VmixApiError::InvalidQuery(_))
        ));

        let too_many = (0..=MAX_QUERY_PARAMS)
            .map(|i| format!("k{i}=v"))
            .collect::<Vec<_>>()
            .join("&");
        assert!(matches!(
            parse_query_pairs(&too_many),
            Err(VmixApiError::InvalidQuery(_))
        ));

        assert!(matches!(
            parse_query_pairs("a=%ZZ"),
            Err(VmixApiError::InvalidQuery(_))
        ));
        assert!(matches!(
            parse_query_pairs("a=%2"),
            Err(VmixApiError::InvalidQuery(_))
        ));
        assert!(matches!(
            parse_query_pairs("a=%FF"),
            Err(VmixApiError::InvalidQuery(_))
        ));
        assert!(matches!(
            parse_query_pairs("a=%00"),
            Err(VmixApiError::InvalidQuery(_))
        ));
        assert!(matches!(
            parse_query_pairs("=val"),
            Err(VmixApiError::InvalidQuery(_))
        ));
    }

    #[test]
    fn xml_renderer_escapes_special_characters() {
        let mut snap = SwitcherState::default_minimal();
        if let Some(first) = snap.inputs.first_mut() {
            first.name = "Cam <1> & \"A\" 'B'\u{0007}".to_owned();
        }
        let xml = render_state_xml(&snap);
        assert!(xml.contains("title=\"Cam &lt;1&gt; &amp; &quot;A&quot; &apos;B&apos;\""));
        assert!(!xml.contains('\u{0007}'));
        assert!(xml.contains("<fadeToBlack>False</fadeToBlack>"));
        assert!(xml.ends_with("</vmix>\r\n"));
    }

    #[test]
    fn forbidden_and_unsupported_commands_are_blocked() {
        let state = AppState::with_default_minimal(Vec::new());
        let blocked = [
            "ScriptStartDynamic",
            "ScriptStart",
            "ScriptStop",
            "ScriptStopAll",
            "ScriptStopDynamic",
            "AddInput",
            "OpenPreset",
            "SavePreset",
            "Snapshot",
            "SnapshotInput",
            "ListAdd",
            "ListExport",
            "ReplayExportLastEvent",
            "BrowserNavigate",
            "SendKeys",
            "KeyPress",
        ];
        for func in blocked {
            assert!(
                matches!(
                    dispatch_vmix_function(&state, func, "Value=evil"),
                    Err(VmixApiError::ForbiddenFunction(_))
                ),
                "expected forbidden: {func}"
            );
        }

        assert!(matches!(
            dispatch_vmix_function(&state, "FadeToBlack", ""),
            Err(VmixApiError::UnsupportedFunction(_))
        ));
    }

    #[test]
    fn valid_vmix_functions_update_switcher_state() {
        let state = AppState::with_default_minimal(Vec::new());

        assert!(dispatch_vmix_function(&state, "PreviewInput", "Input=3").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert_eq!(snap.preview_input_id, "inp-3");
        }

        assert!(dispatch_vmix_function(&state, "Cut", "").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert_eq!(snap.program_input_id, "inp-3");
        }

        assert!(dispatch_vmix_function(&state, "SetFader", "Value=128").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.active_transition.progress > 0.49);
            assert!(snap.active_transition.t_bar_locked);
        }

        assert!(dispatch_vmix_function(&state, "SetFader", "Value=255").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(!snap.active_transition.t_bar_locked);
        }

        assert!(dispatch_vmix_function(&state, "OverlayInput1In", "Input=1").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.overlays[0].active);
        }
        assert!(dispatch_vmix_function(&state, "OverlayInput1Out", "").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(!snap.overlays[0].active);
        }

        assert!(dispatch_vmix_function(&state, "AudioOff", "Input=1").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.inputs[0].audio.muted);
        }
        assert!(dispatch_vmix_function(&state, "AudioBusOn", "Input=1&Value=A").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.inputs[0].audio.routing_buses.contains(&AudioBusId::A));
        }
        assert!(dispatch_vmix_function(&state, "MasterAudioOff", "").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.audio_buses.m.muted);
        }
        assert!(dispatch_vmix_function(&state, "StartRecording", "").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(snap.outputs.recording);
        }
        assert!(dispatch_vmix_function(&state, "StopRecording", "").is_ok());
        if let Ok(snap) = state.state_snapshot() {
            assert!(!snap.outputs.recording);
        }
    }
}
