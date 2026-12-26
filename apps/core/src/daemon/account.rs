//! What a person does with their account, its devices and its teams. Every surface asks here;
//! the relay is only ever asked by the service, which alone has the credential.

use std::future::Future;

use super::DaemonHandler;
use crate::account::{self, Account};
use crate::credentials;
use crate::devices::{self, not_saved};
use crate::ipc::{LinkState, RelayError, Request, Response, refusal};
use crate::logins::Step;
use crate::relay::{Method, Relay};
use crate::teams;

/// The answer, or the refusal in its place.
type Reply = Result<Response, Response>;

impl DaemonHandler {
    /// Waits for a call to the relay (requests run on threads that may wait).
    fn wait(&self, work: impl Future<Output = Reply>) -> Response {
        self.runtime
            .block_on(work)
            .unwrap_or_else(|refused| refused)
    }

    /// Changes `account.json` by `change`, and everything follows. The link ends before that and
    /// opens last: what arrives finds the account that it came for, with all that is its own.
    async fn turn<T>(&self, change: impl FnOnce() -> T) -> T {
        self.link.close().await;
        let changed = change();
        self.drop_key(self.remote.account_changed());
        // Before those of another account take their place.
        self.conversations.end_ungranted();
        self.conversations.account_changed();
        self.talk.account_changed();
        self.link.reload();
        changed
    }

    /// A surface wants the link to begin anew.
    pub(super) fn reload_account(&self) -> Response {
        self.wait(async {
            let _alone = self.logins.alone().await;
            self.turn(|| ()).await;
            let state = self.link.state();
            Ok(Response::Link { state })
        })
    }

    /// What only reads.
    pub(super) fn read_account(&self, request: Request) -> Response {
        let paths = &self.paths;
        self.wait(async {
            match request {
                Request::AccountCheck => devices::check(paths).await,
                Request::Devices => devices::list(paths).await,
                Request::DeviceFind { device } => devices::find(paths, &device).await,
                Request::Teams => teams::list(paths).await,
                Request::TeamFind { team, member } => {
                    teams::find(paths, team.as_deref(), member.as_deref()).await
                }
                Request::TeamMembers { team } => teams::members(paths, &team).await,
                Request::TeamInvites { team } => teams::invites(paths, &team).await,
                Request::TeamSessions => teams::sessions(paths).await,
                Request::Grants => teams::grants(paths).await,
                _ => Err(refusal("unsupported_request")),
            }
        })
    }

    /// Changes, for a person; the caller was checked.
    pub(super) fn change_account(&self, request: Request) -> Response {
        let ended = self.end_with_team(&request);
        // Nobody said who is removed: the relay ends that one's, and the others ended here too.
        let of_others = matches!(request, Request::TeamRemove { login: None, .. });
        let reply = self.changed_account(request);
        // What ended here does not come back, also where the team stays as it was.
        if of_others || !matches!(reply, Response::Saved) {
            ended.iter().for_each(|id| self.take_back(id));
        }
        reply
    }

    fn changed_account(&self, request: Request) -> Response {
        let paths = &self.paths;
        self.wait(async {
            match request {
                Request::LoginStart {
                    server,
                    name,
                    dev,
                    replace_removed,
                    change,
                } => {
                    // The credential goes with every request to it.
                    if !weavr_client::is_safe_address(&server) {
                        return Err(refusal("server_insecure"));
                    }
                    let replaces = self.make_room(replace_removed, change).await?;
                    let dev = dev.as_deref();
                    Ok(self.logins.start(server, name, dev, replaces).await)
                }
                Request::LoginWait { login } => self.login_step(&login).await,
                Request::Logout => self.log_out().await,
                Request::DeviceRename { device, name } => {
                    devices::rename(paths, &device, &name).await
                }
                Request::DeviceRemove { device } => {
                    let account = account::load(paths);
                    if devices::remove(paths, &device).await?
                        && let Some(account) = account
                    {
                        let _alone = self.logins.alone().await;
                        self.leave(&account).await;
                    }
                    Ok(Response::Saved)
                }
                Request::TeamCreate { name } => teams::create(paths, &name).await,
                Request::TeamUse { team } => teams::choose(paths, &team),
                Request::TeamJoin { invite } => teams::join(paths, &invite).await,
                Request::TeamInvite {
                    team,
                    login,
                    expires_in_secs,
                } => teams::invite(paths, &team, login.as_deref(), expires_in_secs).await,
                Request::TeamUninvite { team, invite } => {
                    teams::uninvite(paths, &team, &invite).await
                }
                Request::TeamRole { team, member, role } => {
                    teams::role(paths, &team, &member, &role).await
                }
                Request::TeamRemove { team, member, .. } => {
                    teams::remove(paths, &team, &member).await
                }
                Request::TeamLeave { team } => teams::leave(paths, &team).await,
                Request::TeamTransfer { team, member } => {
                    teams::transfer(paths, &team, &member).await
                }
                Request::TeamRename { team, name } => teams::rename(paths, &team, &name).await,
                Request::TeamDelete { team, confirm_name } => {
                    teams::delete(paths, &team, &confirm_name).await
                }
                _ => Err(refusal("unsupported_request")),
            }
        })
    }

