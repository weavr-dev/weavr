//! Grants at the device that owns the sessions (`policy-1`, R-2): the local service makes and
//! takes back grants for its own sessions and keeps a copy of them (D-8), which it checks before
//! it runs anything for someone else (K6).
//!
//! Only a person may do this (OQ-19, R-3): a request from a process descended from one of the
//! service's own sessions (an agent in a pane, say) is refused, whatever it claims.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::account;
use crate::ipc::{Caller, Response};
use crate::paths::StatePaths;
use crate::remote::{Method, Remote, RemoteError};

/// Why the caller may not change grants or pass gates.
pub fn person_check(caller: Caller, session_pids: &[u32]) -> Result<(), &'static str> {
    let Some(pid) = caller.pid else {
        return Err("caller_unverified");
    };
    // The session job (or, outside Windows, the sessions' environment mark) catches what the
    // process tree cannot: a program whose parent already exited (review I-1).
    match crate::platform::started_from_session(pid) {
        Some(true) => return Err("refused_from_session"),
        Some(false) => {}
        // The caller waits for the reply, so its record can always be read; not being able to
        // means something is off (fails closed).
        None => return Err("caller_unverified"),
    }
    let table = weavr_adapter::process_table().map_err(|_| "caller_unverified")?;
    if descends_from(&table, pid, session_pids) {
        Err("refused_from_session")
    } else {
        Ok(())
    }
}

/// Whether `pid` is one of `roots` or runs below one of them.
pub fn descends_from(table: &[weavr_adapter::ProcInfo], pid: u32, roots: &[u32]) -> bool {
    let mut current = pid;
    // A bounded walk: parent ids can be reused and even form a loop.
    for _ in 0..64 {
        if roots.contains(&current) {
            return true;
        }
        match table.iter().find(|p| p.pid == current) {
            Some(p) if p.parent != 0 && p.parent != current => current = p.parent,
            _ => return false,
        }
    }
    false
}

fn copy_file(paths: &StatePaths) -> PathBuf {
    paths.root.join("grants.json")
}

/// The device's copy of the grants it made (D-8).
pub fn local_copy(paths: &StatePaths) -> Vec<Value> {
    std::fs::read(copy_file(paths))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Drops the copies of grants for sessions that ended, once the relay was told: their grants
/// are void there and never come back (WR-SEC-02).
pub fn forget_sessions(paths: &StatePaths, ended: &[String]) {
    if ended.is_empty() {
        return;
    }
    let kept: Vec<Value> = local_copy(paths)
        .into_iter()
        .filter(|g| {
            !g["session_id"]
                .as_str()
                .is_some_and(|s| ended.iter().any(|e| e == s))
        })
        .collect();
    save_copy(paths, &kept);
}

fn save_copy(paths: &StatePaths, grants: &[Value]) {
    if let Ok(bytes) = serde_json::to_vec_pretty(grants) {
        let _ = crate::ipc::transport::write_private_file(&copy_file(paths), &bytes);
    }
}

fn remote_error(e: RemoteError) -> Response {
    let code = match e {
        RemoteError::Unauthorized => "server:unauthenticated".to_owned(),
        RemoteError::Unreachable(_) => "server:unreachable".to_owned(),
        RemoteError::Failed(_, code) => format!("server:{code}"),
    };
    Response::Error { code }
}

/// The logged-in account's relay and credential.
fn relay(paths: &StatePaths) -> Result<(Remote, String), Response> {
    let not_logged_in = || Response::Error {
        code: "not_logged_in".into(),
    };
    let current = account::load(paths).ok_or_else(not_logged_in)?;
    let credential = account::credential(&current).ok_or_else(not_logged_in)?;
    Ok((Remote::new(&current.server), credential))
}

pub struct NewGrant<'a> {
    pub grantee: &'a str,
    pub session_id: &'a str,
    pub session_alias: &'a str,
    pub capabilities: &'a [String],
    pub duration_secs: i64,
    pub team: Option<&'a str>,
}

