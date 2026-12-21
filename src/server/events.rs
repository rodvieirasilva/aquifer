//! In-process event hub backing SSE. Events never carry secret values.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde::Serialize;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub id: u64,
    pub kind: String,
    pub namespace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub at: String,
}

/// Prefix/kind filter shared by SSE and WebSocket subscribers.
#[derive(Debug, Clone, Default)]
pub struct EventFilter {
    pub prefix: Option<String>,
    pub kinds: Option<Vec<String>>,
}

impl EventFilter {
    pub fn new(prefix: Option<String>, kinds: Option<Vec<String>>) -> Self {
        let prefix = prefix.filter(|p| !p.trim().is_empty());
        let kinds = kinds
            .map(|kinds| {
                kinds
                    .into_iter()
                    .map(|kind| kind.trim().to_string())
                    .filter(|kind| !kind.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|kinds| !kinds.is_empty());
        Self { prefix, kinds }
    }

    /// Parse the SSE query form: `kinds` is comma-separated.
    pub fn from_csv(prefix: Option<String>, kinds: Option<String>) -> Self {
        Self::new(
            prefix,
            kinds.map(|raw| raw.split(',').map(str::to_string).collect()),
        )
    }

    pub fn matches(&self, event: &Event) -> bool {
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

#[derive(Clone)]
pub struct EventHub {
    sender: broadcast::Sender<Event>,
    ring: Arc<Mutex<VecDeque<Event>>>,
    next_id: Arc<AtomicU64>,
    capacity: usize,
}

impl EventHub {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.clamp(64, 65_536));
        Self {
            sender,
            ring: Arc::new(Mutex::new(VecDeque::with_capacity(capacity))),
            next_id: Arc::new(AtomicU64::new(1)),
            capacity,
        }
    }

    pub fn publish(
        &self,
        kind: impl Into<String>,
        namespace: impl Into<String>,
        path: Option<String>,
        source: Option<String>,
    ) -> Event {
        let event = Event {
            id: self.next_id.fetch_add(1, Ordering::SeqCst),
            kind: kind.into(),
            namespace: namespace.into(),
            path,
            source,
            at: Utc::now().to_rfc3339(),
        };
        if let Ok(mut ring) = self.ring.lock() {
            if ring.len() >= self.capacity {
                ring.pop_front();
            }
            ring.push_back(event.clone());
        }
        let _ = self.sender.send(event.clone());
        event
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }

    pub fn replay_after(&self, id: u64) -> Vec<Event> {
        self.ring
            .lock()
            .map(|ring| ring.iter().filter(|event| event.id > id).cloned().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_increase_and_replay_works() {
        let hub = EventHub::new(2);
        let a = hub.publish("item.changed", "default", Some("a".into()), None);
        let b = hub.publish("item.changed", "default", Some("b".into()), None);
        let c = hub.publish("item.changed", "default", Some("c".into()), None);
        assert!(a.id < b.id && b.id < c.id);
        // Capacity 2 keeps only b and c.
        let replay = hub.replay_after(a.id);
        assert_eq!(replay.len(), 2);
        assert_eq!(replay[0].path.as_deref(), Some("b"));
    }

    fn event(kind: &str, path: Option<&str>) -> Event {
        Event {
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
        let filter = EventFilter::new(Some("apps/".into()), Some(vec!["item.changed".into()]));
        assert!(filter.matches(&event("item.changed", Some("apps/x"))));
        assert!(!filter.matches(&event("item.changed", Some("other/x"))));
        assert!(!filter.matches(&event("flag.changed", Some("apps/x"))));
        // Metadata-only events have no path and pass the prefix check.
        assert!(filter.matches(&event("item.changed", None)));

        let by_kind = EventFilter::from_csv(None, Some("flag.changed".into()));
        assert!(by_kind.matches(&event("flag.changed", None)));
        assert!(!by_kind.matches(&event("item.changed", None)));
        assert!(EventFilter::default().matches(&event("anything", None)));
    }

    #[test]
    fn empty_filter_values_mean_no_restriction() {
        let filter = EventFilter::from_csv(Some(String::new()), Some(" , ".into()));
        assert!(filter.prefix.is_none());
        assert!(filter.kinds.is_none());
        assert!(filter.matches(&event("anything", Some("apps/x"))));
    }
}
