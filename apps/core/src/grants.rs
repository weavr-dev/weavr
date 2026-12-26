//! Grants at the device that owns the sessions (`policy-1`, R-2): the local service makes and
//! takes back grants for its own sessions and keeps a copy of them (D-8), which it checks before
//! it runs anything for someone else (K6).
//!
//! Only a person may do this (OQ-19, R-3): a request from a process descended from one of the
//! service's own sessions (an agent in a pane, say) is refused, whatever it claims.

use serde_json::{Value, json};
use weavr_policy::{ApprovalMode, Capability, Length, Scope};

use crate::account::{self, Account};
use crate::credentials;
use crate::ipc::{Caller, RelayError, Response, refusal};
use crate::paths::StatePaths;
use crate::relay::{Method, Relay};
use weavr_client::grants_file;
pub use weavr_client::{Held, held_grants as local_copy};

/// Why the caller may not change grants or pass gates.
pub fn person_check(caller: &Caller, session_pids: &[u32]) -> Result<(), &'static str> {
    let Some(pid) = caller.pid() else {
        return Err("caller_unverified");
    };
    // The session job (or, outside Windows, the sessions' environment mark) catches what the
    // process tree cannot: a program whose parent already exited. On Linux that one comes below
    // the service, so the tree knows it too.
    match caller.in_session() {
        Some(true) => return Err("refused_from_session"),
        Some(false) => {}
        // The caller waits for the reply, so its record can always be read; not being able to
        // means something is off (fails closed).
        None => return Err("caller_unverified"),
    }
    let table = crate::platform::processes().map_err(|_| "caller_unverified")?;
    // What the service itself started is no person either: the run that answers a question.
    let ours = [std::process::id()];
    if descends_from(&table, pid, session_pids) || descends_from(&table, pid, &ours) {
        Err("refused_from_session")
    } else {
        Ok(())
    }
}

/// Whether `pid` is one of `roots` or runs below one of them.
pub fn descends_from(table: &[weavr_adapter::ProcInfo], pid: u32, roots: &[u32]) -> bool {
    nearest_root(table, pid, roots).is_some()
}

/// The first of `roots` on the way up from `pid`, itself included.
pub fn nearest_root(table: &[weavr_adapter::ProcInfo], pid: u32, roots: &[u32]) -> Option<u32> {
    let mut current = pid;
    // Parent ids can be reused and even form a loop; no way up is longer than the table.
    for _ in 0..=table.len() {
        if roots.contains(&current) {
            return Some(current);
        }
        match table.iter().find(|p| p.pid == current) {
            Some(p) if p.parent != 0 && p.parent != current => current = p.parent,
            _ => return None,
        }
    }
    None
}

/// Whether `pid` is, or runs below, a program that a session left behind and that the service took
/// in, as it does on Linux.
pub fn left_a_session(table: &[weavr_adapter::ProcInfo], pid: u32) -> bool {
    let me = std::process::id();
    let children = table.iter().filter(|p| p.parent == me);
    let children: Vec<u32> = children.map(|p| p.pid).collect();
    nearest_root(table, pid, &children).is_some_and(crate::platform::from_a_session)
}

/// Whether `one` and `other` are for the same people and the same place.
fn same_target(one: &Held, other: &Held) -> bool {
    let person = |h: &Held| h.grantee.as_deref().map(str::to_lowercase);
    person(one) == person(other) && one.team_id == other.team_id && one.scope() == other.scope()
}

/// Whether `one` allows something `other` does not: more, longer, or with fewer questions.
fn wider_than(one: &Held, other: &Held) -> bool {
    let longer = match (one.unlimited, other.unlimited) {
        (_, true) => false,
        (true, false) => true,
        (false, false) => one.expires_at > other.expires_at,
    };
    longer
        || one.capabilities.iter().any(|c| !other.allows(*c))
        || opens(one)
            .iter()
            .zip(opens(other))
            .any(|(one, other)| *one && !other)
}

/// Whether they open a live terminal (`remote-2`).
pub fn live(capabilities: &[Capability]) -> bool {
    capabilities.iter().any(|c| c.is_live())
}

/// Whether `old` does not stay beside `new`. A live terminal and a question are two kinds, and
/// neither touches the other (`remote-2` R-13).
fn replaces(new: &Held, old: &Held) -> bool {
    let one_kind = live(&old.capabilities) == live(&new.capabilities);
    one_kind && same_target(old, new) && wider_than(old, new)
}

/// Which of the two gates of a question are open.
fn opens(grant: &Held) -> [bool; 2] {
    let plan = weavr_policy::gate_plan(Capability::Ask, grant.approval_mode);
    [plan.intake, plan.release].map(|gate| gate == weavr_policy::Gate::Auto)
}

pub fn now() -> String {
    weavr_types::iso8601_utc(weavr_client::now_ms())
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
    let _ = std::fs::remove_file(grants_file(paths));
}

