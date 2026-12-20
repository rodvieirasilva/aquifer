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
use crate::policy::{AccessRequest, Context, ResourceRef, authorize};
use crate::server::auth::principal_from_auth;
use crate::server::events::Event as HubEvent;
use crate::server::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct EventsQuery {
    pub prefix: Option<String>,
    /// Comma-separated event kinds, e.g. `item.changed,flag.changed`.
    pub kinds: Option<String>,
}

#[derive(Clone, Default)]
struct EventFilter {
    prefix: Option<String>,
    kinds: Option<Vec<String>>,
}

impl EventFilter {
    fn matches(&self, event: &HubEvent) -> bool {
        if let Some(prefix) = &self.prefix
            && let Some(path) = &event.path
            && !path.starts_with(prefix)
        {
            return false;
        }
        if let Some(kinds) = &self.kinds
            && !kinds.iter().any(|kind| kind == &event.kind)
        {
            return false;
        }
        true
    }
}

pub async fn stream(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let filter = EventFilter {
        prefix: query.prefix,
        kinds: query
            .kinds
            .map(|raw| raw.split(',').map(|kind| kind.trim().to_string()).collect()),
    };
    let last = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);

    let replay: Vec<HubEvent> = state
        .events
        .replay_after(last)
        .into_iter()
        .filter(|event| visible(&state, &auth, event) && filter.matches(event))
        .collect();
    let receiver = state.events.subscribe();
    let state_for_live = state.clone();
    let auth_for_live = auth.clone();
    let filter_for_live = filter.clone();
    let live = BroadcastStream::new(receiver).filter_map(move |item| {
        let event = item.ok()?;
        (visible(&state_for_live, &auth_for_live, &event) && filter_for_live.matches(&event))
            .then_some(event)
    });

    let stream = tokio_stream::iter(replay)
        .chain(live)
        .map(|event| Ok(to_sse(event)));

    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(
        state.config.events.heartbeat_seconds.max(5),
    )))
}

fn to_sse(event: HubEvent) -> SseEvent {
    let data = serde_json::to_string(&event).unwrap_or_else(|_| "{}".into());
    SseEvent::default()
        .id(event.id.to_string())
        .event(event.kind)
        .data(data)
}

fn visible(state: &AppState, auth: &AuthContext, event: &HubEvent) -> bool {
    if auth.is_admin() {
        return true;
    }
    let Some(path) = &event.path else {
        // Metadata-only events carry no secret path.
        return true;
    };
    authorize(
        &state.store,
        &AccessRequest {
            principal: principal_from_auth(auth),
            action: "read".into(),
            resource: ResourceRef {
                path: path.clone(),
                namespace: event.namespace.clone(),
                source: event.source.clone(),
                sensitive: true,
            },
            context: Context::default(),
        },
    )
    .map(|decision| decision.allowed)
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, path: Option<&str>) -> HubEvent {
        HubEvent {
            id: 1,
            kind: kind.into(),
            namespace: "default".into(),
            path: path.map(str::to_string),
            source: Some("env".into()),
            at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn filter_matches_prefix_and_kinds() {
        let filter = EventFilter {
            prefix: Some("apps/".into()),
            kinds: Some(vec!["item.changed".into()]),
        };
        assert!(filter.matches(&event("item.changed", Some("apps/x"))));
        assert!(!filter.matches(&event("item.changed", Some("other/x"))));
        assert!(!filter.matches(&event("flag.changed", Some("apps/x"))));
        // Metadata-only events have no path and pass the prefix check.
        assert!(filter.matches(&event("item.changed", None)));

        let by_kind = EventFilter {
            prefix: None,
            kinds: Some(vec!["flag.changed".into()]),
        };
        assert!(by_kind.matches(&event("flag.changed", None)));
        assert!(!by_kind.matches(&event("item.changed", None)));
        assert!(EventFilter::default().matches(&event("anything", None)));
    }
}
