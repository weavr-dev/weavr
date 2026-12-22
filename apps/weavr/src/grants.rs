//! Grants at the device that owns the sessions (`policy-1`, R-2): the local service makes and
//! takes back grants for its own sessions and keeps a copy of them (D-8), which it checks before
//! it runs anything for someone else (K6).
//!
//! Only a person may do this (OQ-19, R-3): a request from a process descended from one of the
//! service's own sessions (an agent in a pane, say) is refused, whatever it claims.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use weavr_policy::{ApprovalMode, Capability, Length, Scope};

use crate::account;
use crate::credentials;
use crate::ipc::{Caller, RelayError, Response};
use crate::paths::StatePaths;
use crate::relay::{Method, Relay};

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
    let table = crate::platform::processes().map_err(|_| "caller_unverified")?;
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

/// A grant this device made, as its owner confirmed it. The relay's reply adds only the ids
/// and the team's name: a relay that answered with a wider scope, a later end or another mode
/// changes nothing here (`policy-2` P-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub id: String,
    #[serde(default)]
    pub team_id: String,
    /// The team's name, for people.
    #[serde(default)]
    pub team: String,
    /// Login; `None`: everyone on the team.
    #[serde(default)]
    pub grantee: Option<String>,
    /// Missing in copies from before `policy-2`, which name a session.
    #[serde(default)]
    pub scope: Option<Scope>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The session's or workspace's name.
    #[serde(default)]
    pub session_alias: String,
    /// Which workspace, by its key here. Never sent (P-6).
    #[serde(default)]
    pub workspace: Option<String>,
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub approval_mode: ApprovalMode,
    #[serde(default)]
    pub expires_at: Option<String>,
    /// No end; said on its own so that a missing end never means one.
    #[serde(default)]
    pub unlimited: bool,
}

impl Held {
    pub fn scope(&self) -> Option<Scope> {
        let session = || self.session_id.clone().map(Scope::Session);
        self.scope.clone().or_else(session)
    }

    /// Whether it has not run out at `now`, an ISO 8601 UTC time.
    pub fn holds(&self, now: &str) -> bool {
        self.unlimited || self.expires_at.as_deref().is_some_and(|end| end > now)
    }

    pub fn allows(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }

    /// Whether it reaches a session of this device, by the rule the relay uses too.
    pub fn reaches(&self, session: &str, workspace_key: &str) -> bool {
        let Some(scope) = self.scope() else {
            return false;
        };
        let here = self.workspace.as_deref() == Some(workspace_key);
        let id = match &scope {
            Scope::Workspace(id) if here => Some(id.clone()),
            _ => None,
        };
        let grant = weavr_policy::Grant {
            id: String::new(),
            team_id: String::new(),
            owner_account_id: String::new(),
            owner_device_id: "here".into(),
            grantee_account_id: None,
            scope,
            capabilities: Vec::new(),
            mode: self.approval_mode,
            expires_at: None,
            revoked: false,
            voided: false,
        };
        grant.reaches(&weavr_policy::Place {
            session_id: session,
            workspace_id: id.as_deref(),
            device_id: Some("here"),
        })
    }

    /// Whether `other` is for the same people and the same place.
    fn same_target(&self, other: &Held) -> bool {
        let person = |h: &Held| h.grantee.as_deref().map(str::to_lowercase);
        person(self) == person(other)
            && self.team_id == other.team_id
            && self.scope() == other.scope()
    }

    /// Whether it allows something `other` does not: more, longer, or with fewer questions.
    fn wider_than(&self, other: &Held) -> bool {
        let longer = match (self.unlimited, other.unlimited) {
            (_, true) => false,
            (true, false) => true,
            (false, false) => self.expires_at > other.expires_at,
        };
        longer
            || self.capabilities.iter().any(|c| !other.allows(*c))
            || (self.approval_mode != ApprovalMode::Manual
                && other.approval_mode == ApprovalMode::Manual)
    }
}

/// The device's copy of the grants it made (D-8). An entry it cannot read grants nothing.
pub fn local_copy(paths: &StatePaths) -> Vec<Held> {
    let entries: Vec<Value> = std::fs::read(copy_file(paths))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    entries
        .into_iter()
        .filter_map(|e| serde_json::from_value(e).ok())
        .collect()
}

pub fn now() -> String {
    crate::output::iso8601_utc(crate::conversation::now_ms())
}

