//! What a person does with their account, its devices and its teams. Every surface asks here;
//! the relay is only ever asked by the service, which alone has the credential.

use std::future::Future;

use super::DaemonHandler;
use crate::account::{self, Account};
use crate::credentials;
use crate::desk::Desk;
use crate::devices::{self, not_saved};
use crate::ipc::{LinkState, RelayError, Request, Response, refusal};
use crate::logins::Step;
use crate::relay::Method;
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

    /// The account in `account.json` changed: the link and remote access follow.
    pub(super) fn account_changed(&self) {
        self.drop_key(self.remote.account_changed());
        self.link.reload();
        self.conversations.end_ungranted();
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
                } => {
                    // The credential goes with every request to it.
                    if !weavr_client::is_safe_address(&server) {
                        return Err(refusal("server_insecure"));
                    }
                    self.make_room(replace_removed)?;
                    Ok(self.logins.start(server, name, dev.as_deref()).await)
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
                        self.leave(&account);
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

    /// Before a login: an account that no longer works is forgotten, one that does is kept.
    fn make_room(&self, replace_removed: bool) -> Result<(), Response> {
        let Some(known) = account::load(&self.paths) else {
            return Ok(());
        };
        let removed = replace_removed && self.link.state() == LinkState::Removed;
        if !removed && credentials::credential(&known).is_some() {
            return Err(refusal("already_logged_in"));
        }
        self.leave(&known);
        Ok(())
    }

    /// One at a time, so that of two logins confirmed together the second finds the first.
    async fn login_step(&self, login: &str) -> Reply {
        let _alone = self.logins.alone().await;
        // Before the relay is asked: once it has said yes, this computer is a device there.
        let works = |a: Account| credentials::credential(&a).is_some();
        if self.logins.waits(login) && account::load(&self.paths).is_some_and(works) {
            return Err(refusal("already_logged_in"));
        }
        let (account, credential) = match self.logins.step(login).await {
            Step::Reply(reply) => return Ok(reply),
            Step::Done(account, credential) => (account, credential),
        };
        credentials::log_in(&self.paths, &account, &credential).map_err(not_saved)?;
        self.account_changed();
        Ok(Response::LoggedIn {
            account: Box::new(account),
        })
    }

    /// The relay is told if it can be; this computer leaves the account either way.
    async fn log_out(&self) -> Reply {
        let account = account::load(&self.paths).ok_or_else(|| refusal("not_logged_in"))?;
        let mut relay = None;
        if let Ok(desk) = Desk::open(&self.paths) {
            let told = desk.try_call(Method::POST, "/api/logout", serde_json::Value::Null);
            // One the relay no longer knows is logged out there already.
            relay = told.await.err().filter(|e| *e != RelayError::Unauthorized);
        }
        self.leave(&account);
        Ok(Response::LoggedOut { relay })
    }

    fn leave(&self, account: &Account) {
        credentials::log_out(&self.paths, account);
        self.account_changed();
    }
}
