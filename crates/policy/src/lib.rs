//! Weavr's permission rules (`policy-1`): the capability catalog, what a grant may hold, which
//! gates want a human, and the decision every remote request gets. Pure: no clock, network or
//! storage; the relay and the device run this same code (WR-ARC-02, `13` → `policy`).

use serde::{Deserialize, Serialize};

mod shared;

pub use shared::{Operation, SharedRequest, decide_shared};
pub use weavr_types::{
    ApprovalMode, Capability, LONGEST_SECS, Preview, Scope, bundle, normalize, preview,
};

/// The modes a capability may use (`policy-3` A-1); none where there is no gate.
pub fn allowed_modes(capability: Capability) -> &'static [ApprovalMode] {
    match capability {
        Capability::Discover | Capability::Status | Capability::View | Capability::Control => &[],
        Capability::Ask => &[
            ApprovalMode::ManualBoth,
            ApprovalMode::Manual,
            ApprovalMode::AutoIntake,
            ApprovalMode::Auto,
        ],
        Capability::Task => &[ApprovalMode::Manual],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// No gate: the grant itself is the approval.
    None,
    /// The owner decides, at the target device.
    Human,
    Auto,
}

/// Which gates want a human for a capability under a grant's mode (`Policy.gate_plan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatePlan {
    pub intake: Gate,
    pub release: Gate,
}

pub fn gate_plan(capability: Capability, mode: ApprovalMode) -> GatePlan {
    let open_in = |modes: [ApprovalMode; 2]| match modes.contains(&mode) {
        true => Gate::Auto,
        false => Gate::Human,
    };
    match capability {
        Capability::Discover | Capability::Status => GatePlan {
            intake: Gate::None,
            release: Gate::None,
        },
        // A live stream cannot be approved piece by piece (WR-SEC-08), and its owner said yes when
        // it was shared (`remote-2` D-3).
        Capability::View | Capability::Control => GatePlan {
            intake: Gate::None,
            release: Gate::None,
        },
        // Whatever the mode says: opening a gate is offered for questions only.
        Capability::Task => GatePlan {
            intake: Gate::Human,
            release: Gate::Human,
        },
        Capability::Ask => GatePlan {
            intake: open_in([ApprovalMode::AutoIntake, ApprovalMode::Auto]),
            release: open_in([ApprovalMode::Manual, ApprovalMode::Auto]),
        },
    }
}

/// A team's ceiling (§5): it only narrows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamPolicy {
    #[serde(default)]
    pub disabled: Vec<Capability>,
    /// A shorter maximum per capability, in seconds.
    #[serde(default)]
    pub max_secs: Vec<(Capability, i64)>,
}

impl TeamPolicy {
    pub fn max_for(&self, capability: Capability) -> i64 {
        self.max_secs
            .iter()
            .filter(|(c, _)| *c == capability)
            .map(|(_, s)| *s)
            .fold(capability.catalog_max_secs(), i64::min)
    }

    /// Whether the capability may be granted without an end: a team maximum ends that.
    fn allows_unlimited(&self, capability: Capability) -> bool {
        capability.may_be_unlimited() && !self.max_secs.iter().any(|(c, _)| *c == capability)
    }

    /// Whether a grant still fits under this policy (a narrowed policy revokes the rest).
    pub fn admits(&self, grant: &Grant, now: i64) -> bool {
        grant.capabilities.iter().all(|c| {
            !self.disabled.contains(c)
                && match grant.expires_at {
                    Some(end) => end
                        .checked_sub(now)
                        .is_some_and(|left| left <= self.max_for(*c)),
                    None => self.allows_unlimited(*c),
                }
        })
    }
}

/// Request limits per grant (K5, WR-SEC-14); from configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub concurrent: u32,
    pub per_hour: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            concurrent: 2,
            per_hour: 30,
        }
    }
}

/// How much a grant is being used right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub concurrent: u32,
    pub last_hour: u32,
}

/// How long a new grant is asked to last. No end is said, never read from a missing value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    Secs(i64),
    Unlimited,
}

/// Where a session is. The workspace and device come from the device that runs it; a session
/// no device shows is reached only by a grant for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    pub session_id: &'a str,
    pub workspace_id: Option<&'a str>,
    pub device_id: Option<&'a str>,
}

