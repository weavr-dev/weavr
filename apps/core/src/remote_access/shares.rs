//! A terminal shared live with one person (`remote-2`): the grant as its owner confirmed it, its
//! code, and the browser that used the code. Kept in memory only: a sharing ends with its
//! session, and every session ends with this service.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;
use weavr_client::{Held, now_ms};
use weavr_policy::{
    Capability, Decision, Grant, Operation, Reason, Scope, SharedRequest, decide_shared,
};

use super::RemoteLimits;
use super::pair::PairSlot;
use super::store::Browser;
use crate::account::Account;
use crate::ipc::{PairState, RemoteShared};

/// How long a browser may be away before it counts as a new arrival, and how long the windows
/// are told of a sharing that ended.
pub const MINUTE: Duration = Duration::from_secs(60);

/// What came of a sharing. It outlasts the sharing: a visit that was over before a window looked
/// is told all the same (`remote-2` R-7).
pub struct Seen {
    held: Held,
    session: String,
    since_ms: i64,
    code: PairState,
    used_at_ms: Option<i64>,
    visits: u32,
    /// When its browser was last here; while it is, when it came.
    last: Option<(Instant, i64)>,
    typed: bool,
    /// Since when it is known to be over.
    ended: Option<Instant>,
}

/// The streams of one sharing, as the windows are told of them.
pub struct Streams {
    /// Any at all: one may be the last attempt with the code.
    pub open: bool,
    /// One whose browser proved that it is there.
    pub here: bool,
    /// The same, or one that was cut and is not gone yet.
    pub going: bool,
}

impl Seen {
    pub fn new(share: &Share) -> Seen {
        Seen {
            held: share.held.clone(),
            session: share.session.clone(),
            since_ms: now_ms(),
            code: PairState::None,
            used_at_ms: None,
            visits: 0,
            last: None,
            typed: false,
            ended: None,
        }
    }

    /// The code was used, and by whom.
    pub fn used(&mut self, code: PairState) {
        self.code = code;
        self.used_at_ms = Some(now_ms());
        self.came(false);
    }

    /// How the code ended without having been used.
    pub fn code_over(&mut self, code: PairState) {
        self.code = code;
    }

    /// Its browser is there; `beside`: another of its streams was, all along.
    pub fn came(&mut self, beside: bool) {
        let now = Instant::now();
        let back = self
            .last
            .is_some_and(|(at, _)| now.duration_since(at) < MINUTE);
        if !beside && !back {
            self.visits += 1;
        }
        self.last = Some((now, now_ms()));
    }

    pub fn left(&mut self) {
        self.last = Some((Instant::now(), now_ms()));
    }

    pub fn typed(&mut self) {
        self.typed = true;
    }

    /// As the windows are told; `None` once that is long enough after its end. `share`: while it
    /// stands. `stays`: how long the sign names who has gone.
    pub fn told(
        &mut self,
        share: Option<&mut Share>,
        streams: &Streams,
        stays: Duration,
    ) -> Option<RemoteShared> {
        let now = Instant::now();
        let ended = share.is_none();
        match share {
            Some(share) => self.code = share.slot.state(now.into_std(), streams.open),
            None => {
                let since = *self.ended.get_or_insert(now);
                if now.duration_since(since) >= MINUTE {
                    return None;
                }
                if matches!(self.code, PairState::None | PairState::Waiting { .. }) {
                    self.code = PairState::Withdrawn;
                }
            }
        }
        let lately = self
            .last
            .is_some_and(|(at, _)| now.duration_since(at) < stays);
        Some(RemoteShared {
            grant_id: self.held.id.clone(),
            // A grant without the one or the other is never shared.
            login: self.held.grantee.clone().unwrap_or_default(),
            expires_at: self.held.expires_at.clone().unwrap_or_default(),
            session_id: self.session.clone(),
            alias: self.held.session_alias.clone(),
            types: self.held.capabilities.contains(&Capability::Control),
            since_ms: self.since_ms,
            code: self.code.clone(),
            used_at_ms: self.used_at_ms,
            visits: self.visits,
            here: streams.here,
            last_here_ms: match streams.here {
                true => Some(now_ms()),
                false => self.last.map(|(_, ms)| ms),
            },
            typed: self.typed,
            on_sign: streams.going || lately,
            ended,
        })
    }
}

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
