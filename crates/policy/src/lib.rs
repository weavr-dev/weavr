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

    /// The longest grant the catalog allows (§5, OQ-15).
    pub fn catalog_max_secs(self) -> i64 {
        match self {
            Capability::Discover | Capability::Status | Capability::Ask => 24 * 3600,
            Capability::Task => 8 * 3600,
            Capability::View | Capability::Control => 3600,
        }
    }

    /// Questions use the request limits; seeing a session in the list or its state does not.
    fn is_counted(self) -> bool {
        !matches!(self, Capability::Discover | Capability::Status)
    }
}

/// How a capability's gates are passed (§3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalMode {
    Manual,
    AutoAccept,
    Auto,
}

/// The modes a capability may use in this release. Ask is manual only in B4 (D-6); `auto` is
/// allowed nowhere (§12).
pub fn allowed_modes(capability: Capability) -> &'static [ApprovalMode] {
    match capability {
        Capability::Discover | Capability::Status => &[],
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

/// Which gates want a human for a capability (`Policy.gate_plan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatePlan {
    pub intake: Gate,
    pub release: Gate,
}

pub fn gate_plan(capability: Capability) -> GatePlan {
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
            intake: Gate::Human,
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

    /// Whether a grant still fits under this policy (a narrowed policy revokes the rest).
    pub fn admits(&self, grant: &Grant, now: i64) -> bool {
        grant
            .capabilities
            .iter()
            .all(|c| !self.disabled.contains(c) && grant.expires_at - now <= self.max_for(*c))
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

/// A grant as the decision sees it (§4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub id: String,
    pub team_id: String,
    pub owner_account_id: String,
    pub owner_device_id: String,
    pub grantee_account_id: String,
    pub target_session_id: String,
    pub capabilities: Vec<Capability>,
    /// Unix seconds; the grant is valid strictly before this moment (AC-3).
    pub expires_at: i64,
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
    pub fn state(&self, now: i64) -> GrantState {
        if self.voided {
            GrantState::Voided
        } else if self.revoked {
            GrantState::Revoked
        } else if now >= self.expires_at {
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
    pub target_session_id: &'a str,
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
        }
    }

    /// The code the sender gets: anything about grants or visibility is `not_available`, so
    /// nobody learns whether a hidden session exists (WR-CODE-17).
    pub fn to_sender(self) -> &'static str {
        match self {
            Reason::Unauthenticated => "unauthenticated",
            Reason::CapabilityUnavailable => "capability_unavailable",
            Reason::LimitExceeded => "limit_exceeded",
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
        g.grantee_account_id == r.grantee_account_id
            && g.target_session_id == r.target_session_id
            && g.capabilities.contains(&r.capability)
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
    duration_secs: i64,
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
    if duration_secs <= 0 || duration_secs > max_secs {
        return Err(GrantError::Duration { max_secs });
    }
    Ok(())
}
