//! WebSocket event stream at `/v1/ws`.
//!
//! The upgrade is authenticated by the `require_auth` middleware, which accepts
//! `Sec-WebSocket-Protocol: bearer.<token>` for this route only. Frames are the
//! same JSON events as SSE, filtered by the read policy and the connection's
//! prefix/kind filter.

use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, header};
use axum::response::Response;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::server::auth::require_protocol;
use crate::server::events::{Event, EventFilter};
use crate::server::routes::event_visible;
use crate::server::state::AppState;

/// Subprotocol the server speaks, echoed on a successful upgrade.
pub const SUBPROTOCOL: &str = "aquifer.v1";

pub async fn handler(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> AppResult<Response> {
    require_protocol(&state, &auth, "websocket")?;
    if !state.config.websocket.enabled {
        return Err(AppError::Forbidden(
            "the websocket protocol is disabled by [websocket] enabled = false".into(),
        ));
    }
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    if !origin_allowed(&state.config.websocket.allowed_origins, origin) {
        return Err(AppError::Forbidden(format!(
            "origin '{}' is not allowed",
            origin.unwrap_or("")
        )));
    }
    let last_event_id = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let max_message_size = state.config.websocket_max_message_size();
    let ping_interval = state.config.websocket_ping_interval();
    Ok(ws
        .max_message_size(max_message_size)
        .protocols([SUBPROTOCOL])
        .on_upgrade(move |socket| run(state, auth, socket, ping_interval, last_event_id)))
}

fn origin_allowed(allowed: &[String], origin: Option<&str>) -> bool {
    if allowed.is_empty() {
        return true;
    }
    // Non-browser clients do not send Origin; only validate it when present.
    let Some(origin) = origin else {
        return true;
    };
    let origin = origin.trim_end_matches('/');
    allowed.iter().any(|candidate| {
        let candidate = candidate.trim_end_matches('/');
        candidate == "*" || candidate == origin
    })
}

async fn run(
    state: AppState,
    auth: AuthContext,
    mut socket: WebSocket,
    ping_interval: Duration,
    last_event_id: u64,
) {
    let mut filter = EventFilter::default();
    let mut receiver = state.events.subscribe();
    let period = if ping_interval.is_zero() {
        Duration::from_secs(30)
    } else {
        ping_interval
    };
    let mut ping = tokio::time::interval(period);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ping.tick().await; // The first tick is immediate.

    for event in state.events.replay_after(last_event_id) {
        if event_visible(&state, &auth, "websocket", &event)
            && filter.matches(&event)
            && send_event(&mut socket, &event).await.is_err()
        {
            return;
        }
    }

    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if let Some(reply) = apply_client_message(&mut filter, text.as_str())
                        && socket.send(Message::Text(reply.to_string().into())).await.is_err()
                    {
                        return;
                    }
                }
                Some(Ok(Message::Close(_))) | None => return,
                Some(Err(_)) => return,
                _ => {}
            },
            event = receiver.recv() => match event {
                Ok(event) => {
                    if event_visible(&state, &auth, "websocket", &event)
                        && filter.matches(&event)
                        && send_event(&mut socket, &event).await.is_err()
                    {
                        return;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            },
            _ = ping.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    return;
                }
            }
        }
    }
}

async fn send_event(socket: &mut WebSocket, event: &Event) -> Result<(), axum::Error> {
    let text = serde_json::to_string(event).unwrap_or_else(|_| "{}".into());
    socket.send(Message::Text(text.into())).await
}

/// Apply one client text message. Returns the JSON reply, if any.
fn apply_client_message(filter: &mut EventFilter, raw: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(raw).ok()?;
    match value.get("type").and_then(Value::as_str)? {
        "ping" => Some(json!({"type": "pong"})),
        "subscribe" => {
            let prefix = value
                .get("prefix")
                .and_then(Value::as_str)
                .map(str::to_string);
            let kinds = value.get("kinds").and_then(Value::as_array).map(|kinds| {
                kinds
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
            *filter = EventFilter::new(prefix, kinds);
            Some(json!({
                "type": "subscribed",
                "prefix": filter.prefix,
                "kinds": filter.kinds,
            }))
        }
        other => Some(json!({"type": "error", "error": format!("unknown message type '{other}'")})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, path: Option<&str>) -> Event {
        Event {
            id: 7,
            kind: kind.into(),
            namespace: "default".into(),
            path: path.map(str::to_string),
            source: Some("env".into()),
            at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn ping_replies_pong_without_changing_the_filter() {
        let mut filter = EventFilter::default();
        let reply = apply_client_message(&mut filter, r#"{"type":"ping"}"#).unwrap();
        assert_eq!(reply, json!({"type": "pong"}));
        assert!(filter.matches(&event("anything", Some("apps/x"))));
    }

    #[test]
    fn subscribe_replaces_the_connection_filter() {
        let mut filter = EventFilter::default();
        let reply = apply_client_message(
            &mut filter,
            r#"{"type":"subscribe","prefix":"apps","kinds":["item.changed"]}"#,
        )
        .unwrap();
        assert_eq!(
            reply,
            json!({"type": "subscribed", "prefix": "apps", "kinds": ["item.changed"]})
        );
        assert!(filter.matches(&event("item.changed", Some("apps/x"))));
        assert!(!filter.matches(&event("item.changed", Some("other/x"))));
        assert!(!filter.matches(&event("flag.changed", Some("apps/x"))));

        // A later subscribe with no prefix/kinds widens the filter again.
        apply_client_message(&mut filter, r#"{"type":"subscribe"}"#).unwrap();
        assert!(filter.matches(&event("flag.changed", Some("other/x"))));
    }

    #[test]
    fn invalid_and_unknown_messages_are_handled() {
        let mut filter = EventFilter::default();
        assert_eq!(apply_client_message(&mut filter, "not json"), None);
        assert_eq!(apply_client_message(&mut filter, r#"{"no":"type"}"#), None);
        let reply = apply_client_message(&mut filter, r#"{"type":"nope"}"#).unwrap();
        assert_eq!(reply["type"], "error");
    }

    #[test]
    fn origins_are_validated_only_when_configured() {
        assert!(origin_allowed(&[], Some("https://evil.example")));
        let allowed = vec!["https://app.example".to_string()];
        assert!(origin_allowed(&allowed, Some("https://app.example")));
        assert!(origin_allowed(&allowed, Some("https://app.example/")));
        assert!(!origin_allowed(&allowed, Some("https://evil.example")));
        // Non-browser clients omit Origin.
        assert!(origin_allowed(&allowed, None));
        let wildcard = vec!["*".to_string()];
        assert!(origin_allowed(&wildcard, Some("https://anything.example")));
    }
}
