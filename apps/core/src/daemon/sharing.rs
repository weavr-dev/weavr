//! Sharing a terminal live with a teammate (`remote-2`): what its owner's yes starts here, and
//! what ends it. Without the sharing that is kept here a grant to watch opens nothing, so to end
//! one never waits for the relay.

use weavr_client::Held;
use weavr_policy::{Capability, GrantError, Limits, Scope, check_new_grant};

use super::DaemonHandler;
use crate::grants::{self, Made, NewGrant};
use crate::ipc::{Response, refusal};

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
        let Made { held, shown, kept } = match make(asked) {
            Ok(made) => made,
            Err(reply) => return reply,
        };
        // Whoever gets the other choice is not left with the one before it (R-10).
        for earlier in self.remote.keep_shares(|held| !same(held, asked)) {
            self.take_back(&earlier);
        }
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
    fn take_back(&self, grant_id: &str) {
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
