//! What was started in the sessions, and the conversations their AI tools had. A command line may
//! hold what is nobody's business: once it is forgotten it is in the file no more. The name of a
//! conversation stays, so that it is not used twice.

use std::path::PathBuf;

use rusqlite::{Connection, params};

use super::{COLUMNS, Store, StoreError, row_to_info};
use crate::{Layout, OpenTool, Provider, SessionId, SessionInfo};

/// In the header of a file that was written anew without what earlier versions left in it.
const CLEAN: i64 = 0x5765_6176;

/// An older version leaves the tables alone and still reads the rest, so the schema version stays.
pub(super) fn prepare(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS conversations(
             session TEXT NOT NULL,
             name TEXT NOT NULL,
             seen_ms INTEGER,
             PRIMARY KEY(session, name));
         CREATE TABLE IF NOT EXISTS open_tools(
             session TEXT PRIMARY KEY,
             provider TEXT NOT NULL,
             conversation TEXT,
             folder TEXT);
         CREATE TABLE IF NOT EXISTS open_tool_starts(
             session TEXT PRIMARY KEY,
             config TEXT,
             job TEXT);",
    )?;
    let mark: i64 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    if mark == CLEAN {
        return Ok(());
    }
    // Command lines from before they were lists cannot be read, so nothing needs them.
    conn.execute(
        "UPDATE sessions SET command = '' WHERE command <> '' AND
             CASE WHEN json_valid(command) THEN json_type(command) <> 'array' ELSE 1 END",
        [],
    )?;
    // Without room for that on the disk, the next start tries again.
    if conn.execute_batch("VACUUM;").is_ok() {
        conn.execute_batch(&format!("PRAGMA application_id = {CLEAN};"))?;
    }
    Ok(())
}

/// One session, as far as its conversations go.
pub(crate) struct Had {
    pub id: SessionId,
    pub folder: PathBuf,
    /// Empty once it was forgotten.
    pub command: String,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub instance: String,
    /// The names that were written down, and when the tool was seen to have it open; the last
    /// one it was seen with comes last.
    pub names: Vec<(String, Option<i64>)>,
    /// The one that is open in the tool that runs in it, or did when it ended.
    pub open: Option<String>,
}

