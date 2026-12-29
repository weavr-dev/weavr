//! Sharing a terminal live with a teammate (`remote-2`): what its owner's yes starts here, and
//! what ends it. Without the sharing that is kept here a grant to watch opens nothing, so to end
//! one never waits for the relay.

use serde_json::Value;
use weavr_client::Held;
use weavr_policy::{Capability, GrantError, Limits, Scope, check_new_grant};

use super::DaemonHandler;
use crate::grants::{self, Made, NewGrant};
use crate::ipc::{Request, Response, refusal};

/// In the words the relay has for it, which every surface knows (AC-8).
fn why_not(error: &GrantError) -> &'static str {
    match error {
        GrantError::CapabilityUnavailable(_) => "server:capability_unavailable",
        GrantError::TeamPolicy(_) => "server:team_policy_denied",
        GrantError::Duration { .. } => "server:invalid_duration",
        GrantError::Empty | GrantError::NotOneSession | GrantError::NotOnePerson => {
            "server:invalid_request"
        }
    }
}

/// Whether both name the same person and the same terminal.
fn same(held: &Held, asked: &NewGrant) -> bool {
    let person = |login: &Option<String>| login.as_deref().map(str::to_lowercase);
    person(&held.grantee) == person(&asked.grantee) && held.scope().as_ref() == Some(&asked.scope)
}

impl DaemonHandler {
    /// Shares one terminal with one person, and gives the code for that person's browser. Only a
    /// person at this computer gets here ([`super::person::only`]); a browser has no message
    /// that leads to it. `make` asks the relay for the grant.
    ///
    /// Whether that person is on the team and what the team allows only the relay knows: it says
    /// so when it makes the grant, and it ends the grant when that changes.
    pub(super) fn share_live(
        &self,
        asked: &NewGrant,
        make: impl FnOnce(&NewGrant) -> Result<Made, Response>,
    ) -> Response {
        // Here and not only at the relay: a released program shares nothing live (D-2).
        let person = asked.grantee.as_deref();
        let (what, limits) = (&asked.capabilities, Limits::default());
        if let Err(e) = check_new_grant(what, &asked.scope, person, asked.length, None, &limits) {
            return refusal(why_not(&e));
        }
        // To ask and to watch are shared apart (R-13): one ends without the other.
        let asks = |c: &Capability| matches!(c, Capability::Ask | Capability::Task);
        if what.iter().any(asks) {
            return refusal("server:invalid_request");
        }
        let Some(owner) = crate::account::load(&self.paths) else {
            return refusal("not_logged_in");
        };
        // One after the other, or two for the same person would both stand (R-13). Nothing that
        // ends a sharing waits for this.
        let one = self.sharing_one.lock();
        let _one = one.unwrap_or_else(std::sync::PoisonError::into_inner);
        // Whoever is only to watch from now on does not type while the relay is asked (R-10).
        let types = |held: &Held| held.capabilities.contains(&Capability::Control);
        let mut earlier = match what.contains(&Capability::Control) {
            true => Vec::new(),
            false => {
                let narrowed = |held: &Held| same(held, asked) && types(held);
                self.remote.keep_shares(|held| !narrowed(held))
            }
        };
        let made = make(asked);
        if made.is_ok() {
            // Whoever gets the other choice is not left with the one before it (R-10).
            earlier.extend(self.remote.keep_shares(|held| !same(held, asked)));
        }
        for grant_id in &earlier {
            self.take_back(grant_id);
        }
        let Made { held, shown, kept } = match made {
            Ok(made) => made,
            Err(reply) if earlier.is_empty() => return reply,
            Err(reply) => {
                tracing::warn!(?reply, "typing ended, and nothing new is shared");
                return refusal("typing_ended_only");
            }
        };
        let shared = self.remote.share(&owner, &held);
        // The session or the grant may have ended while the relay was asked.
        self.end_unshared();
        match shared {
            Ok(code) if !kept && self.remote.shares(&held.id) => Response::SharedLive {
                grant: shown,
                code,
                expires_in_secs: self.remote.code_secs(),
            },
            _ => {
                self.remote.keep_shares(|h| h.id != held.id);
                self.take_back(&held.id);
                refusal("share_failed")
            }
        }
    }

    /// Takes back what nobody can enter any more: its code ran out or was mistyped too often, and
    /// no browser had used it (D-5). Asks the relay, so nothing else waits for it.
    pub(super) fn take_back_unused(&self) {
        for grant_id in self.remote.end_unused() {
            self.take_back(&grant_id);
        }
    }

    /// Nothing is shared by this grant any more; the relay hears of it if it can.
    pub(super) fn take_back(&self, grant_id: &str) {
        let reply = grants::revoke(&self.paths, &self.runtime, grant_id, None);
        if let Response::Error { code } = reply {
            tracing::warn!(code, "the relay still has a grant that ended here");
        }
        grants::forget(&self.paths, grant_id);
    }

