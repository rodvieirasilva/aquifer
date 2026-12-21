//! SQLite storage: schema migrations and repositories.

mod resources;
mod security;

use std::path::Path;
use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::AppResult;

pub use resources::{Resource, ResourceEvent};
pub use security::{AuditEntry, AuditRecord, AuditRow, Credential, NewCredential};

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::from_conn(Connection::open_in_memory()?)
    }

    fn from_conn(conn: Connection) -> anyhow::Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| crate::error::AppError::Internal("database lock poisoned".into()))?;
        f(&conn)
    }

    pub fn ping(&self) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.query_row("SELECT 1", [], |_| Ok(()))?;
            Ok(())
        })
    }
}

const MIGRATIONS: &[(i64, &str)] = &[
    (
        1,
        r#"
CREATE TABLE resources (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  namespace TEXT NOT NULL,
  name TEXT NOT NULL,
  spec TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(kind, namespace, name)
);
CREATE INDEX idx_resources_kind_ns ON resources(kind, namespace);

CREATE TABLE credentials (
  id TEXT PRIMARY KEY,
  consumer TEXT NOT NULL,
  namespace TEXT NOT NULL DEFAULT 'default',
  kind TEXT NOT NULL,
  prefix TEXT NOT NULL UNIQUE,
  hash TEXT NOT NULL,
  last4 TEXT NOT NULL,
  scopes TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT,
  revoked_at TEXT
);
CREATE INDEX idx_credentials_consumer ON credentials(consumer);

CREATE TABLE audit_log (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  id TEXT NOT NULL UNIQUE,
  ts TEXT NOT NULL,
  actor TEXT NOT NULL,
  consumer TEXT,
  action TEXT NOT NULL,
  resource TEXT,
  decision TEXT NOT NULL,
  reason TEXT,
  source TEXT,
  ip TEXT,
  request_id TEXT,
  trace_id TEXT,
  details TEXT NOT NULL DEFAULT '{}',
  prev_hash TEXT NOT NULL,
  hash TEXT NOT NULL
);
CREATE INDEX idx_audit_ts ON audit_log(ts);
CREATE INDEX idx_audit_consumer ON audit_log(consumer);

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE source_state (
  source TEXT PRIMARY KEY,
  etag TEXT,
  snapshot TEXT,
  health TEXT NOT NULL DEFAULT 'unknown',
  message TEXT,
  checked_at TEXT
);

CREATE TABLE proposals (
  id TEXT PRIMARY KEY,
  consumer TEXT NOT NULL,
  action TEXT NOT NULL,
  resource TEXT NOT NULL,
  payload TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  created_at TEXT NOT NULL,
  decided_at TEXT,
  decided_by TEXT
);
"#,
    ),
    (
        2,
        r#"
CREATE TABLE resource_events (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  namespace TEXT NOT NULL,
  name TEXT NOT NULL,
  action TEXT NOT NULL,
  at TEXT NOT NULL
);
"#,
    ),
    (
        3,
        r#"
ALTER TABLE resources ADD COLUMN metadata TEXT NOT NULL DEFAULT '{}';
"#,
    ),
];

fn migrate(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
           version INTEGER PRIMARY KEY,
           applied_at TEXT NOT NULL
         );",
    )?;
    for (version, sql) in MIGRATIONS {
        let applied: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
            [version],
            |row| row.get(0),
        )?;
        if applied {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![version, chrono::Utc::now().to_rfc3339()],
        )?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_idempotent_and_preserve_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aquifer.db");
        {
            let store = Store::open(&path).unwrap();
            store
                .resource_upsert(
                    "Consumer",
                    "default",
                    "alice",
                    &serde_json::json!({"kind": "human"}),
                )
                .unwrap();
        }
        {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.resource_list("Consumer", None).unwrap().len(), 1);
            let applied = store
                .with_conn(|conn| {
                    Ok(
                        conn.query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
                            row.get::<_, i64>(0)
                        })?,
                    )
                })
                .unwrap();
            assert_eq!(applied, MIGRATIONS.len() as i64);
        }
    }

    #[test]
    fn concurrent_writes_are_serialized() {
        let store = std::sync::Arc::new(Store::open_in_memory().unwrap());
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let store = store.clone();
                scope.spawn(move || {
                    for index in 0..25 {
                        let name = format!("t{thread}-{index}");
                        store
                            .resource_upsert(
                                "Item",
                                "default",
                                &name,
                                &serde_json::json!({"n": index}),
                            )
                            .unwrap();
                        assert!(
                            store
                                .resource_get("Item", "default", &name)
                                .unwrap()
                                .is_some()
                        );
                    }
                });
            }
        });
        assert_eq!(store.resource_list("Item", None).unwrap().len(), 200);
    }
}
