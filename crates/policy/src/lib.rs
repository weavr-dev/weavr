//! Weavr's permission rules (`policy-1`): the capability catalog, what a grant may hold, which
//! gates want a human, and the decision every remote request gets. Pure: no clock, network or
//! storage; the relay and the device run this same code (WR-ARC-02, `13` → `policy`).

use serde::{Deserialize, Serialize};

/// What someone may do in a session (§3.2). Capabilities never contain one another
/// (WR-SEC-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Discover,
    Status,
    Ask,
    Task,
    View,
    Control,
}

impl Capability {
    pub const ALL: [Capability; 6] = [
        Capability::Discover,
        Capability::Status,
        Capability::Ask,
        Capability::Task,
        Capability::View,
        Capability::Control,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Capability::Discover => "discover",
            Capability::Status => "status",
            Capability::Ask => "ask",
            Capability::Task => "task",
            Capability::View => "view",
            Capability::Control => "control",
        }
    }

    pub fn parse(text: &str) -> Option<Capability> {
        Capability::ALL.into_iter().find(|c| c.as_str() == text)
    }

    /// Open in this release (B4): discover, status and ask. The others are catalogued and
    /// refused with `capability_unavailable` until their step (§3.2 rule 4).
    pub fn is_open(self) -> bool {
        matches!(
            self,
            Capability::Discover | Capability::Status | Capability::Ask
        )
    }

    /// The longest grant with an end the catalog allows (§5, `policy-2` P-2).
    pub fn catalog_max_secs(self) -> i64 {
        match self {
            Capability::Discover | Capability::Status | Capability::Ask => LONGEST_SECS,
            Capability::Task => 8 * 3600,
            Capability::View | Capability::Control => 3600,
        }
    }

    /// Whether a grant for it may have no end (P-2): never what changes files or shows a
    /// terminal live.
    pub fn may_be_unlimited(self) -> bool {
        matches!(
            self,
            Capability::Discover | Capability::Status | Capability::Ask
        )
    }

    /// Questions use the request limits; seeing a session in the list or its state does not.
    fn is_counted(self) -> bool {
        !matches!(self, Capability::Discover | Capability::Status)
    }
}

/// How a capability's gates are passed (§3.3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalMode {
    #[default]
    Manual,
    AutoAccept,
    Auto,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalMode::Manual => "manual",
            ApprovalMode::AutoAccept => "auto-accept",
            ApprovalMode::Auto => "auto",
        }
    }

    /// Anything unknown asks the owner.
    pub fn parse(text: &str) -> ApprovalMode {
        match text {
            "auto-accept" => ApprovalMode::AutoAccept,
            "auto" => ApprovalMode::Auto,
            _ => ApprovalMode::Manual,
        }
    }
}

/// The modes a capability may use in this release (`policy-2` P-4); `auto` is allowed nowhere
/// (§12).
pub fn allowed_modes(capability: Capability) -> &'static [ApprovalMode] {
    match capability {
        Capability::Discover | Capability::Status => &[],
        Capability::Ask => &[ApprovalMode::Manual, ApprovalMode::AutoAccept],
        _ => &[ApprovalMode::Manual],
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
    // A mode the capability does not allow asks the owner.
    let accepts = mode == ApprovalMode::AutoAccept && allowed_modes(capability).contains(&mode);
    match capability {
        Capability::Discover | Capability::Status => GatePlan {
            intake: Gate::None,
            release: Gate::None,
        },
        // Live streams cannot be approved piece by piece (WR-SEC-08).
        Capability::View | Capability::Control => GatePlan {
            intake: Gate::Human,
            release: Gate::None,
        },
        Capability::Ask | Capability::Task => GatePlan {
            intake: if accepts { Gate::Auto } else { Gate::Human },
            release: Gate::Human,
        },
    }
}

/// The catalog's bundles (§3.2 rule 2): shortcuts that list each capability they hold.
pub fn bundle(name: &str) -> Option<Vec<Capability>> {
    use Capability::*;
    match name {
        "ask" => Some(vec![Discover, Status, Ask]),
        "task" => Some(vec![Discover, Status, Ask, Task]),
        "view" => Some(vec![Discover, Status, View]),
        "control" => Some(vec![Discover, Status, View, Control]),
        _ => None,
    }
}

