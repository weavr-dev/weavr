//! Grants at the device that owns the sessions (`policy-1`, R-2): the local service makes and
//! takes back grants for its own sessions and keeps a copy of them (D-8), which it checks before
//! it runs anything for someone else (K6). Each account of this computer has a copy of its own;
//! only the active one's is in force (`identity-3`).
//!
//! Only a person may do this (OQ-19, R-3): a request from a process descended from one of the
//! service's own sessions (an agent in a pane, say) is refused, whatever it claims.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use weavr_policy::{ApprovalMode, Capability, Length, Scope};

use crate::account::{self, Account};
use crate::ipc::{Caller, RelayError, Response, refusal};
use crate::paths::StatePaths;
use crate::relay::{Method, Relay};
use crate::{credentials, kept};
pub use weavr_client::{Held, held_grants as local_copy};
use weavr_client::{HeldBy, Owner, grants_file};

/// Why the caller may not change grants or pass gates.
pub fn person_check(caller: &Caller, session_pids: &[u32]) -> Result<(), &'static str> {
    if caller.is_over_ssh() {
        return Err("refused_over_ssh");
    }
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

/// Drops the copies of the grants of `owner` for sessions that ended, once its relay was told:
/// they are void there and never come back (WR-SEC-02). Wider grants do not end with a session.
pub fn forget_sessions(paths: &StatePaths, owner: &Account, ended: &[String]) {
    if ended.is_empty() {
        return;
    }
    let over = |e: &HeldBy| {
        let session = matches!(e.held.scope(), Some(Scope::Session(id)) if ended.contains(&id));
        session && e.counts_for(Some(owner))
    };
    take_away(paths, |copy| copy.retain(|e| !over(e)));
}

/// Drops the active account's copy: this computer left it, and its grants ended there.
pub fn forget_all(paths: &StatePaths) {
    let _ = crate::files::remove(&grants_file(paths));
}

/// Held by whoever changes a file that belongs to an account, or which account is active: a
/// switch moves several files, and nobody is to find half of them.
pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The copy, for whoever acts on a grant that is not in it: `None` when it cannot be read or is
/// not in place yet, which says nothing about any grant. No file means no grants.
pub fn whole_copy(paths: &StatePaths) -> Option<Vec<Held>> {
    let _one = one_at_a_time();
    whole(paths)
}

fn whole(paths: &StatePaths) -> Option<Vec<Held>> {
    if kept::grants_wait(paths) {
        return None;
    }
    let entries: Vec<HeldBy> = match std::fs::read(grants_file(paths)) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return None,
    };
    let active = account::load(paths);
    let its = entries
        .into_iter()
        .filter(|e| e.counts_for(active.as_ref()));
    Some(its.map(|entry| entry.held).collect())
}

/// Whether nothing can be said about the grants of the account with this id: another one is
/// active, or they are not in place yet.
fn stand_still(paths: &StatePaths, account_id: &str) -> bool {
    let other = account::load(paths).is_some_and(|a| a.account_id != account_id);
    other || kept::grants_wait(paths)
}

/// [`whole_copy`] of the account with this id; `None` also while its grants stand still.
pub fn whole_copy_of(paths: &StatePaths, account_id: &str) -> Option<Vec<Held>> {
    let _one = one_at_a_time();
    let still = stand_still(paths, account_id);
    if still { None } else { whole(paths) }
}

