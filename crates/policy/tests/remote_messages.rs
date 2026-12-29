//! Which paired phone or browser may read and write the messages of its owner's teams
//! (`conversation-9` S-1, S-4): every combination of what the rule is given.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const BOTH: [bool; 2] = [false, true];
/// Never set, off, on.
const SWITCH: [Option<bool>; 3] = [None, Some(false), Some(true)];

fn deny(reason: Reason, checkpoint: Checkpoint) -> Decision {
    Decision::Deny { reason, checkpoint }
}

fn requests() -> Vec<MessageRequest> {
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
                        let own = OwnRequest {
                            authenticated,
                            same_account,
                            device_active,
                            local: *local,
                            capability,
                        };
                        all.extend(SWITCH.map(|switch| MessageRequest { own, switch }));
                    }
                }
            }
        }
    }
    assert_eq!(all.len(), 6 * 8 * 5 * 3);
    all
}

/// AC-2: one combination of them all is allowed. Who is refused hears it in the order of
/// `decide_own`, so the switch is named only to a paired device of the computer's own account.
#[test]
fn ac_2_only_a_paired_device_with_its_switch_on_has_the_messages() {
    let the_one = MessageRequest {
        own: OwnRequest {
            authenticated: true,
            same_account: true,
            device_active: true,
            local: Some(OwnLocal {
                remote_on: true,
                paired: true,
            }),
            capability: Capability::Control,
        },
        switch: Some(true),
    };
    let mut allowed = requests();
    allowed.retain(|r| matches!(may_message(r), Decision::Allow { .. }));
    assert_eq!(allowed, [the_one]);
    for request in requests() {
        let own = request.own;
        let expected = if !own.authenticated {
            deny(Reason::Unauthenticated, Checkpoint::K1)
        } else if !own.same_account || !own.device_active {
            deny(Reason::NotMember, Checkpoint::K2)
        } else if own.capability != Capability::Control {
            deny(Reason::CapabilityUnavailable, Checkpoint::K2)
        } else {
            match own.local.map(|l| (l.remote_on, l.paired)) {
                // Whoever cannot say how the computer stands gets a no (WR-SEC-04).
                None | Some((false, _)) => deny(Reason::RemoteOff, Checkpoint::K4),
                Some((_, false)) => deny(Reason::NotPaired, Checkpoint::K4),
                _ if request.switch != Some(true) => deny(Reason::MessagesOff, Checkpoint::K4),
                _ => Decision::Allow {
                    grant_id: OWN_DEVICE.into(),
                },
            }
        };
        assert_eq!(may_message(&request), expected, "{request:?}");
    }
}

/// S-1: what a surface shows is what the rule goes by.
#[test]
fn ac_1_a_switch_that_nobody_set_is_off() {
    assert_eq!(SWITCH.map(messages_on), [false, false, true]);
}

#[test]
fn a_switch_that_is_off_has_a_name() {
    let reason = Reason::MessagesOff;
    assert_eq!(serde_json::to_value(reason).unwrap(), "messages_off");
    assert_eq!(reason.as_str(), "messages_off");
    assert_eq!(reason.to_sender(), "not_allowed");
}