/// Sorted, without repeats, and with `view` beside `control` (rule 3: no control unseen).
pub fn normalize(capabilities: &[Capability]) -> Vec<Capability> {
    let mut out = capabilities.to_vec();
    if out.contains(&Capability::Control) {
        out.push(Capability::View);
    }
    out.sort();
    out.dedup();
    out
}

/// What a grant will and will not allow, both said before it is saved (AC-10, WR-UI-04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub can: Vec<Capability>,
    pub cannot: Vec<Capability>,
}

pub fn preview(capabilities: &[Capability]) -> Preview {
    let can = normalize(capabilities);
    let cannot = Capability::ALL
        .into_iter()
        .filter(|c| !can.contains(c))
        .collect();
    Preview { can, cannot }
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
                    Some(end) => end - now <= self.max_for(*c),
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

/// The longest grant that has an end: a year.
pub const LONGEST_SECS: i64 = 365 * 24 * 3600;

/// How long a new grant is asked to last. No end is said, never read from a missing value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    Secs(i64),
    Unlimited,
}

/// What a grant reaches (`policy-2` P-1). The wide scopes also reach sessions opened later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Scope {
    /// One session, by its process's id, not its name (WR-SEC-02).
    Session(String),
    /// Every session of a workspace on the owner's device.
    Workspace(String),
    /// Every session on the owner's device.
    Device,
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
        match &self.scope {
            Scope::Session(id) => id == place.session_id,
            Scope::Workspace(id) => here && place.workspace_id == Some(id.as_str()),
            Scope::Device => here,
        }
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
    NoSign,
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
            Reason::NoSign => "no_sign",
        }
    }

    /// The code the sender gets: anything about grants or visibility is `not_available`, so
    /// nobody learns whether a hidden session exists (WR-CODE-17).
    pub fn to_sender(self) -> &'static str {
        match self {
            Reason::Unauthenticated => "unauthenticated",
            Reason::CapabilityUnavailable => "capability_unavailable",
            Reason::LimitExceeded => "limit_exceeded",
            // Said only to the computer's own account, which has to know what to do there.
            Reason::RemoteOff => "remote_off",
            Reason::NotPaired => "not_paired",
            Reason::NoSign => "no_sign",
            Reason::NotMember
            | Reason::TeamPolicyDenied
            | Reason::NoGrant
            | Reason::Expired
            | Reason::Revoked
            | Reason::Voided => "not_available",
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
    if !r.capability.is_open() {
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
    match grant.state(r.now) {
        GrantState::Active => {}
        GrantState::Expired => return deny(Reason::Expired, Checkpoint::K4),
        GrantState::Revoked => return deny(Reason::Revoked, Checkpoint::K4),
        GrantState::Voided => return deny(Reason::Voided, Checkpoint::K4),
    }
    if r.capability.is_counted()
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
    /// The computer shows that a browser is connected.
    pub sign_shown: bool,
}

/// `Policy.decide_own`: the relay asks when a stream opens and while it is open, the computer
/// at every request and every key.
pub fn decide_own(r: &OwnRequest) -> Decision {
    if !r.authenticated {
        return deny(Reason::Unauthenticated, Checkpoint::K1);
    }
    if !r.same_account || !r.device_active {
        return deny(Reason::NotMember, Checkpoint::K2);
    }
    // Asking and giving work go through a grant and its gates, not through a browser.
    if matches!(r.capability, Capability::Ask | Capability::Task) {
        return deny(Reason::CapabilityUnavailable, Checkpoint::K2);
    }
    if let Some(local) = r.local {
        if !local.remote_on {
            return deny(Reason::RemoteOff, Checkpoint::K4);
        }
        if !local.paired {
            return deny(Reason::NotPaired, Checkpoint::K4);
        }
        if !local.sign_shown {
            return deny(Reason::NoSign, Checkpoint::K4);
        }
    }
    Decision::Allow {
        grant_id: OWN_DEVICE.to_owned(),
    }
}

/// Why a new grant cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantError {
    Empty,
    CapabilityUnavailable(Capability),
    TeamPolicy(Capability),
    /// The duration is not above zero or above the allowed maximum.
    Duration {
        max_secs: i64,
    },
}

/// Checks a grant before it is saved: open capabilities, allowed by the team, and a duration
/// within the narrowest maximum (§5, AC-8, AC-11).
pub fn check_new_grant(
    capabilities: &[Capability],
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
