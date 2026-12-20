//! Tail the `resource_events` table so changes made by another process
//! (CLI, stdio MCP, another server) reach this server's SSE subscribers.
//!
//! Events are at-least-once: HTTP handlers also publish directly. Clients
//! must treat an event as an invalidation, not a state transition.

use crate::error::AppResult;
use crate::server::state::AppState;

pub async fn run(state: AppState) {
    let mut last = state.store.latest_resource_event_seq().unwrap_or(0);
    let mut ticker = tokio::time::interval(state.config.resource_poll());
    loop {
        ticker.tick().await;
        match publish_once(&state, last) {
            Ok(next) => last = next,
            Err(err) => tracing::warn!(error = %err, "resource event tail failed"),
        }
    }
}

/// Publish pending events and return the last sequence number seen.
pub fn publish_once(state: &AppState, after: i64) -> AppResult<i64> {
    let events = state.store.resource_events_after(after, 500)?;
    let mut last = after;
    for event in events {
        last = event.seq;
        let (kind, path) = match event.kind.as_str() {
            "Item" => (
                if event.action == "delete" {
                    "item.deleted"
                } else {
                    "item.changed"
                },
                Some(event.name.clone()),
            ),
            "Flag" => ("flag.changed", None),
            "Policy" | "Grant" => ("policy.changed", None),
            "Source" => ("source.changed", None),
            "FederationPeer" => ("federation.peer.changed", None),
            _ => ("resource.changed", None),
        };
        state.events.publish(kind, &event.namespace, path, None);
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::config::Config;
    use crate::store::Store;

    #[tokio::test]
    async fn publishes_events_written_by_another_writer() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.database.path = dir.path().join("aquifer.db");
        config.security.master_key_file = dir.path().join("aquifer.key");
        let store = Arc::new(Store::open(&config.database.path).unwrap());
        let (state, _) = AppState::from_store(config, store.clone()).unwrap();
        let start = state.store.latest_resource_event_seq().unwrap();
        let mut receiver = state.events.subscribe();

        store
            .resource_upsert(
                "Flag",
                "default",
                "hot",
                &serde_json::json!({"enabled": true}),
            )
            .unwrap();
        let last = publish_once(&state, start).unwrap();
        assert!(last > 0);
        let event = receiver.try_recv().unwrap();
        assert_eq!(event.kind, "flag.changed");

        // Nothing new: the sequence does not advance.
        assert_eq!(publish_once(&state, last).unwrap(), last);
    }
}
