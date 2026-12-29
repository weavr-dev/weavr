//! What other computers are to know of this one and its account, between the keys and the link
//! (`conversation-10` N-5, N-7).

use weavr_protocol::{Envelope, Kind, PresentBody, RELAY_ACCOUNT, SEALED};

use super::DaemonHandler;
use crate::account::{self, Account};
use crate::devices;
use crate::ipc::{RelayError, Response};
use crate::team_keys::Moment;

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