/// Drops the copies of grants for sessions that ended, once the relay was told: their grants
/// are void there and never come back (WR-SEC-02). Wider grants do not end with a session.
pub fn forget_sessions(paths: &StatePaths, ended: &[String]) {
    if ended.is_empty() {
        return;
    }
    keep(
        paths,
        |g| !matches!(g.scope(), Some(Scope::Session(id)) if ended.contains(&id)),
    );
}

/// Drops every copy: this computer left its account, and its grants ended there.
pub fn forget_all(paths: &StatePaths) {
    let _ = std::fs::remove_file(copy_file(paths));
}

fn keep(paths: &StatePaths, wanted: impl Fn(&Held) -> bool) {
    change_copy(paths, |copy| copy.retain(|g| wanted(g)));
}

/// Reads, changes and writes the copy as one step: requests are handled side by side.
fn change_copy(paths: &StatePaths, change: impl FnOnce(&mut Vec<Held>)) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut copy = local_copy(paths);
    change(&mut copy);
    if let Ok(bytes) = serde_json::to_vec_pretty(&copy) {
        let _ = crate::ipc::transport::write_private_file(&copy_file(paths), &bytes);
    }
}

fn relay_error(e: RelayError) -> Response {
    let code = match e {
        RelayError::Unauthorized => "server:unauthenticated".to_owned(),
        RelayError::Unreachable(_) => "server:unreachable".to_owned(),
        RelayError::Failed(_, code) => format!("server:{code}"),
    };
    Response::Error { code }
}

/// The logged-in account's relay and credential.
fn relay(paths: &StatePaths) -> Result<(Relay, String), Response> {
    let refusal = |code: &str| Response::Error { code: code.into() };
    let current = account::load(paths).ok_or_else(|| refusal("not_logged_in"))?;
    let credential =
        credentials::credential(&current).ok_or_else(|| refusal("credential_missing"))?;
    Ok((Relay::new(&current.server), credential))
}

/// What the owner confirmed.
pub struct NewGrant {
    /// Login; `None`: everyone on the team.
    pub grantee: Option<String>,
    pub scope: Scope,
    /// The workspace's key when it is a workspace's grant.
    pub workspace: Option<String>,
    /// The session's or workspace's name.
    pub alias: String,
    pub capabilities: Vec<Capability>,
    pub length: Length,
    pub mode: ApprovalMode,
    pub team: Option<String>,
}

impl NewGrant {
    /// The request. What a relay from before `policy-2` can grant is asked in its words; for
    /// the rest `scope` replaces `session_id`, which such a relay refuses instead of granting
    /// something else.
    fn body(&self) -> Value {
        let mut body = json!({
            "session_alias": self.alias, "capabilities": self.capabilities, "team_id": self.team,
        });
        match (&self.grantee, &self.scope, self.length, self.mode) {
            (Some(who), Scope::Session(id), Length::Secs(secs), ApprovalMode::Manual) => {
                body["grantee"] = json!(who);
                body["session_id"] = json!(id);
                body["duration_secs"] = json!(secs);
            }
            (who, scope, length, mode) => {
                match who {
                    Some(who) => body["grantee"] = json!(who),
                    None => body["everyone"] = json!(true),
                }
                match length {
                    Length::Secs(secs) => body["duration_secs"] = json!(secs),
                    Length::Unlimited => body["unlimited"] = json!(true),
                }
                body["scope"] = json!(scope);
                body["approval_mode"] = json!(mode);
            }
        }
        body
    }

    /// The copy to keep: what was confirmed, under the ids the relay gave it.
    fn held(&self, reply: &Value) -> Held {
        let text = |key: &str| reply[key].as_str().unwrap_or_default().to_owned();
        let now = crate::conversation::now_ms();
        Held {
            id: text("id"),
            team_id: text("team_id"),
            team: text("team"),
            grantee: self.grantee.clone(),
            session_id: match &self.scope {
                Scope::Session(id) => Some(id.clone()),
                _ => None,
            },
            scope: Some(self.scope.clone()),
            session_alias: self.alias.clone(),
            workspace: self.workspace.clone(),
            capabilities: weavr_policy::normalize(&self.capabilities),
            approval_mode: self.mode,
            expires_at: match self.length {
                Length::Secs(s) => Some(crate::output::iso8601_utc(now + s.saturating_mul(1000))),
                Length::Unlimited => None,
            },
            unlimited: self.length == Length::Unlimited,
        }
    }
}

/// The id a workspace is shared under: random, the same for every grant of it, and gone with
/// the last one. It says nothing about the folder (P-6).
pub fn workspace_scope(paths: &StatePaths, key: &str) -> Scope {
    let known = local_copy(paths).into_iter().find_map(|g| {
        let here = g.workspace.as_deref() == Some(key);
        g.scope()
            .filter(|s| here && matches!(s, Scope::Workspace(_)))
    });
    known.unwrap_or_else(|| Scope::Workspace(crate::conversation::new_id("wsp")))
}

