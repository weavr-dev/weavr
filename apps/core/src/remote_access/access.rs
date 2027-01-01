//! Who may reach this computer now: the setting, the paired browsers, the terminals shared with
//! a teammate and the open streams. Every surface and every stream asks here (WR-ARC-02); the
//! rules themselves are [`weavr_policy::decide_own`] for its owner's browsers, with
//! [`weavr_policy::may_approve`] for the questions of teammates and
//! [`weavr_policy::may_message`] for the messages of the team, and
//! [`weavr_policy::decide_shared`] for a teammate's. Neither answers for the other.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};
use weavr_client::Held;
use weavr_policy::{
    ApprovalRequest, Capability, Decision, Limits, MessageRequest, Operation, OwnLocal, OwnRequest,
    Reason, decide_own, may_approve, may_message,
};
use weavr_protocol::remote::{ByeReason, Purpose, RefuseReason, RemoteOpenBody};

use super::RemoteLimits;
use super::pair::PairSlot;
use super::shares::{MINUTE, Seen, Share, Streams};
use super::store::{Browser, Owner, Store, Switch};
use crate::account::{self, Account};
pub use crate::ipc::RemoteConnected as Connected;
use crate::ipc::{PairCode, PairState, SignWindows};
use crate::ipc::{RemoteShared, RemoteWatching};
use crate::kept;
use crate::paths::StatePaths;
use crate::sizes::SizeHub;
use weavr_client::now_ms;

/// The time [`Limits::per_hour`] is about.
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Whether `id` has the shape of a stream's id. It comes from the relay, and becomes part of an
/// address and of the log.
pub fn is_stream_id(id: &str) -> bool {
    let digits = id.strip_prefix("rst_").unwrap_or_default();
    digits.len() == 24
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Notes one more at `now`, unless there were `most` within the last minute.
pub(super) fn within_a_minute(times: &mut VecDeque<Instant>, most: usize, now: Instant) -> bool {
    within(MINUTE, times, most, now)
}

fn within(span: Duration, times: &mut VecDeque<Instant>, most: usize, now: Instant) -> bool {
    while times
        .front()
        .is_some_and(|t| now.duration_since(*t) >= span)
    {
        times.pop_front();
    }
    let fits = times.len() < most;
    if fits {
        times.push_back(now);
    }
    fits
}

/// At the same time in the same network, and of those how many that have not shown who they are.
const MAX_NEAR: usize = 8;
const MAX_NEAR_UNKNOWN: usize = 2;
/// Their place in [`Inner::minutes`].
const NEAR: usize = 2;

/// Which streams to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which<'a> {
    All,
    /// Those of the owner's own browsers.
    Own,
    /// Those that came straight, in the same network.
    Near,
    /// By the browser's id.
    Browser(&'a str),
    /// By the grant's id.
    Share(&'a str),
    One(u64),
}

/// What a stream was opened for, from the relay's call to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
enum About {
    /// The owner's own access.
    Own,
    /// One sharing, and nothing beside it.
    Share {
        grant_id: String,
        /// The terminal it is about.
        session: String,
        /// Since when a window shows the sign ([`SignWindows::since`]).
        sign: u64,
    },
}

/// Why a finished pairing was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairError {
    /// The code was used, replaced or too old by then.
    CodeOver,
    NotSaved,
}

pub struct RemoteAccess {
    me: Weak<RemoteAccess>,
    paths: StatePaths,
    limits: RemoteLimits,
    sizes: Arc<SizeHub>,
    windows: SignWindows,
    inner: Mutex<Inner>,
    /// Has another owner for every thread that types for a browser of the owner; and for those
    /// of teammates.
    typists: [Arc<()>; 2],
    /// Held while the secure store is read or changed.
    keys: Mutex<()>,
    /// Where it listens in the network now.
    near_at: Mutex<Option<SocketAddr>>,
}

struct Inner {
    /// Whose computer this is; the store belongs to it and goes with it.
    account: Option<Account>,
    store: Store,
    slot: PairSlot,
    /// By the grant's id.
    shares: HashMap<String, Share>,
    /// What came of each, also of those that ended a moment ago; by the grant's id.
    seen: BTreeMap<String, Seen>,
    /// The sessions a teammate typed in. Kept past the end of the sharing, of the account and of
    /// the session itself: what they started there may go on.
    typed_by_others: BTreeSet<String>,
    streams: HashMap<u64, Open>,
    next: u64,
    /// For the owner's own browsers, for teammates, and for whoever finds the port in the network:
    /// none uses up what another needs.
    minutes: [LastMinute; 3],
    /// By the browser's id: who was here since remote access was turned on.
    visits: BTreeMap<String, Visit>,
    /// [`RemoteAccess::last_arrival`].
    arrival: i64,
}

/// What came within the last minute.
#[derive(Default)]
struct LastMinute {
    shakes: VecDeque<Instant>,
    /// The relay's calls.
    calls: VecDeque<Instant>,
}

impl About {
    fn is_shared(&self) -> bool {
        matches!(self, About::Share { .. })
    }

    fn is_of(&self, grant: &str) -> bool {
        matches!(self, About::Share { grant_id, .. } if grant_id == grant)
    }
}

struct Open {
    about: About,
    cut: watch::Sender<Option<ByeReason>>,
    /// It came straight, in the same network.
    near: bool,
    /// Set once the browser proved that it is there.
    browser: Option<There>,
    /// An attempt with the pairing code is going on.
    pairing: bool,
}

/// The browser at the other end of a stream.
struct There {
    shown: Connected,
    key: [u8; 32],
    since: Instant,
}

/// What stays of a browser when its streams are over.
#[derive(Default)]
struct Visit {
    /// The sessions it typed in; what it started there may go on.
    typed_in: BTreeSet<String>,
    /// When its last stream was over.
    left: Option<Instant>,
}

/// What a cut leaves behind.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// Whether a browser was here at all.
    pub used: bool,
    /// The sessions it typed in, also such that ended a moment ago.
    pub typed_in: BTreeSet<String>,
}

/// A code and how to follow it.
#[derive(Debug)]
pub struct Offered {
    pub code: PairCode,
    /// The number [`RemoteAccess::pairing`] gives for this code.
    pub offer: u64,
    pub expires_in_secs: u32,
}

impl Open {
    fn lives(&self) -> bool {
        self.cut.borrow().is_none()
    }
}

impl Inner {
    fn cut(&mut self, which: Which<'_>, reason: ByeReason) {
        for (number, stream) in &self.streams {
            let meant = match which {
                Which::All => true,
                Which::Own => stream.about == About::Own,
                Which::Near => stream.near,
                Which::Browser(id) => {
                    let browser = stream.browser.as_ref();
                    stream.about == About::Own && browser.is_some_and(|b| b.shown.browser_id == id)
                }
                Which::Share(id) => stream.about.is_of(id),
                Which::One(one) => *number == one,
            };
            if meant && stream.lives() {
                stream.cut.send_replace(Some(reason));
            }
        }
    }

    /// The account left this computer; `next` takes its place, with nothing of it.
    fn leave(&mut self, next: Option<Account>) -> Option<Account> {
        self.cut(Which::Own, ByeReason::NotPaired);
        self.cut(Which::All, ByeReason::EndedByOwner);
        self.shares.clear();
        self.slot.withdraw();
        self.visits.clear();
        forgotten(self.store.clear(next.as_ref().map(Owner::of)));
        std::mem::replace(&mut self.account, next)
    }

    /// The sharing a stream was opened for, and the key its browser proved. The error is why it
    /// ends: no window shows the sign any more, or nothing is shared. `sign`: as it is now.
    fn sharing(
        &mut self,
        stream: u64,
        sign: Option<u64>,
    ) -> Result<(&mut Share, Option<&[u8; 32]>), ByeReason> {
        let open = self.streams.get(&stream).ok_or(ByeReason::Internal)?;
        if let Some(reason) = *open.cut.borrow() {
            return Err(reason);
        }
        let About::Share {
            grant_id,
            sign: then,
            ..
        } = &open.about
        else {
            return Err(ByeReason::Internal);
        };
        if sign != Some(*then) {
            return Err(ByeReason::NoSign);
        }
        let share = standing(&mut self.shares, grant_id).ok_or(ByeReason::EndedByOwner)?;
        Ok((share, open.browser.as_ref().map(|b| &b.key)))
    }

    /// The browser of `stream` is there, in the sharing `grant`.
    fn came(&mut self, grant: &str, stream: u64) {
        let mut others = self.streams.iter().filter(|(number, _)| **number != stream);
        let beside = others.any(|(_, s)| s.about.is_of(grant) && s.browser.is_some());
        if let Some(seen) = self.seen.get_mut(grant) {
            seen.came(beside);
        }
    }

    /// Every sharing as the windows are told of it; what is over for long is forgotten.
    fn told(&mut self, stays: Duration) -> Vec<RemoteShared> {
        let Inner {
            shares,
            seen,
            streams,
            ..
        } = self;
        let mut all = Vec::new();
        seen.retain(|id, seen| {
            let its = || streams.values().filter(|s| s.about.is_of(id));
            let streams = Streams {
                open: its().any(Open::lives),
                here: its().any(|s| s.lives() && s.browser.is_some()),
                going: its().any(|s| s.browser.is_some()),
            };
            let told = seen.told(standing(shares, id), &streams, stays);
            let stays = told.is_some();
            all.extend(told);
            stays
        });
        all.sort_by_key(|s| s.since_ms);
        all
    }

