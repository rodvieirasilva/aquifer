//! SSE event stream, filtered by the subscriber's read policy.

use std::convert::Infallible;
use std::time::Duration;

use axum::Extension;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use serde::Deserialize;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

use crate::auth::AuthContext;
use crate::error::AppResult;
use crate::server::auth::require_protocol;
use crate::server::events::{Event as HubEvent, EventFilter};
use crate::server::routes::event_visible;
use crate::server::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct EventsQuery {
    pub prefix: Option<String>,
    /// Comma-separated event kinds, e.g. `item.changed,flag.changed`.
    pub kinds: Option<String>,
}

pub async fn stream(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> AppResult<Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>>> {
    require_protocol(&state, &auth, "sse")?;
    let filter = EventFilter::from_csv(query.prefix, query.kinds);
    let last = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);

    let replay: Vec<HubEvent> = state
        .events
        .replay_after(last)
        .into_iter()
        .filter(|event| event_visible(&state, &auth, "sse", event) && filter.matches(event))
        .collect();
    let receiver = state.events.subscribe();
    let state_for_live = state.clone();
    let auth_for_live = auth.clone();
    let filter_for_live = filter.clone();
    let live = BroadcastStream::new(receiver).filter_map(move |item| {
        let event = item.ok()?;
        (event_visible(&state_for_live, &auth_for_live, "sse", &event)
            && filter_for_live.matches(&event))
        .then_some(event)
    });

    let stream = tokio_stream::iter(replay)
        .chain(live)
        .map(|event| Ok(to_sse(event)));

    Ok(
        Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(
            state.config.events.heartbeat_seconds.max(5),
        ))),
    )
}

fn to_sse(event: HubEvent) -> SseEvent {
    let data = serde_json::to_string(&event).unwrap_or_else(|_| "{}".into());
    SseEvent::default()
        .id(event.id.to_string())
        .event(event.kind)
        .data(data)
}
