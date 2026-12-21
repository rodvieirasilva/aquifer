//! Audit retention: global defaults with per-source/per-event overrides.

use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::config::parse_duration;
use crate::domain::manifest::RetentionSpec;
use crate::server::state::AppState;
use crate::store::AuditRow;

pub async fn run(state: AppState) {
    let mut ticker = tokio::time::interval(state.config.audit_prune_interval());
    loop {
        ticker.tick().await;
        match prune_once(&state) {
            Ok(0) => {}
            Ok(deleted) => tracing::info!(deleted, "audit retention pruned rows"),
            Err(err) => tracing::warn!(error = %err, "audit retention failed"),
        }
    }
}

pub fn prune_once(state: &AppState) -> anyhow::Result<usize> {
    let global_audit = state.config.audit_retention();
    let global_access = state.config.access_retention();
    let rules: Vec<RetentionSpec> = state
        .store
        .resource_list("Retention", None)?
        .into_iter()
        .filter_map(|resource| serde_json::from_value(resource.spec).ok())
        .collect();

    let shortest = rules
        .iter()
        .flat_map(|rule| [rule.audit.as_deref(), rule.access.as_deref()])
        .flatten()
        .filter_map(parse_duration)
        .chain([global_audit, global_access])
        .min()
        .unwrap_or(global_audit);

    let cutoff = Utc::now() - chrono::Duration::from_std(shortest)?;
    let rows = state
        .store
        .audit_rows_before(&cutoff.to_rfc3339(), 10_000)?;
    let now = Utc::now();
    let mut delete = Vec::new();
    for row in rows {
        let Ok(timestamp) = DateTime::parse_from_rfc3339(&row.ts) else {
            continue;
        };
        let age = now
            .signed_duration_since(timestamp.with_timezone(&Utc))
            .to_std()
            .unwrap_or_default();
        if age > keep_for(&row, &rules, global_audit, global_access) {
            delete.push(row.seq);
        }
    }
    Ok(state.store.audit_delete(&delete)?)
}

/// Most specific rule wins; ties keep the longer duration.
pub fn keep_for(
    row: &AuditRow,
    rules: &[RetentionSpec],
    global_audit: Duration,
    global_access: Duration,
) -> Duration {
    let access = is_access(&row.action);
    let mut keep = if access { global_access } else { global_audit };
    let mut best_score = 0u8;
    for rule in rules {
        let source_ok = rule
            .source
            .as_deref()
            .map(|source| row.source.as_deref() == Some(source))
            .unwrap_or(true);
        let event_ok = rule
            .event
            .as_deref()
            .map(|event| event == row.action)
            .unwrap_or(true);
        if !(source_ok && event_ok) {
            continue;
        }
        let score = u8::from(rule.source.is_some()) + u8::from(rule.event.is_some());
        let candidate = if access {
            rule.access.as_deref().or(rule.audit.as_deref())
        } else {
            rule.audit.as_deref()
        };
        let Some(candidate) = candidate.and_then(parse_duration) else {
            continue;
        };
        if score > best_score || (score == best_score && candidate > keep) {
            best_score = score;
            keep = candidate;
        }
    }
    keep
}

/// Access rows are the high-volume ones that usually need a shorter TTL.
pub fn is_access(action: &str) -> bool {
    matches!(
        action,
        "read" | "bundle" | "policy.check" | "federation.read"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::store::Store;
    use rusqlite::params;
    use std::sync::Arc;

    fn row(action: &str, source: Option<&str>) -> AuditRow {
        AuditRow {
            seq: 1,
            ts: Utc::now().to_rfc3339(),
            action: action.into(),
            source: source.map(str::to_string),
        }
    }

    #[test]
    fn specific_rules_override_globals() {
        let ten = Duration::from_secs(10 * 86_400);
        let ninety = Duration::from_secs(90 * 86_400);
        let rule = RetentionSpec {
            source: Some("env".into()),
            access: Some("200d".into()),
            ..Default::default()
        };
        // A matching source rule wins, even when it keeps longer.
        assert_eq!(
            keep_for(
                &row("read", Some("env")),
                std::slice::from_ref(&rule),
                ten,
                ninety
            ),
            Duration::from_secs(200 * 86_400)
        );
        // A non-matching source falls back to the global.
        assert_eq!(
            keep_for(
                &row("read", Some("other")),
                std::slice::from_ref(&rule),
                ten,
                ninety
            ),
            ninety
        );
        // General audit rows use `audit`, not `access`.
        assert_eq!(
            keep_for(&row("apply", Some("env")), &[rule], ten, ninety),
            ten
        );
    }

    #[test]
    fn event_rules_match_actions() {
        let ten = Duration::from_secs(10 * 86_400);
        let rule = RetentionSpec {
            event: Some("read".into()),
            access: Some("1d".into()),
            ..Default::default()
        };
        assert_eq!(
            keep_for(&row("read", None), std::slice::from_ref(&rule), ten, ten),
            Duration::from_secs(86_400)
        );
        assert_eq!(keep_for(&row("bundle", None), &[rule], ten, ten), ten);
    }

    #[tokio::test]
    async fn prunes_old_rows_and_honours_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.database.path = dir.path().join("aquifer.db");
        config.security.master_key_file = dir.path().join("aquifer.key");
        config.auth.bootstrap_admin = false;
        config.audit.retention = "10d".into();
        config.audit.access_retention = "10d".into();
        let store = Arc::new(Store::open(&config.database.path).unwrap());
        let (state, _) = AppState::from_store(config, store.clone()).unwrap();
        state
            .store
            .resource_upsert(
                "Retention",
                "default",
                "keep-env-reads",
                &serde_json::json!({"source": "env", "event": "read", "access": "400d"}),
            )
            .unwrap();

        let old = (Utc::now() - chrono::Duration::days(100)).to_rfc3339();
        store
            .with_conn(|conn| {
                for (action, source) in [("read", Some("env")), ("read", Some("other")), ("apply", None)] {
                    conn.execute(
                        "INSERT INTO audit_log (id, ts, actor, action, decision, source, details, prev_hash, hash)
                         VALUES (?1, ?2, 'test', ?3, 'allow', ?4, '{}', '', '')",
                        params![uuid::Uuid::new_v4().to_string(), old, action, source],
                    )?;
                }
                Ok(())
            })
            .unwrap();

        let deleted = prune_once(&state).unwrap();
        // env read is kept by the specific rule; the other read and the apply row go.
        assert_eq!(deleted, 2);
        let remaining = state.store.audit_list(None, None, 10, None).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].entry.source.as_deref(), Some("env"));
    }
}