    /// Before a login: an account that no longer works is forgotten, one that does is kept. To
    /// `change` it gives the id of the computer whose place the login takes once confirmed.
    async fn make_room(
        &self,
        replace_removed: bool,
        change: bool,
    ) -> Result<Option<String>, Response> {
        let _alone = self.logins.alone().await;
        let Some(known) = account::load(&self.paths) else {
            return Ok(None);
        };
        let removed = replace_removed && self.link.state() == LinkState::Removed;
        if removed || credentials::credential(&known).is_none() {
            self.leave(&known).await;
            return Ok(None);
        }
        if change {
            Ok(Some(known.device_id))
        } else {
            Err(refusal("already_logged_in"))
        }
    }

    /// One at a time, so that of two logins confirmed together the second finds the first.
    async fn login_step(&self, login: &str) -> Reply {
        let _alone = self.logins.alone().await;
        let here = account::load(&self.paths);
        let here = here.filter(|a| credentials::credential(a).is_some());
        // Before the relay is asked: once it has said yes, this computer is a device there.
        let barred = |here: &Account| self.logins.is_barred_by(login, here);
        if here.as_ref().is_some_and(barred) {
            return Err(refusal("already_logged_in"));
        }
        let (account, credential) = match self.logins.step(login).await {
            Step::Reply(reply) => return Ok(reply),
            Step::Done(account, credential) => (account, credential),
        };
        let relay = match here {
            Some(here) if is_same(&here, &account) => {
                // Not the credential in use: this login made this computer a device once more.
                let relay = end_at_relay(&account, &credential).await;
                let account = Box::new(here);
                return Ok(Response::LoggedIn {
                    account,
                    same: true,
                    relay,
                });
            }
            Some(here) => self.part_from(&here).await,
            None => None,
        };
        let log_in = || credentials::log_in(&self.paths, &account, &credential);
        self.turn(log_in).await.map_err(not_saved)?;
        Ok(Response::LoggedIn {
            account: Box::new(account),
            same: false,
            relay,
        })
    }

    /// The relay is told if it can be; this computer leaves the account either way.
    async fn log_out(&self) -> Reply {
        let _alone = self.logins.alone().await;
        let account = account::load(&self.paths).ok_or_else(|| refusal("not_logged_in"))?;
        let relay = self.part_from(&account).await;
        Ok(Response::LoggedOut { relay })
    }

    /// Tells the relay and leaves `account`; gives why the relay could not be told.
    async fn part_from(&self, account: &Account) -> Option<RelayError> {
        let relay = match credentials::credential(account) {
            Some(credential) => end_at_relay(account, &credential).await,
            None => None,
        };
        self.leave(account).await;
        relay
    }

    async fn leave(&self, account: &Account) {
        let log_out = || credentials::log_out(&self.paths, account);
        self.turn(log_out).await;
    }
}

/// Whether both are the same person's account; each login makes another device of it.
fn is_same(one: &Account, other: &Account) -> bool {
    let server = |a: &Account| a.server.trim_end_matches('/').to_owned();
    one.account_id == other.account_id && server(one) == server(other)
}

/// Gives a credential back; what went wrong if the relay may still take it.
async fn end_at_relay(account: &Account, credential: &str) -> Option<RelayError> {
    let relay = Relay::new(&account.server);
    let none = serde_json::Value::Null;
    let told = relay.api(Method::POST, "/api/logout", credential, none);
    // One the relay no longer knows is logged out there already.
    told.await.err().filter(|e| *e != RelayError::Unauthorized)
}

#[cfg(test)]
mod tests;
