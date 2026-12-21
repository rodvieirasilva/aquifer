//! Credentials, audit log and settings.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::Store;
use crate::error::AppResult;

/// `(health, etag, snapshot)`.
pub type SourceState = (String, Option<String>, Option<String>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_audit_settings_state_and_proposals() {
        let store = Store::open_in_memory().unwrap();
        let scopes = vec!["read".to_string()];
        let credential = store
            .credential_create(NewCredential {
                consumer: "Alice",
                namespace: "default",
                kind: "pat",
                prefix: "abcdefgh",
                hash: "stored-hash",
                last4: "1234",
                scopes: &scopes,
                expires_at: None,
            })
            .unwrap();
        assert_eq!(credential.namespace, "default");
        let (found, hash) = store.credential_find("abcdefgh").unwrap().unwrap();
        assert_eq!(hash, "stored-hash");
        assert_eq!(found.consumer, "Alice");
        assert_eq!(store.credential_list(Some("Alice")).unwrap().len(), 1);
        assert_eq!(store.credential_list(None).unwrap().len(), 1);
        assert!(store.credential_revoke("abcdefgh").unwrap());
        assert!(!store.credential_revoke("abcdefgh").unwrap());
        assert!(store.credential_find("missing").unwrap().is_none());

        let first = store
            .audit_append(&AuditEntry {
                actor: "Alice".into(),
                consumer: Some("Alice".into()),
                action: "read".into(),
                decision: "allow".into(),
                ..Default::default()
            })
            .unwrap();
        let second = store
            .audit_append(&AuditEntry {
                actor: "Alice".into(),
                consumer: Some("Alice".into()),
                action: "deny".into(),
                decision: "deny".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(second.seq > first.seq);
        assert_ne!(first.hash, second.hash);
        let records = store
            .audit_list(Some("Alice"), Some("allow"), 10, None)
            .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].entry.action, "read");
        assert_eq!(
            store
                .audit_list(None, None, 10, Some(first.seq))
                .unwrap()
                .len(),
            1
        );

        store.setting_set("k", "v").unwrap();
        assert_eq!(store.setting_get("k").unwrap().as_deref(), Some("v"));
        assert!(store.setting_get("missing").unwrap().is_none());

        store
            .source_state_set("env", Some("etag"), Some("{\"a\":\"b\"}"), "healthy", None)
            .unwrap();
        let (health, etag, snapshot) = store.source_state_get("env").unwrap().unwrap();
        assert_eq!(health, "healthy");
        assert_eq!(etag.as_deref(), Some("etag"));
        assert!(snapshot.is_some());
        assert!(store.source_state_get("missing").unwrap().is_none());

        let id = store
            .proposal_create("agent", "upsert", "Flag/x", &serde_json::json!({"a": 1}))
            .unwrap();
        assert_eq!(store.proposal_list(Some("pending")).unwrap().len(), 1);
        assert!(store.proposal_decide(&id, "approved", "admin").unwrap());
        assert!(!store.proposal_decide(&id, "approved", "admin").unwrap());
        assert_eq!(store.proposal_list(Some("approved")).unwrap().len(), 1);
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Credential {
    pub id: String,
    pub consumer: String,
    pub namespace: String,
    pub kind: String,
    pub prefix: String,
    pub last4: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
}

pub struct NewCredential<'a> {
    pub consumer: &'a str,
    pub namespace: &'a str,
    pub kind: &'a str,
    pub prefix: &'a str,
    pub hash: &'a str,
    pub last4: &'a str,
    pub scopes: &'a [String],
    pub expires_at: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuditEntry {
    pub actor: String,
    pub consumer: Option<String>,
    pub action: String,
    pub resource: Option<String>,
    pub decision: String,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub ip: Option<String>,
    pub request_id: Option<String>,
    pub trace_id: Option<String>,
    #[serde(default)]
    pub details: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditRecord {
    pub seq: i64,
    pub id: String,
    pub ts: String,
    #[serde(flatten)]
    pub entry: AuditEntry,
    pub hash: String,
}

impl Store {
    pub fn credential_create(&self, new: NewCredential<'_>) -> AppResult<Credential> {
        self.with_conn(|conn| {
            let id = Uuid::new_v4().to_string();
            let now = Utc::now().to_rfc3339();
            let scopes = serde_json::to_string(new.scopes).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "INSERT INTO credentials (id, consumer, namespace, kind, prefix, hash, last4, scopes, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![id, new.consumer, new.namespace, new.kind, new.prefix, new.hash, new.last4, scopes, now, new.expires_at],
            )?;
            Ok(Credential {
                id,
                consumer: new.consumer.to_string(),
                namespace: new.namespace.to_string(),
                kind: new.kind.to_string(),
                prefix: new.prefix.to_string(),
                last4: new.last4.to_string(),
                scopes: new.scopes.to_vec(),
                created_at: now,
                expires_at: new.expires_at.map(str::to_string),
                revoked_at: None,
            })
        })
    }

    pub fn credential_find(&self, prefix: &str) -> AppResult<Option<(Credential, String)>> {
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, consumer, namespace, kind, prefix, hash, last4, scopes, created_at, expires_at, revoked_at
                     FROM credentials WHERE prefix = ?1",
                    [prefix],
                    |row| {
                        let scopes: String = row.get(7)?;
                        Ok((
                            Credential {
                                id: row.get(0)?,
                                consumer: row.get(1)?,
                                namespace: row.get(2)?,
                                kind: row.get(3)?,
                                prefix: row.get(4)?,
                                last4: row.get(6)?,
                                scopes: serde_json::from_str(&scopes).unwrap_or_default(),
                                created_at: row.get(8)?,
                                expires_at: row.get(9)?,
                                revoked_at: row.get(10)?,
                            },
                            row.get::<_, String>(5)?,
                        ))
                    },
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn credential_list(&self, consumer: Option<&str>) -> AppResult<Vec<Credential>> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, consumer, namespace, kind, prefix, last4, scopes, created_at, expires_at, revoked_at
                 FROM credentials WHERE (?1 IS NULL OR consumer = ?1) ORDER BY created_at DESC",
            )?;
            let mut rows = stmt.query([consumer])?;
            while let Some(row) = rows.next()? {
                let scopes: String = row.get(6)?;
                out.push(Credential {
                    id: row.get(0)?,
                    consumer: row.get(1)?,
                    namespace: row.get(2)?,
                    kind: row.get(3)?,
                    prefix: row.get(4)?,
                    last4: row.get(5)?,
                    scopes: serde_json::from_str(&scopes).unwrap_or_default(),
                    created_at: row.get(7)?,
                    expires_at: row.get(8)?,
                    revoked_at: row.get(9)?,
                });
            }
            Ok(out)
        })
    }

    pub fn credential_revoke(&self, prefix: &str) -> AppResult<bool> {
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE credentials SET revoked_at = ?1 WHERE prefix = ?2 AND revoked_at IS NULL",
                params![Utc::now().to_rfc3339(), prefix],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn audit_append(&self, entry: &AuditEntry) -> AppResult<AuditRecord> {
        self.with_conn(|conn| {
            let prev: String = conn
                .query_row("SELECT hash FROM audit_log ORDER BY seq DESC LIMIT 1", [], |row| row.get(0))
                .optional()?
                .unwrap_or_default();
            let id = Uuid::new_v4().to_string();
            let ts = Utc::now().to_rfc3339();
            let details = serde_json::to_string(&entry.details).unwrap_or_else(|_| "{}".into());
            let canonical = format!(
                "{prev}|{id}|{ts}|{}|{}|{}|{}|{}|{}|{}|{}|{details}",
                entry.actor,
                entry.consumer.clone().unwrap_or_default(),
                entry.action,
                entry.resource.clone().unwrap_or_default(),
                entry.decision,
                entry.reason.clone().unwrap_or_default(),
                entry.request_id.clone().unwrap_or_default(),
                entry.trace_id.clone().unwrap_or_default(),
            );
            let hash = B64.encode(Sha256::digest(canonical.as_bytes()));
            conn.execute(
                "INSERT INTO audit_log
                 (id, ts, actor, consumer, action, resource, decision, reason, source, ip, request_id, trace_id, details, prev_hash, hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![id, ts, entry.actor, entry.consumer, entry.action, entry.resource, entry.decision,
                    entry.reason, entry.source, entry.ip, entry.request_id, entry.trace_id, details, prev, hash],
            )?;
            let seq = conn.last_insert_rowid();
            Ok(AuditRecord { seq, id, ts, entry: entry.clone(), hash })
        })
    }

    pub fn audit_list(
        &self,
        consumer: Option<&str>,
        decision: Option<&str>,
        limit: usize,
        after_seq: Option<i64>,
    ) -> AppResult<Vec<AuditRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT seq, id, ts, actor, consumer, action, resource, decision, reason, source, ip, request_id, trace_id, details, hash
                 FROM audit_log
                 WHERE (?1 IS NULL OR consumer = ?1)
                   AND (?2 IS NULL OR decision = ?2)
                   AND (?3 IS NULL OR seq > ?3)
                 ORDER BY seq DESC LIMIT ?4",
            )?;
            let mut rows = stmt.query(params![consumer, decision, after_seq, limit as i64])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                let details: String = row.get(13)?;
                out.push(AuditRecord {
                    seq: row.get(0)?,
                    id: row.get(1)?,
                    ts: row.get(2)?,
                    entry: AuditEntry {
                        actor: row.get(3)?,
                        consumer: row.get(4)?,
                        action: row.get(5)?,
                        resource: row.get(6)?,
                        decision: row.get(7)?,
                        reason: row.get(8)?,
                        source: row.get(9)?,
                        ip: row.get(10)?,
                        request_id: row.get(11)?,
                        trace_id: row.get(12)?,
                        details: serde_json::from_str(&details).unwrap_or(Value::Null),
                    },
                    hash: row.get(14)?,
                });
            }
            Ok(out)
        })
    }

    pub fn setting_get(&self, key: &str) -> AppResult<Option<String>> {
        self.with_conn(|conn| {
            let value = conn
                .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                    row.get(0)
                })
                .optional()?;
            Ok(value)
        })
    }

    pub fn setting_set(&self, key: &str, value: &str) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
    }

    pub fn source_state_set(
        &self,
        source: &str,
        etag: Option<&str>,
        snapshot: Option<&str>,
        health: &str,
        message: Option<&str>,
    ) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO source_state (source, etag, snapshot, health, message, checked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(source) DO UPDATE SET
                   etag = excluded.etag, snapshot = excluded.snapshot, health = excluded.health,
                   message = excluded.message, checked_at = excluded.checked_at",
                params![
                    source,
                    etag,
                    snapshot,
                    health,
                    message,
                    Utc::now().to_rfc3339()
                ],
            )?;
            Ok(())
        })
    }

    pub fn source_state_get(&self, source: &str) -> AppResult<Option<SourceState>> {
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT health, etag, snapshot FROM source_state WHERE source = ?1",
                    [source],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn proposal_create(
        &self,
        consumer: &str,
        action: &str,
        resource: &str,
        payload: &Value,
    ) -> AppResult<String> {
        self.with_conn(|conn| {
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO proposals (id, consumer, action, resource, payload, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6)",
                params![id, consumer, action, resource, payload.to_string(), Utc::now().to_rfc3339()],
            )?;
            Ok(id)
        })
    }

    pub fn proposal_decide(&self, id: &str, status: &str, by: &str) -> AppResult<bool> {
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE proposals SET status = ?1, decided_at = ?2, decided_by = ?3
                 WHERE id = ?4 AND status = 'pending'",
                params![status, Utc::now().to_rfc3339(), by, id],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn proposal_list(&self, status: Option<&str>) -> AppResult<Vec<Value>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, consumer, action, resource, payload, status, created_at, decided_at, decided_by
                 FROM proposals WHERE (?1 IS NULL OR status = ?1) ORDER BY created_at DESC",
            )?;
            let mut rows = stmt.query([status])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                let payload: String = row.get(4)?;
                out.push(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "consumer": row.get::<_, String>(1)?,
                    "action": row.get::<_, String>(2)?,
                    "resource": row.get::<_, String>(3)?,
                    "payload": serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null),
                    "status": row.get::<_, String>(5)?,
                    "created_at": row.get::<_, String>(6)?,
                    "decided_at": row.get::<_, Option<String>>(7)?,
                    "decided_by": row.get::<_, Option<String>>(8)?,
                }));
            }
            Ok(out)
        })
    }
}

