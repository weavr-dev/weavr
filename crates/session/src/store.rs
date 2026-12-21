//! Session records in SQLite: what ran, how it ended, and what a crash left behind (§3.1 item 4).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, Row, params};

use crate::{Alias, SessionId, SessionInfo, SessionState};

/// The session database could not be used.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("session database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("session database holds a record this version cannot read: {0}")]
    Corrupt(String),
}

/// Session records, one database file per state directory.
pub struct Store {
    conn: Mutex<Connection>,
}

const SCHEMA_VERSION: i64 = 1;
const COLUMNS: &str = "id, alias, workspace, state, started_at_ms, ended_at_ms, exit_code";

fn state_text(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::Exited => "exited",
        SessionState::Lost => "lost",
    }
}

fn row_to_info(row: &Row<'_>) -> rusqlite::Result<Result<SessionInfo, StoreError>> {
    let id: String = row.get(0)?;
    let alias: String = row.get(1)?;
    let workspace: String = row.get(2)?;
    let state: String = row.get(3)?;
    let info = (|| {
        let state = match state.as_str() {
            "running" => SessionState::Running,
            "exited" => SessionState::Exited,
            "lost" => SessionState::Lost,
            other => return Err(StoreError::Corrupt(format!("state {other}"))),
        };
        Ok(SessionInfo {
            id: SessionId::parse(&id).map_err(|_| StoreError::Corrupt(format!("id {id}")))?,
            alias: Alias::new(&alias).map_err(|_| StoreError::Corrupt(format!("alias {alias}")))?,
            workspace: PathBuf::from(workspace),
            state,
            started_at_ms: row.get(4)?,
            ended_at_ms: row.get(5)?,
            exit_code: row.get(6)?,
        })
    })();
    Ok(info)
}

