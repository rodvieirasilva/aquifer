//! Resource repository: generic (kind, namespace, name) storage with revisions.

use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use super::Store;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize)]
pub struct Resource {
    pub kind: String,
    pub namespace: String,
    pub name: String,
    pub spec: Value,
    pub revision: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Resource {
    pub fn id(&self) -> String {
        format!("{}/{}/{}", self.namespace, self.kind, self.name)
    }
}

impl Store {
    pub fn resource_upsert(
        &self,
        kind: &str,
        namespace: &str,
        name: &str,
        spec: &Value,
    ) -> AppResult<Resource> {
        self.with_conn(|conn| {
            let now = Utc::now().to_rfc3339();
            let spec = serde_json::to_string(spec)
                .map_err(|err| AppError::BadRequest(format!("invalid spec: {err}")))?;
            conn.execute(
                "INSERT INTO resources (kind, namespace, name, spec, revision, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5)
                 ON CONFLICT(kind, namespace, name) DO UPDATE SET
                   spec = excluded.spec,
                   revision = resources.revision + 1,
                   updated_at = excluded.updated_at",
                params![kind, namespace, name, spec, &now],
            )?;
            conn.execute(
                "INSERT INTO resource_events (kind, namespace, name, action, at)
                 VALUES (?1, ?2, ?3, 'upsert', ?4)",
                params![kind, namespace, name, &now],
            )?;
            Ok(())
        })?;
        self.resource_get(kind, namespace, name)?
            .ok_or_else(|| AppError::Internal("resource vanished after upsert".into()))
    }

    pub fn resource_get(
        &self,
        kind: &str,
        namespace: &str,
        name: &str,
    ) -> AppResult<Option<Resource>> {
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT kind, namespace, name, spec, revision, created_at, updated_at
                     FROM resources WHERE kind = ?1 AND namespace = ?2 AND name = ?3",
                    params![kind, namespace, name],
                    map_resource,
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn resource_list(&self, kind: &str, namespace: Option<&str>) -> AppResult<Vec<Resource>> {
        self.with_conn(|conn| {
            let mut rows = Vec::new();
            match namespace {
                Some(ns) => {
                    let mut stmt = conn.prepare(
                        "SELECT kind, namespace, name, spec, revision, created_at, updated_at
                         FROM resources WHERE kind = ?1 AND namespace = ?2 ORDER BY name",
                    )?;
                    let iter = stmt.query_map(params![kind, ns], map_resource)?;
                    for row in iter {
                        rows.push(row?);
                    }
                }
                None => {
                    let mut stmt = conn.prepare(
                        "SELECT kind, namespace, name, spec, revision, created_at, updated_at
                         FROM resources WHERE kind = ?1 ORDER BY namespace, name",
                    )?;
                    let iter = stmt.query_map(params![kind], map_resource)?;
                    for row in iter {
                        rows.push(row?);
                    }
                }
            }
            Ok(rows)
        })
    }

    pub fn resource_delete(&self, kind: &str, namespace: &str, name: &str) -> AppResult<bool> {
        self.with_conn(|conn| {
            let changed = conn.execute(
                "DELETE FROM resources WHERE kind = ?1 AND namespace = ?2 AND name = ?3",
                params![kind, namespace, name],
            )?;
            if changed > 0 {
                conn.execute(
                    "INSERT INTO resource_events (kind, namespace, name, action, at)
                     VALUES (?1, ?2, ?3, 'delete', ?4)",
                    params![kind, namespace, name, Utc::now().to_rfc3339()],
                )?;
            }
            Ok(changed > 0)
        })
    }

    pub fn resource_counts(&self) -> AppResult<Vec<(String, i64)>> {
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT kind, COUNT(*) FROM resources GROUP BY kind ORDER BY kind")?;
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn namespaces(&self) -> AppResult<Vec<String>> {
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT DISTINCT namespace FROM resources ORDER BY namespace")?;
            let rows = stmt
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<String>, _>>()?;
            Ok(rows)
        })
    }

    pub fn latest_resource_event_seq(&self) -> AppResult<i64> {
        self.with_conn(|conn| {
            let seq = conn.query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM resource_events",
                [],
                |row| row.get(0),
            )?;
            Ok(seq)
        })
    }

    pub fn resource_events_after(&self, after: i64, limit: usize) -> AppResult<Vec<ResourceEvent>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT seq, kind, namespace, name, action, at
                 FROM resource_events WHERE seq > ?1 ORDER BY seq LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(params![after, limit as i64], |row| {
                    Ok(ResourceEvent {
                        seq: row.get(0)?,
                        kind: row.get(1)?,
                        namespace: row.get(2)?,
                        name: row.get(3)?,
                        action: row.get(4)?,
                        at: row.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceEvent {
    pub seq: i64,
    pub kind: String,
    pub namespace: String,
    pub name: String,
    pub action: String,
    pub at: String,
}

fn map_resource(row: &rusqlite::Row<'_>) -> rusqlite::Result<Resource> {
    let spec: String = row.get(3)?;
    Ok(Resource {
        kind: row.get(0)?,
        namespace: row.get(1)?,
        name: row.get(2)?,
        spec: serde_json::from_str(&spec).unwrap_or(Value::Null),
        revision: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_increments_revision_and_delete_works() {
        let store = Store::open_in_memory().unwrap();
        let spec = serde_json::json!({"kind": "service"});
        let first = store
            .resource_upsert("Consumer", "default", "alice", &spec)
            .unwrap();
        assert_eq!(first.revision, 1);
        let second = store
            .resource_upsert("Consumer", "default", "alice", &spec)
            .unwrap();
        assert_eq!(second.revision, 2);
        assert_eq!(store.resource_list("Consumer", None).unwrap().len(), 1);
        assert_eq!(store.namespaces().unwrap(), vec!["default"]);
        assert!(
            store
                .resource_delete("Consumer", "default", "alice")
                .unwrap()
        );
        assert!(
            !store
                .resource_delete("Consumer", "default", "alice")
                .unwrap()
        );
    }
}