/// One audit row, reduced for retention decisions.
#[derive(Debug, Clone)]
pub struct AuditRow {
    pub seq: i64,
    pub ts: String,
    pub action: String,
    pub source: Option<String>,
}

impl Store {
    pub fn audit_rows_before(&self, cutoff: &str, limit: usize) -> AppResult<Vec<AuditRow>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT seq, ts, action, source FROM audit_log
                 WHERE ts < ?1 ORDER BY seq LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(params![cutoff, limit as i64], |row| {
                    Ok(AuditRow {
                        seq: row.get(0)?,
                        ts: row.get(1)?,
                        action: row.get(2)?,
                        source: row.get(3)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn audit_delete(&self, seqs: &[i64]) -> AppResult<usize> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let mut deleted = 0;
            for seq in seqs {
                deleted += tx.execute("DELETE FROM audit_log WHERE seq = ?1", [seq])?;
            }
            tx.commit()?;
            Ok(deleted)
        })
    }
}

/// Never return a stored hash to a caller by accident.
impl Credential {
    pub fn public(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "consumer": self.consumer, "namespace": self.namespace,
            "kind": self.kind, "prefix": self.prefix, "last4": self.last4,
            "scopes": self.scopes, "created_at": self.created_at,
            "expires_at": self.expires_at, "revoked_at": self.revoked_at,
        })
    }
}
