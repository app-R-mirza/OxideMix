//! Lightweight REST and WebSocket control server for OxideMix.
//!
//! All mutations are strictly validated against contract v1.0.0 through
//! [`oxidemix_core::SwitcherStateMachine`] before committing or broadcasting.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{DefaultBodyLimit, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use oxidemix_core::{
    CommandEnvelope, CommandResult, EventMessage, SwitcherState, SwitcherStateMachine,
    TallySnapshot, SCHEMA_VERSION,
};
use serde::Serialize;
use tokio::sync::broadcast;

#[cfg(feature = "vmix_xml_api")]
use axum::http::Uri;

pub mod tcp_api;
pub mod vmix_api;

/// Default bind address restricted to localhost for safe operation out of the box.
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:8088";

/// Maximum accepted JSON command request body (256 KiB).
pub const MAX_COMMAND_BODY_BYTES: usize = 256 * 1024;

/// Bounded capacity for real-time event broadcasting to WebSocket subscribers.
pub const EVENT_CHANNEL_CAPACITY: usize = 64;

/// Shared server state holding the deterministic state machine and broadcast hub.
#[derive(Debug, Clone)]
pub struct AppState {
    machine: Arc<Mutex<SwitcherStateMachine>>,
    events: broadcast::Sender<EventMessage>,
    allowed_origins: Arc<Vec<String>>,
}

impl AppState {
    /// Creates a new [`AppState`] wrapping a validated [`SwitcherStateMachine`].
    #[must_use]
    pub fn new(machine: SwitcherStateMachine, allowed_origins: Vec<String>) -> Self {
        let (events, _rx) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Self {
            machine: Arc::new(Mutex::new(machine)),
            events,
            allowed_origins: Arc::new(allowed_origins),
        }
    }

    /// Creates an [`AppState`] initialized with the minimal native state.
    #[must_use]
    pub fn with_default_minimal(allowed_origins: Vec<String>) -> Self {
        let machine = match SwitcherStateMachine::new(SwitcherState::default_minimal()) {
            Ok(m) => m,
            Err(_) => unreachable_default_guard(),
        };
        Self::new(machine, allowed_origins)
    }

    /// Dispatches a validated command atomically and broadcasts resulting events.
    pub fn dispatch_command(
        &self,
        envelope: CommandEnvelope,
    ) -> Result<CommandResult, ControlError> {
        let result = {
            let mut guard = self
                .machine
                .lock()
                .map_err(|_| ControlError::StateUnavailable)?;
            guard.dispatch(envelope)
        };

        for event in &result.events {
            // Broadcast send returns Err only when there are zero active subscribers.
            let _ = self.events.send(event.clone());
        }
        Ok(result)
    }

    /// Returns a cloned snapshot of the current switcher state.
    pub fn state_snapshot(&self) -> Result<SwitcherState, ControlError> {
        let guard = self
            .machine
            .lock()
            .map_err(|_| ControlError::StateUnavailable)?;
        Ok(guard.state().clone())
    }

    /// Returns the current tally snapshot.
    pub fn tally_snapshot(&self) -> Result<TallySnapshot, ControlError> {
        let guard = self
            .machine
            .lock()
            .map_err(|_| ControlError::StateUnavailable)?;
        Ok(guard.tally_snapshot())
    }

    /// Subscribes to the bounded real-time event stream.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<EventMessage> {
        self.events.subscribe()
    }

    /// Checks whether the request `Origin` header is allowed (absent Origin is permitted
    /// for native/local CLI clients; present browser origins must be loopback or allow-listed).
    #[must_use]
    pub fn is_origin_allowed(&self, headers: &HeaderMap) -> bool {
        let Some(raw) = headers.get(header::ORIGIN) else {
            return true;
        };
        let Ok(origin) = raw.to_str() else {
            return false;
        };
        is_origin_permitted(origin, &self.allowed_origins)
    }
}

fn unreachable_default_guard() -> SwitcherStateMachine {
    // Unreachable for `SwitcherState::default_minimal()`, which is verified in core tests.
    // Using `panic!` avoids clippy::unwrap_used/expect_used while never silencing broken state.
    panic!("SwitcherState::default_minimal() violated core invariants");
}

/// Internal server error variants mapped cleanly to HTTP responses without leaking internals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    StateUnavailable,
    OriginForbidden,
}