    /// `Policy.decide_own` for one of the owner's browsers.
    fn own(&self, open: &Open, operation: Operation) -> Decision {
        decide_own(&self.own_request(
            open,
            match operation {
                Operation::Watch => Capability::View,
                Operation::Type | Operation::Other => Capability::Control,
            },
        ))
    }

    /// `Policy.may_approve` for one of them, with its switch as it is now.
    fn approves(&self, open: &Open) -> Decision {
        let browser = open.browser.as_ref();
        let browser = browser.and_then(|b| self.store.find(&b.key));
        may_approve(&ApprovalRequest {
            own: self.own_request(open, Capability::Ask),
            switch_on: browser.is_some_and(|b| b.remote_approval),
        })
    }

    /// `Policy.may_message` for one of them, likewise.
    fn messages(&self, open: &Open) -> Decision {
        let browser = open.browser.as_ref();
        let browser = browser.and_then(|b| self.store.find(&b.key));
        may_message(&MessageRequest {
            own: self.own_request(open, Capability::Control),
            switch: browser.and_then(|b| b.remote_messages),
        })
    }

    fn own_request(&self, open: &Open, capability: Capability) -> OwnRequest {
        let browser = open.browser.as_ref();
        OwnRequest {
            authenticated: browser.is_some(),
            // A stream lives only as long as the account it was opened for: both end together.
            same_account: self.account.is_some(),
            device_active: self.account.is_some(),
            local: Some(OwnLocal {
                remote_on: self.store.is_on(),
                paired: browser.is_some_and(|b| self.store.find(&b.key).is_some()),
            }),
            capability,
        }
    }
}

/// The sharing with this grant. One that is over is forgotten, with the key of its browser.
fn standing<'a>(shares: &'a mut HashMap<String, Share>, grant_id: &str) -> Option<&'a mut Share> {
    if !shares.get(grant_id)?.stands() {
        shares.remove(grant_id);
    }
    shares.get_mut(grant_id)
}

/// What a browser is told when the rule says no.
fn bye(reason: Reason) -> ByeReason {
    match reason {
        Reason::NotPaired => ByeReason::NotPaired,
        // One answer, however a sharing ended (`remote-2`, "This is no longer shared").
        Reason::RemoteOff
        | Reason::NoGrant
        | Reason::Expired
        | Reason::Revoked
        | Reason::Voided
        | Reason::PersonNotNamed
        | Reason::EndNotAllowed => ByeReason::EndedByOwner,
        // What the sharing does not hold; Weavr's own page never asks for it.
        Reason::CapabilityUnavailable | Reason::CapabilityNotGranted | Reason::SessionNotNamed => {
            ByeReason::Invalid
        }
        Reason::Unauthenticated
        | Reason::NotMember
        | Reason::TeamPolicyDenied
        | Reason::LimitExceeded
        // Refuses one request and ends no connection (`conversation-6` §5, `conversation-9` §4).
        | Reason::ApprovalOff
        | Reason::MessagesOff => ByeReason::Internal,
    }
}

/// Nobody waits for this result, so a failure is only noted.
fn forgotten(result: io::Result<()>) {
    if let Err(e) = result {
        tracing::warn!(kind = ?e.kind(), "the paired browsers were not deleted");
    }
}

