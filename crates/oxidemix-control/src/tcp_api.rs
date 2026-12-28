//! Lightweight UTF-8 `\r\n` TCP API protocol framing matching vMix PDF p. 234–237.
//!
//! Protocol parsing and formatting are zero-dependency and always compiled so unit
//! tests run under `--no-default-features`. The async listener runner is gated behind
//! the `tcp_api` feature flag and uses `TcpStream::readable`/`writable` without
//! pulling `tokio/io-util` into the workspace dependency graph.

use std::collections::VecDeque;
use std::fmt;

use oxidemix_core::TallySnapshot;

/// Default TCP API bind address (fixed port 8099 per vMix PDF p. 235).
pub const DEFAULT_TCP_API_ADDR: &str = "127.0.0.1:8099";

/// Maximum tally entries returned per `TALLY` response (PDF p. 236).
pub const MAX_TALLY_ENTRIES: usize = 1000;

/// Maximum UTF-8 command line accepted from a TCP API client (64 KiB).
pub const MAX_TCP_LINE_BYTES: usize = 64 * 1024;

/// Maximum queued asynchronous event lines per connection before dropping oldest.
pub const MAX_ASYNC_EVENT_QUEUE: usize = 64;

/// Parsed commands from the vMix-compatible TCP API (PDF p. 235–237).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TcpCommand {
    Tally,
    Function {
        name: String,
        query: String,
    },
    Acts {
        activator: String,
        input: Option<u32>,
    },
    Xml,
    Subscribe {
        event: String,
    },
    Unsubscribe {
        event: String,
    },
    Quit,
}

/// Errors produced when validating raw TCP API command lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TcpProtocolError {
    EmptyCommand,
    LineTooLong,
    InvalidControlChars,
    UnknownCommand(String),
    MissingArgument(&'static str),
}

impl fmt::Display for TcpProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCommand => write!(f, "Empty command"),
            Self::LineTooLong => write!(f, "Command exceeds maximum line length"),
            Self::InvalidControlChars => write!(f, "Command contains invalid control characters"),
            Self::UnknownCommand(cmd) => write!(f, "Unknown command: {cmd}"),
            Self::MissingArgument(arg) => write!(f, "Missing required argument: {arg}"),
        }
    }
}

impl std::error::Error for TcpProtocolError {}

/// Parses a single UTF-8 TCP API command line (optional trailing `\r\n` stripped).
pub fn parse_tcp_command(raw_line: &str) -> Result<TcpCommand, TcpProtocolError> {
    if raw_line.len() > MAX_TCP_LINE_BYTES {
        return Err(TcpProtocolError::LineTooLong);
    }
    let trimmed = raw_line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return Err(TcpProtocolError::EmptyCommand);
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(TcpProtocolError::InvalidControlChars);
    }

    let (verb, rest) = match trimmed.split_once(' ') {
        Some((v, r)) => (v, r.trim()),
        None => (trimmed, ""),
    };

    match verb.to_ascii_uppercase().as_str() {
        "TALLY" => Ok(TcpCommand::Tally),
        "XML" => Ok(TcpCommand::Xml),
        "QUIT" => Ok(TcpCommand::Quit),
        "FUNCTION" => {
            if rest.is_empty() {
                return Err(TcpProtocolError::MissingArgument("Function"));
            }
            let (name, query) = match rest.split_once(' ') {
                Some((n, q)) => (n.to_owned(), q.trim().to_owned()),
                None => (rest.to_owned(), String::new()),
            };
            Ok(TcpCommand::Function { name, query })
        }
        "ACTS" => {
            if rest.is_empty() {
                return Err(TcpProtocolError::MissingArgument("ActivatorName"));
            }
            let (activator, input) = match rest.split_once(' ') {
                Some((a, num)) => (a.to_owned(), num.trim().parse::<u32>().ok()),
                None => (rest.to_owned(), None),
            };
            Ok(TcpCommand::Acts { activator, input })
        }
        "SUBSCRIBE" => {
            if rest.is_empty() {
                return Err(TcpProtocolError::MissingArgument("Command"));
            }
            Ok(TcpCommand::Subscribe {
                event: rest.to_ascii_uppercase(),
            })
        }
        "UNSUBSCRIBE" => {
            if rest.is_empty() {
                return Err(TcpProtocolError::MissingArgument("Command"));
            }
            Ok(TcpCommand::Unsubscribe {
                event: rest.to_ascii_uppercase(),
            })
        }
        other => Err(TcpProtocolError::UnknownCommand(other.to_owned())),
    }
}