impl IntoResponse for ControlError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::StateUnavailable => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "STATE_UNAVAILABLE",
                "switcher state is temporarily unavailable",
            ),
            Self::OriginForbidden => (
                StatusCode::FORBIDDEN,
                "ORIGIN_FORBIDDEN",
                "cross-origin request rejected",
            ),
        };
        (
            status,
            Json(ErrorResponse {
                ok: false,
                code,
                message,
            }),
        )
            .into_response()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorResponse {
    ok: bool,
    code: &'static str,
    message: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
    schema_version: &'static str,
}

/// Parses `OXIDEMIX_BIND` or returns [`DEFAULT_BIND_ADDR`].
#[must_use]
pub fn resolve_bind_addr() -> String {
    std::env::var("OXIDEMIX_BIND")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BIND_ADDR.to_owned())
}

/// Parses comma-separated origins from `OXIDEMIX_ALLOWED_ORIGINS`.
#[must_use]
pub fn resolve_allowed_origins() -> Vec<String> {
    std::env::var("OXIDEMIX_ALLOWED_ORIGINS")
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Validates a concrete `Origin` header value against loopback origins and explicit allow-list.
#[must_use]
pub fn is_origin_permitted(origin: &str, allow_list: &[String]) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return false;
    }
    if allow_list.iter().any(|allowed| allowed == trimmed) {
        return true;
    }
    is_loopback_origin(trimmed)
}

fn is_loopback_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    if host_port.is_empty() {
        return false;
    }
    if let Some(after_ipv6) = host_port.strip_prefix("[::1]") {
        return after_ipv6.is_empty() || is_valid_port_suffix(after_ipv6);
    }
    let (host, port_suffix) = match host_port.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (host_port, None),
    };
    let valid_host = host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1";
    let valid_port = port_suffix.is_none_or(|p| p.parse::<u16>().is_ok());
    valid_host && valid_port
}

fn is_valid_port_suffix(suffix: &str) -> bool {
    suffix
        .strip_prefix(':')
        .is_some_and(|p| p.parse::<u16>().is_ok())
}

/// Builds the lightweight Axum router for OxideMix control endpoints.
pub fn build_router(state: AppState) -> Router {
    let command_route = post(handle_command).layer(DefaultBodyLimit::max(MAX_COMMAND_BODY_BYTES));

    let router = Router::new()
        .route("/health", get(handle_health))
        .route("/api/v1/state", get(handle_get_state))
        .route("/api/v1/tally", get(handle_get_tally))
        .route("/api/v1/command", command_route)
        .route("/api/v1/ws", get(handle_ws_upgrade));

    #[cfg(feature = "vmix_xml_api")]
    let router = router
        .route("/", get(handle_vmix_api))
        .route("/api", get(handle_vmix_api))
        .route("/api/", get(handle_vmix_api));

    router.with_state(state)
}

/// Parses a bind address string into a [`SocketAddr`].
pub fn parse_bind_addr(addr: &str) -> Result<SocketAddr, std::net::AddrParseError> {
    addr.parse()
}

/// Enforces the 256 KiB payload ceiling for incoming WebSocket text frames.
#[must_use]
pub fn is_ws_payload_within_limit(bytes_len: usize) -> bool {
    bytes_len <= MAX_COMMAND_BODY_BYTES
}

/// Returns `true` for loopback, RFC 1918 private, link-local, or ULA IP addresses.
///
/// Mirrors the default "Restrict access to LAN only" policy from vMix PDF p. 165.
#[must_use]
pub fn is_lan_or_loopback_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => {
            if v6.is_loopback() {
                return true;
            }
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return mapped.is_loopback() || mapped.is_private() || mapped.is_link_local();
            }
            let seg0 = v6.segments()[0];
            // Unique local (fc00::/7) or unicast link-local (fe80::/10); stable on Rust 1.83+.
            (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
        }
    }
}

async fn handle_health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        schema_version: SCHEMA_VERSION,
    })
}

async fn handle_get_state(State(state): State<AppState>) -> Response {
    match state.state_snapshot() {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(err) => err.into_response(),
    }
}

async fn handle_get_tally(State(state): State<AppState>) -> Response {
    match state.tally_snapshot() {
        Ok(tally) => (StatusCode::OK, Json(tally)).into_response(),
        Err(err) => err.into_response(),
    }
}