impl RemoteAccess {
    /// `windows`: the open interfaces that show who is connected.
    pub fn new(
        paths: StatePaths,
        limits: RemoteLimits,
        sizes: Arc<SizeHub>,
        windows: SignWindows,
    ) -> Arc<RemoteAccess> {
        let account = account::load(&paths);
        let owner = account.as_ref().map(Owner::of);
        let mut store = Store::load(&paths, owner, now_ms());
        if account.is_none() {
            forgotten(store.clear(None));
        }
        Arc::new_cyclic(|me| RemoteAccess {
            me: me.clone(),
            paths,
            limits,
            sizes,
            windows,
            typists: Default::default(),
            keys: Mutex::default(),
            near_at: Mutex::default(),
            inner: Mutex::new(Inner {
                account,
                store,
                slot: PairSlot::new(limits),
                shares: HashMap::new(),
                seen: BTreeMap::new(),
                typed_by_others: BTreeSet::new(),
                streams: HashMap::new(),
                next: 0,
                minutes: Default::default(),
                visits: BTreeMap::new(),
                arrival: 0,
            }),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn limits(&self) -> &RemoteLimits {
        &self.limits
    }

    pub fn sizes(&self) -> &SizeHub {
        &self.sizes
    }

    pub fn is_on(&self) -> bool {
        self.inner().store.is_on()
    }

    /// The same for the account with this id; `None` if this computer is not in it now.
    pub fn is_on_for(&self, account_id: &str) -> Option<bool> {
        let inner = self.inner();
        let here = inner.account.as_ref()?.account_id == account_id;
        here.then(|| inner.store.is_on())
    }

    /// For a thread to hold for as long as it types; `shared`: for a teammate.
    pub fn typist(&self, shared: bool) -> Arc<()> {
        Arc::clone(&self.typists[usize::from(shared)])
    }

    /// How many threads type for the owner's browsers now, or for teammates (`shared`), also of
    /// streams that are over: one waits as long as its terminal takes no input.
    pub fn typing(&self, shared: bool) -> usize {
        Arc::strong_count(&self.typists[usize::from(shared)]) - 1
    }

    pub fn browsers(&self) -> Vec<Browser> {
        self.inner().store.browsers().to_vec()
    }

    /// The owner's browsers that proved to be there, whose streams were not ended.
    pub fn connected(&self) -> Vec<Connected> {
        let inner = self.inner();
        let own = inner.streams.values().filter(|s| s.about == About::Own);
        let open = own.filter(|s| s.lives());
        let mut found: Vec<_> = open
            .filter_map(|s| s.browser.as_ref().map(|b| b.shown.clone()))
            .collect();
        found.sort_by_key(|c| c.since_ms);
        found
    }

    /// The teammates whose browser proved to be there (`remote-2` R-7), each sharing once: who
    /// may type first, then the longest connected.
    pub fn watching(&self) -> Vec<RemoteWatching> {
        let inner = self.inner();
        let there = |share: &Share| {
            let held = share.held();
            let streams = inner.streams.values();
            let its = streams.filter(|s| s.lives() && s.about.is_of(&held.id));
            let since = its
                .filter_map(|s| s.browser.as_ref())
                .map(|b| b.shown.since_ms);
            Some(RemoteWatching {
                since_ms: since.min()?,
                grant_id: held.id.clone(),
                // A grant without the one or the other is never shared; if one were, its
                // people would be shown all the same.
                login: held.grantee.clone().unwrap_or_default(),
                expires_at: held.expires_at.clone().unwrap_or_default(),
                session_id: share.session().to_owned(),
                alias: held.session_alias.clone(),
                types: held.capabilities.contains(&Capability::Control),
            })
        };
        let mut found: Vec<_> = inner.shares.values().filter_map(there).collect();
        found.sort_by_key(|w| (!w.types, w.since_ms));
        found
    }

    /// Every live sharing and what came of it, for a minute also after its end; the one that was
    /// shared first comes first.
    pub fn shared(&self) -> Vec<RemoteShared> {
        self.inner().told(self.limits.sign_stays)
    }

    /// Whether this session is shared live now, also when nobody has used the code yet.
    pub fn shares_live(&self, session: &str) -> bool {
        let inner = self.inner();
        let mut standing = inner.shares.values().filter(|s| s.stands());
        standing.any(|s| s.session() == session)
    }

    /// The sessions a teammate may type in now, and those in which one did.
    pub fn others_type_in(&self) -> BTreeSet<String> {
        let inner = self.inner();
        let shares = inner.shares.values().filter(|s| s.stands());
        let open = shares.filter(|s| s.held().capabilities.contains(&Capability::Control));
        let mut sessions: BTreeSet<_> = open.map(|s| s.session().to_owned()).collect();
        sessions.extend(inner.typed_by_others.iter().cloned());
        sessions
    }

    /// Stands for the last browser that came: another number is another arrival, 0 is none
    /// yet. One that was away for less than a minute did not come anew.
    pub fn last_arrival(&self) -> i64 {
        self.inner().arrival
    }

    /// Drops ended sessions from what browsers typed in; `runs` says which go on. To be called
    /// while browsers are connected: that bounds the list by the sessions that run.
    pub fn drop_ended(&self, runs: impl Fn(&str) -> bool) {
        let visits = |inner: &Inner| -> BTreeSet<String> {
            let all = inner.visits.values().flat_map(|v| &v.typed_in);
            all.cloned().collect()
        };
        let known = visits(&self.inner());
        let ended: Vec<String> = known.into_iter().filter(|id| !runs(id)).collect();
        if !ended.is_empty() {
            for visit in self.inner().visits.values_mut() {
                visit.typed_in.retain(|id| !ended.contains(id));
            }
        }
    }

    /// Turning it off ends every stream first, and holds even if it cannot be saved; the error
    /// then says that it would be on again after a restart.
    pub fn set_on(&self, on: bool) -> io::Result<()> {
        let mut inner = self.inner();
        if on && inner.account.is_none() {
            return Err(io::Error::other("not logged in"));
        }
        if !on {
            drop(inner);
            return self.turn_off().1;
        }
        if !inner.store.is_on() {
            inner.visits.clear();
        }
        inner.store.set_on(true)
    }

    /// [`RemoteAccess::set_on`] with `false`; gives also what the browsers leave behind that
    /// were here since it was turned on, connected or not. That is kept until it is turned on
    /// again: a cut by closing the window tells nobody. A terminal that is shared with a
    /// teammate stays shared: that is another switch (`remote-2` R-11).
    pub fn turn_off(&self) -> (Left, io::Result<()>) {
        let mut inner = self.inner();
        inner.cut(Which::Own, ByeReason::EndedByOwner);
        inner.slot.withdraw();
        let typed_in = inner.visits.values().flat_map(|v| v.typed_in.clone());
        let left = Left {
            typed_in: typed_in.collect(),
            used: !inner.visits.is_empty(),
        };
        (left, inner.store.set_on(false))
    }

    /// A code for one browser. Works only while remote access is on.
    pub fn offer_code(&self) -> io::Result<Offered> {
        let mut inner = self.inner();
        if !inner.store.is_on() {
            return Err(io::Error::other("remote access is off"));
        }
        let code = inner.slot.offer(Instant::now().into_std())?;
        Ok(Offered {
            code,
            offer: inner.slot.number(),
            expires_in_secs: self.code_secs(),
        })
    }

    /// How long a new code works.
    pub fn code_secs(&self) -> u32 {
        u32::try_from(self.limits.code_life.as_secs()).unwrap_or(u32::MAX)
    }

    /// The number of the last code, and what came of it.
    pub fn pairing(&self) -> (u64, PairState) {
        let mut inner = self.inner();
        let trying = inner.streams.values().any(|s| s.pairing);
        let state = inner.slot.state(Instant::now().into_std(), trying);
        (inner.slot.number(), state)
    }

    /// Ends the browser's streams, then forgets it; gives also what it leaves behind. An error
    /// says that it would be known again after a restart.
    pub fn forget(&self, id: &str) -> (Left, io::Result<Option<Browser>>) {
        let mut inner = self.inner();
        inner.cut(Which::Browser(id), ByeReason::NotPaired);
        let visit = inner.visits.remove(id);
        let left = Left {
            used: visit.is_some(),
            typed_in: visit.unwrap_or_default().typed_in,
        };
        (left, inner.store.forget(id))
    }

    /// Gives one browser a name; `false` if there is none with this id.
    pub fn rename(&self, id: &str, name: Option<String>) -> io::Result<bool> {
        self.inner().store.rename(id, name)
    }

    /// Turns a switch on for one browser (`conversation-6` S-1, `conversation-9` S-1); `false` if
    /// there is none with this id. Only while remote access is on, with which it ends.
    pub fn allow(&self, switch: Switch, id: &str) -> io::Result<bool> {
        let mut inner = self.inner();
        if !inner.store.is_on() {
            return Err(io::Error::other("remote access is off"));
        }
        inner.store.allow(switch, id)
    }

    /// Turns it off for one browser, or for all: at once, also for one that is connected. An error
    /// says that it would be on again after a restart.
    pub fn end(&self, switch: Switch, id: Option<&str>) -> io::Result<bool> {
        self.inner().store.end(switch, id)
    }

    /// Shares the terminal of the grant `held` live, and gives the code for the one browser that
    /// may reach it; there is no second code (`remote-2` D-4). `owner`: whose computer this was
    /// when the grant was made.
    pub fn share(&self, owner: &Account, held: &Held) -> io::Result<PairCode> {
        let mut inner = self.inner();
        if inner.account.as_ref().map(Owner::of) != Some(Owner::of(owner)) {
            return Err(io::Error::other("this computer left the account"));
        }
        inner.shares.retain(|_, share| share.stands());
        // The relay makes the ids. Under one that is in use, one person's browser would reach
        // what is shared with another.
        if inner.shares.contains_key(&held.id) {
            return Err(io::Error::other("another sharing has this id"));
        }
        let share = Share::new(held, owner, self.limits);
        let mut share = share.ok_or_else(|| io::Error::other("no grant for a live terminal"))?;
        let code = share.slot.offer(Instant::now().into_std())?;
        // Forgets what is over also where no window asks.
        inner.told(self.limits.sign_stays);
        inner.seen.insert(held.id.clone(), Seen::new(&share));
        inner.shares.insert(held.id.clone(), share);
        Ok(code)
    }

    /// The grants by which something is shared now.
    pub fn sharing_by(&self) -> BTreeSet<String> {
        self.inner().shares.keys().cloned().collect()
    }

    /// Whether something is shared by this grant now.
    pub fn shares(&self, grant_id: &str) -> bool {
        standing(&mut self.inner().shares, grant_id).is_some()
    }

    /// Ends every sharing whose grant `keeps` does not want, cuts its streams at once and
    /// forgets its code and its browser. `keeps` may ask other parts of the service. Gives the
    /// ids of the grants whose sharing ended by it.
    pub fn keep_shares(&self, keeps: impl Fn(&Held) -> bool) -> Vec<String> {
        let all: Vec<Held> = {
            let inner = self.inner();
            inner.shares.values().map(|s| s.held().clone()).collect()
        };
        let mut ended = Vec::new();
        for Held { id, .. } in all.into_iter().filter(|held| !keeps(held)) {
            let mut inner = self.inner();
            inner.cut(Which::Share(&id), ByeReason::EndedByOwner);
            if inner.shares.remove(&id).is_some() {
                ended.push(id);
            }
        }
        ended
    }

    /// Ends every sharing whose code no longer works before a browser used it, and gives the ids
    /// of their grants. Not while a stream of it is open: that may be the last attempt.
    pub fn end_unused(&self) -> Vec<String> {
        let now = Instant::now();
        let mut inner = self.inner();
        let Inner {
            shares,
            seen,
            streams,
            ..
        } = &mut *inner;
        let open = |id: &str| streams.values().any(|s| s.lives() && s.about.is_of(id));
        let mut unused = Vec::new();
        shares.retain(|id, share| {
            let over = !open(id) && share.unused(now);
            if over {
                if let Some(seen) = seen.get_mut(id) {
                    seen.code_over(share.slot.state(now.into_std(), false));
                }
                unused.push(id.clone());
            }
            !over
        });
        unused
    }

    /// `account.json` was written or deleted. Unless this is still the same computer of the
    /// same account, remote access is off and every pairing is gone. Gives the account that
    /// left: its key is of no use any more.
    pub fn account_changed(&self) -> Option<Account> {
        let now = account::load(&self.paths);
        let mut inner = self.inner();
        if let (Some(before), Some(now)) = (&inner.account, &now)
            && Owner::of(before) == Owner::of(now)
        {
            return None;
        }
        inner.leave(now)
    }

    /// Whether a browser is connected or a terminal is shared live.
    pub fn is_live(&self) -> bool {
        let connected = !self.connected().is_empty();
        let mut inner = self.inner();
        inner.shares.retain(|_, share| share.stands());
        connected || !inner.shares.is_empty()
    }

    /// Carries out `change`, which moves the files of accounts, while nothing here writes them,
    /// and goes on with what is in place then. An account that is not active any more takes its
    /// browsers and their key along, for when it is back (`identity-3`).
    pub fn change_place<T>(&self, change: impl FnOnce() -> T) -> T {
        let mut inner = self.inner();
        let waited = kept::pairings_wait(&self.paths);
        let changed = change();
        let account = account::load(&self.paths);
        let owner = account.as_ref().map(Owner::of);
        if inner.account.as_ref().map(Owner::of) != owner {
            inner.cut(Which::All, ByeReason::EndedByOwner);
            inner.shares.clear();
            inner.seen.clear();
            inner.slot.withdraw();
            inner.visits.clear();
        } else if !waited && !kept::pairings_wait(&self.paths) {
            // Nothing came into place. What was taken away and could not be saved is still in the
            // file, and does not come back by this.
            inner.account = account;
            return changed;
        }
        inner.store = Store::load(&self.paths, owner, now_ms());
        inner.account = account;
        changed
    }

    /// The relay no longer knows this computer: the same end as logging out. Gives the account
    /// that left.
    pub fn removed(&self) -> Option<Account> {
        self.inner().leave(None)
    }

    /// Reads this computer's key, which `read` makes if there is none yet; an error if
    /// `account` has left. Never at the same time as [`RemoteAccess::drop_key`], which comes
    /// after an account left: so no key is made for it any more, or that one is deleted. The
    /// secure store can take long; turning remote access off does not wait for it.
    pub fn key<K>(
        &self,
        account: &Account,
        read: impl FnOnce(&Account) -> io::Result<K>,
    ) -> io::Result<K> {
        let _alone = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        let owner = Owner::of(account);
        let here = self.inner().account.as_ref().map(Owner::of) == Some(owner);
        if !here {
            return Err(io::Error::other("this computer left the account"));
        }
        read(account)
    }

    /// The account that left this computer takes the key for its browsers along.
    pub fn drop_key(&self, left: Option<Account>, delete: impl FnOnce(&Account)) {
        let _alone = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(account) = left {
            delete(&account);
        }
    }

    /// The relay calls this computer to a stream. Its id was checked with [`is_stream_id`]. A
    /// call that names a grant is about that sharing or refused, never about the owner's own
    /// access.
    pub fn admit(&self, body: &RemoteOpenBody) -> Result<Ticket, RefuseReason> {
        let access = self.me.upgrade().ok_or(RefuseReason::RemoteOff)?;
        let mut inner = self.inner();
        let inner = &mut *inner;
        let account = inner.account.clone().ok_or(RefuseReason::RemoteOff)?;
        let now = Instant::now();
        let about = match &body.grant_id {
            None if inner.store.is_on() => About::Own,
            None => return Err(RefuseReason::RemoteOff),
            Some(grant_id) => {
                let share = standing(&mut inner.shares, grant_id);
                let share = share.ok_or(RefuseReason::EndedByOwner)?;
                let about = About::Share {
                    grant_id: grant_id.clone(),
                    session: share.session().to_owned(),
                    sign: self.windows.since().ok_or(RefuseReason::NoSign)?,
                };
                let (limits, streams) = (Limits::default(), inner.streams.values());
                let here = streams.filter(|s| s.about.is_of(grant_id)).count();
                if here >= limits.concurrent as usize
                    || !within(HOUR, &mut share.calls, limits.per_hour as usize, now)
                {
                    return Err(RefuseReason::LimitExceeded);
                }
                about
            }
        };
        // Each call reads the secure store and opens a connection.
        let most = self.limits.calls_per_minute;
        let shared = about.is_shared();
        let alike = inner.streams.values();
        let alike = alike
            .filter(|s| !s.near && s.about.is_shared() == shared)
            .count();
        let calls = &mut inner.minutes[usize::from(shared)].calls;
        if alike >= self.limits.max_streams || !within_a_minute(calls, most, now) {
            return Err(RefuseReason::LimitExceeded);
        }
        let stream = inner.next;
        inner.next += 1;
        let (cut, ended) = watch::channel(None);
        let open = Open {
            about: about.clone(),
            cut,
            near: false,
            browser: None,
            pairing: false,
        };
        inner.streams.insert(stream, open);
        tracing::info!(stream = %body.stream_id, "called to a remote stream");
        Ok(Ticket {
            gate: Gate { access, stream },
            about,
            account,
            cut: ended,
            near: false,
        })
    }

    pub fn is_near_on(&self) -> bool {
        self.inner().store.is_near()
    }

    /// Turning it off ends what came this way at once (N-1).
    pub fn set_near(&self, on: bool) -> io::Result<()> {
        let mut inner = self.inner();
        if on && !inner.store.is_on() {
            return Err(io::Error::other("remote access is off"));
        }
        if !on {
            inner.cut(Which::Near, ByeReason::EndedByOwner);
        }
        inner.store.set_near(on)
    }

    pub(super) fn near_at(&self, at: Option<SocketAddr>) {
        *self.near_at.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    /// Where a paired device finds it in the network now.
    pub fn near(&self) -> Option<SocketAddr> {
        let at = *self.near_at.lock().unwrap_or_else(PoisonError::into_inner);
        at.filter(|_| self.is_near_on())
    }

    /// Somebody in the same network came to the port (`remote-6` §4). Who it is shows only later.
    pub fn admit_near(&self) -> Result<Ticket, RefuseReason> {
        let access = self.me.upgrade().ok_or(RefuseReason::RemoteOff)?;
        let mut inner = self.inner();
        let inner = &mut *inner;
        let account = inner.account.clone().ok_or(RefuseReason::RemoteOff)?;
        if !inner.store.is_near() {
            return Err(RefuseReason::RemoteOff);
        }
        let near = || inner.streams.values().filter(|s| s.near);
        let unknown = near().filter(|s| s.browser.is_none()).count();
        let full = near().count() >= MAX_NEAR || unknown >= MAX_NEAR_UNKNOWN;
        let calls = &mut inner.minutes[NEAR].calls;
        let most = self.limits.calls_per_minute;
        if full || !within_a_minute(calls, most, Instant::now()) {
            return Err(RefuseReason::LimitExceeded);
        }
        let stream = inner.next;
        inner.next += 1;
        let (cut, ended) = watch::channel(None);
        let open = Open {
            about: About::Own,
            cut,
            near: true,
            browser: None,
            pairing: false,
        };
        inner.streams.insert(stream, open);
        Ok(Ticket {
            gate: Gate { access, stream },
            about: About::Own,
            account,
            cut: ended,
            near: true,
        })
    }

    /// The decision for one request, keystroke or piece of output of a stream.
    fn may(
        &self,
        stream: u64,
        operation: Operation,
        session: Option<&str>,
    ) -> Result<(), ByeReason> {
        let mut inner = self.inner();
        let open = inner.streams.get(&stream).ok_or(ByeReason::Internal)?;
        // An ended stream may do nothing; why it ended is known better there.
        if let Some(reason) = *open.cut.borrow() {
            return Err(reason);
        }
        let decision = match &open.about {
            About::Own => inner.own(open, operation),
            About::Share { .. } => {
                let (share, key) = inner.sharing(stream, self.windows.since())?;
                share.decide(operation, session, key)
            }
        };
        match decision {
            Decision::Allow { .. } => Ok(()),
            Decision::Deny { reason, .. } => Err(bye(reason)),
        }
    }

    fn standing(&self, stream: u64, switch: Switch) -> Standing {
        let inner = self.inner();
        let open = inner.streams.get(&stream).filter(|s| s.lives());
        let decide = |open| match switch {
            Switch::Questions => inner.approves(open),
            Switch::Messages => inner.messages(open),
        };
        match open.filter(|s| s.about == About::Own).map(decide) {
            Some(Decision::Allow { .. }) => Standing::Allowed,
            Some(Decision::Deny {
                reason: Reason::ApprovalOff | Reason::MessagesOff,
                ..
            }) => Standing::SwitchedOff,
            _ => Standing::Never,
        }
    }
}

/// How a browser stands with the questions of teammates (`conversation-6`), or with the messages
/// of the team (`conversation-9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Allowed,
    /// Its owner has not turned that on for this browser.
    SwitchedOff,
    /// They are no matter of this stream: a teammate's, one that is over, or any in a build in
    /// which this is closed.
    Never,
}

/// Asks for one stream, also from its threads. Says no once the stream is over.
#[derive(Clone)]
pub struct Gate {
    access: Arc<RemoteAccess>,
    stream: u64,
}

impl Gate {
    /// `session`: the terminal it is about, if one is named. The error is why the stream ends.
    pub fn may(&self, operation: Operation, session: Option<&str>) -> Result<(), ByeReason> {
        self.access.may(self.stream, operation, session)
    }

    pub fn allows(&self, operation: Operation) -> bool {
        self.may(operation, None).is_ok()
    }

    /// Asked beside [`Gate::may`], which says whether the stream goes on: this never ends one.
    pub fn standing(&self, switch: Switch) -> Standing {
        self.access.standing(self.stream, switch)
    }

    /// The label of the browser that proved to be there.
    pub fn browser(&self) -> Option<String> {
        let inner = self.access.inner();
        let browser = inner.streams.get(&self.stream)?.browser.as_ref()?;
        Some(browser.shown.label.clone())
    }
}

/// One stream's place among the open ones; dropping it frees the place.
pub struct Ticket {
    gate: Gate,
    about: About,
    account: Account,
    cut: watch::Receiver<Option<ByeReason>>,
    near: bool,
}

impl Ticket {
    pub fn access(&self) -> &Arc<RemoteAccess> {
        &self.gate.access
    }

    pub fn is_near(&self) -> bool {
        self.near
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn gate(&self) -> Gate {
        self.gate.clone()
    }

    /// The one terminal a teammate's stream is about; `None` for the owner's own browser.
    pub fn shared(&self) -> Option<&str> {
        match &self.about {
            About::Own => None,
            About::Share { session, .. } => Some(session),
        }
    }

    pub fn is_shared(&self) -> bool {
        self.shared().is_some()
    }

    fn sharing<'a>(&self, inner: &'a mut Inner) -> Result<&'a mut Share, ByeReason> {
        let sign = self.access().windows.since();
        Ok(inner.sharing(self.gate.stream, sign)?.0)
    }

    /// What the handshake is for; `pairs`: the one with a code.
    pub fn purpose(&self, pairs: bool) -> Purpose<'_> {
        match &self.about {
            About::Share { grant_id, .. } => Purpose::Share { grant_id },
            About::Own if pairs => Purpose::Pair,
            About::Own if self.near => Purpose::ConnectNear,
            About::Own => Purpose::Connect,
        }
    }

    /// Cuts a teammate's stream when no window shows the sign any more or the time is up. Each
    /// decision looks at both as well; this is for a stream on which nothing happens.
    pub fn over(&self) -> Option<impl Future<Output = ()> + Send + use<>> {
        let About::Share { grant_id, sign, .. } = &self.about else {
            return None;
        };
        let (gate, sign) = (self.gate(), *sign);
        let share = gate.access.inner().shares.get(grant_id).map(Share::until);
        let until = share.unwrap_or_else(Instant::now);
        Some(async move {
            let reason = tokio::select! {
                () = gate.access.windows.all_closed(sign) => ByeReason::NoSign,
                () = sleep_until(until) => ByeReason::EndedByOwner,
            };
            gate.access.inner().cut(Which::One(gate.stream), reason);
        })
    }

    /// Becomes the reason once the stream is to end.
    pub fn cut(&self) -> watch::Receiver<Option<ByeReason>> {
        self.cut.clone()
    }

    /// Counts a handshake; `false` if there were too many within a minute.
    pub fn may_shake(&self) -> bool {
        let access = self.access();
        let most = access.limits.handshakes_per_minute;
        let whose = if self.near {
            NEAR
        } else {
            usize::from(self.is_shared())
        };
        let shakes = &mut access.inner().minutes[whose].shakes;
        within_a_minute(shakes, most, Instant::now())
    }

    pub fn knows(&self, key: &[u8; 32]) -> bool {
        let mut inner = self.access().inner();
        if self.is_shared() {
            let share = self.sharing(&mut inner).ok();
            return share.is_some_and(|s| s.browser.as_ref().is_some_and(|b| b.has(key)));
        }
        if let Err(e) = inner.store.drop_unused(now_ms()) {
            tracing::warn!(kind = ?e.kind(), "could not save the remote access settings");
        }
        inner.store.find(key).is_some()
    }

    /// Counts an attempt with the pairing code, if one is on offer.
    pub fn pair_begin(&self) -> Option<[u8; 32]> {
        let now = Instant::now().into_std();
        let mut inner = self.access().inner();
        if self.is_shared() {
            return self.sharing(&mut inner).ok()?.slot.begin(now);
        }
        let psk = inner.slot.begin(now)?;
        if let Some(open) = inner.streams.get_mut(&self.gate.stream) {
            open.pairing = true;
        }
        Some(psk)
    }

    /// The browser knew the code: it is paired from now on. Gives its id.
    pub fn pair_done(
        &self,
        psk: &[u8; 32],
        key: [u8; 32],
        label: &str,
    ) -> Result<String, PairError> {
        let now = Instant::now().into_std();
        let mut inner = self.access().inner();
        if let About::Share { grant_id, .. } = &self.about {
            let share = self.sharing(&mut inner);
            let share = share.map_err(|_| PairError::CodeOver)?;
            if !share.slot.done(psk, now) {
                return Err(PairError::CodeOver);
            }
            let Ok(browser) = Browser::new(key, label, now_ms()) else {
                share.slot.ended(PairState::NotSaved);
                return Err(PairError::NotSaved);
            };
            let paired = PairState::Paired {
                browser_id: browser.id.clone(),
                label: browser.shown(),
            };
            share.slot.ended(paired.clone());
            let id = share.browser.insert(browser).id.clone();
            if let Some(seen) = inner.seen.get_mut(grant_id) {
                seen.used(paired);
            }
            return Ok(id);
        }
        if let Some(open) = inner.streams.get_mut(&self.gate.stream) {
            open.pairing = false;
        }
        if !inner.slot.done(psk, now) {
            return Err(PairError::CodeOver);
        }
        let added = inner.store.add(key, label, now_ms());
        inner.slot.ended(match &added {
            Ok(browser) => PairState::Paired {
                browser_id: browser.id.clone(),
                label: browser.shown(),
            },
            Err(_) => PairState::NotSaved,
        });
        added.map(|browser| browser.id).map_err(|e| {
            tracing::warn!(kind = ?e.kind(), "a paired browser could not be saved");
            PairError::NotSaved
        })
    }

    /// The browser with this key proved that it is there: from now on it counts as connected.
    /// The error is why the stream ends instead: mostly, it is not paired any more.
    pub fn proved(&self, key: &[u8; 32]) -> Result<(), ByeReason> {
        let now = now_ms();
        let mut inner = self.access().inner();
        let found = if self.is_shared() {
            let browser = self.sharing(&mut inner)?.browser.clone();
            browser.filter(|b| b.has(key))
        } else {
            inner.store.find(key).cloned()
        };
        let browser = found.ok_or(ByeReason::NotPaired)?;
        // It is there and may connect; that its last use was not written only shortens the
        // pairing.
        if !self.is_shared()
            && let Err(e) = inner.store.touch(key, now)
        {
            tracing::warn!(kind = ?e.kind(), "could not save the remote access settings");
        }
        let id = browser.id.clone();
        let there = There {
            shown: Connected {
                label: browser.shown(),
                browser_id: browser.id,
                since_ms: now,
                near: self.near,
            },
            key: *key,
            since: Instant::now(),
        };
        let others = inner.streams.values().filter(|s| s.lives());
        let mut others = others.filter_map(|s| s.browser.as_ref());
        let here = others.any(|b| b.shown.browser_id == id);
        let open = inner.streams.get_mut(&self.gate.stream);
        let open = open.ok_or(ByeReason::Internal)?;
        let since = there.since;
        open.browser = Some(there);
        let lives = open.lives();
        if let About::Share { grant_id, .. } = &self.about {
            inner.came(grant_id, self.gate.stream);
        } else if lives {
            // What the owner's browsers leave behind is told when that access is turned off.
            let left = inner.visits.entry(id).or_default().left;
            let back = left.is_some_and(|at| since.duration_since(at) < MINUTE);
            if !here && !back {
                inner.arrival = now.max(inner.arrival + 1);
            }
        }
        Ok(())
    }

    /// The browser types in this session from now on.
    pub fn types_in(&self, session: &str) {
        let mut inner = self.access().inner();
        let open = inner.streams.get(&self.gate.stream);
        let browser = open.filter(|s| s.lives()).and_then(|s| s.browser.as_ref());
        let Some(id) = browser.map(|b| b.shown.browser_id.clone()) else {
            return;
        };
        if let About::Share { grant_id, .. } = &self.about {
            if let Some(seen) = inner.seen.get_mut(grant_id) {
                seen.typed();
            }
            inner.typed_by_others.insert(session.to_owned());
            return;
        }
        let visit = inner.visits.entry(id).or_default();
        visit.typed_in.insert(session.to_owned());
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut inner = self.gate.access.inner();
        let over = inner.streams.remove(&self.gate.stream);
        let Some(browser) = over.and_then(|s| s.browser) else {
            return;
        };
        if let About::Share { grant_id, .. } = &self.about {
            if let Some(seen) = inner.seen.get_mut(grant_id) {
                seen.left();
            }
        } else if let Some(visit) = inner.visits.get_mut(&browser.shown.browser_id) {
            visit.left = Some(Instant::now());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::super::testing::ACCOUNT;
    use super::*;
    use crate::credentials;

    pub const DEVICE: &str = "dev_1112131415161718191a1b1c";
    pub const GRANT: &str = "grt_4142434445464748494a4b4c";

    pub fn account() -> Account {
        Account {
            server: "https://weavr.example.org".into(),
            account_id: ACCOUNT.into(),
            login: "elif".into(),
            device_id: DEVICE.into(),
            device_name: "İş bilgisayarı".into(),
            team: None,
        }
    }

    pub struct Home {
        pub _dir: tempfile::TempDir,
        pub paths: StatePaths,
        pub access: Arc<RemoteAccess>,
        pub windows: SignWindows,
    }

    /// A computer that is logged in, with remote access on.
    pub fn home_with(limits: RemoteLimits) -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(&dir.path().join("weavr"));
        credentials::save(&paths, &account()).unwrap();
        let sizes = Arc::new(SizeHub::default());
        let windows = SignWindows::default();
        let access = RemoteAccess::new(paths.clone(), limits, sizes, windows.clone());
        access.set_on(true).unwrap();
        Home {
            _dir: dir,
            paths,
            access,
            windows,
        }
    }

    pub fn call() -> RemoteOpenBody {
        RemoteOpenBody {
            stream_id: "rst_3132333435363738393a3b3c".into(),
            expires_in_secs: 10,
            grant_id: None,
        }
    }

    impl Home {
        fn paired(&self, key: [u8; 32]) -> Browser {
            let mut inner = self.access.inner();
            inner.store.add(key, "Chrome", now_ms()).unwrap()
        }

        fn stream(&self, key: [u8; 32]) -> Ticket {
            let ticket = self.access.admit(&call()).unwrap();
            assert_eq!(ticket.proved(&key), Ok(()));
            ticket
        }

        /// The browsers whose switch is on, by their ids: now, and as they would be after a
        /// restart.
        fn switched(&self, switch: Switch) -> [Vec<String>; 2] {
            let (sizes, windows) = (Arc::default(), SignWindows::default());
            let limits = RemoteLimits::default();
            let restarted = RemoteAccess::new(self.paths.clone(), limits, sizes, windows);
            [&self.access, &restarted].map(|access| {
                let browsers = access.browsers().into_iter();
                let on = browsers.filter(|b| match switch {
                    Switch::Questions => b.remote_approval,
                    Switch::Messages => weavr_policy::messages_on(b.remote_messages),
                });
                on.map(|b| b.id).collect()
            })
        }

        /// Another account of this computer becomes the active one, and then the first again.
        fn goes_and_comes_back(&self) {
            let other = Account {
                account_id: "acc_2".into(),
                device_id: "dev_2".into(),
                ..account()
            };
            {
                let _one = crate::grants::one_at_a_time();
                kept::add(&self.paths, &other).unwrap();
            }
            let known = self.access.browsers().len();
            for (to, browsers) in [(other, 0), (account(), known)] {
                let switch = || credentials::switch(&self.paths, &kept::id(&to), false);
                self.access.change_place(switch).unwrap();
                assert_eq!(self.access.browsers().len(), browsers);
                assert!(!self.access.is_on());
            }
        }

        /// Nothing is shared any more, and nobody cuts the streams.
        pub fn loses_shares(&self) {
            self.access.inner().shares.clear();
        }

        fn saved(&self) -> bool {
            self.paths.root.join("remote.json").exists()
        }
    }

    #[test]
    fn a_stream_is_refused_while_off_and_beyond_the_limit() {
        let h = home_with(RemoteLimits::default());
        let mut open: Vec<_> = (0..4).map(|_| h.access.admit(&call()).unwrap()).collect();
        let refused = |h: &Home| h.access.admit(&call()).err();
        assert_eq!(refused(&h), Some(RefuseReason::LimitExceeded));
        open.pop();
        open.push(h.access.admit(&call()).unwrap());
        h.access.set_on(false).unwrap();
        assert_eq!(refused(&h), Some(RefuseReason::RemoteOff));
    }

    pub fn call_for(grant_id: &str) -> RemoteOpenBody {
        RemoteOpenBody {
            grant_id: Some(grant_id.into()),
            ..call()
        }
    }

    /// WR-SEC-03: also with an id that is none. A computer that read such a call as one without a
    /// grant would give a teammate's browser the owner's own access to try.
    #[test]
    fn a_call_that_names_a_grant_never_gets_the_owners_own_access() {
        let h = home_with(RemoteLimits::default());
        h.paired([1; 32]);
        for grant_id in [GRANT, "", "grt_", "grt_1\nx", "own_device", " "] {
            let refused = h.access.admit(&call_for(grant_id)).err();
            assert_eq!(refused, Some(RefuseReason::EndedByOwner), "{grant_id:?}");
        }
        assert!(h.access.admit(&call()).is_ok());
    }

    #[test]
    fn a_stream_may_do_something_only_while_everything_holds() {
        let h = home_with(RemoteLimits::default());
        h.paired([1; 32]);
        let ticket = h.access.admit(&call()).unwrap();
        let ask = |t: &Ticket| t.gate().may(Operation::Type, None);
        assert_eq!(ask(&ticket), Err(ByeReason::Internal), "not proven");
        let stranger = ticket.proved(&[2; 32]);
        assert_eq!(stranger, Err(ByeReason::NotPaired), "never paired");
        assert_eq!(ticket.proved(&[1; 32]), Ok(()));
        assert_eq!(ask(&ticket), Ok(()));
        let gate = ticket.gate();
        drop(ticket);
        assert!(!gate.allows(Operation::Type), "the stream is over");
    }

    #[test]
    fn ac_9_off_and_forget_end_streams_at_once() {
        let h = home_with(RemoteLimits::default());
        let (phone, _desk) = (h.paired([1; 32]), h.paired([2; 32]));
        let (a, b) = (h.stream([1; 32]), h.stream([2; 32]));
        assert_eq!(h.access.connected().len(), 2);
        assert_eq!(h.access.connected()[0].label, "Chrome");

        let gone = h.access.forget(&phone.id).1.unwrap().unwrap();
        assert_eq!(gone.id, phone.id);
        assert_eq!(*a.cut().borrow(), Some(ByeReason::NotPaired));
        assert!(!a.gate().allows(Operation::Type));
        assert_eq!(*b.cut().borrow(), None);
        assert!(b.gate().allows(Operation::Type));
        assert_eq!(h.access.connected().len(), 1);
        assert_eq!(h.access.forget("rbr_yok").1.unwrap(), None);

        h.access.set_on(false).unwrap();
        assert_eq!(*b.cut().borrow(), Some(ByeReason::EndedByOwner));
        assert!(h.access.connected().is_empty());
        // Turned on again, an ended stream does not come back to life.
        h.access.set_on(true).unwrap();
        assert!(!b.gate().allows(Operation::Type));
        assert_eq!(h.access.browsers().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_browser_arrives_once_however_often_its_line_breaks() {
        let h = home_with(RemoteLimits::default());
        h.paired([1; 32]);
        h.paired([2; 32]);
        assert_eq!(h.access.last_arrival(), 0);
        let mut last = 0;
        let mut came = |h: &Home| {
            let before = std::mem::replace(&mut last, h.access.last_arrival());
            before != last
        };
        let phone = h.stream([1; 32]);
        assert!(came(&h));
        assert!(!came(&h));
        // Back before the old stream was given up.
        let again = h.stream([1; 32]);
        assert!(!came(&h));
        drop(phone);
        drop(again);
        for _ in 0..5 {
            tokio::time::advance(MINUTE - Duration::from_millis(1)).await;
            drop(h.stream([1; 32]));
            assert!(!came(&h), "a bad line");
        }
        // Another browser is another matter, also beside the first.
        let phone = h.stream([1; 32]);
        let desk = h.stream([2; 32]);
        assert!(came(&h));
        drop((phone, desk));
        tokio::time::advance(MINUTE).await;
        let phone = h.stream([1; 32]);
        assert!(came(&h));
        // The owner cut it: that is no bad line, also while the old stream is still ending.
        h.access.set_on(false).unwrap();
        h.access.set_on(true).unwrap();
        let _again = h.stream([1; 32]);
        assert!(came(&h));
        drop(phone);
    }

    /// Kept by browser, and no longer than the sessions run.
    #[test]
    fn what_browsers_typed_in_outlives_their_streams() {
        let h = home_with(RemoteLimits::default());
        let (phone, _desk) = (h.paired([1; 32]), h.paired([2; 32]));
        let left = |used, sessions: &[&str]| Left {
            used,
            typed_in: sessions.iter().map(|s| (*s).to_owned()).collect(),
        };
        assert_eq!(h.access.turn_off().0, left(false, &[]));
        h.access.set_on(true).unwrap();
        for (key, session) in [
            ([1; 32], "a"),
            ([1; 32], "b"),
            ([2; 32], "b"),
            ([2; 32], "c"),
        ] {
            h.stream(key).types_in(session);
        }
        assert!(h.access.connected().is_empty());
        h.access.drop_ended(|id| id != "a");
        // Turned on while it is on: nothing starts anew.
        h.access.set_on(true).unwrap();
        assert_eq!(h.access.forget(&phone.id).0, left(true, &["b"]));
        assert_eq!(h.access.forget(&phone.id).0, left(false, &[]));
        let desk = h.stream([2; 32]);
        assert_eq!(h.access.turn_off().0, left(true, &["b", "c"]));
        desk.types_in("d");
        assert_eq!(h.access.turn_off().0, left(true, &["b", "c"]), "said again");
        drop(desk);
        h.access.set_on(true).unwrap();
        assert_eq!(h.access.turn_off().0, left(false, &[]));
        // The next account hears nothing of it.
        h.access.set_on(true).unwrap();
        h.stream([2; 32]).types_in("e");
        h.access.removed();
        assert_eq!(h.access.turn_off().0, left(false, &[]));
    }

    /// WR-SEC-05: what cannot be written is said, and holds all the same.
    #[test]
    fn off_and_forget_say_when_they_cannot_be_saved() {
        let h = home_with(RemoteLimits::default());
        let phone = h.paired([1; 32]);
        h.paired([2; 32]);
        let stream = h.stream([1; 32]);
        let other = h.stream([2; 32]);
        // A folder in the file's place: it cannot be replaced.
        let file = h.paths.root.join("remote.json");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("x")).unwrap();
        assert!(h.access.forget(&phone.id).1.is_err());
        assert_eq!(*stream.cut().borrow(), Some(ByeReason::NotPaired));
        assert!(!stream.gate().allows(Operation::Type));
        assert_eq!(h.access.browsers().len(), 1);
        assert_eq!(*other.cut().borrow(), None);
        assert!(h.access.set_on(false).is_err());
        assert_eq!(*other.cut().borrow(), Some(ByeReason::EndedByOwner));
        assert!(!other.gate().allows(Operation::Type));
        assert!(!h.access.is_on());
        assert!(h.access.set_on(true).is_err());
        assert!(!h.access.is_on(), "not on without being saved");
    }

    /// `conversation-9` AC-2, as a stream meets the rule: what each row leaves of it, and that
    /// neither another device's switch nor the one for questions opens it (WR-SEC-03).
    #[test]
    fn ac_2_messages_are_for_a_proved_device_with_its_own_switch() {
        type Change = fn(&Home, &str, &str);
        let rows: [(&str, Change, Standing); 9] = [
            ("never set", |_, _, _| (), Standing::SwitchedOff),
            (
                "on",
                |h, phone, _| assert!(h.access.allow(Switch::Messages, phone).unwrap()),
                Standing::Allowed,
            ),
            (
                "off",
                |h, phone, _| assert!(h.access.end(Switch::Messages, Some(phone)).unwrap()),
                Standing::SwitchedOff,
            ),
            (
                "only another device",
                |h, _, desk| assert!(h.access.allow(Switch::Messages, desk).unwrap()),
                Standing::SwitchedOff,
            ),
            (
                "only questions",
                |h, phone, _| assert!(h.access.allow(Switch::Questions, phone).unwrap()),
                Standing::SwitchedOff,
            ),
            (
                "off for all",
                |h, phone, _| {
                    h.access.allow(Switch::Messages, phone).unwrap();
                    h.access.end(Switch::Messages, None).unwrap();
                },
                Standing::SwitchedOff,
            ),
            (
                "forgotten",
                |h, phone, _| {
                    h.access.allow(Switch::Messages, phone).unwrap();
                    h.access.forget(phone).1.unwrap();
                },
                Standing::Never,
            ),
            (
                "remote access off",
                |h, phone, _| {
                    h.access.allow(Switch::Messages, phone).unwrap();
                    h.access.turn_off().1.unwrap();
                },
                Standing::Never,
            ),
            (
                "the account gone",
                |h, phone, _| {
                    h.access.allow(Switch::Messages, phone).unwrap();
                    assert!(h.access.removed().is_some());
                },
                Standing::Never,
            ),
        ];
        for (what, change, expected) in rows {
            let h = home_with(RemoteLimits::default());
            let (phone, desk) = (h.paired([1; 32]).id, h.paired([2; 32]).id);
            let unproved = h.access.admit(&call()).unwrap();
            let ticket = h.stream([1; 32]);
            change(&h, &phone, &desk);
            let stands = |t: &Ticket| t.gate().standing(Switch::Messages);
            assert_eq!(stands(&ticket), expected, "{what}");
            assert_eq!(stands(&unproved), Standing::Never, "{what}, not proved");
            let gate = ticket.gate();
            drop(ticket);
            assert_eq!(gate.standing(Switch::Messages), Standing::Never, "{what}");
        }
    }

    const BOTH: [Switch; 2] = [Switch::Questions, Switch::Messages];

    /// `conversation-6` S-1, `conversation-9` S-1: also for a browser that had it.
    #[test]
    fn ac_1_every_new_pairing_starts_without_it() {
        BOTH.into_iter().for_each(starts_without);
    }

    fn starts_without(switch: Switch) {
        let h = home_with(RemoteLimits::default());
        let pairs = |key| {
            h.access.offer_code().unwrap();
            let ticket = h.access.admit(&call()).unwrap();
            let psk = ticket.pair_begin().unwrap();
            ticket.pair_done(&psk, key, "Chrome").unwrap()
        };
        let phone = pairs([1; 32]);
        assert_eq!(h.switched(switch), [[""; 0]; 2]);
        assert!(h.access.allow(switch, &phone).unwrap());
        assert_eq!(h.switched(switch), [[&*phone]; 2]);
        pairs([2; 32]);
        assert_eq!(h.switched(switch), [[&*phone]; 2], "another one");
        pairs([1; 32]);
        assert_eq!(h.switched(switch), [[""; 0]; 2], "the same one");
        assert_eq!(h.access.browsers().len(), 2);
    }

    /// `conversation-6` S-4, `conversation-9` S-3: at once, after a restart, and when remote
    /// access is on again.
    #[test]
    fn ac_9_each_end_takes_the_switch_away() {
        BOTH.into_iter().for_each(ends_with_each);
    }

    fn ends_with_each(switch: Switch) {
        type End = fn(&Home, Switch, &str);
        let ends: [(&str, End); 8] = [
            ("off for one", |h, switch, id| {
                assert!(h.access.end(switch, Some(id)).unwrap());
            }),
            ("off for all", |h, switch, _| {
                assert!(h.access.end(switch, None).unwrap());
            }),
            ("the pairing", |h, _, id| {
                assert!(h.access.forget(id).1.unwrap().is_some());
            }),
            ("remote access", |h, _, _| h.access.turn_off().1.unwrap()),
            ("the account", |h, _, _| {
                let test = h.paths.root.join("credential.test");
                credentials::forget_in(&h.paths, Some(test));
                assert!(h.access.account_changed().is_some());
            }),
            ("removed", |h, _, _| assert!(h.access.removed().is_some())),
            // `identity-3` 3.1: its browsers are still known, and none may answer.
            ("a switch, there and back", |h, _, _| {
                h.access.turn_off().1.unwrap();
                h.goes_and_comes_back();
            }),
            ("a switch, with an off that was not saved", |h, _, _| {
                h.goes_and_comes_back();
            }),
        ];
        for (what, end) in ends {
            let h = home_with(RemoteLimits::default());
            let (phone, desk) = (h.paired([1; 32]).id, h.paired([2; 32]).id);
            assert!(h.access.allow(switch, &phone).unwrap());
            // Said again while it is on: nothing ends by that.
            h.access.set_on(true).unwrap();
            assert_eq!(h.switched(switch), [[&*phone]; 2]);
            end(&h, switch, &phone);
            assert_eq!(h.switched(switch), [[""; 0]; 2], "{what}");
            if h.access.set_on(true).is_ok() {
                assert_eq!(h.switched(switch), [[""; 0]; 2], "{what}, and on again");
                assert!(h.access.allow(switch, &desk).unwrap(), "{what}");
            }
        }
    }

    /// `conversation-6`: there is nothing to allow in a browser that cannot reach this computer.
    #[test]
    fn a_switch_is_turned_on_only_with_remote_access_and_a_pairing() {
        BOTH.into_iter().for_each(needs_access_and_pairing);
    }

    fn needs_access_and_pairing(switch: Switch) {
        let h = home_with(RemoteLimits::default());
        let phone = h.paired([1; 32]).id;
        assert!(!h.access.allow(switch, "rbr_yok").unwrap());
        assert!(!h.access.end(switch, Some("rbr_yok")).unwrap());
        h.access.turn_off().1.unwrap();
        assert!(h.access.allow(switch, &phone).is_err());
        h.access.set_on(true).unwrap();
        assert_eq!(h.switched(switch), [[""; 0]; 2]);
    }

    /// WR-SEC-05: on counts only once it is written, and off at once.
    #[test]
    fn ac_9_a_switch_that_cannot_be_saved_is_off() {
        BOTH.into_iter().for_each(is_off_unsaved);
    }

    fn is_off_unsaved(switch: Switch) {
        type End = fn(&Home, Switch, &str) -> bool;
        let ends: [(&str, End); 4] = [
            ("off for one", |h, switch, id| {
                h.access.end(switch, Some(id)).is_err()
            }),
            ("off for all", |h, switch, _| {
                h.access.end(switch, None).is_err()
            }),
            ("the pairing", |h, _, id| h.access.forget(id).1.is_err()),
            ("remote access", |h, _, _| h.access.turn_off().1.is_err()),
        ];
        for (what, end) in ends {
            let h = home_with(RemoteLimits::default());
            let (phone, desk) = (h.paired([1; 32]).id, h.paired([2; 32]).id);
            assert!(h.access.allow(switch, &phone).unwrap());
            // A folder in the file's place: it cannot be replaced.
            let file = h.paths.root.join("remote.json");
            std::fs::remove_file(&file).unwrap();
            std::fs::create_dir_all(file.join("x")).unwrap();
            assert!(h.access.allow(switch, &desk).is_err());
            assert_eq!(h.switched(switch)[0], [&*phone]);
            assert!(end(&h, switch, &phone), "{what} is said not to be saved");
            assert_eq!(h.switched(switch)[0], [""; 0], "{what}");
        }
    }

    /// Said once more it is written, although nothing changes here any more.
    #[test]
    fn a_switch_that_was_not_saved_can_be_turned_off_again() {
        BOTH.into_iter().for_each(turns_off_again);
    }

    fn turns_off_again(switch: Switch) {
        let h = home_with(RemoteLimits::default());
        let phone = h.paired([1; 32]).id;
        assert!(h.access.allow(switch, &phone).unwrap());
        let (file, away) = (h.paths.root.join("remote.json"), h.paths.root.join("away"));
        std::fs::rename(&file, &away).unwrap();
        std::fs::create_dir_all(file.join("x")).unwrap();
        assert!(h.access.end(switch, Some(&phone)).is_err());
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::rename(&away, &file).unwrap();
        assert_eq!(h.switched(switch)[1], [&*phone], "a restart brings it back");
        // Nothing else does: the service looks again for files that a switch left behind.
        h.access.change_place(|| ());
        assert_eq!(h.switched(switch)[0], [""; 0]);
        assert!(h.access.end(switch, Some(&phone)).unwrap());
        assert_eq!(h.switched(switch), [[""; 0]; 2]);
    }

    #[test]
    fn ac_9_ac_22_leaving_the_account_ends_everything_for_good() {
        let other = Account {
            device_id: "dev_ffffffffffffffffffffffff".into(),
            ..account()
        };
        // Logged out; logged in as another device; removed by the relay.
        for case in 0..3 {
            let h = home_with(RemoteLimits::default());
            h.paired([1; 32]);
            let stream = h.stream([1; 32]);
            let code = h.access.offer_code().unwrap().code;
            assert_eq!(code.0.len(), 19);
            match case {
                0 => {
                    let test = h.paths.root.join("credential.test");
                    credentials::forget_in(&h.paths, Some(test));
                    // A stream's last use is written after the file was deleted.
                    assert_eq!(stream.proved(&[1; 32]), Ok(()));
                    assert!(h.saved());
                    assert_eq!(h.access.account_changed(), Some(account()));
                }
                1 => {
                    credentials::save(&h.paths, &other).unwrap();
                    assert_eq!(h.access.account_changed(), Some(account()));
                }
                _ => assert_eq!(h.access.removed(), Some(account())),
            }
            assert_eq!(*stream.cut().borrow(), Some(ByeReason::NotPaired));
            assert!(!stream.gate().allows(Operation::Watch));
            assert!(!h.saved(), "case {case}");
            // The stream's own task goes on for a moment.
            assert!(stream.proved(&[1; 32]).is_err());
            assert!(!h.saved(), "a late use brings nothing back");
            assert!(!h.access.is_on() && h.access.browsers().is_empty());
            assert_eq!(stream.pair_begin(), None, "nor does the code work");
            assert!(h.access.admit(&call()).is_err());
            assert_eq!(h.access.set_on(true).is_ok(), case == 1);
        }
    }

    /// `remote.json` outlives a logout when it cannot be deleted, or when another process logs
    /// out while the service writes its own copy. The next login has nothing of it.
    #[test]
    fn ac_22_a_file_left_behind_gives_the_next_login_nothing() {
        let next = |change: fn(&mut Account)| {
            let mut next = account();
            change(&mut next);
            next
        };
        for (next, kept) in [
            (
                next(|a| a.device_id = "dev_ffffffffffffffffffffffff".into()),
                false,
            ),
            (
                next(|a| a.account_id = "acc_ffffffffffffffffffffffff".into()),
                false,
            ),
            (
                next(|a| a.server = "https://other.example.org".into()),
                false,
            ),
            (next(|a| a.team = Some("ekip".into())), true),
        ] {
            let h = home_with(RemoteLimits::default());
            h.paired([1; 32]);
            let file = h.paths.root.join("remote.json");
            let left = std::fs::read(&file).unwrap();
            let started = || {
                let sizes = Arc::new(SizeHub::default());
                let windows = h.windows.clone();
                RemoteAccess::new(h.paths.clone(), RemoteLimits::default(), sizes, windows)
            };
            // Another process logs out and in again; the service has not heard of it and
            // stops before it does.
            credentials::save(&h.paths, &next).unwrap();
            assert!(h.stream([1; 32]).access().is_on());
            assert!(h.saved());
            let access = started();
            assert_eq!(access.is_on(), kept);
            assert_eq!(access.browsers().len(), usize::from(kept));
            // The same with a file that could not be deleted.
            std::fs::write(&file, &left).unwrap();
            assert_eq!(started().is_on(), kept);
        }
    }

    #[test]
    fn the_same_account_read_again_changes_nothing() {
        let h = home_with(RemoteLimits::default());
        h.paired([1; 32]);
        let stream = h.stream([1; 32]);
        let team = Account {
            team: Some("ekip".into()),
            ..account()
        };
        credentials::save(&h.paths, &team).unwrap();
        assert_eq!(h.access.account_changed(), None);
        assert!(stream.gate().allows(Operation::Type));
        assert!(h.access.is_on() && h.saved());
    }

    /// AC-22: a stream that joins while the account leaves makes no key that stays behind.
    #[test]
    fn no_key_is_made_for_an_account_that_left() {
        let h = home_with(RemoteLimits::default());
        let ticket = h.access.admit(&call()).unwrap();
        let kept = Arc::new(Mutex::new(false));
        let (reads, in_read) = std::sync::mpsc::channel();
        let (go_on, waits) = std::sync::mpsc::channel::<()>();
        let (access, slot) = (Arc::clone(&h.access), Arc::clone(&kept));
        let who = ticket.account().clone();
        let joining = std::thread::spawn(move || {
            access.key(&who, |_| {
                reads.send(()).unwrap();
                waits.recv().unwrap();
                *slot.lock().unwrap() = true;
                Ok(())
            })
        });
        in_read.recv().unwrap();
        // Leaving does not wait for the store; deleting the key does.
        let left = h.access.removed();
        assert!(!h.access.is_on());
        let (access, slot) = (Arc::clone(&h.access), Arc::clone(&kept));
        let leaving =
            std::thread::spawn(move || access.drop_key(left, |_| *slot.lock().unwrap() = false));
        go_on.send(()).unwrap();
        joining.join().unwrap().unwrap();
        leaving.join().unwrap();
        assert!(!*kept.lock().unwrap());
        let late = h.access.key(ticket.account(), |_| -> io::Result<()> {
            panic!("asked for after it left")
        });
        assert!(late.is_err());
    }

    /// The relay decides how often it calls; each call costs a look into the secure store.
    #[tokio::test(start_paused = true)]
    async fn at_most_thirty_calls_within_a_minute() {
        let h = home_with(RemoteLimits::default());
        for _ in 0..30 {
            assert!(h.access.admit(&call()).is_ok());
        }
        tokio::time::advance(MINUTE - Duration::from_millis(1)).await;
        assert_eq!(
            h.access.admit(&call()).err(),
            Some(RefuseReason::LimitExceeded)
        );
        tokio::time::advance(Duration::from_millis(1)).await;
        assert!(h.access.admit(&call()).is_ok());
    }

    #[test]
    fn pairing_needs_a_code_and_uses_it_up() {
        let h = home_with(RemoteLimits::default());
        let ticket = h.access.admit(&call()).unwrap();
        assert_eq!(ticket.pair_begin(), None);
        h.access.offer_code().unwrap();
        let psk = ticket.pair_begin().unwrap();
        assert!(!ticket.knows(&[1; 32]));
        let id = ticket.pair_done(&psk, [1; 32], "Chrome · Android").unwrap();
        assert!(ticket.knows(&[1; 32]));
        assert_eq!(h.access.browsers()[0].id, id);
        assert!(h.access.connected().is_empty(), "paired is not connected");
        assert_eq!(
            ticket.pair_done(&psk, [2; 32], "x"),
            Err(PairError::CodeOver)
        );
        h.access.offer_code().unwrap();
        h.access.set_on(false).unwrap();
        assert_eq!(ticket.pair_begin(), None, "off ends the code too");
        assert!(h.access.offer_code().is_err());
    }

    /// Who shows a code learns what came of exactly that one.
    #[tokio::test(start_paused = true)]
    async fn a_code_can_be_followed_to_its_end() {
        let waiting = |expires_in_secs| PairState::Waiting { expires_in_secs };
        let h = home_with(RemoteLimits::default());
        assert_eq!(h.access.pairing(), (0, PairState::None));
        let offered = h.access.offer_code().unwrap();
        assert_eq!((offered.offer, offered.expires_in_secs), (1, 300));
        assert!(!format!("{offered:?}").contains(&offered.code.0));
        assert_eq!(h.access.pairing(), (1, waiting(300)));
        tokio::time::advance(Duration::from_millis(299_001)).await;
        assert_eq!(h.access.pairing(), (1, waiting(1)));
        tokio::time::advance(Duration::from_millis(999)).await;
        assert_eq!(h.access.pairing(), (1, PairState::Expired));

        h.access.offer_code().unwrap();
        for _ in 0..4 {
            assert!(h.access.admit(&call()).unwrap().pair_begin().is_some());
        }
        assert_eq!(h.access.pairing(), (2, waiting(300)));
        // The last attempt may still be the right one.
        let last = h.access.admit(&call()).unwrap();
        let old = last.pair_begin().unwrap();
        assert_eq!(h.access.pairing(), (2, waiting(300)));
        drop(last);
        assert_eq!(h.access.pairing(), (2, PairState::UsedUp));

        h.access.offer_code().unwrap();
        let ticket = h.access.admit(&call()).unwrap();
        assert!(ticket.pair_done(&old, [1; 32], "x").is_err());
        assert_eq!(h.access.pairing(), (3, waiting(300)));
        let psk = ticket.pair_begin().unwrap();
        let browser_id = ticket.pair_done(&psk, [1; 32], "Chrome").unwrap();
        let label = "Chrome".to_owned();
        let paired = PairState::Paired { browser_id, label };
        assert_eq!(h.access.pairing(), (3, paired.clone()));
        h.access.set_on(false).unwrap();
        assert_eq!(h.access.pairing(), (3, paired), "off is no news for it");

        h.access.set_on(true).unwrap();
        h.access.offer_code().unwrap();
        h.access.set_on(false).unwrap();
        assert_eq!(h.access.pairing(), (4, PairState::Withdrawn));
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_thirty_handshakes_within_a_minute() {
        let h = home_with(RemoteLimits::default());
        let ticket = h.access.admit(&call()).unwrap();
        for _ in 0..30 {
            assert!(ticket.may_shake());
        }
        assert!(!ticket.may_shake());
        tokio::time::advance(MINUTE - Duration::from_millis(1)).await;
        assert!(!ticket.may_shake());
        tokio::time::advance(Duration::from_millis(1)).await;
        assert!(ticket.may_shake());
    }
}