pub fn create(paths: &StatePaths, runtime: &tokio::runtime::Handle, g: &NewGrant) -> Response {
    let (remote, credential) = match relay(paths) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let reply = remote.api(Method::POST, "/api/grants", &credential, g.body());
    let mut grant = match runtime.block_on(reply) {
        Ok(grant) => grant,
        // The body could not be read there: a relay that does not know this kind of grant.
        Err(RelayError::Failed(422, _)) => {
            return Response::Error {
                code: "server:unsupported".into(),
            };
        }
        Err(e) => return relay_error(e),
    };
    let held = g.held(&grant);
    // What was said last holds: an earlier grant for the same people and place that allows
    // more does not stay beside it.
    let now = now();
    let earlier: Vec<String> = local_copy(paths)
        .into_iter()
        .filter(|old| old.holds(&now) && old.same_target(&held) && old.wider_than(&held))
        .map(|old| old.id)
        .collect();
    change_copy(paths, |copy| copy.push(held.clone()));
    for id in earlier {
        if let Response::Error { code } = revoke(paths, runtime, &id, None)
            && code != "server:not_found"
        {
            tracing::warn!(code, "an earlier, wider grant could not be taken back");
            return Response::Error {
                code: "earlier_grant_kept".into(),
            };
        }
    }
    if let (Some(shown), Value::Object(said)) = (grant.as_object_mut(), json!(held)) {
        shown.extend(said.into_iter().filter(|(key, _)| key != "workspace"));
    }
    Response::Json { value: grant }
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
            let taken = capability.and_then(Capability::parse);
            change_copy(paths, |copy| {
                for g in copy.iter_mut().filter(|g| g.id == grant_id) {
                    g.capabilities.retain(|c| taken.is_some_and(|t| *c != t));
                }
                copy.retain(|g| !g.capabilities.is_empty());
            });
            Response::Json { value: Value::Null }
        }
        Err(e) => {
            // It ended there already (its time, the team's policy): not in force here either.
            if matches!(&e, RelayError::Failed(404, code) if code == "not_found") {
                keep(paths, |g| g.id != grant_id);
            }
            relay_error(e)
        }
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
            keep(
                paths,
                |g| !matches!(g.scope(), Some(Scope::Session(id)) if id == session_id),
            );
            Response::Json { value: Value::Null }
        }
        Err(e) => relay_error(e),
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
        let make = |id: &str, scope| new_grant(scope, Length::Secs(60)).held(&json!({ "id": id }));
        change_copy(&paths, |copy| {
            copy.extend([
                make("grt_1", Scope::Session("ses_a".into())),
                make("grt_2", Scope::Session("ses_b".into())),
                make("grt_3", Scope::Workspace("wsp_1".into())),
                make("grt_4", Scope::Device),
            ]);
        });
        forget_sessions(&paths, &["ses_a".to_owned()]);
        let left: Vec<String> = local_copy(&paths).into_iter().map(|g| g.id).collect();
        // A wider grant does not end with a session.
        assert_eq!(left, ["grt_2", "grt_3", "grt_4"]);
        forget_all(&paths);
        assert!(local_copy(&paths).is_empty());
    }

    #[test]
    fn without_a_known_caller_nothing_is_allowed() {
        assert_eq!(
            person_check(Caller { pid: None }, &[]),
            Err("caller_unverified")
        );
    }

    fn new_grant(scope: Scope, length: Length) -> NewGrant {
        NewGrant {
            grantee: Some("elif".into()),
            workspace: matches!(scope, Scope::Workspace(_)).then(|| "c:/is/site".into()),
            scope,
            alias: "site".into(),
            capabilities: vec![Capability::Discover, Capability::Ask],
            length,
            mode: ApprovalMode::Manual,
            team: None,
        }
    }

    /// AC-8: a relay that reads `session_id` finds it only when nothing new is asked for.
    #[test]
    fn a_new_kind_of_grant_is_never_asked_in_the_old_words() {
        let session = || Scope::Session("ses_1".into());
        let plain = new_grant(session(), Length::Secs(60)).body();
        assert_eq!(
            (&plain["session_id"], &plain["duration_secs"]),
            (&json!("ses_1"), &json!(60))
        );
        assert!(plain.get("scope").is_none());
        let mut everyone = new_grant(session(), Length::Secs(60));
        everyone.grantee = None;
        let mut accepting = new_grant(session(), Length::Secs(60));
        accepting.mode = ApprovalMode::AutoAccept;
        for g in [
            everyone,
            accepting,
            new_grant(session(), Length::Unlimited),
            new_grant(Scope::Device, Length::Secs(60)),
            new_grant(Scope::Workspace("wsp_1".into()), Length::Secs(60)),
        ] {
            let body = g.body();
            assert!(body.get("session_id").is_none(), "{body}");
            assert!(body.get("scope").is_some(), "{body}");
            assert!(
                !body.to_string().contains("c:/is"),
                "the path stays here: {body}"
            );
        }
    }

    /// A service and a `weavr` from different versions: neither takes the other's grant for
    /// something else; the request is refused before anything happens.
    #[test]
    fn a_grant_request_of_the_earlier_shape_is_not_understood() {
        let earlier = json!({"type": "Grant", "grantee": "elif", "target": "api",
            "capabilities": ["ask"], "duration_secs": 60, "team": null});
        assert!(serde_json::from_value::<crate::ipc::Request>(earlier).is_err());
    }

    /// AC-9: a relay cannot widen a grant with its reply.
    #[test]
    fn the_copy_is_what_the_owner_confirmed() {
        let reply = json!({"id": "grt_1", "team_id": "team_1", "team": "Ödeme", "grantee": null,
            "everyone": true, "scope": {"kind": "device"}, "session_id": null,
            "capabilities": ["discover", "status", "ask", "control"],
            "approval_mode": "auto-accept", "expires_at": null, "unlimited": true});
        let held = new_grant(Scope::Session("ses_1".into()), Length::Secs(60)).held(&reply);
        assert_eq!((held.id.as_str(), held.team.as_str()), ("grt_1", "Ödeme"));
        assert_eq!(held.grantee.as_deref(), Some("elif"));
        assert_eq!(held.capabilities, [Capability::Discover, Capability::Ask]);
        assert_eq!(held.approval_mode, ApprovalMode::Manual);
        assert!(held.reaches("ses_1", "c:/is/site") && !held.reaches("ses_2", "c:/is/site"));
        assert!(held.holds(&now()) && !held.holds("2100-01-01T00:00:00Z"));
    }

    #[test]
    fn a_copy_reaches_by_scope_and_old_ones_still_read() {
        // Every field as the versions before wrote it: the relay's reply.
        let old: Held = serde_json::from_value(json!({"id": "grt_0", "team_id": "team_1",
            "owner": "deniz", "owner_device": "EV", "grantee": "elif", "session_id": "ses_1",
            "session_alias": "api", "capabilities": ["discover", "status", "ask"],
            "expires_at": "2026-12-22T15:00:00Z", "state": "active"}))
        .unwrap();
        assert!(old.reaches("ses_1", "x") && !old.reaches("ses_2", "x"));
        assert!(old.holds("2026-12-22T14:59:59Z") && !old.holds("2026-12-22T15:00:00Z"));
        let endless = Held {
            expires_at: None,
            ..old.clone()
        };
        assert!(
            !endless.holds("2026-01-01T00:00:00Z"),
            "a missing end is not no end"
        );
        let reply = json!({"id": "grt_2"});
        let site = new_grant(Scope::Workspace("wsp_1".into()), Length::Unlimited).held(&reply);
        assert!(site.reaches("ses_9", "c:/is/site") && !site.reaches("ses_9", "c:/is/api"));
        assert!(site.holds("2100-01-01T00:00:00Z"));
        let all = new_grant(Scope::Device, Length::Unlimited).held(&reply);
        assert!(all.reaches("ses_9", "c:/is/api"));
    }

    #[test]
    fn a_narrower_grant_for_the_same_place_replaces_the_wider_one() {
        let make = |length| new_grant(Scope::Device, length).held(&json!({"id": "grt_1"}));
        let (hour, endless) = (make(Length::Secs(3600)), make(Length::Unlimited));
        assert!(endless.same_target(&hour) && endless.wider_than(&hour));
        assert!(
            !hour.wider_than(&endless),
            "a wider one leaves the narrower to run out"
        );
        let accepting = Held {
            approval_mode: ApprovalMode::AutoAccept,
            ..hour.clone()
        };
        assert!(accepting.wider_than(&hour) && !hour.wider_than(&accepting));
        let more = Held {
            capabilities: Capability::ALL.to_vec(),
            ..hour.clone()
        };
        assert!(more.wider_than(&hour));
        let other = Held {
            grantee: Some("can".into()),
            ..endless
        };
        assert!(!other.same_target(&hour));
    }
}