/// A grant as the decision sees it (§4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub id: String,
    pub team_id: String,
    pub owner_account_id: String,
    pub owner_device_id: String,
    /// `None`: everyone on the team, whoever that is at the moment (P-3).
    pub grantee_account_id: Option<String>,
    pub scope: Scope,
    pub capabilities: Vec<Capability>,
    pub mode: ApprovalMode,
    /// Unix seconds; the grant is valid strictly before this moment (AC-3). `None`: no end.
    pub expires_at: Option<i64>,
    pub revoked: bool,
    pub voided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantState {
    Active,
    Expired,
    Revoked,
    Voided,
}

impl Grant {
    /// Whether the grant is for this person and reaches this session: the one rule the relay,
    /// the device and the sharing mark use (WR-ARC-02). Being on the team is K2's question.
    pub fn covers(&self, account: &str, place: &Place<'_>) -> bool {
        let person = self
            .grantee_account_id
            .as_deref()
            .is_none_or(|g| g == account);
        person && self.reaches(place)
    }

    pub fn reaches(&self, place: &Place<'_>) -> bool {
        let here = place.device_id == Some(self.owner_device_id.as_str());
        self.scope
            .reaches(place.session_id, place.workspace_id, here)
    }

    pub fn state(&self, now: i64) -> GrantState {
        if self.voided {
            GrantState::Voided
        } else if self.revoked {
            GrantState::Revoked
        } else if self.expires_at.is_some_and(|end| now >= end) {
            GrantState::Expired
        } else {
            GrantState::Active
        }
    }

    /// Why it no longer holds at `now`, if it does not.
    fn over(&self, now: i64) -> Option<Reason> {
        match self.state(now) {
            GrantState::Active => None,
            GrantState::Expired => Some(Reason::Expired),
            GrantState::Revoked => Some(Reason::Revoked),
            GrantState::Voided => Some(Reason::Voided),
        }
    }
}

/// Where the request comes from (§3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// The same account's other device: closed until B6 (D-3).
    OwnDevice,
    /// Someone in a team with the owner.
    Teammate,
    /// Anyone else.
    Outsider,
}

pub struct Request<'a> {
    /// K1: the sender's account and device were verified from the link, not the message.
    pub authenticated: bool,
    pub relation: Relation,
    pub capability: Capability,
    pub place: Place<'a>,
    pub grantee_account_id: &'a str,
    pub now: i64,
    /// The grant the request rests on, if any was found.
    pub grant: Option<&'a Grant>,
    pub team_policy: Option<&'a TeamPolicy>,
    pub usage: Usage,
    pub limits: Limits,
}

/// Why a request was refused. The owner and the decision record see this; the sender sees
/// [`Reason::to_sender`] (D-9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Unauthenticated,
    NotMember,
    CapabilityUnavailable,
    TeamPolicyDenied,
    NoGrant,
    Expired,
    Revoked,
    Voided,
    LimitExceeded,
    /// Reaching one's own computer (`remote-1` §3.6): only that computer knows these.
    RemoteOff,
    NotPaired,
    /// This paired browser may not decide on questions (`conversation-6` S-1).
    ApprovalOff,
    /// This paired device may not read and write the team's messages (`conversation-9` S-1).
    MessagesOff,
    /// The grant of a shared terminal (`remote-2`) names somebody else, or a whole team.
    PersonNotNamed,
    /// It names another session, or a wider place.
    SessionNotNamed,
    CapabilityNotGranted,
    /// It has no end, or one further off than the catalog allows.
    EndNotAllowed,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Unauthenticated => "unauthenticated",
            Reason::NotMember => "not_member",
            Reason::CapabilityUnavailable => "capability_unavailable",
            Reason::TeamPolicyDenied => "team_policy_denied",
            Reason::NoGrant => "no_grant",
            Reason::Expired => "expired",
            Reason::Revoked => "revoked",
            Reason::Voided => "voided",
            Reason::LimitExceeded => "limit_exceeded",
            Reason::RemoteOff => "remote_off",
            Reason::NotPaired => "not_paired",
            Reason::ApprovalOff => "approval_off",
            Reason::MessagesOff => "messages_off",
            Reason::PersonNotNamed => "person_not_named",
            Reason::SessionNotNamed => "session_not_named",
            Reason::CapabilityNotGranted => "capability_not_granted",
            Reason::EndNotAllowed => "end_not_allowed",
        }
    }

    /// The code the sender gets: anything about grants or visibility is `not_available`, so
    /// nobody learns whether a hidden session exists (WR-CODE-17).
    pub fn to_sender(self) -> &'static str {
        match self {
            Reason::Unauthenticated => "unauthenticated",
            Reason::CapabilityUnavailable => "capability_unavailable",
            Reason::LimitExceeded => "limit_exceeded",
            // Said only to the computer's own account, and to the person named by a sharing that
            // is still open: they have to know what to do.
            Reason::RemoteOff => "remote_off",
            Reason::NotPaired => "not_paired",
            // The word of the contract (`conversation-6` §5, `conversation-9` §4).
            Reason::ApprovalOff | Reason::MessagesOff => "not_allowed",
            Reason::NotMember
            | Reason::TeamPolicyDenied
            | Reason::NoGrant
            | Reason::Expired
            | Reason::Revoked
            | Reason::Voided
            | Reason::PersonNotNamed
            | Reason::SessionNotNamed
            | Reason::CapabilityNotGranted
            | Reason::EndNotAllowed => "not_available",
        }
    }
}

