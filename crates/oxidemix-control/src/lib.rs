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
    // This path is unreachable for `SwitcherState::default_minimal()`, which is verified in core tests.
    // Using `panic!` avoids clippy::unwrap_used/expect_used while never silencing a broken invariant.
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

    Router::new()
        .route("/health", get(handle_health))
        .route("/api/v1/state", get(handle_get_state))
        .route("/api/v1/tally", get(handle_get_tally))
        .route("/api/v1/command", command_route)
        .route("/api/v1/ws", get(handle_ws_upgrade))
        .with_state(state)
}

/// Parses a bind address string into a [`SocketAddr`].
pub fn parse_bind_addr(addr: &str) -> Result<SocketAddr, std::net::AddrParseError> {
    addr.parse()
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
                        match serde_json::from_str::<CommandEnvelope>(&text) {
                            Ok(envelope) => {
                                let req_id = envelope.request_id.clone();
                                match state.dispatch_command(envelope) {
                                    Ok(result) => {
                                        if let Ok(reply) = serde_json::to_string(&result) {
                                            if socket.send(Message::Text(reply.into())).await.is_err() {
                                                break;
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let warn = EventMessage::Warning {
                                            code: "STATE_UNAVAILABLE".to_owned(),
                                            message: format!("failed to dispatch request '{req_id}'"),
                                        };
                                        if !send_event(&mut socket, &warn).await {
                                            break;
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                let warn = EventMessage::Warning {
                                    code: "INVALID_COMMAND_JSON".to_owned(),
                                    message: "message did not match CommandEnvelope contract v1.0.0".to_owned(),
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
                            if !send_event(&mut socket, &EventMessage::TallyChanged { tally }).await {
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
}