#[cfg(feature = "vmix_xml_api")]
fn vmix_response(status: StatusCode, content_type: &'static str, body: String) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, content_type),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}

#[cfg(feature = "vmix_xml_api")]
async fn handle_vmix_api(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    if !state.is_origin_allowed(&headers) {
        return ControlError::OriginForbidden.into_response();
    }

    let raw_query = uri.query().unwrap_or("");
    let pairs = match vmix_api::parse_query_pairs(raw_query) {
        Ok(parsed) => parsed,
        Err(err) => {
            return vmix_response(
                StatusCode::BAD_REQUEST,
                "text/plain; charset=utf-8",
                err.to_string(),
            );
        }
    };

    let func_opt = vmix_api::find_param(&pairs, "function").filter(|s| !s.is_empty());
    let Some(func_name) = func_opt else {
        return match state.state_snapshot() {
            Ok(snap) => vmix_response(
                StatusCode::OK,
                "application/xml; charset=utf-8",
                vmix_api::render_state_xml(&snap),
            ),
            Err(err) => err.into_response(),
        };
    };

    match vmix_api::dispatch_vmix_function(&state, func_name, raw_query) {
        Ok(msg) => vmix_response(StatusCode::OK, "text/plain; charset=utf-8", msg),
        Err(err) => {
            let status = match err {
                vmix_api::VmixApiError::InvalidQuery(_)
                | vmix_api::VmixApiError::InvalidParam(_) => StatusCode::BAD_REQUEST,
                vmix_api::VmixApiError::ForbiddenFunction(_) => StatusCode::FORBIDDEN,
                vmix_api::VmixApiError::InputNotFound(_) => StatusCode::NOT_FOUND,
                vmix_api::VmixApiError::Rejected(_) => StatusCode::UNPROCESSABLE_ENTITY,
                vmix_api::VmixApiError::UnsupportedFunction(_) => StatusCode::NOT_IMPLEMENTED,
                vmix_api::VmixApiError::StateUnavailable => StatusCode::INTERNAL_SERVER_ERROR,
            };
            vmix_response(status, "text/plain; charset=utf-8", err.to_string())
        }
    }
}

async fn handle_command(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(envelope): Json<CommandEnvelope>,
) -> Response {
    if !state.is_origin_allowed(&headers) {
        return ControlError::OriginForbidden.into_response();
    }

    match state.dispatch_command(envelope) {
        Ok(result) => {
            let status = if result.ok {
                StatusCode::OK
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            (status, Json(result)).into_response()
        }
        Err(err) => err.into_response(),
    }
}

async fn handle_ws_upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if !state.is_origin_allowed(&headers) {
        return ControlError::OriginForbidden.into_response();
    }
    ws.max_message_size(MAX_COMMAND_BODY_BYTES)
        .on_upgrade(move |socket| handle_ws_connection(socket, state))
}

async fn send_event(socket: &mut WebSocket, event: &EventMessage) -> bool {
    let Ok(payload) = serde_json::to_string(event) else {
        return true;
    };
    socket.send(Message::Text(payload.into())).await.is_ok()
}

async fn handle_ws_connection(mut socket: WebSocket, state: AppState) {
    let mut rx = state.subscribe();

    if let Ok(snapshot) = state.state_snapshot() {
        let msg = EventMessage::StateSnapshot {
            state: Box::new(snapshot),
        };
        if !send_event(&mut socket, &msg).await {
            return;
        }
    }
    if let Ok(tally) = state.tally_snapshot() {
        if !send_event(&mut socket, &EventMessage::TallyChanged { tally }).await {
            return;
        }
    }

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(message)) = incoming else {
                    break;
                };
                match message {
                    Message::Text(text) => {
                        if !is_ws_payload_within_limit(text.len()) {
                            let warn = EventMessage::Warning {
                                code: "PAYLOAD_TOO_LARGE".to_owned(),
                                message: "message exceeded 256 KiB limit".to_owned(),
                            };
                            if !send_event(&mut socket, &warn).await {
                                break;
                            }
                            continue;
                        }
                        match serde_json::from_str::<CommandEnvelope>(&text) {
                            Ok(envelope) => {
                                let req_id = envelope.request_id.clone();
                                match state.dispatch_command(envelope) {
                                    Ok(result) => {
                                        if let Ok(reply) = serde_json::to_string(&result) {
                                            let frame = Message::Text(reply.into());
                                            if socket.send(frame).await.is_err() {
                                                break;
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let msg = format!("failed to dispatch request '{req_id}'");
                                        let warn = EventMessage::Warning {
                                            code: "STATE_UNAVAILABLE".to_owned(),
                                            message: msg,
                                        };
                                        if !send_event(&mut socket, &warn).await {
                                            break;
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                let msg =
                                    "message did not match CommandEnvelope contract v1.0.0"
                                        .to_owned();
                                let warn = EventMessage::Warning {
                                    code: "INVALID_COMMAND_JSON".to_owned(),
                                    message: msg,
                                };
                                if !send_event(&mut socket, &warn).await {
                                    break;
                                }
                            }
                        }
                    }
                    Message::Close(_) => break,
                    Message::Binary(_) | Message::Ping(_) | Message::Pong(_) => {}
                }
            }
            broadcast_msg = rx.recv() => {
                match broadcast_msg {
                    Ok(event) => {
                        if !send_event(&mut socket, &event).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        let warn = EventMessage::Warning {
                            code: "EVENT_STREAM_LAGGED".to_owned(),
                            message: format!("skipped {skipped} events; resynchronizing tally"),
                        };
                        if !send_event(&mut socket, &warn).await {
                            break;
                        }
                        if let Ok(tally) = state.tally_snapshot() {
                            let ev = EventMessage::TallyChanged { tally };
                            if !send_event(&mut socket, &ev).await {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxidemix_core::CommandType;
    use serde_json::json;

    #[test]
    fn origin_policy_allows_loopback_and_rejects_foreign() {
        let allow_list = vec!["https://studio.local:8443".to_owned()];
        assert!(is_origin_permitted("http://127.0.0.1:3000", &allow_list));
        assert!(is_origin_permitted("http://localhost:8088", &allow_list));
        assert!(is_origin_permitted("http://[::1]:5173", &allow_list));
        assert!(is_origin_permitted(
            "https://studio.local:8443",
            &allow_list
        ));
        assert!(!is_origin_permitted(
            "https://untrusted.example",
            &allow_list
        ));
        assert!(!is_origin_permitted(
            "http://127.0.0.1.evil.test",
            &allow_list
        ));
        assert!(!is_origin_permitted("javascript:alert(1)", &allow_list));
        assert!(!is_origin_permitted("", &allow_list));
    }

    #[test]
    fn dispatch_command_broadcasts_tally_event() {
        let state = AppState::with_default_minimal(Vec::new());
        let mut rx = state.subscribe();

        let payload = serde_json::from_value(json!({ "type": "cut" }));
        assert!(payload.is_ok());
        let Ok(payload_map) = payload else {
            return;
        };

        let envelope = CommandEnvelope {
            schema_version: SCHEMA_VERSION.to_owned(),
            request_id: "ctl-test-01".to_owned(),
            timestamp: "2026-12-28T00:00:00Z".to_owned(),
            command_type: CommandType::TransitionExecute,
            payload: payload_map,
        };

        let result = state.dispatch_command(envelope);
        assert!(result.is_ok());
        if let Ok(res) = result {
            assert!(res.ok);
        }

        let mut saw_tally = false;
        while let Ok(evt) = rx.try_recv() {
            if matches!(evt, EventMessage::TallyChanged { .. }) {
                saw_tally = true;
            }
        }
        assert!(saw_tally);
    }

    #[test]
    fn default_bind_is_loopback() {
        assert!(DEFAULT_BIND_ADDR.starts_with("127.0.0.1:"));
    }

    #[test]
    fn dispatch_command_broadcasts_overlay_and_audio_events() {
        let state = AppState::with_default_minimal(Vec::new());
        let mut rx = state.subscribe();

        let Ok(snap) = state.state_snapshot() else {
            panic!("state snapshot should succeed");
        };
        let Some(first_input) = snap.inputs.first() else {
            panic!("default minimal state must contain at least one input");
        };

        let ov_payload = serde_json::from_value(json!({
            "channel": 1,
            "inputId": first_input.id,
        }));
        let Ok(ov_map) = ov_payload else {
            panic!("overlay payload must deserialize");
        };
        let ov_res = state.dispatch_command(CommandEnvelope {
            schema_version: SCHEMA_VERSION.to_owned(),
            request_id: "ctl-ov-01".to_owned(),
            timestamp: "2026-12-28T00:00:00Z".to_owned(),
            command_type: CommandType::OverlayToggle,
            payload: ov_map,
        });
        assert!(ov_res.is_ok_and(|r| r.ok));

        let aud_payload = serde_json::from_value(json!({
            "busId": "M",
            "muted": true,
        }));
        let Ok(aud_map) = aud_payload else {
            panic!("audio payload must deserialize");
        };
        let aud_res = state.dispatch_command(CommandEnvelope {
            schema_version: SCHEMA_VERSION.to_owned(),
            request_id: "ctl-aud-01".to_owned(),
            timestamp: "2026-12-28T00:00:00Z".to_owned(),
            command_type: CommandType::AudioUpdateBus,
            payload: aud_map,
        });
        assert!(aud_res.is_ok_and(|r| r.ok));

        let mut saw_overlay = false;
        let mut saw_audio = false;
        while let Ok(evt) = rx.try_recv() {
            match evt {
                EventMessage::OverlayChanged { channel: 1, .. } => saw_overlay = true,
                EventMessage::AudioChanged { scope, target_id }
                    if scope == "bus" && target_id == "M" =>
                {
                    saw_audio = true;
                }
                _ => {}
            }
        }
        assert!(saw_overlay);
        assert!(saw_audio);
    }

    #[test]
    fn ws_payload_cap_and_lan_ip_policy() {
        use std::net::IpAddr;

        assert!(is_ws_payload_within_limit(MAX_COMMAND_BODY_BYTES));
        assert!(!is_ws_payload_within_limit(MAX_COMMAND_BODY_BYTES + 1));

        let allowed = [
            "127.0.0.1",
            "192.168.1.10",
            "10.0.0.5",
            "169.254.1.2",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:192.168.0.5",
        ];
        for raw in allowed {
            let Ok(ip) = raw.parse::<IpAddr>() else {
                panic!("test IP must parse: {raw}");
            };
            assert!(is_lan_or_loopback_ip(ip), "expected LAN allowed: {raw}");
        }

        let rejected = ["8.8.8.8", "2001:db8::1"];
        for raw in rejected {
            let Ok(ip) = raw.parse::<IpAddr>() else {
                panic!("test IP must parse: {raw}");
            };
            assert!(!is_lan_or_loopback_ip(ip), "expected WAN rejected: {raw}");
        }
    }

    #[test]
    fn tcp_api_framing_cap_and_async_interleaving() {
        use tcp_api::{
            format_binary_response, format_tally_response, parse_tcp_command, AsyncTcpEventQueue,
            TcpCommand, TcpProtocolError, MAX_TALLY_ENTRIES, MAX_TCP_LINE_BYTES,
        };

        assert_eq!(parse_tcp_command("TALLY\r\n"), Ok(TcpCommand::Tally));
        assert_eq!(
            parse_tcp_command("FUNCTION Fade Input=1&Duration=500\r\n"),
            Ok(TcpCommand::Function {
                name: "Fade".to_owned(),
                query: "Input=1&Duration=500".to_owned(),
            })
        );
        assert_eq!(
            parse_tcp_command("ACTS Input 2\r\n"),
            Ok(TcpCommand::Acts {
                activator: "Input".to_owned(),
                input: Some(2),
            })
        );
        assert_eq!(parse_tcp_command("XML\r\n"), Ok(TcpCommand::Xml));
        assert_eq!(
            parse_tcp_command("SUBSCRIBE tally\r\n"),
            Ok(TcpCommand::Subscribe {
                event: "TALLY".to_owned(),
            })
        );
        assert_eq!(
            parse_tcp_command("UNSUBSCRIBE tally\r\n"),
            Ok(TcpCommand::Unsubscribe {
                event: "TALLY".to_owned(),
            })
        );
        assert_eq!(parse_tcp_command("QUIT\r\n"), Ok(TcpCommand::Quit));
        assert_eq!(
            parse_tcp_command("TALLY\u{0007}\r\n"),
            Err(TcpProtocolError::InvalidControlChars)
        );
        let too_long = "X".repeat(MAX_TCP_LINE_BYTES + 1);
        assert_eq!(
            parse_tcp_command(&too_long),
            Err(TcpProtocolError::LineTooLong)
        );

        let codes = vec![1u8; MAX_TALLY_ENTRIES + 50];
        let tally_line = format_tally_response(&codes);
        assert_eq!(tally_line.len(), "TALLY OK ".len() + MAX_TALLY_ENTRIES + 2);
        assert!(tally_line.ends_with("\r\n"));

        let bin = format_binary_response("XML", "<vmix/>");
        assert_eq!(bin, "XML 7\r\n<vmix/>");

        let mut queue = AsyncTcpEventQueue::default();
        queue.set_command_response("FUNCTION OK Completed\r\n".to_owned());
        queue.push_event("TALLY OK 120\r\n".to_owned());
        assert_eq!(queue.next_frame().as_deref(), Some("TALLY OK 120\r\n"));
        assert_eq!(
            queue.next_frame().as_deref(),
            Some("FUNCTION OK Completed\r\n")
        );
        assert_eq!(queue.next_frame(), None);
    }
}
