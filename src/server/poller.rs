//! Background source polling: health, snapshots and change events.
//!
//! Snapshots store a fingerprint per key, never the value itself. Per-source
//! `poll_interval` and `events` from the Source manifest override the defaults.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use crate::config::parse_duration;
use crate::domain::manifest::SourceSpec;
use crate::server::routes::data::join_path;
use crate::server::state::AppState;
use crate::sources::build;
use crate::store::Resource;

pub async fn run(state: AppState) {
    // Wake often enough to honour short per-source intervals.
    let tick = Duration::from_secs(1).min(state.config.poll_interval());
    let mut ticker = tokio::time::interval(tick);
    let mut last: HashMap<String, Instant> = HashMap::new();
    loop {
        ticker.tick().await;
        if let Err(err) = poll_due(&state, &mut last).await {
            tracing::warn!(error = %err, "source poll failed");
        }
    }
}

async fn poll_due(state: &AppState, last: &mut HashMap<String, Instant>) -> anyhow::Result<()> {
    for source in state.store.resource_list("Source", None)? {
        let spec: SourceSpec = serde_json::from_value(source.spec.clone()).unwrap_or_default();
        let interval = spec
            .poll_interval
            .as_deref()
            .and_then(parse_duration)
            .unwrap_or_else(|| state.config.poll_interval());
        let id = format!("{}/{}", source.namespace, source.name);
        let due = last
            .get(&id)
            .map(|at| at.elapsed() >= interval)
            .unwrap_or(true);
        if !due {
            continue;
        }
        last.insert(id, Instant::now());
        poll_source(state, &source, &spec).await?;
    }
    Ok(())
}

/// Poll every source once. Used by tests and `aquifer source sync`.
pub(crate) async fn poll_once(state: &AppState) -> anyhow::Result<()> {
    for source in state.store.resource_list("Source", None)? {
        let spec: SourceSpec = serde_json::from_value(source.spec.clone()).unwrap_or_default();
        poll_source(state, &source, &spec).await?;
    }
    Ok(())
}

async fn poll_source(state: &AppState, source: &Resource, spec: &SourceSpec) -> anyhow::Result<()> {
    let adapter = match build(source, &state.config.tls) {
        Ok(adapter) => adapter,
        Err(err) => {
            state.store.source_state_set(
                &source.name,
                None,
                None,
                "error",
                Some(&err.to_string()),
            )?;
            return Ok(());
        }
    };
    let health = adapter.probe().await;
    let snapshot = match adapter.snapshot().await {
        Ok(snapshot) => snapshot,
        Err(err) => {
            state.store.source_state_set(
                &source.name,
                None,
                None,
                &health.status,
                Some(&err.to_string()),
            )?;
            return Ok(());
        }
    };
    let serialized = serde_json::to_string(&snapshot)?;
    let previous = state.store.source_state_get(&source.name)?;
    let previous_snapshot: BTreeMap<String, String> = previous
        .as_ref()
        .and_then(|(_, _, snapshot)| snapshot.as_deref())
        .and_then(|snapshot| serde_json::from_str(snapshot).ok())
        .unwrap_or_default();
    let prefix = spec.prefix.clone().unwrap_or_default();

    if !previous_snapshot.is_empty() {
        for (key, hash) in &snapshot {
            if previous_snapshot.get(key) != Some(hash)
                && event_enabled(&spec.events, "item.changed")
            {
                state.events.publish(
                    "item.changed",
                    &source.namespace,
                    Some(join_path(&prefix, key)),
                    Some(source.name.clone()),
                );
            }
        }
        for key in previous_snapshot.keys() {
            if !snapshot.contains_key(key) && event_enabled(&spec.events, "item.deleted") {
                state.events.publish(
                    "item.deleted",
                    &source.namespace,
                    Some(join_path(&prefix, key)),
                    Some(source.name.clone()),
                );
            }
        }
    }
    state.store.source_state_set(
        &source.name,
        None,
        Some(&serialized),
        &health.status,
        health.message.as_deref(),
    )?;
    Ok(())
}

/// `events` is empty (all), exact (`item.changed`) or a wildcard (`item.*`).
fn event_enabled(events: &[String], kind: &str) -> bool {
    events.is_empty()
        || events.iter().any(|pattern| {
            pattern == "*"
                || pattern == kind
                || pattern
                    .strip_suffix('*')
                    .map(|prefix| kind.starts_with(prefix))
                    .unwrap_or(false)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::state::AppState;

    #[tokio::test]
    async fn detects_changes_and_stores_only_fingerprints() {
        let dir = tempfile::tempdir().unwrap();
        let env_file = dir.path().join(".env");
        std::fs::write(&env_file, "APP__TOKEN=one\n").unwrap();

        let state = AppState::for_tests();
        state
            .store
            .resource_upsert(
                "Source",
                "default",
                "env",
                &serde_json::json!({
                    "type": "env", "files": [env_file.to_string_lossy()], "prefix": "apps"
                }),
            )
            .unwrap();
        let mut events = state.events.subscribe();

        // First pass establishes the baseline and emits nothing.
        poll_once(&state).await.unwrap();
        assert!(events.try_recv().is_err());

        std::fs::write(&env_file, "APP__TOKEN=two\n").unwrap();
        poll_once(&state).await.unwrap();
        let event = events.try_recv().unwrap();
        assert_eq!(event.path.as_deref(), Some("apps/app/token"));

        let (_, _, snapshot) = state.store.source_state_get("env").unwrap().unwrap();
        let snapshot = snapshot.unwrap();
        assert!(snapshot.contains("app/token"));
        assert!(!snapshot.contains("two"));
        assert!(!snapshot.contains("one"));
    }

    #[test]
    fn event_filters_support_wildcards() {
        assert!(event_enabled(&[], "item.changed"));
        assert!(event_enabled(&["item.*".into()], "item.changed"));
        assert!(event_enabled(&["*".into()], "flag.changed"));
        assert!(!event_enabled(&["flag.*".into()], "item.changed"));
        assert!(!event_enabled(&["item.deleted".into()], "item.changed"));
    }

    #[test]
    fn per_source_intervals_are_parsed() {
        assert_eq!(parse_duration("5s").unwrap(), Duration::from_secs(5));
        assert!(parse_duration("nope").is_none());
    }
}
