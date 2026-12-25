//! A terminal shared live with one person (`remote-2`): the grant as its owner confirmed it, its
//! code, and the browser that used the code. Kept in memory only: a sharing ends with its
//! session, and every session ends with this service.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;
use weavr_client::{Held, now_ms};
use weavr_policy::{Decision, Grant, Operation, Reason, Scope, SharedRequest, decide_shared};

use super::RemoteLimits;
use super::pair::PairSlot;
use super::store::Browser;
use crate::account::Account;

pub struct Share {
    held: Held,
    grant: Grant,
    session: String,
    /// Its end by a clock that nobody sets back.
    until: Instant,
    /// Its one code.
    pub slot: PairSlot,
    /// The browser that used the code. It may come back without one.
    pub browser: Option<Browser>,
    /// The relay's calls of the last hour.
    pub calls: VecDeque<Instant>,
}

impl Share {
    /// `None` unless `held` lets one person watch one session now, and in this build. The relay
    /// made its id, which goes into the handshake and the log.
    pub fn new(held: &Held, owner: &Account, limits: RemoteLimits) -> Option<Share> {
        let ends = weavr_types::ms_of_iso8601(held.expires_at.as_deref()?)?;
        let left = Duration::from_millis(u64::try_from(ends.checked_sub(now_ms())?).ok()?);
        let scope = held.scope()?;
        let Scope::Session(session) = scope.clone() else {
            return None;
        };
        let share = Share {
            grant: Grant {
                id: held.id.clone(),
                team_id: held.team_id.clone(),
                owner_account_id: owner.account_id.clone(),
                owner_device_id: owner.device_id.clone(),
                grantee_account_id: held.grantee.clone(),
                scope,
                capabilities: held.capabilities.clone(),
                mode: held.approval_mode,
                expires_at: Some(ends / 1000),
                revoked: false,
                voided: false,
            },
            held: held.clone(),
            session,
            until: Instant::now().checked_add(left)?,
            slot: PairSlot::new(limits),
            browser: None,
            calls: VecDeque::new(),
        };
        (weavr_protocol::is_id(&held.id, "grt_") && share.stands()).then_some(share)
    }

    pub fn held(&self) -> &Held {
        &self.held
    }

    pub fn until(&self) -> Instant {
        self.until
    }

    pub fn session(&self) -> &str {
        &self.session
    }

    /// Whether no browser used the code and none can any more.
    pub fn unused(&mut self, now: Instant) -> bool {
        self.browser.is_none() && !self.slot.works(now.into_std())
    }

    /// `Policy.decide_shared`. `session`: the terminal it is about, if one is named; `key`: the
    /// one the browser proved.
    pub fn decide(
        &self,
        operation: Operation,
        session: Option<&str>,
        key: Option<&[u8; 32]>,
    ) -> Decision {
        let browser = self.browser.as_ref();
        let paired = browser.zip(key).is_some_and(|(b, key)| b.has(key));
        decide_shared(&SharedRequest {
            grant: (Instant::now() < self.until).then_some(&self.grant),
            // Who it is, no message says: it is whom the owner gave the code (D-1). This computer
            // knows that person by the login in the grant, so that stands on both sides here. The
            // relay, which knows the accounts, compares those before it calls.
            account_id: self.grant.grantee_account_id.as_deref().unwrap_or_default(),
            session_id: session.unwrap_or(&self.session),
            operation,
            paired_grant_id: paired.then_some(&self.grant.id),
            now: now_ms() / 1000,
        })
    }

    /// Whether everything holds but the key, which the rule asks for last.
    pub fn stands(&self) -> bool {
        let decision = self.decide(Operation::Watch, None, None);
        matches!(decision, Decision::Deny { reason, .. } if reason == Reason::NotPaired)
    }
}

#[cfg(test)]
pub(crate) mod tests;
