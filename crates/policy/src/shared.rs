//! What a teammate's browser may do in a terminal that was shared with that person (`remote-2`).

use crate::{Capability, Checkpoint, Decision, Grant, Reason, Scope, TeamPolicy, deny};

/// What a message of the browser asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// Seeing the terminal, and what keeps the connection going.
    Watch,
    /// Input, and changing the size.
    Type,
    /// Everything else: starting, renaming or ending a terminal.
    Other,
}

/// A teammate's browser at a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedRequest<'a> {
    /// The grant the connection was opened for, from the computer's own copy: what its owner
    /// approved.
    pub grant: Option<&'a Grant>,
    /// Whose browser it is, from the link and not from a message (WR-CODE-14).
    pub account_id: &'a str,
    pub session_id: &'a str,
    pub operation: Operation,
    /// The grant that the key the browser proved was paired for (D-1). `None`: it proved none.
    pub paired_grant_id: Option<&'a str>,
    /// Unix seconds.
    pub now: i64,
}

/// `Policy.decide_shared`: the computer asks at every connection and at every piece of input
/// (WR-SEC-04). The key comes last, so only the person the grant names learns that one is missing.
pub fn decide_shared(r: &SharedRequest<'_>) -> Decision {
    let needed: &[Capability] = match r.operation {
        Operation::Watch => &[Capability::View],
        // Nobody types in what they cannot see (`policy-1` §3.2 rule 3).
        Operation::Type => &[Capability::View, Capability::Control],
        Operation::Other => &[],
    };
    if needed.is_empty() || !needed.iter().all(|c| c.is_open()) {
        return deny(Reason::CapabilityUnavailable, Checkpoint::K3);
    }
    let Some(grant) = r.grant else {
        return deny(Reason::NoGrant, Checkpoint::K4);
    };
    // Such a grant was not made here. It opens nothing, not even the part that is open: its owner
    // said yes to more than this program can show and end (WR-SEC-04).
    if grant
        .capabilities
        .iter()
        .any(|c| c.is_live() && !c.is_open())
    {
        return deny(Reason::CapabilityUnavailable, Checkpoint::K3);
    }
    match refusal(grant, needed, r) {
        Some(reason) => deny(reason, Checkpoint::K4),
        None => Decision::Allow {
            grant_id: grant.id.clone(),
        },
    }
}

/// Why this grant does not let the browser do it. Stricter than [`Grant::covers`]: a live
/// terminal is shared with one named person and one session, and with an end.
fn refusal(grant: &Grant, needed: &[Capability], r: &SharedRequest<'_>) -> Option<Reason> {
    if grant.grantee_account_id.as_deref() != Some(r.account_id) {
        return Some(Reason::PersonNotNamed);
    }
    if !matches!(&grant.scope, Scope::Session(id) if id == r.session_id) {
        return Some(Reason::SessionNotNamed);
    }
    if !needed.iter().all(|c| grant.capabilities.contains(c)) {
        return Some(Reason::CapabilityNotGranted);
    }
    if let Some(over) = grant.over(r.now) {
        return Some(over);
    }
    // No such grant can be made. A clock that was set back leaves an hour at most, too.
    if !TeamPolicy::default().admits(grant, r.now) {
        return Some(Reason::EndNotAllowed);
    }
    (r.paired_grant_id != Some(grant.id.as_str())).then_some(Reason::NotPaired)
}