impl Store {
    /// A session and what was started in it, as `insert` was told.
    pub fn started(&self, id: &SessionId) -> Result<Option<(SessionInfo, String)>, StoreError> {
        let conn = self.conn();
        let mut query = conn.prepare(&format!(
            "SELECT {COLUMNS}, command FROM sessions WHERE id = ?1"
        ))?;
        let mut rows = query.query([id.as_str()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some((row_to_info(row)??, row.get(10)?)))
    }

    /// Whether a session is of the last instance before `now` that started any.
    pub(crate) fn ran_last(&self, id: &SessionId, now: &str) -> Result<bool, StoreError> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND daemon_instance =
                 (SELECT daemon_instance FROM sessions WHERE daemon_instance <> ?2
                  ORDER BY rowid DESC LIMIT 1))",
            [id.as_str(), now],
            |r| r.get(0),
        )?)
    }

    /// Whoever `old` started was started by `new` from now on.
    pub(crate) fn set_starter(&self, old: &SessionId, new: &SessionId) -> Result<(), StoreError> {
        self.conn().execute(
            "UPDATE starters SET starter = ?2 WHERE starter = ?1",
            [old.as_str(), new.as_str()],
        )?;
        Ok(())
    }

    /// The last `most` sessions, the newest first.
    pub(crate) fn had(&self, most: u32) -> Result<Vec<Had>, StoreError> {
        let conn = self.conn();
        let mut query = conn.prepare(
            "SELECT s.id, s.workspace, s.command, s.started_at_ms, s.ended_at_ms,
                    s.daemon_instance, c.name, c.seen_ms, t.conversation
             FROM (SELECT rowid AS number, * FROM sessions ORDER BY rowid DESC LIMIT ?1) s
             LEFT JOIN conversations c ON c.session = s.id
             LEFT JOIN open_tools t ON t.session = s.id
             ORDER BY s.number DESC, c.seen_ms",
        )?;
        let mut rows = query.query([most])?;
        let mut out: Vec<Had> = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let Ok(id) = SessionId::parse(&id) else {
                continue;
            };
            let name: Option<String> = row.get(6)?;
            let name = name.zip(Some(row.get(7)?));
            match out.last_mut() {
                Some(last) if last.id == id => last.names.extend(name),
                _ => out.push(Had {
                    id,
                    folder: PathBuf::from(row.get::<_, String>(1)?),
                    command: row.get(2)?,
                    started_at_ms: row.get(3)?,
                    ended_at_ms: row.get(4)?,
                    instance: row.get(5)?,
                    names: name.into_iter().collect(),
                    open: row.get(8)?,
                }),
            }
        }
        Ok(out)
    }

    /// The sessions that ended and whose command line is still here.
    pub(crate) fn ended_commands(&self) -> Result<Vec<(SessionId, String)>, StoreError> {
        let conn = self.conn();
        let mut query = conn.prepare(
            "SELECT id, command FROM sessions WHERE state <> 'running' AND command <> ''",
        )?;
        let mut rows = query.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if let Ok(id) = SessionId::parse(&id) {
                out.push((id, row.get(1)?));
            }
        }
        Ok(out)
    }

    /// The layouts of all workspaces.
    pub(crate) fn layouts(&self) -> Result<Vec<Layout>, StoreError> {
        let conn = self.conn();
        let mut query = conn.prepare("SELECT layout_json FROM workspaces")?;
        let mut rows = query.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let json: String = row.get(0)?;
            let layout = serde_json::from_str(&json);
            out.push(layout.map_err(|e| StoreError::Corrupt(e.to_string()))?);
        }
        Ok(out)
    }

    /// Forgets what was started in these sessions, all or none; what stays is the name of the
    /// conversation that it gave, if any.
    pub(crate) fn forget_commands(
        &self,
        sessions: &[(SessionId, Option<String>)],
    ) -> Result<(), StoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (id, name) in sessions {
            if let Some(name) = name {
                tx.execute(
                    "INSERT OR IGNORE INTO conversations(session, name) VALUES (?1, ?2)",
                    params![id.as_str(), name],
                )?;
            }
            tx.execute(
                "UPDATE sessions SET command = '' WHERE id = ?1",
                [id.as_str()],
            )?;
            tx.execute("DELETE FROM open_tools WHERE session = ?1", [id.as_str()])?;
            tx.execute(
                "DELETE FROM open_tool_starts WHERE session = ?1",
                [id.as_str()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Which tool runs in a session now, and what it has open.
    pub(crate) fn saw_tool(
        &self,
        id: &SessionId,
        tool: Option<&OpenTool>,
        at_ms: i64,
    ) -> Result<(), StoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM open_tools WHERE session = ?1", [id.as_str()])?;
        tx.execute(
            "DELETE FROM open_tool_starts WHERE session = ?1",
            [id.as_str()],
        )?;
        if let Some(tool) = tool {
            let folder = tool.folder.as_ref().map(|f| f.to_string_lossy());
            tx.execute(
                "INSERT INTO open_tools(session, provider, conversation, folder)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id.as_str(), tool.provider.id(), tool.conversation, folder],
            )?;
            let config = tool.config.as_ref().map(|f| f.to_string_lossy());
            tx.execute(
                "INSERT INTO open_tool_starts(session, config, job) VALUES (?1, ?2, ?3)",
                params![id.as_str(), config, tool.job],
            )?;
        }
        if let Some(name) = tool.and_then(|t| t.conversation.as_ref()) {
            tx.execute(
                "INSERT INTO conversations(session, name, seen_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT(session, name) DO UPDATE SET seen_ms = excluded.seen_ms",
                params![id.as_str(), name, at_ms],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The tool that ran in a session when it was last looked at.
    pub(crate) fn open_tool(&self, id: &SessionId) -> Result<Option<OpenTool>, StoreError> {
        let conn = self.conn();
        let mut query = conn.prepare(
            "SELECT t.provider, t.conversation, t.folder, s.config, s.job FROM open_tools t
                 LEFT JOIN open_tool_starts s ON s.session = t.session WHERE t.session = ?1",
        )?;
        let mut rows = query.query([id.as_str()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let (provider, folder): (String, Option<String>) = (row.get(0)?, row.get(2)?);
        let conversation = row.get(1)?;
        let (config, job): (Option<String>, Option<String>) = (row.get(3)?, row.get(4)?);
        let provider = Provider::ALL.into_iter().find(|p| p.id() == provider);
        Ok(provider.map(|provider| OpenTool {
            provider,
            conversation,
            folder: folder.map(PathBuf::from),
            config: config.map(PathBuf::from),
            job,
        }))
    }
}
