//! The grants this device made, as its service keeps them (`policy-1` D-8). A surface asks for
//! them with [`Request::SharesHere`](crate::Request::SharesHere).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use weavr_types::{ApprovalMode, Capability, Scope};

use crate::account::{Account, Owner, load_account};
use crate::paths::StatePaths;

/// Where the service keeps them.
pub fn grants_file(paths: &StatePaths) -> PathBuf {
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

    /// Whether it reaches this session of this device. One that shows a server is reached by a share
    /// of its own only: nobody who shared a folder meant the server too (`session-21` H-9).
    pub fn reaches_view(&self, session: &crate::SessionView, workspace_key: &str) -> bool {
        let meant = || matches!(self.scope(), Some(Scope::Session(_)));
        self.reaches(&session.id, workspace_key) && (!session.shows_a_server() || meant())
    }

    /// Whether it reaches a session of this device, by the rule the relay uses too.
    pub fn reaches(&self, session: &str, workspace_key: &str) -> bool {
        let Some(scope) = self.scope() else {
            return false;
        };
        let here = self.workspace.as_deref() == Some(workspace_key);
        match &scope {
            // It is one of this device's, so only the folder is left to compare.
            Scope::Workspace(id) => scope.reaches(session, here.then_some(id.as_str()), true),
            _ => scope.reaches(session, None, true),
        }
    }
}

/// When a teammate's question can no longer be answered: at its own end `expires_ms` (0: not
/// known), or before that with the grant `grant_id` it came by. 0 when neither is known.
pub fn question_ends(expires_ms: i64, grant_id: &str, grants: &[Held]) -> i64 {
    let grant = grants.iter().find(|g| g.id == grant_id && !g.unlimited);
    let end = grant.and_then(|g| weavr_types::ms_of_iso8601(g.expires_at.as_deref()?));
    match (expires_ms, end) {
        (0, end) => end.unwrap_or(0),
        (own, end) => end.map_or(own, |end| end.min(own)),
    }
}

/// An entry of the copy: a grant, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldBy {
    #[serde(flatten)]
    pub held: Held,
    /// Missing where a version from before `identity-3` wrote it, which knows only the account in
    /// `account.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Owner>,
}

impl HeldBy {
    /// Whether it is in force while `active` is the account of this computer.
    pub fn counts_for(&self, active: Option<&Account>) -> bool {
        let owner = self.owner.as_ref();
        owner.is_none_or(|owner| active.map(Owner::of).as_ref() == Some(owner))
    }
}

/// The device's copy of the grants it made (D-8), as far as they are the active account's. An
/// entry it cannot read grants nothing.
pub fn held_grants(paths: &StatePaths) -> Vec<Held> {
    let entries: Vec<Value> = std::fs::read(grants_file(paths))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let active = load_account(paths);
    let entries = entries.into_iter();
    let entries = entries.filter_map(|e| serde_json::from_value::<HeldBy>(e).ok());
    let its = entries.filter(|entry| entry.counts_for(active.as_ref()));
    its.map(|entry| entry.held).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// `identity-3` AC-12: the shares of one account beside the record of another.
    #[test]
    fn ac_12_only_the_grants_of_the_active_account_are_shown() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let account = |login: &str, device: &str| Account {
            server: "https://weavr.example.org".into(),
            account_id: format!("acc_{login}"),
            login: login.into(),
            device_id: device.into(),
            device_name: "pc".into(),
            team: None,
        };
        let elif = account("elif", "dev_1");
        let entry = |id: &str, owner: Option<Owner>| {
            let mut entry = serde_json::json!({"id": id, "session_id": "ses_1",
                "unlimited": true, "capabilities": ["ask"]});
            if let Some(owner) = owner {
                entry["owner"] = serde_json::json!(owner);
            }
            entry
        };
        let all = serde_json::json!([
            entry("elifs", Some(Owner::of(&elif))),
            entry("from_before", None)
        ]);
        std::fs::write(grants_file(&paths), all.to_string()).unwrap();
        let shown = |here: Option<&Account>| {
            let file = crate::account_file(&paths);
            match here {
                Some(here) => std::fs::write(file, serde_json::json!(here).to_string()).unwrap(),
                None => drop(std::fs::remove_file(file)),
            }
            let held = held_grants(&paths).into_iter();
            held.map(|g| g.id).collect::<Vec<_>>()
        };
        assert_eq!(shown(Some(&elif)), ["elifs", "from_before"]);
        // Another account, the same one after another login, and none.
        for here in [account("deniz", "dev_1"), account("elif", "dev_2")] {
            assert_eq!(shown(Some(&here)), ["from_before"], "{here:?}");
        }
        assert_eq!(shown(None), ["from_before"]);
    }

    #[test]
    fn a_question_ends_with_its_grant_or_before() {
        let held = |id: &str, end: Option<&str>| -> Held {
            serde_json::from_value(serde_json::json!({"id": id, "session_id": "ses_1",
                "expires_at": end, "unlimited": end.is_none(), "capabilities": ["ask"]}))
            .unwrap()
        };
        let grants = [
            held("hour", Some("1970-01-01T01:00:00Z")),
            held("ever", None),
            held("odd", Some("soon")),
        ];
        const HOUR: i64 = 3_600_000;
        for (own, grant, end) in [
            (24 * HOUR, "hour", HOUR),
            (HOUR / 2, "hour", HOUR / 2),
            (24 * HOUR, "ever", 24 * HOUR),
            (24 * HOUR, "odd", 24 * HOUR),
            (24 * HOUR, "gone", 24 * HOUR),
            (0, "hour", HOUR),
            (0, "ever", 0),
        ] {
            assert_eq!(question_ends(own, grant, &grants), end, "{own} {grant}");
        }
    }
}
