//! Session records in SQLite: what ran, how it ended, and what a crash left behind (§3.1 item 4).

mod started;
pub(crate) use started::Had;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{Alias, Description, Layout, SessionId, SessionInfo, SessionState, workspace_key};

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

const SCHEMA_VERSION: i64 = 3;
const COLUMNS: &str =
    "id, alias, workspace, state, started_at_ms, ended_at_ms, exit_code, description,
     (SELECT starter FROM starters WHERE session = sessions.id),
     (SELECT home FROM starters WHERE session = sessions.id)";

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
    let description: Option<String> = row.get(7)?;
    let starter: Option<String> = row.get(8)?;
    let home: Option<String> = row.get(9)?;
    let info = (|| {
        let state = match state.as_str() {
            "running" => SessionState::Running,
            "exited" => SessionState::Exited,
            "lost" => SessionState::Lost,
            other => return Err(StoreError::Corrupt(format!("state {other}"))),
        };
        Ok(SessionInfo {
            id: SessionId::parse(&id).map_err(|_| StoreError::Corrupt(format!("id {id}")))?,
            alias: Alias::from_saved(&alias),
            workspace: PathBuf::from(workspace),
            state,
            started_at_ms: row.get(4)?,
            ended_at_ms: row.get(5)?,
            exit_code: row.get(6)?,
            description: description.and_then(|d| Description::new(&d).ok()),
            started_by: starter.and_then(|id| SessionId::parse(&id).ok()),
            home: home.map(PathBuf::from),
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
        // What is taken out of the file is overwritten in it.
        conn.execute_batch("PRAGMA secure_delete = ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::Corrupt(format!("schema version {version}")));
        }
        if version < 1 {
            conn.execute_batch(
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
            )?;
        }
        if version < 2 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE workspaces(
                     key TEXT PRIMARY KEY,
                     path TEXT NOT NULL,
                     layout_json TEXT NOT NULL,
                     updated_at_ms INTEGER NOT NULL);
                 PRAGMA user_version = 2;
                 COMMIT;",
            )?;
        }
        if version < 3 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE sessions ADD COLUMN description TEXT;
                 PRAGMA user_version = 3;
                 COMMIT;",
            )?;
        }
        // Beside the numbered versions: earlier ones open the file as before and know no places.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS places(key TEXT PRIMARY KEY, place INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS starters(
                 session TEXT PRIMARY KEY, starter TEXT NOT NULL, home TEXT);",
        )?;
        started::prepare(&conn)?;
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
        let conn = self.conn();
        // First, so that no session is ever here without it.
        if let Some(starter) = &info.started_by {
            let home = info.home.as_ref().map(|h| h.to_string_lossy());
            conn.execute(
                "INSERT OR REPLACE INTO starters(session, starter, home) VALUES (?1, ?2, ?3)",
                params![info.id.as_str(), starter.as_str(), home],
            )?;
        }
        conn.execute(
            "INSERT INTO sessions(id, alias, workspace, command, state, started_at_ms, ended_at_ms, exit_code, daemon_instance, description)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                info.id.as_str(),
                info.alias.as_str(),
                info.workspace.to_string_lossy(),
                command,
                state_text(info.state),
                info.started_at_ms,
                info.ended_at_ms,
                info.exit_code,
                instance,
                info.description.as_ref().map(Description::as_str)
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

    pub fn set_description(
        &self,
        id: &SessionId,
        description: Option<&Description>,
    ) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE sessions SET description = ?2 WHERE id = ?1",
            params![id.as_str(), description.map(Description::as_str)],
        )?;
        Ok(())
    }

    /// What the last session of this name in this folder was said to be for.
    pub fn last_description(
        &self,
        alias: &Alias,
        workspace: &Path,
    ) -> Result<Option<Description>, StoreError> {
        let key = workspace_key(workspace);
        let conn = self.conn();
        let mut query = conn.prepare(
            "SELECT workspace, description FROM sessions WHERE alias = ?1 ORDER BY rowid DESC",
        )?;
        let mut rows = query.query([alias.as_str()])?;
        while let Some(row) = rows.next()? {
            let folder: String = row.get(0)?;
            if workspace_key(Path::new(&folder)) == key {
                let last: Option<String> = row.get(1)?;
                return Ok(last.and_then(|d| Description::new(&d).ok()));
            }
        }
        Ok(None)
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

    /// Stores the layout of the workspace whose key is `key` (`workspace_key`).
    pub fn save_layout(
        &self,
        key: &str,
        path: &Path,
        layout: &Layout,
        at_ms: i64,
    ) -> Result<(), StoreError> {
        let json = serde_json::to_string(layout).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        self.conn().execute(
            "INSERT INTO workspaces(key, path, layout_json, updated_at_ms) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET path = excluded.path, layout_json = excluded.layout_json,
                 updated_at_ms = excluded.updated_at_ms",
            params![key, path.to_string_lossy(), json, at_ms],
        )?;
        Ok(())
    }

    /// Changes a stored layout. When its workspace was used last stays as it is.
    pub(crate) fn change_layout(&self, key: &str, layout: &Layout) -> Result<(), StoreError> {
        let json = serde_json::to_string(layout).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        self.conn().execute(
            "UPDATE workspaces SET layout_json = ?2 WHERE key = ?1",
            params![key, json],
        )?;
        Ok(())
    }

    pub fn load_layout(&self, key: &str) -> Result<Option<(PathBuf, Layout)>, StoreError> {
        let row = self
            .conn()
            .query_row(
                "SELECT path, layout_json FROM workspaces WHERE key = ?1",
                params![key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        row.map(|(path, json)| {
            let layout =
                serde_json::from_str(&json).map_err(|e| StoreError::Corrupt(e.to_string()))?;
            Ok((PathBuf::from(path), layout))
        })
        .transpose()
    }

    /// Forgets a workspace; nothing happens if it is not stored.
    pub fn delete_workspace(&self, key: &str) -> Result<(), StoreError> {
        let conn = self.conn();
        conn.execute("DELETE FROM workspaces WHERE key = ?1", params![key])?;
        conn.execute("DELETE FROM places WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Gives the stored workspaces among `keys` their places in this order; all others lose
    /// theirs.
    pub fn order_workspaces(&self, keys: &[String]) -> Result<(), StoreError> {
        let mut conn = self.conn();
        let change = conn.transaction()?;
        change.execute("DELETE FROM places", [])?;
        for (place, key) in (0_i64..).zip(keys) {
            change.execute(
                "INSERT OR IGNORE INTO places(key, place) SELECT key, ?2 FROM workspaces WHERE key = ?1",
                params![key, place],
            )?;
        }
        change.commit()?;
        Ok(())
    }

    /// The places given by `order_workspaces`, by key.
    pub fn places(&self) -> Result<HashMap<String, u32>, StoreError> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT key, place FROM places")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stored workspaces with the time they last changed, most recent first.
    pub fn list_workspaces(&self) -> Result<Vec<(PathBuf, i64)>, StoreError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT path, updated_at_ms FROM workspaces ORDER BY updated_at_ms DESC, key",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((PathBuf::from(r.get::<_, String>(0)?), r.get::<_, i64>(1)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
    use crate::SplitDir;

    fn info(hex: char, alias: &str, workspace: &str) -> SessionInfo {
        SessionInfo {
            id: SessionId::parse(&format!("ses_{}", hex.to_string().repeat(32))).unwrap(),
            alias: Alias::new(alias).unwrap(),
            workspace: PathBuf::from(workspace),
            state: SessionState::Running,
            started_at_ms: 1_000,
            ended_at_ms: None,
            exit_code: None,
            description: None,
            started_by: None,
            home: None,
        }
    }

    /// Earlier versions allowed names with invisible characters. They must not keep the service
    /// from starting.
    #[test]
    fn a_saved_name_that_is_not_allowed_any_more_is_cleaned() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert(&info('a', "api", "C:/w"), "cmd.exe", "instance-a")
            .unwrap();
        let hidden = "api\u{202e}yedek";
        let set = store
            .conn()
            .execute("UPDATE sessions SET alias = ?1", params![hidden]);
        assert_eq!(set.unwrap(), 1);
        let lost = store.mark_lost_except("instance-b").unwrap();
        assert_eq!(lost[0].alias.as_str(), "api-yedek");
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

    /// `adapter-13` G-12: an instance that started nothing leaves no trace and does not count.
    #[test]
    fn what_ran_in_the_last_instance_is_told_from_what_is_left_from_longer_ago() {
        let store = Store::open_in_memory().unwrap();
        for (id, instance) in [('a', "first"), ('b', "second"), ('c', "now")] {
            let session = info(id, "api", "C:/w");
            store.insert(&session, "[null]", instance).unwrap();
        }
        let last = |id, now| store.ran_last(&info(id, "api", "C:/w").id, now).unwrap();
        assert_eq!(
            ['a', 'b', 'c'].map(|id| last(id, "now")),
            [false, true, false]
        );
        assert_eq!(
            ['a', 'b', 'c'].map(|id| last(id, "next")),
            [false, false, true]
        );
    }

    /// `adapter-13` G-11: a plain `weavr` opens the workspace that was used last.
    #[test]
    fn a_changed_layout_is_no_use_of_its_workspace() {
        let store = Store::open_in_memory().unwrap();
        let (one, two) = (
            Layout::new(None),
            Layout::new(Some(info('a', "api", "C:/w").id)),
        );
        store.save_layout("w", Path::new("C:/w"), &one, 1).unwrap();
        store.save_layout("x", Path::new("C:/x"), &one, 2).unwrap();
        let before = store.list_workspaces().unwrap();
        store.change_layout("w", &two).unwrap();
        store.change_layout("none", &two).unwrap();
        assert_eq!(store.list_workspaces().unwrap(), before);
        assert_eq!(store.load_layout("w").unwrap().unwrap().1, two);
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

    #[test]
    fn version_1_database_is_upgraded_without_losing_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("weavr.db");
        let s = info('a', "api", "C:/w");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions(id TEXT PRIMARY KEY, alias TEXT NOT NULL, workspace TEXT NOT NULL,
                     command TEXT NOT NULL, state TEXT NOT NULL, started_at_ms INTEGER NOT NULL,
                     ended_at_ms INTEGER, exit_code INTEGER, daemon_instance TEXT NOT NULL,
                     lost_reported INTEGER NOT NULL DEFAULT 0);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions(id, alias, workspace, command, state, started_at_ms, daemon_instance)
                 VALUES (?1, 'api', 'C:/w', 'cmd.exe', 'running', 1000, 'i')",
                [s.id.as_str()],
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 3);
        assert_eq!(store.load_instance("i").unwrap(), vec![s]);
        assert!(store.list_workspaces().unwrap().is_empty());
    }

    #[test]
    fn version_2_database_is_upgraded_without_losing_sessions_or_layouts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("weavr.db");
        let s = info('a', "api", "C:/w");
        {
            let store = Store::open(&path).unwrap();
            store.insert(&s, "cmd.exe", "i").unwrap();
            store
                .save_layout("c:/w", Path::new("C:/w"), &Layout::new(None), 5)
                .unwrap();
            let conn = store.conn();
            let _ = conn.execute("ALTER TABLE sessions DROP COLUMN description", []);
            conn.execute_batch("PRAGMA user_version = 2").unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 3);
        assert_eq!(store.load_instance("i").unwrap(), vec![s]);
        assert_eq!(store.list_workspaces().unwrap().len(), 1);
    }

    /// Earlier versions kept command lines in words that cannot be told apart, and left the
    /// bytes of forgotten ones in the file.
    #[test]
    fn command_lines_of_earlier_versions_leave_the_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("weavr.db");
        let kept = r#"["claude","--append-system-prompt","lemur-43"]"#;
        {
            let store = Store::open(&path).unwrap();
            let conn = store.conn();
            conn.execute_batch(
                "PRAGMA secure_delete = OFF; PRAGMA application_id = 0;
                 DROP TABLE IF EXISTS conversations;",
            )
            .unwrap();
            drop(conn);
            let command = |hex, text: &str| {
                let session = info(hex, "api", "C:/w");
                store.insert(&session, text, "i").unwrap();
                session.id
            };
            command('a', "claude --append-system-prompt zebra-17");
            // Long enough that what is written over it does not reach its beginning.
            let long = format!(r#"["claude","otter-29","{}"]"#, "x".repeat(300));
            let forgotten = command('b', &long);
            command('c', kept);
            let conn = store.conn();
            let empty = "UPDATE sessions SET command = '' WHERE id = ?1";
            conn.execute(empty, [forgotten.as_str()]).unwrap();
        }
        let holds = |word: &str| {
            let bytes = std::fs::read(&path).unwrap();
            bytes.windows(word.len()).any(|w| w == word.as_bytes())
        };
        assert!(holds("zebra-17") && holds("otter-29"));
        let store = Store::open(&path).unwrap();
        assert!(!holds("zebra-17"), "in words");
        assert!(!holds("otter-29"), "forgotten, but still in the file");
        assert_eq!(store.load_instance("i").unwrap().len(), 3);
        let id = info('c', "api", "C:/w").id;
        assert_eq!(store.started(&id).unwrap().unwrap().1, kept);
        // No second file that would keep old pages while the service runs.
        let conn = store.conn();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
    }

    #[test]
    fn layout_is_saved_and_loaded_by_key() {
        let store = Store::open_in_memory().unwrap();
        let mut layout = Layout::new(None);
        let first = layout.active().unwrap().focus;
        layout.split(first, SplitDir::SideBySide).unwrap();
        let path = PathBuf::from(r"C:\Projeler\Ön-Yüz");
        store
            .save_layout("c:/projeler/ön-yüz", &path, &layout, 5)
            .unwrap();
        assert_eq!(
            store.load_layout("c:/projeler/ön-yüz").unwrap(),
            Some((path.clone(), layout.clone()))
        );
        assert_eq!(store.load_layout("c:/yok").unwrap(), None);
        let mut changed = layout.clone();
        changed.new_tab("2");
        store
            .save_layout("c:/projeler/ön-yüz", &path, &changed, 6)
            .unwrap();
        assert_eq!(
            store.load_layout("c:/projeler/ön-yüz").unwrap(),
            Some((path, changed))
        );
    }

    #[test]
    fn workspaces_keep_the_places_their_owner_gave_them() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("weavr.db");
        let layout = Layout::new(None);
        let keys = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let store = Store::open(&file).unwrap();
        for (at, name) in (0..).zip(["a", "b", "c"]) {
            store
                .save_layout(name, Path::new(name), &layout, at)
                .unwrap();
        }
        assert!(store.places().unwrap().is_empty());
        store
            .order_workspaces(&keys(&["c", "unknown", "a", "c"]))
            .unwrap();
        // Used again, and after a restart, each stays where it is.
        store.save_layout("a", Path::new("a"), &layout, 9).unwrap();
        drop(store);
        let store = Store::open(&file).unwrap();
        let places = store.places().unwrap();
        assert_eq!(places.len(), 2, "{places:?}");
        assert!(places["c"] < places["a"]);
        store.delete_workspace("c").unwrap();
        assert_eq!(store.places().unwrap().len(), 1);
        store.order_workspaces(&keys(&["b"])).unwrap();
        assert!(store.places().unwrap().contains_key("b"));
        // The build before this one refuses a file with a version it does not know.
        assert_eq!(store.schema_version().unwrap(), 3);
    }

    #[test]
    fn workspaces_are_listed_newest_first() {
        let store = Store::open_in_memory().unwrap();
        let layout = Layout::new(None);
        store
            .save_layout("a", Path::new("C:/a"), &layout, 10)
            .unwrap();
        store
            .save_layout("b", Path::new("C:/b"), &layout, 20)
            .unwrap();
        assert_eq!(
            store.list_workspaces().unwrap(),
            vec![(PathBuf::from("C:/b"), 20), (PathBuf::from("C:/a"), 10)]
        );
    }
}