    /// A person takes this grant back, or `capability` of it. What is shared live ends before
    /// the relay is asked, and as a whole: with the other choice it is another sharing (R-10).
    /// Only a capability that it never held leaves it as it is (R-13). When the relay cannot be
    /// told, the answer still says that it is over: the owner may be in a hurry.
    pub(super) fn revoke_grant(&self, grant_id: &str, capability: Option<&str>) -> Response {
        let named = capability.and_then(Capability::parse);
        let ended = self.remote.keep_shares(|held| {
            held.id != grant_id || named.is_some_and(|c| !held.capabilities.contains(&c))
        });
        let capability = capability.filter(|_| ended.is_empty());
        let reply = grants::revoke(&self.paths, &self.runtime, grant_id, capability);
        match reply {
            Response::Error { code } if !ended.is_empty() => {
                grants::forget(&self.paths, grant_id);
                if code == "server:not_found" {
                    // It is over there too.
                    return Response::Json {
                        value: serde_json::Value::Null,
                    };
                }
                tracing::warn!(code, "the relay still has a grant that ended here");
                refusal("share_ended_here")
            }
            reply => reply,
        }
    }

    /// As above, for all that is shared of this session. When the relay cannot be told, what is
    /// not live still stands, and the answer says so.
    pub(super) fn revoke_session_grants(&self, session_id: &str) -> Response {
        let ends =
            |held: &Held| matches!(held.scope(), Some(Scope::Session(id)) if id == session_id);
        let ended = self.remote.keep_shares(|held| !ends(held));
        let reply = grants::revoke_session(&self.paths, &self.runtime, session_id);
        match reply {
            Response::Error { code } if !ended.is_empty() => {
                tracing::warn!(code, "the relay still has a grant that ended here");
                for grant_id in &ended {
                    grants::forget(&self.paths, grant_id);
                }
                let rest = grants::whole_copy(&self.paths);
                refusal(match rest.is_some_and(|rest| !rest.iter().any(ends)) {
                    true => "share_ended_here",
                    false => "share_ended_here_only",
                })
            }
            reply => reply,
        }
    }

    /// Ends what is shared live of a team before the relay hears of `request`: whoever leaves the
    /// team, deletes it or removes somebody has said here that it is over. Gives the grants.
    pub(super) fn end_with_team(&self, request: &Request) -> Vec<String> {
        let (team, who) = match request {
            Request::TeamLeave { team } | Request::TeamDelete { team, .. } => (team, None),
            // From a surface that does not say who it could be anybody.
            Request::TeamRemove { team, login, .. } => (team, login.as_deref()),
            _ => return Vec::new(),
        };
        // What was shared stands under the login that the relay had for them then.
        let who = who.map(|login| self.talk.logins_of(login));
        let meant = |held: &Held| {
            let login = held.grantee.as_deref().unwrap_or_default();
            let is_theirs = |all: &Vec<String>| all.iter().any(|l| l.eq_ignore_ascii_case(login));
            held.team_id == *team && who.as_ref().is_none_or(is_theirs)
        };
        let ended = self.remote.keep_shares(|held| !meant(held));
        for grant_id in &ended {
            grants::forget(&self.paths, grant_id);
        }
        ended
    }

    /// What is shared live and does not stand in the relay's list any more ended there: taken
    /// back in a browser, or by a change in the team. It ends here too, also where only a part
    /// was taken back (R-10). `list`: the grants as the relay has them; asked for only while
    /// something is shared, and an answer that is none ends nothing.
    pub(super) async fn compare_shares(
        &self,
        list: impl Future<Output = Result<Response, Response>>,
    ) {
        // What is shared while the relay answers cannot stand in its answer.
        let before = self.remote.sharing_by();
        if before.is_empty() {
            return;
        }
        let Ok(Response::Json { value }) = list.await else {
            return;
        };
        let Some(given) = value["given"].as_array() else {
            return;
        };
        let listed = |id: &str| given.iter().find(|grant| grant["id"] == id);
        let whole = |held: &Held, grant: &Value| match grant["capabilities"].as_array() {
            Some(all) => {
                (held.capabilities.iter()).all(|c| all.iter().any(|one| one == c.as_str()))
            }
            None => true,
        };
        let ended = self.remote.keep_shares(|held| {
            !before.contains(&held.id) || listed(&held.id).is_some_and(|grant| whole(held, grant))
        });
        let (rest, gone): (Vec<_>, Vec<_>) = ended.into_iter().partition(|id| listed(id).is_some());
        for grant_id in &gone {
            grants::forget(&self.paths, grant_id);
        }
        // The rest of a grant opens nothing any more.
        if let Some(this) = self.me.upgrade().filter(|_| !rest.is_empty()) {
            let take_back = move || rest.iter().for_each(|id| this.take_back(id));
            let _ = tokio::task::spawn_blocking(take_back).await;
        }
    }

    /// Ends what is shared live of sessions that do not run any more (R-9).
    pub(super) fn end_shares_of_ended(&self) {
        self.remote.keep_shares(|held| self.runs(held));
    }

    /// Ends what is shared live without a grant in this computer's copy, exactly as it was
    /// confirmed; also when that copy cannot be read.
    pub(super) fn end_unshared(&self) {
        self.remote.keep_shares(|held| {
            let copy = grants::whole_copy(&self.paths);
            self.runs(held) && copy.is_some_and(|copy| copy.contains(held))
        });
    }

    fn runs(&self, held: &Held) -> bool {
        matches!(held.scope(), Some(Scope::Session(id)) if self.running(&id).is_ok())
    }
}

#[cfg(test)]
mod tests;