/// The checkpoint a refusal came from (§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Checkpoint {
    K1,
    K2,
    K3,
    K4,
    K5,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow {
        grant_id: String,
    },
    Deny {
        reason: Reason,
        checkpoint: Checkpoint,
    },
}

fn deny(reason: Reason, checkpoint: Checkpoint) -> Decision {
    Decision::Deny { reason, checkpoint }
}

/// Questions use the request limits; seeing a session in the list or its state does not.
fn is_counted(capability: Capability) -> bool {
    !matches!(capability, Capability::Discover | Capability::Status)
}

/// `Policy.decide`: K1–K5 in order; the first refusal ends it (§6).
pub fn decide(r: &Request<'_>) -> Decision {
    if !r.authenticated {
        return deny(Reason::Unauthenticated, Checkpoint::K1);
    }
    match r.relation {
        Relation::Teammate => {}
        Relation::Outsider => return deny(Reason::NotMember, Checkpoint::K2),
        Relation::OwnDevice => return deny(Reason::CapabilityUnavailable, Checkpoint::K2),
    }
    // A live terminal never goes this way, open or not: it takes a proven key (`decide_shared`).
    if r.capability.is_live() || !r.capability.is_open() {
        return deny(Reason::CapabilityUnavailable, Checkpoint::K3);
    }
    if r.team_policy
        .is_some_and(|p| p.disabled.contains(&r.capability))
    {
        return deny(Reason::TeamPolicyDenied, Checkpoint::K3);
    }
    // K4: a grant counts only for this person, this session and this capability.
    let Some(grant) = r.grant.filter(|g| {
        g.covers(r.grantee_account_id, &r.place) && g.capabilities.contains(&r.capability)
    }) else {
        return deny(Reason::NoGrant, Checkpoint::K4);
    };
    if let Some(over) = grant.over(r.now) {
        return deny(over, Checkpoint::K4);
    }
    if is_counted(r.capability)
        && (r.usage.concurrent >= r.limits.concurrent || r.usage.last_hour >= r.limits.per_hour)
    {
        return deny(Reason::LimitExceeded, Checkpoint::K5);
    }
    Decision::Allow {
        grant_id: grant.id.clone(),
    }
}

/// The `grant_id` of an allowed [`decide_own`]: one's own computer rests on no grant.
pub const OWN_DEVICE: &str = "own_device";

/// A browser reaching a computer of the same account (`remote-1` §3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnRequest {
    /// K1: the web session or the encrypted stream was verified, not claimed.
    pub authenticated: bool,
    pub same_account: bool,
    /// The computer was not removed from the account.
    pub device_active: bool,
    /// What only the computer knows. `None`: the relay asks, which cannot know it.
    pub local: Option<OwnLocal>,
    pub capability: Capability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnLocal {
    pub remote_on: bool,
    pub paired: bool,
}

/// `Policy.decide_own`: the relay asks when a stream opens and while it is open, the computer
/// at every request and every key.
pub fn decide_own(r: &OwnRequest) -> Decision {
    // Asking and giving work go through a grant and its gates, not through a browser.
    let open = !matches!(r.capability, Capability::Ask | Capability::Task);
    reach_own(r, open)
}

/// What reaching one's own computer takes, if what is asked for is `open` this way at all.
fn reach_own(r: &OwnRequest, open: bool) -> Decision {
    if !r.authenticated {
        return deny(Reason::Unauthenticated, Checkpoint::K1);
    }
    if !r.same_account || !r.device_active {
        return deny(Reason::NotMember, Checkpoint::K2);
    }
    if !open {
        return deny(Reason::CapabilityUnavailable, Checkpoint::K2);
    }
    if let Some(local) = r.local {
        if !local.remote_on {
            return deny(Reason::RemoteOff, Checkpoint::K4);
        }
        if !local.paired {
            return deny(Reason::NotPaired, Checkpoint::K4);
        }
    }
    Decision::Allow {
        grant_id: OWN_DEVICE.to_owned(),
    }
}

