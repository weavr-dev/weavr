//! Which of this device's sessions teammates may reach now (`conversation-2` C-6), from the
//! device's own copy of its grants: no network, and a grant past its end no longer counts.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::commands::printable;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Shares {
    /// Session id, its workspace's key, and with whom.
    list: Vec<(String, String, BTreeSet<String>)>,
}

impl Shares {
    /// `sessions` are the running ones as (id, workspace key); `now` is an ISO 8601 UTC time.
    pub fn new(grants: &[Value], sessions: &[(String, String)], now: &str) -> Shares {
        let list = sessions.iter().filter_map(|(id, workspace)| {
            let held = grants.iter().filter(|g| {
                g["session_id"] == *id && g["expires_at"].as_str().is_some_and(|end| end > now)
            });
            let who = held.filter_map(|g| g["grantee"].as_str().map(printable));
            let who: BTreeSet<String> = who.collect();
            (!who.is_empty()).then(|| (id.clone(), workspace.clone(), who))
        });
        Shares {
            list: list.collect(),
        }
    }

    /// The teammates a session is shared with.
    pub fn with(&self, session: &str) -> Option<&BTreeSet<String>> {
        let found = self.list.iter().find(|(id, ..)| id == session);
        found.map(|(_, _, who)| who)
    }

    pub fn in_workspace(&self, key: &str) -> bool {
        self.list.iter().any(|(_, workspace, _)| workspace == key)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use serde_json::json;

    use super::*;

    #[test]
    fn running_sessions_with_a_grant_that_still_holds_are_shared() {
        let grant = |session: &str, who: &str, end: &str| json!({"session_id": session, "grantee": who, "expires_at": end});
        let shares = Shares::new(
            &[
                grant("ses_1", "elif", "2026-12-22T15:00:00Z"),
                grant("ses_1", "can", "2026-12-22T16:00:00Z"),
                grant("ses_2", "elif", "2026-12-22T13:59:59Z"),
                grant("ses_3", "elif", "2026-12-22T15:00:00Z"),
            ],
            &[
                ("ses_1".into(), "api".into()),
                ("ses_2".into(), "web".into()),
            ],
            "2026-12-22T14:00:00Z",
        );
        let who: Vec<&String> = shares.with("ses_1").unwrap().iter().collect();
        assert_eq!(who, ["can", "elif"]);
        assert!(shares.with("ses_2").is_none(), "past its end");
        assert!(shares.with("ses_3").is_none(), "no longer running");
        assert!(shares.in_workspace("api") && !shares.in_workspace("web"));
    }
}
