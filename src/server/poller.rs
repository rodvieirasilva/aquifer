//! Background source polling: health, snapshots and change events.
//!
//! Snapshots store a fingerprint per key, never the value itself.

use std::collections::BTreeMap;

use crate::domain::manifest::SourceSpec;
use crate::server::routes::data::join_path;
use crate::server::state::AppState;
use crate::sources::build;

pub async fn run(state: AppState) {
    let mut ticker = tokio::time::interval(state.config.poll_interval());
    loop {
        ticker.tick().await;
        if let Err(err) = poll_once(&state).await {
            tracing::warn!(error = %err, "source poll failed");
        }
    }
}

pub(crate) async fn poll_once(state: &AppState) -> anyhow::Result<()> {
    for source in state.store.resource_list("Source", None)? {
        let adapter = match build(&source) {
            Ok(adapter) => adapter,
            Err(err) => {
                state.store.source_state_set(
                    &source.name,
                    None,
                    None,
                    "error",
                    Some(&err.to_string()),
                )?;
                continue;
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
                continue;
            }
        };
        let serialized = serde_json::to_string(&snapshot)?;
        let previous = state.store.source_state_get(&source.name)?;
        let previous_snapshot: BTreeMap<String, String> = previous
            .as_ref()
            .and_then(|(_, _, snapshot)| snapshot.as_deref())
            .and_then(|snapshot| serde_json::from_str(snapshot).ok())
            .unwrap_or_default();
        let spec: SourceSpec = serde_json::from_value(source.spec.clone()).unwrap_or_default();
        let prefix = spec.prefix.unwrap_or_default();

        if !previous_snapshot.is_empty() {
            for (key, hash) in &snapshot {
                if previous_snapshot.get(key) != Some(hash) {
                    state.events.publish(
                        "item.changed",
                        &source.namespace,
                        Some(join_path(&prefix, key)),
                        Some(source.name.clone()),
                    );
                }
            }
            for key in previous_snapshot.keys() {
                if !snapshot.contains_key(key) {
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
    }
    Ok(())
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
}