/// Formats an `OK` response line terminated with `\r\n`.
#[must_use]
pub fn format_ok(command: &str, message: &str) -> String {
    if message.is_empty() {
        format!("{command} OK\r\n")
    } else {
        format!("{command} OK {message}\r\n")
    }
}

/// Formats an `ER` error response line terminated with `\r\n`.
#[must_use]
pub fn format_err(command: &str, message: &str) -> String {
    format!("{command} ER {message}\r\n")
}

/// Formats a binary-length response header followed by UTF-8 payload (PDF p. 235).
#[must_use]
pub fn format_binary_response(command: &str, payload: &str) -> String {
    format!("{command} {}\r\n{payload}", payload.len())
}

/// Formats a `TALLY OK 0120...\r\n` response capped at [`MAX_TALLY_ENTRIES`] (1000).
///
/// Encoding matches PDF p. 236: `0` = off, `1` = program, `2` = preview.
#[must_use]
pub fn format_tally_response(codes: &[u8]) -> String {
    let len = codes.len().min(MAX_TALLY_ENTRIES);
    let mut digits = String::with_capacity(len);
    for &code in &codes[..len] {
        let ch = match code {
            1 => '1',
            2 => '2',
            _ => '0',
        };
        digits.push(ch);
    }
    format_ok("TALLY", &digits)
}

/// Converts a [`TallySnapshot`] plus ordered input IDs into a `TALLY OK ...` line.
#[must_use]
pub fn format_tally_from_snapshot(
    snapshot: &TallySnapshot,
    ordered_input_ids: &[String],
) -> String {
    let mut codes = Vec::with_capacity(ordered_input_ids.len().min(MAX_TALLY_ENTRIES));
    for id in ordered_input_ids.iter().take(MAX_TALLY_ENTRIES) {
        let code = if snapshot.program.as_deref() == Some(id.as_str()) {
            1
        } else if snapshot.preview.as_deref() == Some(id.as_str()) {
            2
        } else {
            0
        };
        codes.push(code);
    }
    format_tally_response(&codes)
}

/// Edge case #17 (PDF p. 235): asynchronous event queue allowing event frames to
/// interleave ahead of or alongside pending command responses cleanly.
#[derive(Debug, Default)]
pub struct AsyncTcpEventQueue {
    events: VecDeque<String>,
    pending_response: Option<String>,
}

impl AsyncTcpEventQueue {
    /// Queues an asynchronous event line (evicts oldest when at capacity).
    pub fn push_event(&mut self, frame: String) {
        if self.events.len() >= MAX_ASYNC_EVENT_QUEUE {
            let _ = self.events.pop_front();
        }
        self.events.push_back(frame);
    }

    /// Stores the reply for the latest processed command.
    pub fn set_command_response(&mut self, frame: String) {
        self.pending_response = Some(frame);
    }

    /// Pops the next frame to transmit (events flush asynchronously ahead of replies).
    pub fn next_frame(&mut self) -> Option<String> {
        if let Some(evt) = self.events.pop_front() {
            return Some(evt);
        }
        self.pending_response.take()
    }
}

/// Runs the feature-gated TCP API listener on port 8099 without `tokio/io-util`.
#[cfg(feature = "tcp_api")]
pub async fn serve_tcp_api(
    listener: tokio::net::TcpListener,
    state: crate::AppState,
) -> std::io::Result<()> {
    loop {
        let (stream, peer) = listener.accept().await?;
        if !crate::is_lan_or_loopback_ip(peer.ip()) {
            drop(stream);
            continue;
        }
        let conn_state = state.clone();
        tokio::spawn(async move {
            let _ = handle_tcp_connection(stream, conn_state).await;
        });
    }
}