fn keep(paths: &StatePaths, wanted: impl Fn(&Held) -> bool) {
    change_copy(paths, |copy| copy.retain(|g| wanted(g)));
}

pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The copy, for whoever acts on a grant that is not in it: `None` when it cannot be read,
/// which says nothing about any grant. No file means no grants.
pub fn whole_copy(paths: &StatePaths) -> Option<Vec<Held>> {
    let _one = one_at_a_time();
    match std::fs::read(grants_file(paths)) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

/// What the device shares, for its surfaces. How it is approved is not part of this answer: an
/// app from before `policy-3` cannot read the later names, nor then the rest. So it is always the
/// one name every version knows; `Request::Grants` says the real one.
pub fn for_surfaces(shares: Vec<Held>) -> Vec<Held> {
    let known = |held| Held {
        approval_mode: ApprovalMode::Manual,
        ..held
    };
    shares.into_iter().map(known).collect()
}

/// Reads, changes and writes the copy as one step: requests are handled side by side.
fn change_copy(paths: &StatePaths, change: impl FnOnce(&mut Vec<Held>)) {
    let _one = one_at_a_time();
    let mut copy = local_copy(paths);
    change(&mut copy);
    if let Ok(bytes) = serde_json::to_vec_pretty(&copy) {
        let _ = crate::ipc::transport::write_private_file(&grants_file(paths), &bytes);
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
fn relay(paths: &StatePaths) -> Result<(Account, Relay, String), Response> {
    let current = account::load(paths).ok_or_else(|| refusal("not_logged_in"))?;
    let credential =
        credentials::credential(&current).ok_or_else(|| refusal("credential_missing"))?;
    let relay = Relay::new(&current.server);
    Ok((current, relay, credential))
}

/// A grant that the relay made.
pub struct Made {
    pub held: Held,
    /// For the surface that asked.
    pub shown: Value,
    /// An earlier grant that allows more could not be taken back.
    pub kept: bool,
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
    /// Whether it opens a live terminal (`remote-2`).
    pub fn is_live(&self) -> bool {
        live(&self.capabilities)
    }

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
        let now = weavr_client::now_ms();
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
                Length::Secs(s) => Some(weavr_types::iso8601_utc(now + s.saturating_mul(1000))),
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
    match make(paths, runtime, g) {
        Ok(Made { kept: true, .. }) => refusal("earlier_grant_kept"),
        Ok(made) => Response::Json { value: made.shown },
        Err(reply) => reply,
    }
}

/// Asks the relay for the grant and keeps it.
pub fn make(
    paths: &StatePaths,
    runtime: &tokio::runtime::Handle,
    g: &NewGrant,
) -> Result<Made, Response> {
    let (owner, remote, credential) = relay(paths)?;
    let reply = remote.api(Method::POST, "/api/grants", &credential, g.body());
    let reply = match runtime.block_on(reply) {
        Ok(grant) => grant,
        // The body could not be read there: a relay that does not know this kind of grant.
        Err(RelayError::Failed(422, _)) => return Err(refusal("server:unsupported")),
        Err(e) => return Err(relay_error(e)),
    };
    let mut made = keep_made(paths, &owner, g, reply)?;
    let held = &made.held;
    // What was said last holds: an earlier grant for the same people and place that allows
    // more does not stay beside it.
    let now = now();
    let earlier: Vec<String> = local_copy(paths)
        .into_iter()
        .filter(|old| old.holds(&now) && replaces(held, old))
        .map(|old| old.id)
        .collect();
    for id in earlier {
        if let Response::Error { code } = revoke(paths, runtime, &id, None)
            && code != "server:not_found"
        {
            tracing::warn!(code, "an earlier, wider grant could not be taken back");
            made.kept = true;
            break;
        }
    }
    Ok(made)
}

/// Writes the grant that the relay made for `owner` into the copy, as it was confirmed here. If
/// that computer has left its account meanwhile, the grant ended with it, and whoever is here now
/// does not get it.
pub(crate) fn keep_made(
    paths: &StatePaths,
    owner: &Account,
    g: &NewGrant,
    mut reply: Value,
) -> Result<Made, Response> {
    let held = g.held(&reply);
    let mut its = false;
    change_copy(paths, |copy| {
        its = account::load(paths).is_some_and(|now| credentials::same(&now, owner));
        if its {
            copy.push(held.clone());
        }
    });
    if !its {
        return Err(relay_error(RelayError::Unauthorized));
    }
    if let (Some(shown), Value::Object(said)) = (reply.as_object_mut(), json!(held)) {
        shown.extend(said.into_iter().filter(|(key, _)| key != "workspace"));
    }
    Ok(Made {
        held,
        shown: reply,
        kept: false,
    })
}

/// Drops the copy of this grant: whatever the relay says, it allows nothing here.
pub fn forget(paths: &StatePaths, grant_id: &str) {
    keep(paths, |g| g.id != grant_id);
}

pub fn revoke(
    paths: &StatePaths,
    runtime: &tokio::runtime::Handle,
    grant_id: &str,
    capability: Option<&str>,
) -> Response {
    // It goes into a URL: only a grant id's own characters.
    let well_formed = grant_id.strip_prefix("grt_").is_some_and(|rest| {
        !rest.is_empty() && rest.len() <= 48 && rest.chars().all(|c| c.is_ascii_hexdigit())
    });
    if !well_formed {
        return Response::NotFound;
    }
    let (_, remote, credential) = match relay(paths) {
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
    let (_, remote, credential) = match relay(paths) {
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
        // However many programs stand in between.
        let deep: Vec<_> = (10..500).map(|pid| p(pid, pid - 1)).collect();
        assert!(descends_from(&deep, 499, &[10]));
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
            person_check(&Caller::default(), &[]),
            Err("caller_unverified")
        );
    }

    /// As a run that answers a question is: below the service, in no session.
    #[test]
    fn what_the_service_started_is_no_person() {
        let (program, args) = if cfg!(windows) {
            ("cmd.exe", ["/d", "/c", "pause"])
        } else {
            ("sh", ["-c", "echo ready; read line", ""])
        };
        let mut child = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // It runs once it says something. Before that its environment may not be there to read.
        let mut said = [0];
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut said).unwrap();
        let caller = Caller::of(Some(child.id()));
        assert_eq!(person_check(&caller, &[]), Err("refused_from_session"));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(person_check(&caller, &[]), Err("caller_unverified"));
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
        accepting.mode = ApprovalMode::AutoIntake;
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
            "approval_mode": "auto", "expires_at": null, "unlimited": true});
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

    /// An app from before `policy-3` reads the whole answer or nothing, and then takes the service
    /// for lost.
    #[test]
    fn surfaces_get_no_approval_name_an_earlier_one_cannot_read() {
        let mut shares = Vec::new();
        for mode in weavr_policy::allowed_modes(Capability::Ask) {
            let mut one = new_grant(Scope::Device, Length::Unlimited);
            one.mode = *mode;
            shares.push(one.held(&json!({"id": "grt_1"})));
        }
        assert_eq!(shares.len(), 4);
        for told in for_surfaces(shares) {
            assert_eq!(json!(told)["approval_mode"], "manual");
        }
    }

    /// To ask in a terminal and to watch it are two things: an hour of the one does not take back
    /// a week of the other (`remote-2` R-13).
    #[test]
    fn ac_13_a_live_terminal_and_a_question_never_replace_each_other() {
        let make = |bundle: &str, length| {
            let mut asked = new_grant(Scope::Session("ses_1".into()), length);
            asked.capabilities = weavr_policy::bundle(bundle).unwrap();
            asked.held(&json!({"id": "grt_1"}))
        };
        let (hour, minute) = (Length::Secs(3600), Length::Secs(60));
        for (live, other) in [("view", "ask"), ("control", "ask"), ("view", "task")] {
            for (one, two) in [(live, other), (other, live)] {
                assert!(
                    !replaces(&make(one, minute), &make(two, hour)),
                    "{one} {two}"
                );
            }
        }
        assert!(replaces(&make("view", hour), &make("control", hour)));
        assert!(replaces(&make("ask", minute), &make("ask", hour)));
    }

    #[test]
    fn a_narrower_grant_for_the_same_place_replaces_the_wider_one() {
        let make = |length| new_grant(Scope::Device, length).held(&json!({"id": "grt_1"}));
        let (hour, endless) = (make(Length::Secs(3600)), make(Length::Unlimited));
        assert!(same_target(&endless, &hour) && wider_than(&endless, &hour));
        assert!(
            !wider_than(&hour, &endless),
            "a wider one leaves the narrower to run out"
        );
        // Each gate counts for itself: neither of the two in the middle holds the other.
        let modes = [
            ApprovalMode::ManualBoth,
            ApprovalMode::Manual,
            ApprovalMode::AutoIntake,
            ApprovalMode::Auto,
        ];
        let [asks, releases, accepts, all] = modes.map(|approval_mode| Held {
            approval_mode,
            ..hour.clone()
        });
        for wide in [&releases, &accepts, &all] {
            assert!(wider_than(wide, &asks) && !wider_than(&asks, wide));
        }
        for one in [&releases, &accepts] {
            assert!(wider_than(&all, one) && !wider_than(one, &all));
        }
        assert!(wider_than(&releases, &accepts) && wider_than(&accepts, &releases));
        let more = Held {
            capabilities: Capability::ALL.to_vec(),
            ..hour.clone()
        };
        assert!(wider_than(&more, &hour));
        let other = Held {
            grantee: Some("can".into()),
            ..endless
        };
        assert!(!same_target(&other, &hour));
    }
}
