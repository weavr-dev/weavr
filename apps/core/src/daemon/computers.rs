//! What other computers are to know of this one and its account, between the keys and the link
//! (`conversation-10` N-5, N-7).

use std::time::Duration;

use weavr_protocol::{Envelope, Kind, PresentBody, RELAY_ACCOUNT, SEALED};

use super::DaemonHandler;
use crate::account::{self, Account};
use crate::devices;
use crate::ipc::{PairCode, RelayError, Request, Response, refusal};
use crate::team_keys::Moment;

/// So long the other computer has to answer a code that was typed here. Those that show none are
/// silent, so without a limit nobody would hear that it was wrong.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

impl DaemonHandler {
    /// Takes what is about computers and keys; `false` if somebody else is to have it, too.
    pub(super) fn on_computers(&self, e: &Envelope) -> bool {
        if e.kind == Kind::Present && e.sender_account_id.as_deref() == Some(RELAY_ACCOUNT) {
            if let Ok(body) = serde_json::from_value::<PresentBody>(e.body.clone()) {
                self.team_keys.is_present(&body.account);
                self.carry_notes();
            }
            return false;
        }
        if self.team_keys.on_envelope(e) {
            self.computers_changed();
            return true;
        }
        let now = Moment::now();
        let back = self.team_keys.on_check(e, now);
        let Some(back) = back.or_else(|| self.team_keys.on_note(e, now)) else {
            return false;
        };
        self.carry(back);
        self.computers_changed();
        true
    }

    /// Somebody may be known now who was not, or not any more: also for messages that wait.
    pub(super) fn computers_changed(&self) {
        self.carry_notes();
    }

    /// Sends what others have still to hear. It is asked for at each turn of the link.
    pub(super) fn carry_notes(&self) {
        // Nothing counts as tried on a link that cannot carry it.
        if self.link.knows(SEALED) {
            self.carry(self.team_keys.due(Moment::now()));
        }
    }

    fn carry(&self, envelopes: Vec<Envelope>) {
        let Some(account) = account::load(&self.paths) else {
            return;
        };
        for envelope in envelopes {
            if !self.link.send(&account.account_id, &envelope) {
                return;
            }
        }
    }

    /// Whom this computer knows, and how: to read, like the messages.
    pub(super) fn known_people(&self, team: Option<&str>) -> Response {
        let Some(account) = account::load(&self.paths) else {
            return refusal("not_logged_in");
        };
        match self.team_keys.people(&account, team) {
            Ok(people) => Response::Computers { people },
            Err(_) => refusal("list_unreadable"),
        }
    }

    /// What makes a computer known. A person's; the caller was checked (N-12).
    pub(super) fn computer_request(&self, request: Request) -> Response {
        let Some(account) = account::load(&self.paths) else {
            return refusal("not_logged_in");
        };
        // Comparing with a teammate is a later part of the plan (N-6).
        let is_own = |of: Option<&String>| of.is_none_or(|of| *of == account.account_id);
        match request {
            Request::ComputerConfirm { device } => {
                match self.team_keys.confirms(&account, &device, Moment::now()) {
                    None => refusal("computer_not_saved"),
                    Some(false) => refusal("computer_not_confirmable"),
                    Some(true) => {
                        self.computers_changed();
                        Response::Saved
                    }
                }
            }
            Request::CodeShow { account: of } if is_own(of.as_ref()) => {
                if let Err(refused) = self.can_compare(&account) {
                    return refused;
                }
                let shown = self.team_keys.show_code(&account.account_id, Moment::now());
                match shown {
                    Err(why) => refusal(why.as_str()),
                    Ok((code, lasts)) => Response::CodeShown {
                        code,
                        expires_in_secs: u32::try_from(lasts.as_secs()).unwrap_or(u32::MAX),
                    },
                }
            }
            Request::CodeEnter {
                code,
                account: of,
                device,
            } if is_own(of.as_ref()) => self.enters(&account, &code, device.as_deref()),
            _ => refusal("unsupported_request"),
        }
    }

    /// The two speak to each other over the server alone.
    fn can_compare(&self, account: &Account) -> Result<(), Response> {
        match () {
            () if !self.link.stands(&account.account_id) => Err(refusal("not_linked")),
            () if !self.link.knows(SEALED) => Err(refusal("server_too_old")),
            () => Ok(()),
        }
    }

    fn enters(&self, account: &Account, code: &PairCode, device: Option<&str>) -> Response {
        if let Err(refused) = self.can_compare(account) {
            return refused;
        }
        let whose = &account.account_id;
        let (first, compared) = match self.team_keys.enter_code(code, whose, device) {
            Ok(begun) => begun,
            Err(why) => return refusal(why.as_str()),
        };
        self.carry(first);
        let compared = compared.recv_timeout(ANSWERS_WITHIN);
        self.team_keys.stops_typing();
        let Ok(compared) = compared else {
            return refusal("code_not_accepted");
        };
        let people = self.team_keys.people(account, None).unwrap_or_default();
        let me = people.into_iter().next();
        let its = me.and_then(|me| {
            let mut computers = me.computers.into_iter();
            computers.find(|c| c.device == compared.as_str())
        });
        its.map_or(refusal("code_not_accepted"), |computer| {
            Response::Compared {
                account: account.account_id.clone(),
                login: account.login.clone(),
                computer,
            }
        })
    }

    /// Takes a computer out of the account, and tells those of teammates (N-7). `true`: it is this
    /// one, which then has to leave.
    pub(super) async fn removes(
        &self,
        account: Option<&Account>,
        device: &str,
    ) -> Result<bool, Response> {
        let another = account.filter(|account| account.device_id != device);
        if let Some(account) = another {
            self.team_keys.is_leaving(account, device);
        }
        let removed = devices::remove(&self.paths, device).await;
        // Without an answer it may be out all the same: the server's next list says it.
        let nobody_knows = matches!(
            removed,
            Err(Response::RelayRefused {
                error: RelayError::Unreachable(_)
            })
        );
        if let Some(account) = another.filter(|_| !nobody_knows) {
            let is_out = removed.is_ok();
            self.team_keys.has_left_account(account, device, is_out);
            self.computers_changed();
        }
        removed
    }
}