fn query_infos(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<SessionInfo>, StoreError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, row_to_info)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row??);
    }
    Ok(out)
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, StoreError> {
        Store::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Store, StoreError> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store, StoreError> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match version {
            0 => conn.execute_batch(
                "BEGIN;
                 CREATE TABLE sessions(
                     id TEXT PRIMARY KEY,
                     alias TEXT NOT NULL,
                     workspace TEXT NOT NULL,
                     command TEXT NOT NULL,
                     state TEXT NOT NULL,
                     started_at_ms INTEGER NOT NULL,
                     ended_at_ms INTEGER,
                     exit_code INTEGER,
                     daemon_instance TEXT NOT NULL,
                     lost_reported INTEGER NOT NULL DEFAULT 0);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?,
            SCHEMA_VERSION => {}
            newer => return Err(StoreError::Corrupt(format!("schema version {newer}"))),
        }
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn schema_version(&self) -> Result<i64, StoreError> {
        Ok(self
            .conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Records a session that just started under service instance `instance`.
    pub fn insert(
        &self,
        info: &SessionInfo,
        command: &str,
        instance: &str,
    ) -> Result<(), StoreError> {
        self.conn().execute(
            "INSERT INTO sessions(id, alias, workspace, command, state, started_at_ms, ended_at_ms, exit_code, daemon_instance)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                info.id.as_str(),
                info.alias.as_str(),
                info.workspace.to_string_lossy(),
                command,
                state_text(info.state),
                info.started_at_ms,
                info.ended_at_ms,
                info.exit_code,
                instance
            ],
        )?;
        Ok(())
    }

    pub fn set_alias(&self, id: &SessionId, alias: &Alias) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE sessions SET alias = ?2 WHERE id = ?1",
            params![id.as_str(), alias.as_str()],
        )?;
        Ok(())
    }

    pub fn mark_exited(
        &self,
        id: &SessionId,
        code: Option<i32>,
        at_ms: i64,
    ) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE sessions SET state = 'exited', exit_code = ?2, ended_at_ms = ?3 WHERE id = ?1 AND state = 'running'",
            params![id.as_str(), code, at_ms],
        )?;
        Ok(())
    }

    /// Marks running sessions of every other instance as lost and returns them.
    pub fn mark_lost_except(&self, instance: &str) -> Result<Vec<SessionInfo>, StoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut lost = query_infos(
            &tx,
            &format!(
                "SELECT {COLUMNS} FROM sessions WHERE state = 'running' AND daemon_instance <> ?1 ORDER BY started_at_ms, id"
            ),
            params![instance],
        )?;
        tx.execute(
            "UPDATE sessions SET state = 'lost' WHERE state = 'running' AND daemon_instance <> ?1",
            params![instance],
        )?;
        tx.commit()?;
        for info in &mut lost {
            info.state = SessionState::Lost;
        }
        Ok(lost)
    }

    /// Lost sessions not yet shown to the user; each is returned only once.
    pub fn take_unreported_lost(&self) -> Result<Vec<SessionInfo>, StoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let lost = query_infos(
            &tx,
            &format!(
                "SELECT {COLUMNS} FROM sessions WHERE state = 'lost' AND lost_reported = 0 ORDER BY started_at_ms, id"
            ),
            [],
        )?;
        tx.execute(
            "UPDATE sessions SET lost_reported = 1 WHERE state = 'lost' AND lost_reported = 0",
            [],
        )?;
        tx.commit()?;
        Ok(lost)
    }

    /// Sessions recorded by one service instance, oldest first.
    pub fn load_instance(&self, instance: &str) -> Result<Vec<SessionInfo>, StoreError> {
        query_infos(
            &self.conn(),
            &format!(
                "SELECT {COLUMNS} FROM sessions WHERE daemon_instance = ?1 ORDER BY started_at_ms, id"
            ),
            params![instance],
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;

    use super::*;

    fn info(hex: char, alias: &str, workspace: &str) -> SessionInfo {
        SessionInfo {
            id: SessionId::parse(&format!("ses_{}", hex.to_string().repeat(32))).unwrap(),
            alias: Alias::new(alias).unwrap(),
            workspace: PathBuf::from(workspace),
            state: SessionState::Running,
            started_at_ms: 1_000,
            ended_at_ms: None,
            exit_code: None,
        }
    }

    #[test]
    fn schema_version_is_one() {
        assert_eq!(
            Store::open_in_memory().unwrap().schema_version().unwrap(),
            1
        );
    }

    #[test]
    fn lost_sessions_are_marked_once_and_reported_once() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert(&info('a', "api", "C:/w"), "cmd.exe", "instance-a")
            .unwrap();
        store
            .insert(&info('b', "web", "C:/w"), "cmd.exe", "instance-a")
            .unwrap();
        store
            .insert(&info('c', "now", "C:/w"), "cmd.exe", "instance-b")
            .unwrap();
        let lost = store.mark_lost_except("instance-b").unwrap();
        assert_eq!(
            lost.iter().map(|s| s.alias.as_str()).collect::<Vec<_>>(),
            ["api", "web"]
        );
        assert!(lost.iter().all(|s| s.state == SessionState::Lost));
        assert!(store.mark_lost_except("instance-b").unwrap().is_empty());
        assert_eq!(store.take_unreported_lost().unwrap().len(), 2);
        assert!(store.take_unreported_lost().unwrap().is_empty());
        assert_eq!(
            store.load_instance("instance-b").unwrap()[0].state,
            SessionState::Running
        );
    }

    #[test]
    fn exited_sessions_are_not_marked_lost() {
        let store = Store::open_in_memory().unwrap();
        let s = info('a', "api", "C:/w");
        store.insert(&s, "cmd.exe", "instance-a").unwrap();
        store.mark_exited(&s.id, Some(3), 2_000).unwrap();
        assert!(store.mark_lost_except("instance-b").unwrap().is_empty());
        let loaded = &store.load_instance("instance-a").unwrap()[0];
        assert_eq!(
            (loaded.state, loaded.exit_code, loaded.ended_at_ms),
            (SessionState::Exited, Some(3), Some(2_000))
        );
    }

    #[test]
    fn turkish_workspace_path_round_trips() {
        let store = Store::open_in_memory().unwrap();
        let s = info('a', "ön-yüz", r"C:\projeler\ön-yüz çalışma");
        store.insert(&s, "cmd.exe", "i").unwrap();
        assert_eq!(store.load_instance("i").unwrap(), vec![s]);
    }

    #[test]
    fn rename_is_stored() {
        let store = Store::open_in_memory().unwrap();
        let s = info('a', "api", "C:/w");
        store.insert(&s, "cmd.exe", "i").unwrap();
        store
            .set_alias(&s.id, &Alias::new("backend").unwrap())
            .unwrap();
        let loaded = &store.load_instance("i").unwrap()[0];
        assert_eq!(
            (loaded.id.clone(), loaded.alias.as_str()),
            (s.id, "backend")
        );
    }
}
