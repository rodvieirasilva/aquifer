//! Shared application state.

use std::sync::Arc;

use chrono::{DateTime, Utc};

use super::events::EventHub;
use crate::config::Config;
use crate::domain::manifest::ConsumerSpec;
use crate::store::Store;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub store: Arc<Store>,
    pub events: EventHub,
    pub started_at: DateTime<Utc>,
}

impl AppState {
    pub fn new(config: Config) -> anyhow::Result<(Self, Option<String>)> {
        let store = Arc::new(Store::open(&config.database.path)?);
        Self::from_store(config, store)
    }

    pub fn from_store(config: Config, store: Arc<Store>) -> anyhow::Result<(Self, Option<String>)> {
        crate::config::ensure_master_key(&config.security.master_key_file)?;
        let bootstrap = if config.auth.bootstrap_admin {
            bootstrap_admin(&store)?
        } else {
            None
        };
        if store.setting_get("instance_id")?.is_none() {
            store.setting_set("instance_id", &uuid::Uuid::new_v4().to_string())?;
        }
        let events = EventHub::new(config.events.replay_capacity);
        Ok((
            Self {
                config: Arc::new(config),
                store,
                events,
                started_at: Utc::now(),
            },
            bootstrap,
        ))
    }

    pub fn for_tests() -> Self {
        let store = Arc::new(Store::open_in_memory().expect("in-memory store"));
        let events = EventHub::new(1000);
        Self {
            config: Arc::new(Config::default()),
            store,
            events,
            started_at: Utc::now(),
        }
    }
}

/// Create the admin consumer and one bootstrap token if no credential exists.
fn bootstrap_admin(store: &Store) -> anyhow::Result<Option<String>> {
    if store
        .resource_get("Consumer", "default", "admin")?
        .is_none()
    {
        let spec = serde_json::to_value(ConsumerSpec {
            kind: "human".into(),
            roles: vec!["admin".into()],
            ..Default::default()
        })?;
        store.resource_upsert("Consumer", "default", "admin", &spec)?;
    }
    if !store.credential_list(Some("admin"))?.is_empty() {
        return Ok(None);
    }
    let scopes = vec!["admin".to_string(), "read".into(), "write".into()];
    let issued = crate::auth::issue_token(store, "admin", "default", "admin", &scopes, None)?;
    Ok(Some(issued.token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_is_idempotent_and_records_an_instance_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.database.path = dir.path().join("aquifer.db");
        config.security.master_key_file = dir.path().join("aquifer.key");
        let store = Arc::new(Store::open(&config.database.path).unwrap());

        let (state, first) = AppState::from_store(config.clone(), store.clone()).unwrap();
        assert!(first.is_some());
        assert!(state.store.setting_get("instance_id").unwrap().is_some());

        let (_, second) = AppState::from_store(config, store).unwrap();
        assert!(second.is_none());
    }

    #[test]
    fn test_state_uses_an_in_memory_store() {
        let state = AppState::for_tests();
        assert!(state.store.resource_counts().unwrap().is_empty());
        assert_eq!(state.config.server.bind, "127.0.0.1:8766");
    }
}