pub fn create(paths: &StatePaths, runtime: &tokio::runtime::Handle, g: &NewGrant<'_>) -> Response {
    let (remote, credential) = match relay(paths) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let body = json!({
        "grantee": g.grantee, "session_id": g.session_id, "session_alias": g.session_alias,
        "capabilities": g.capabilities, "duration_secs": g.duration_secs, "team_id": g.team,
    });
    match runtime.block_on(remote.api(Method::POST, "/api/grants", &credential, body)) {
        Ok(grant) => {
            let mut copy = local_copy(paths);
            copy.push(grant.clone());
            save_copy(paths, &copy);
            Response::Json { value: grant }
        }
        Err(e) => remote_error(e),
    }
}

pub fn revoke(
    paths: &StatePaths,
    runtime: &tokio::runtime::Handle,
    grant_id: &str,
    capability: Option<&str>,
) -> Response {
    // It goes into a URL: only a grant id's own characters (review).
    let well_formed = grant_id.strip_prefix("grt_").is_some_and(|rest| {
        !rest.is_empty() && rest.len() <= 48 && rest.chars().all(|c| c.is_ascii_hexdigit())
    });
    if !well_formed {
        return Response::NotFound;
    }
    let (remote, credential) = match relay(paths) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let body = capability.map_or(Value::Null, |c| json!({"capability": c}));
    let path = format!("/api/grants/{grant_id}");
    match runtime.block_on(remote.api(Method::DELETE, &path, &credential, body)) {
        Ok(_) => {
            // The copy only narrows here; the relay's answer is the truth for what is left.
            let copy: Vec<Value> = local_copy(paths)
                .into_iter()
                .filter(|g| capability.is_some() || g["id"] != grant_id)
                .collect();
            save_copy(paths, &copy);
            Response::Json { value: Value::Null }
        }
        Err(e) => remote_error(e),
    }
}

pub fn revoke_session(
    paths: &StatePaths,
    runtime: &tokio::runtime::Handle,
    session_id: &str,
) -> Response {
    let (remote, credential) = match relay(paths) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let body = json!({"session_id": session_id});
    match runtime.block_on(remote.api(Method::POST, "/api/grants/revoke", &credential, body)) {
        Ok(_) => {
            let copy: Vec<Value> = local_copy(paths)
                .into_iter()
                .filter(|g| g["session_id"] != session_id)
                .collect();
            save_copy(paths, &copy);
            Response::Json { value: Value::Null }
        }
        Err(e) => remote_error(e),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn p(pid: u32, parent: u32) -> weavr_adapter::ProcInfo {
        weavr_adapter::ProcInfo {
            pid,
            parent,
            name: "x".into(),
            command_line: String::new(),
        }
    }

    #[test]
    fn a_process_below_a_session_is_not_a_person() {
        // session 10 → shell 11 → agent 12 → weavr 13; a terminal 20 → weavr 21 elsewhere.
        let table = [
            p(10, 1),
            p(11, 10),
            p(12, 11),
            p(13, 12),
            p(20, 1),
            p(21, 20),
        ];
        assert!(descends_from(&table, 13, &[10]));
        assert!(descends_from(&table, 10, &[10]));
        assert!(!descends_from(&table, 21, &[10]));
        // Unknown processes and parent loops end the walk without a match.
        assert!(!descends_from(&table, 99, &[10]));
        let looped = [p(5, 6), p(6, 5)];
        assert!(!descends_from(&looped, 5, &[10]));
    }

    #[test]
    fn ended_sessions_leave_the_local_copy() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        paths.ensure_root().unwrap();
        save_copy(
            &paths,
            &[
                json!({"id": "grt_1", "session_id": "ses_a"}),
                json!({"id": "grt_2", "session_id": "ses_b"}),
            ],
        );
        forget_sessions(&paths, &["ses_a".to_owned()]);
        let left: Vec<Value> = local_copy(&paths);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0]["id"], "grt_2");
    }

    #[test]
    fn without_a_known_caller_nothing_is_allowed() {
        assert_eq!(
            person_check(Caller { pid: None }, &[]),
            Err("caller_unverified")
        );
    }
}