#[cfg(feature = "tcp_api")]
async fn write_all_async(stream: &tokio::net::TcpStream, data: &[u8]) -> std::io::Result<()> {
    let mut written = 0usize;
    while written < data.len() {
        stream.writable().await?;
        match stream.try_write(&data[written..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "peer closed connection",
                ));
            }
            Ok(n) => written += n,
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(feature = "tcp_api")]
async fn handle_tcp_connection(
    stream: tokio::net::TcpStream,
    state: crate::AppState,
) -> std::io::Result<()> {
    let mut read_buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let mut tally_subscribed = false;
    let mut rx = state.subscribe();
    let mut queue = AsyncTcpEventQueue::default();

    loop {
        while let Some(frame) = queue.next_frame() {
            write_all_async(&stream, frame.as_bytes()).await?;
        }

        tokio::select! {
            ready = stream.readable() => {
                ready?;
                match stream.try_read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        read_buf.extend_from_slice(&chunk[..n]);
                        if read_buf.len() > MAX_TCP_LINE_BYTES {
                            let err = format_err("LINE", "Command exceeds maximum line length");
                            write_all_async(&stream, err.as_bytes()).await?;
                            read_buf.clear();
                            continue;
                        }
                        while let Some(pos) = read_buf.iter().position(|&b| b == b'\n') {
                            let line_bytes: Vec<u8> = read_buf.drain(..=pos).collect();
                            let Ok(line) = std::str::from_utf8(&line_bytes) else {
                                queue.set_command_response(format_err("CMD", "Invalid UTF-8"));
                                continue;
                            };
                            match parse_tcp_command(line) {
                                Ok(TcpCommand::Quit) => return Ok(()),
                                Ok(TcpCommand::Tally) => {
                                    let reply = build_tally_reply(&state);
                                    queue.set_command_response(reply);
                                }
                                Ok(TcpCommand::Subscribe { event }) if event == "TALLY" => {
                                    tally_subscribed = true;
                                    queue.set_command_response(format_ok("SUBSCRIBE", "TALLY"));
                                    queue.push_event(build_tally_reply(&state));
                                }
                                Ok(TcpCommand::Unsubscribe { event }) if event == "TALLY" => {
                                    tally_subscribed = false;
                                    queue.set_command_response(format_ok("UNSUBSCRIBE", "TALLY"));
                                }
                                Ok(TcpCommand::Subscribe { event }) => {
                                    let msg = format!("Unsupported event {event}");
                                    queue.set_command_response(format_err("SUBSCRIBE", &msg));
                                }
                                Ok(TcpCommand::Unsubscribe { event }) => {
                                    let msg = format!("Unsupported event {event}");
                                    queue.set_command_response(format_err("UNSUBSCRIBE", &msg));
                                }
                                Ok(TcpCommand::Xml) => {
                                    let xml = build_minimal_xml_reply(&state);
                                    queue.set_command_response(format_binary_response("XML", &xml));
                                }
                                Ok(TcpCommand::Acts { .. }) => {
                                    queue.set_command_response(format_err("ACTS", "No Input"));
                                }
                                Ok(TcpCommand::Function { name, .. }) => {
                                    let msg = format!("Unsupported function {name}");
                                    queue.set_command_response(format_err("FUNCTION", &msg));
                                }
                                Err(e) => {
                                    queue.set_command_response(format_err("CMD", &e.to_string()));
                                }
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                    Err(e) => return Err(e),
                }
            }
            broadcast_msg = rx.recv() => {
                if tally_subscribed {
                    if let Ok(oxidemix_core::EventMessage::TallyChanged { .. }) = broadcast_msg {
                        queue.push_event(build_tally_reply(&state));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(feature = "tcp_api")]
fn build_tally_reply(state: &crate::AppState) -> String {
    let (Ok(tally), Ok(snap)) = (state.tally_snapshot(), state.state_snapshot()) else {
        return format_err("TALLY", "State unavailable");
    };
    let ids: Vec<String> = snap.inputs.iter().map(|i| i.id.clone()).collect();
    format_tally_from_snapshot(&tally, &ids)
}

#[cfg(feature = "tcp_api")]
fn build_minimal_xml_reply(state: &crate::AppState) -> String {
    let Ok(snap) = state.state_snapshot() else {
        return "<vmix><version>0.0.0</version></vmix>\r\n".to_owned();
    };
    let preview = snap
        .inputs
        .iter()
        .find(|i| i.id == snap.preview_input_id)
        .map_or(0, |i| i.index);
    let active = snap
        .inputs
        .iter()
        .find(|i| i.id == snap.program_input_id)
        .map_or(0, |i| i.index);
    format!(
        "<vmix><version>{}</version><preview>{preview}</preview>\
         <active>{active}</active></vmix>\r\n",
        snap.schema_version
    )
}
