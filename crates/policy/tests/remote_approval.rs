//! Deciding on a teammate's question from one's own browser (`conversation-6`, AC-2). The build
//! feature `answer-in-browser` opens it, so these tests run with it and without it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const BOTH: [bool; 2] = [false, true];

#[cfg(feature = "answer-in-browser")]
fn deny(reason: Reason, checkpoint: Checkpoint) -> Decision {
    Decision::Deny { reason, checkpoint }
}

/// Every combination of what the rule is given, for every capability.
fn requests() -> Vec<ApprovalRequest> {
    let mut locals = vec![None];
    for remote_on in BOTH {
        for paired in BOTH {
            locals.push(Some(OwnLocal { remote_on, paired }));
        }
    }
    let mut all = Vec::new();
    for capability in Capability::ALL {
        for authenticated in BOTH {
            for same_account in BOTH {
                for device_active in BOTH {
                    for local in &locals {
                        for switch_on in BOTH {
                            let own = OwnRequest {
                                authenticated,
                                same_account,
                                device_active,
                                local: *local,
                                capability,
                            };
                            all.push(ApprovalRequest { own, switch_on });
                        }
                    }
                }
            }
        }
    }
    assert_eq!(all.len(), 6 * 8 * 5 * 2);
    all
}

/// AC-2, D-3: one combination of them all is allowed. Whoever is refused hears it in the order of
/// `decide_own`, so the switch is named only to a paired browser of the computer's own account.
#[cfg(feature = "answer-in-browser")]
#[test]
fn ac_2_only_a_paired_browser_with_its_switch_on_approves_a_question() {
    let the_one = ApprovalRequest {
        own: OwnRequest {
            authenticated: true,
            same_account: true,
            device_active: true,
            local: Some(OwnLocal {
                remote_on: true,
                paired: true,
            }),
            capability: Capability::Ask,
        },
        switch_on: true,
    };
    let mut allowed = requests();
    allowed.retain(|r| matches!(may_approve(r), Decision::Allow { .. }));
    assert_eq!(allowed, [the_one]);
    for request in requests() {
        let own = request.own;
        let expected = if !own.authenticated {
            deny(Reason::Unauthenticated, Checkpoint::K1)
        } else if !own.same_account || !own.device_active {
            deny(Reason::NotMember, Checkpoint::K2)
        } else if own.capability != Capability::Ask {
            deny(Reason::CapabilityUnavailable, Checkpoint::K2)
        } else {
            match own.local.map(|l| (l.remote_on, l.paired)) {
                // Whoever cannot say how the computer stands gets a no (WR-SEC-04).
                None | Some((false, _)) => deny(Reason::RemoteOff, Checkpoint::K4),
                Some((_, false)) => deny(Reason::NotPaired, Checkpoint::K4),
                _ if !request.switch_on => deny(Reason::ApprovalOff, Checkpoint::K4),
                _ => Decision::Allow {
                    grant_id: OWN_DEVICE.into(),
                },
            }
        };
        assert_eq!(may_approve(&request), expected, "{request:?}");
    }
}

/// WR-SEC-13: until the review a released program refuses everything, whatever a setting, a
/// server or a page says.
#[cfg(not(feature = "answer-in-browser"))]
#[test]
fn a_released_program_lets_no_browser_approve() {
    for request in requests() {
        let decision = may_approve(&request);
        let refused = matches!(decision, Decision::Deny { .. });
        assert!(refused, "{request:?}: {decision:?}");
    }
}

/// The owner's own record names the switch; the browser gets the word of the contract (§5).
#[test]
fn a_switch_that_is_off_has_a_name() {
    let reason = Reason::ApprovalOff;
    assert_eq!(serde_json::to_value(reason).unwrap(), "approval_off");
    assert_eq!(reason.as_str(), "approval_off");
    assert_eq!(reason.to_sender(), "not_allowed");
}