/// A browser of the owner that wants to decide on a teammate's question (`conversation-6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub own: OwnRequest,
    /// The switch of this one browser, which its owner sets at the computer (S-1, S-2).
    pub switch_on: bool,
}

/// `Policy.may_approve`: the computer asks before every decision that comes from a browser. It
/// takes all that reaching the computer takes, and the switch, which is asked for last: only a
/// paired browser hears of it.
pub fn may_approve(r: &ApprovalRequest) -> Decision {
    let decision = reach_own(&r.own, r.own.capability.may_be_approved_in_browser());
    if matches!(decision, Decision::Deny { .. }) {
        return decision;
    }
    // Whoever does not know how the computer stands cannot say yes for it (WR-SEC-04).
    if r.own.local.is_none() {
        return deny(Reason::RemoteOff, Checkpoint::K4);
    }
    if !r.switch_on {
        return deny(Reason::ApprovalOff, Checkpoint::K4);
    }
    decision
}

/// A phone or browser of the owner that wants to read or write the messages of their teams
/// (`conversation-9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageRequest {
    pub own: OwnRequest,
    /// The switch of this one device, which its owner sets at the computer. `None`: they never
    /// did.
    pub switch: Option<bool>,
}

/// How the switch of a device stands that nobody set (🟡 `conversation-9` Q-1). Said here only.
const MESSAGES_AT_FIRST: bool = false;

/// How that switch stands.
pub fn messages_on(switch: Option<bool>) -> bool {
    switch.unwrap_or(MESSAGES_AT_FIRST)
}

/// `Policy.may_message`: the computer asks before each request about messages and each thing it
/// sends of them. It takes all that typing into a terminal here takes, and the switch, which is
/// asked for last: only a paired device hears of it. Reaching the terminals does not open it
/// (WR-SEC-03): a message goes to other people, in the owner's name.
pub fn may_message(r: &MessageRequest) -> Decision {
    let decision = reach_own(&r.own, r.own.capability == Capability::Control);
    if matches!(decision, Decision::Deny { .. }) {
        return decision;
    }
    // Whoever does not know how the computer stands cannot say yes for it (WR-SEC-04).
    if r.own.local.is_none() {
        return deny(Reason::RemoteOff, Checkpoint::K4);
    }
    if !messages_on(r.switch) {
        return deny(Reason::MessagesOff, Checkpoint::K4);
    }
    decision
}

/// Why a new grant cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantError {
    Empty,
    CapabilityUnavailable(Capability),
    TeamPolicy(Capability),
    /// A live terminal is shared one session at a time (`remote-2` AC-8).
    NotOneSession,
    /// And with one named person.
    NotOnePerson,
    /// The duration is not above zero or above the allowed maximum.
    Duration {
        max_secs: i64,
    },
}

/// Checks a grant before it is saved: open capabilities, allowed by the team, a live terminal
/// for one session and one person only, and a duration within the narrowest maximum (§5, AC-8,
/// AC-11). `grantee` is `None` for everyone on the team, as in [`Grant`].
pub fn check_new_grant(
    capabilities: &[Capability],
    scope: &Scope,
    grantee: Option<&str>,
    length: Length,
    team: Option<&TeamPolicy>,
    _limits: &Limits,
) -> Result<(), GrantError> {
    // The refusal names what was asked for, not what `normalize` adds beside it.
    if let Some(closed) = capabilities.iter().find(|c| !c.is_open()) {
        return Err(GrantError::CapabilityUnavailable(*closed));
    }
    let capabilities = normalize(capabilities);
    if capabilities.is_empty() {
        return Err(GrantError::Empty);
    }
    let default_team = TeamPolicy::default();
    let team = team.unwrap_or(&default_team);
    if let Some(disabled) = capabilities.iter().find(|c| team.disabled.contains(c)) {
        return Err(GrantError::TeamPolicy(*disabled));
    }
    if capabilities.iter().any(|c| c.is_live()) {
        if !matches!(scope, Scope::Session(_)) {
            return Err(GrantError::NotOneSession);
        }
        if grantee.is_none() {
            return Err(GrantError::NotOnePerson);
        }
    }
    let max_secs = capabilities
        .iter()
        .map(|c| team.max_for(*c))
        .min()
        .unwrap_or(0);
    let fits = match length {
        Length::Secs(secs) => secs > 0 && secs <= max_secs,
        Length::Unlimited => capabilities.iter().all(|c| team.allows_unlimited(*c)),
    };
    if !fits {
        return Err(GrantError::Duration { max_secs });
    }
    Ok(())
}