/// [`local_copy`] of the account with this id; `None` while its grants stand still.
pub fn local_copy_of(paths: &StatePaths, account_id: &str) -> Option<Vec<Held>> {
    let _one = one_at_a_time();
    let still = stand_still(paths, account_id);
    (!still).then(|| local_copy(paths))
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

/// The copy of `owner`, wherever it is now; without a file that is there it holds nothing.
fn copy_in(file: &Path, owner: &Account) -> Vec<Held> {
    let entries = entries(file).into_iter();
    let its = entries.filter(|e| e.counts_for(Some(owner)));
    its.map(|entry| entry.held).collect()
}

/// The entries of a copy that can be read.
fn entries(file: &Path) -> Vec<HeldBy> {
    let read = std::fs::read(file).ok();
    let all: Option<Vec<Value>> = read.and_then(|text| serde_json::from_slice(&text).ok());
    let all = all.unwrap_or_default().into_iter();
    all.filter_map(|e| serde_json::from_value(e).ok()).collect()
}

/// Takes something out of the copies, wherever they lie: also out of one that could not be moved
/// into place yet, or what was taken back would return with it (WR-TEST-12).
fn take_away(paths: &StatePaths, change: impl Fn(&mut Vec<HeldBy>)) {
    let _one = one_at_a_time();
    for place in kept::places(paths) {
        let file = place.join(kept::GRANTS);
        let before = entries(&file);
        let mut copy = before.clone();
        change(&mut copy);
        if copy != before {
            write_entries(&file, &copy);
        }
    }
}

fn write_entries(file: &Path, entries: &[HeldBy]) {
    if let Ok(bytes) = serde_json::to_vec_pretty(entries) {
        let _ = crate::files::write(file, &bytes);
    }
}

/// Where the copy of `owner` is written; `None` if that login is not here any more, or if its
/// copy is not in place yet.
fn copy_of(paths: &StatePaths, owner: &Account) -> Option<PathBuf> {
    let place = kept::place(paths, owner)?;
    let waits = place == paths.root && kept::grants_wait(paths);
    (!waits).then(|| place.join(kept::GRANTS))
}

/// Reads, changes and writes the copy of `owner` as one step, whether it is active or not:
/// requests are handled side by side. `false`: it has no copy here any more.
fn change_copy(paths: &StatePaths, owner: &Account, change: impl FnOnce(&mut Vec<Held>)) -> bool {
    let _one = one_at_a_time();
    let Some(file) = copy_of(paths, owner) else {
        return false;
    };
    let mut copy = copy_in(&file, owner);
    change(&mut copy);
    let named = |held| HeldBy {
        held,
        owner: Some(Owner::of(owner)),
    };
    write_entries(&file, &copy.into_iter().map(named).collect::<Vec<_>>());
    true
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
    relay_of(account::load(paths))
}

fn relay_of(account: Option<Account>) -> Result<(Account, Relay, String), Response> {
    let account = account.ok_or_else(|| refusal("not_logged_in"))?;
    let credential =
        credentials::credential(&account).ok_or_else(|| refusal("credential_missing"))?;
    let relay = Relay::new(&account.server);
    Ok((account, relay, credential))
}

/// The account whose grant this is; the active one if none here has it. It may have been changed
/// away from in this moment, and its relay is to hear of it all the same.
fn holder(paths: &StatePaths, grant_id: &str) -> Option<Account> {
    let _one = one_at_a_time();
    let active = account::load(paths);
    let kept = kept::list(paths).into_iter().map(|k| k.account);
    let mut all = active.clone().into_iter().chain(kept);
    let has = |account: &Account| {
        let file = copy_of(paths, account);
        file.is_some_and(|file| copy_in(&file, account).iter().any(|g| g.id == grant_id))
    };
    all.find(has).or(active)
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
    let copy = copy_of(paths, &owner).map(|file| copy_in(&file, &owner));
    let earlier: Vec<String> = copy
        .unwrap_or_default()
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

/// Writes the grant that the relay made for `owner` into that account's copy, as it was confirmed
/// here, also if another one is active by now. If this computer has left it meanwhile, the grant
/// ended with that, and whoever is here now does not get it.
pub(crate) fn keep_made(
    paths: &StatePaths,
    owner: &Account,
    g: &NewGrant,
    mut reply: Value,
) -> Result<Made, Response> {
    let held = g.held(&reply);
    if !change_copy(paths, owner, |copy| copy.push(held.clone())) {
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

/// Drops the copy of this grant, whichever account made it: whatever the relay says, it allows
/// nothing here.
pub fn forget(paths: &StatePaths, grant_id: &str) {
    take_away(paths, |copy| copy.retain(|e| e.held.id != grant_id));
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
    let (_, remote, credential) = match relay_of(holder(paths, grant_id)) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let body = capability.map_or(Value::Null, |c| json!({"capability": c}));
    let path = format!("/api/grants/{grant_id}");
    match runtime.block_on(remote.api(Method::DELETE, &path, &credential, body)) {
        Ok(_) => {
            let taken = capability.and_then(Capability::parse);
            take_away(paths, |copy| {
                for e in copy.iter_mut().filter(|e| e.held.id == grant_id) {
                    let capabilities = &mut e.held.capabilities;
                    capabilities.retain(|c| taken.is_some_and(|t| *c != t));
                }
                copy.retain(|e| !e.held.capabilities.is_empty());
            });
            Response::Json { value: Value::Null }
        }
        Err(e) => {
            // It ended there already (its time, the team's policy): not in force here either.
            if matches!(&e, RelayError::Failed(404, code) if code == "not_found") {
                forget(paths, grant_id);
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
    let (owner, remote, credential) = match relay(paths) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let body = json!({"session_id": session_id});
    match runtime.block_on(remote.api(Method::POST, "/api/grants/revoke", &credential, body)) {
        Ok(_) => {
            forget_sessions(paths, &owner, &[session_id.to_owned()]);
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
        let elif = Account {
            server: "https://weavr.example.org".into(),
            account_id: "acc_elif".into(),
            login: "elif".into(),
            device_id: "dev_1".into(),
            device_name: "pc".into(),
            team: None,
        };
        credentials::save(&paths, &elif).unwrap();
        let make = |id: &str, scope| new_grant(scope, Length::Secs(60)).held(&json!({ "id": id }));
        change_copy(&paths, &elif, |copy| {
            copy.extend([
                make("grt_1", Scope::Session("ses_a".into())),
                make("grt_2", Scope::Session("ses_b".into())),
                make("grt_3", Scope::Workspace("wsp_1".into())),
                make("grt_4", Scope::Device),
            ]);
        });
        forget_sessions(&paths, &elif, &["ses_a".to_owned()]);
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
