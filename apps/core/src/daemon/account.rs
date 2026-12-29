//! What a person does with their accounts, their devices and their teams. Every surface asks here;
//! the relay is only ever asked by the service, which alone has the credentials.

use std::future::Future;

use super::DaemonHandler;
use crate::account::{self, Account};
use crate::credentials;
use crate::desk::relay_refused;
use crate::devices::{self, not_saved};
use crate::ipc::{AccountView, LinkState, RelayError, Request, Response, refusal};
use crate::kept::{self, Kept};
use crate::logins::{Active, Step};
use crate::paths::StatePaths;
use crate::relay::{Method, Relay};
use crate::teams;

/// The answer, or the refusal in its place.
type Reply = Result<Response, Response>;

/// At the start of the service: finishes a switch that a stop interrupted, or takes it back, and
/// drops what an earlier version left of a login that was made anew.
pub(super) fn put_in_order(paths: &StatePaths, runtime: &tokio::runtime::Handle) {
    put_in_order_with(paths, runtime, credentials::can_keep_waiting());
}

/// `beside`: what needs the secure store is done beside the start, for which terminals wait.
fn put_in_order_with(paths: &StatePaths, runtime: &tokio::runtime::Handle, beside: bool) {
    credentials::settle(paths);
    let (paths, own) = (paths.clone(), runtime.clone());
    let clear = move || {
        if let Some((account, credential)) = credentials::drop_earlier(&paths) {
            own.spawn(async move { end_at_relay(&account, &credential).await });
        }
        #[cfg(target_os = "linux")]
        credentials::tidy(&paths);
        #[cfg(feature = "lock-messages")]
        crate::team_keys::Keeper::of(&paths).settle();
    };
    match beside {
        true => drop(runtime.spawn_blocking(clear)),
        false => clear(),
    }
}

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
        #[cfg(feature = "lock-messages")]
        self.team_keys.ends();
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
            // Whoever wrote it knows nothing of the files beside it.
            self.turn(|| put_in_order(&self.paths, &self.runtime)).await;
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
                Request::DeviceFind { device } => {
                    let found = devices::find(paths, &device).await;
                    #[cfg(feature = "lock-messages")]
                    let found = found.or_else(|no| self.finds_on_the_list(&device).ok_or(no));
                    found
                }
                Request::Teams => teams::list(paths).await,
                Request::TeamFind { team, member } => {
                    let (team, member) = (team.as_deref(), member.as_deref());
                    teams::find(paths, team, member, |all| self.talk.name_members(all)).await
                }
                Request::TeamMembers { team } => {
                    teams::members(paths, &team, |all| self.talk.name_members(all)).await
                }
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
                    let leaves = self.make_room(replace_removed, change).await?;
                    self.has_room(leaves.is_some())?;
                    let (dev, leaves) = (dev.as_deref(), Active::Leaves(leaves));
                    Ok(self.logins.start(server, name, dev, leaves).await)
                }
                Request::AccountAdd { server, name, dev } => {
                    if !weavr_client::is_safe_address(&server) {
                        return Err(refusal("server_insecure"));
                    }
                    self.has_room(false)?;
                    let started = self
                        .logins
                        .start(server, name, dev.as_deref(), Active::Stays);
                    Ok(started.await)
                }
                Request::LoginWait { login } => self.login_step(&login).await,
                Request::Logout => self.log_out().await,
                Request::Accounts => Ok(self.accounts()),
                Request::AccountUse { account, end_live } => {
                    self.use_account(&account, end_live).await
                }
                Request::AccountRemove { account } => self.remove_account(&account).await,
                Request::DeviceRename { device, name } => {
                    devices::rename(paths, &device, &name).await
                }
                Request::DeviceRemove { device } => {
                    let account = account::load(paths);
                    #[cfg(feature = "lock-messages")]
                    let removed = self.removes(account.as_ref(), &device).await;
                    #[cfg(not(feature = "lock-messages"))]
                    let removed = devices::remove(paths, &device).await;
                    if removed? && let Some(account) = account {
                        let _alone = self.logins.alone().await;
                        self.key_ends(&account).await;
                        self.leave(&account).await;
                        self.key_ended(&account);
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
        if removed || !has_credential(&known)? {
            self.leave(&known).await;
            return Ok(None);
        }
        if change {
            Ok(Some(known.device_id))
        } else {
            Err(refusal("already_logged_in"))
        }
    }

    /// One at a time, so that of two logins confirmed together the second finds the first. Whom
    /// it confirms decides what becomes of it (`identity-3` 3.3).
    async fn login_step(&self, login: &str) -> Reply {
        let _alone = self.logins.alone().await;
        let here = account::load(&self.paths);
        let has = match &here {
            Some(account) if has_credential(account)? => here.clone(),
            _ => None,
        };
        // Before the relay is asked: once it has said yes, this computer is a device there.
        let barred = |here: &Account| self.logins.is_barred_by(login, here);
        if has.as_ref().is_some_and(barred) {
            return Err(refusal("already_logged_in"));
        }
        let (account, credential, active) = match self.logins.step(login).await {
            Step::Reply(reply) => return Ok(reply),
            Step::Done(account, credential, active) => (account, credential, active),
        };
        let works = has.filter(|_| !self.active_needs_login());
        if let Some(here) = works.filter(|here| is_same(here, &account)) {
            // Not the credential in use: this login made this computer a device once more.
            let relay = end_at_relay(&account, &credential).await;
            let account = Box::new(here);
            return Ok(Response::LoggedIn {
                account,
                same: true,
                relay,
            });
        }
        let stays = active == Active::Stays;
        let leaves = here.filter(|here| !stays || is_same(here, &account));
        let known = match self.known(&account, leaves.is_some()).await {
            Ok(known) => known,
            Err(refused) => {
                end_at_relay(&account, &credential).await;
                return Err(refused);
            }
        };
        let left = match leaves {
            // The same person logs in anew: the earlier key has still to introduce the new one.
            Some(here) if is_same(&here, &account) => self.part_from(&here).await,
            Some(here) => self.log_out_of(&here).await,
            None => None,
        };
        let (to, unused) = match known {
            // All that it has here belongs to the login it was kept with.
            Some(kept) => (kept, end_at_relay(&account, &credential).await),
            None => {
                #[cfg(feature = "lock-messages")]
                {
                    let now = crate::team_keys::Moment::now();
                    self.team_keys.is_logged_in(&account, &self.working(), now);
                }
                if let Err(e) = credentials::keep(&self.paths, &account, &credential) {
                    end_at_relay(&account, &credential).await;
                    return Err(not_saved(e));
                }
                (account, None)
            }
        };
        let account = Box::new(self.switch(&to, false).await?);
        Ok(Response::LoggedIn {
            account,
            same: false,
            relay: left.or(unused),
        })
    }

    /// The kept account that a login confirmed, if the relay still accepts it as it is here;
    /// `None` if that login is to be written down. An error if it is not to be used at all.
    async fn known(&self, account: &Account, leaves: bool) -> Result<Option<Account>, Response> {
        let (here, kept) = credentials::accounts(&self.paths);
        let Some(its) = kept.iter().find(|k| is_same(&k.account, account)) else {
            let there = kept.len() + usize::from(here.is_some() && !leaves);
            return match there < kept::MOST {
                true => Ok(None),
                false => Err(refusal("too_many_accounts")),
            };
        };
        match self.still_accepted(its).await {
            Ok(()) => Ok(Some(its.account.clone())),
            Err(Refused::NeedsLogin) => Ok(None),
            Err(Refused::Unknown(why)) => Err(why),
        }
    }

    /// Refuses a login that could only confirm one account too many; one that needs a login may
    /// still get it. `leaves`: the active account goes with it.
    fn has_room(&self, leaves: bool) -> Result<(), Response> {
        let (here, kept) = credentials::accounts(&self.paths);
        let here = here.filter(|_| !leaves);
        let there = kept.len() + usize::from(here.is_some());
        let waits =
            kept.iter().any(|k| k.needs_login) || here.is_some() && self.active_needs_login();
        match there < kept::MOST || waits {
            true => Ok(()),
            false => Err(refusal("too_many_accounts")),
        }
    }

    fn active_needs_login(&self) -> bool {
        let state = self.link.state();
        matches!(state, LinkState::Removed | LinkState::CredentialMissing) || self.key_is_lost()
    }

    /// The accounts here whose login works, as far as that is known without asking.
    #[cfg(feature = "lock-messages")]
    fn working(&self) -> std::collections::BTreeSet<String> {
        let (here, kept) = credentials::accounts(&self.paths);
        let here = here.filter(|_| !self.active_needs_login());
        let kept = kept.into_iter().filter(|k| !k.needs_login);
        let all = here.into_iter().chain(kept.map(|k| k.account));
        all.map(|account| kept::id(&account)).collect()
    }

    /// The key of the active account for the team is gone. A registration gets no second one, so
    /// only a new login helps (`conversation-10` K-1).
    fn key_is_lost(&self) -> bool {
        #[cfg(feature = "lock-messages")]
        return matches!(self.team_keys.own(), Some(crate::team_keys::Own::Lost));
        #[cfg(not(feature = "lock-messages"))]
        false
    }

    /// For their person alone: nobody is asked, neither the relay nor the secure store.
    fn accounts(&self) -> Response {
        let view = |account: &Account, active: bool, login_needed: bool| AccountView {
            id: kept::id(account),
            login: account.login.clone(),
            server: account.server.clone(),
            active,
            login_needed,
        };
        let (here, kept) = credentials::accounts(&self.paths);
        let here = here.map(|a| view(&a, true, self.active_needs_login()));
        let kept = kept.iter().map(|k| view(&k.account, false, k.needs_login));
        Response::Accounts {
            accounts: here.into_iter().chain(kept).collect(),
        }
    }

    async fn use_account(&self, wanted: &str, end_live: bool) -> Reply {
        let _alone = self.logins.alone().await;
        let (here, kept) = credentials::accounts(&self.paths);
        if let Some(here) = here.filter(|a| kept::id(a) == wanted) {
            let account = Box::new(here);
            return Ok(Response::LoggedIn {
                account,
                same: true,
                relay: None,
            });
        }
        let its = kept.iter().find(|k| kept::id(&k.account) == wanted);
        let its = its.ok_or_else(|| refusal("account_not_found"))?;
        self.still_accepted(its).await.map_err(|no| match no {
            Refused::NeedsLogin => refusal("login_needed"),
            Refused::Unknown(why) => why,
        })?;
        let account = Box::new(self.switch(&its.account, end_live).await?);
        Ok(Response::LoggedIn {
            account,
            same: false,
            relay: None,
        })
    }

    /// Whether the relay still accepts this computer for a kept account. That it does not is
    /// noted; whoever cannot say changes nothing.
    async fn still_accepted(&self, kept: &Kept) -> Result<(), Refused> {
        let account = &kept.account;
        let stored = credentials::stored_credential(account).map_err(|e| {
            tracing::warn!(kind = ?e.kind(), "the secure store could not be read");
            Refused::Unknown(refusal("credential_unreadable"))
        })?;
        let accepts = match stored {
            Some(credential) => {
                let relay = Relay::new(&account.server);
                let none = serde_json::Value::Null;
                match relay.api(Method::GET, "/api/me", &credential, none).await {
                    Ok(me) if me["account_id"].is_string() => {
                        me["account_id"] == account.account_id
                            && me["device_id"] == account.device_id
                    }
                    Err(RelayError::Unauthorized) => false,
                    Ok(_) => {
                        let what = "it did not say whose computer this is".to_owned();
                        return Err(Refused::Unknown(relay_refused(RelayError::Unreachable(
                            what,
                        ))));
                    }
                    Err(e) => return Err(Refused::Unknown(relay_refused(e))),
                }
            }
            None => false,
        };
        if kept.needs_login == accepts {
            credentials::mark(&self.paths, account, !accepts);
        }
        accepts.then_some(()).ok_or(Refused::NeedsLogin)
    }

    /// Makes the kept account `to` the active one (`identity-3` 3.2). The relay was asked before:
    /// a refusal is to end nothing here.
    async fn switch(&self, to: &Account, end_live: bool) -> Result<Account, Response> {
        if self.remote.is_live() && !end_live {
            return Err(refusal("live_now"));
        }
        let failed = |e: std::io::Error| {
            tracing::warn!(kind = ?e.kind(), "the account was not switched");
            refusal(&format!("switch_failed: {e}"))
        };
        // What the account that leaves is told and what is taken back needs its credential, so
        // it comes first.
        let ended = self.remote.keep_shares(|_| false);
        if let Some(this) = self.me.upgrade().filter(|_| !ended.is_empty()) {
            let take_back = move || ended.iter().for_each(|id| this.take_back(id));
            let _ = tokio::task::spawn_blocking(take_back).await;
        }
        if self.remote.is_on() {
            self.remote.turn_off().1.map_err(failed)?;
        }
        let needs_login = self.active_needs_login();
        self.link.close().await;
        #[cfg(feature = "lock-messages")]
        self.team_keys.ends();
        let wanted = kept::id(to);
        let switch = || credentials::switch(&self.paths, &wanted, needs_login);
        let turned = self.remote.change_place(switch);
        self.conversations.account_changed();
        self.conversations.end_ungranted();
        self.talk.account_changed();
        *self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.link.reload();
        turned.map_err(failed)
    }

    /// What a switch could not move into place is tried again.
    pub(super) fn finish_switch(&self) {
        if kept::grants_wait(&self.paths) || kept::pairings_wait(&self.paths) {
            self.remote
                .change_place(|| credentials::settle(&self.paths));
        }
    }

    /// As [`Self::log_out`], for any account of this computer.
    async fn remove_account(&self, wanted: &str) -> Reply {
        let _alone = self.logins.alone().await;
        let (here, kept) = credentials::accounts(&self.paths);
        if let Some(here) = here.filter(|a| kept::id(a) == wanted) {
            let relay = self.log_out_of(&here).await;
            return Ok(Response::LoggedOut { relay });
        }
        let its = kept.into_iter().map(|k| k.account);
        let its = { its }.find(|a| kept::id(a) == wanted);
        let its = its.ok_or_else(|| refusal("account_not_found"))?;
        #[cfg(feature = "lock-messages")]
        crate::team_keys::Keeper::of(&self.paths).ends(&its);
        let relay = tell_the_end(&its).await;
        credentials::remove(&self.paths, &its);
        self.key_ended(&its);
        self.conversations.account_removed(&its.account_id);
        Ok(Response::LoggedOut { relay })
    }

    /// The relay is told if it can be; this computer leaves the account either way.
    async fn log_out(&self) -> Reply {
        let _alone = self.logins.alone().await;
        let account = account::load(&self.paths).ok_or_else(|| refusal("not_logged_in"))?;
        let relay = self.log_out_of(&account).await;
        Ok(Response::LoggedOut { relay })
    }

    /// The person of `account` leaves it. Its key for the team goes with it, unlike with a login
    /// that only ended (`conversation-10` K-2).
    async fn log_out_of(&self, account: &Account) -> Option<RelayError> {
        self.key_ends(account).await;
        let relay = self.part_from(account).await;
        self.key_ended(account);
        relay
    }

    /// Notes that the key of `account` is to go, before the account does.
    async fn key_ends(&self, _account: &Account) {
        #[cfg(feature = "lock-messages")]
        {
            // A new link would make one where there is none yet.
            self.link.close().await;
            crate::team_keys::Keeper::of(&self.paths).ends(_account);
        }
    }

    /// `account` is not here any more: what was noted of its key is carried out.
    fn key_ended(&self, _account: &Account) {
        #[cfg(feature = "lock-messages")]
        crate::team_keys::Keeper::of(&self.paths).ended(_account);
    }

    /// Tells the relay and leaves `account`; gives why the relay could not be told.
    async fn part_from(&self, account: &Account) -> Option<RelayError> {
        let relay = tell_the_end(account).await;
        self.leave(account).await;
        relay
    }

    async fn leave(&self, account: &Account) {
        let log_out = || credentials::log_out(&self.paths, account);
        self.turn(log_out).await;
    }
}

/// Why a kept account cannot become the active one now.
enum Refused {
    /// The relay does not accept this computer for it any more.
    NeedsLogin,
    /// Nobody could say; this is the answer.
    Unknown(Response),
}

/// Whether the credential of this login is there. One that is only out of reach is not gone, and
/// neither is its account: their person can unlock the keyring, or log out.
fn has_credential(account: &Account) -> Result<bool, Response> {
    match credentials::stored_credential(account) {
        Err(e) if credentials::is_out_of_reach(&e) => Err(refusal("keyring_locked")),
        read => Ok(read.ok().flatten().is_some()),
    }
}

/// Whether both are the same person's account; each login makes another device of it.
fn is_same(one: &Account, other: &Account) -> bool {
    kept::id(one) == kept::id(other)
}

/// Gives the credential of an account back that leaves; what went wrong if the relay may still
/// take it.
async fn tell_the_end(account: &Account) -> Option<RelayError> {
    match credentials::stored_credential(account) {
        Ok(Some(credential)) => end_at_relay(account, &credential).await,
        // Nothing to tell it with, and nobody here who could use it.
        Ok(None) => None,
        Err(e) => Some(RelayError::Unreachable(format!("secure store: {e}"))),
    }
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
