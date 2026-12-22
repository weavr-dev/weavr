//! Reaching one's own computer from a browser (`remote-1` §3.6, AC-8).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const BOTH: [bool; 2] = [false, true];

fn deny(reason: Reason, checkpoint: Checkpoint) -> Decision {
    Decision::Deny { reason, checkpoint }
}

fn allow() -> Decision {
    Decision::Allow {
        grant_id: OWN_DEVICE.into(),
    }
}

/// Every combination of what is known, against the order of refusals in the plan: who asks,
/// whose computer, what may be asked at all, then what the computer itself says.
#[test]
fn ac_8_own_device_matrix() {
    let mut locals = vec![None];
    for remote_on in BOTH {
        for paired in BOTH {
            for sign_shown in BOTH {
                locals.push(Some(OwnLocal {
                    remote_on,
                    paired,
                    sign_shown,
                }));
            }
        }
    }
    let open = [
        Capability::Discover,
        Capability::Status,
        Capability::View,
        Capability::Control,
    ];
    let (mut allowed, mut asked) = (0, 0);
    for capability in Capability::ALL {
        for authenticated in BOTH {
            for same_account in BOTH {
                for device_active in BOTH {
                    for local in &locals {
                        let request = OwnRequest {
                            authenticated,
                            same_account,
                            device_active,
                            local: *local,
                            capability,
                        };
                        let known = local.map(|l| (l.remote_on, l.paired, l.sign_shown));
                        let expected = match (authenticated, same_account, device_active, known) {
                            (false, ..) => deny(Reason::Unauthenticated, Checkpoint::K1),
                            (_, false, ..) | (_, _, false, _) => {
                                deny(Reason::NotMember, Checkpoint::K2)
                            }
                            _ if !open.contains(&capability) => {
                                deny(Reason::CapabilityUnavailable, Checkpoint::K2)
                            }
                            (.., Some((false, _, _))) => deny(Reason::RemoteOff, Checkpoint::K4),
                            (.., Some((_, false, _))) => deny(Reason::NotPaired, Checkpoint::K4),
                            (.., Some((_, _, false))) => deny(Reason::NoSign, Checkpoint::K4),
                            _ => allow(),
                        };
                        assert_eq!(decide_own(&request), expected, "{request:?}");
                        asked += 1;
                        allowed += usize::from(expected == allow());
                    }
                }
            }
        }
    }
    // Four capabilities, each once for the relay and once for a computer that agrees.
    assert_eq!((asked, allowed), (6 * 8 * 9, 4 * 2));
}

/// AC-7: a computer of another account and one that was removed are refused the same way, and
/// the refusal does not say which it was.
#[test]
fn ac_7_someone_elses_computer_and_a_removed_one_look_the_same() {
    let ask = |same_account, device_active| {
        decide_own(&OwnRequest {
            authenticated: true,
            same_account,
            device_active,
            local: None,
            capability: Capability::View,
        })
    };
    assert_eq!(ask(false, true), ask(true, false));
    assert_eq!(ask(false, false), ask(true, false));
    assert_eq!(Reason::NotMember.to_sender(), "not_available");
}

/// AC-8, WR-SEC-03: nothing about teammates changed. `view` and `control` stay closed to them,
/// also with a grant that lists them, and `decide` still knows no way to one's own device.
#[test]
fn ac_8_teammates_still_cannot_view_or_control() {
    let grant = Grant {
        id: "grt_1".into(),
        team_id: "team_1".into(),
        owner_account_id: "acc_deniz".into(),
        owner_device_id: "dev_deniz".into(),
        grantee_account_id: Some("acc_elif".into()),
        scope: Scope::Device,
        capabilities: Capability::ALL.to_vec(),
        mode: ApprovalMode::Manual,
        expires_at: None,
        revoked: false,
        voided: false,
    };
    for capability in Capability::ALL {
        for relation in [Relation::Teammate, Relation::OwnDevice, Relation::Outsider] {
            let decision = decide(&Request {
                authenticated: true,
                relation,
                capability,
                place: Place {
                    session_id: "ses_frontend",
                    workspace_id: None,
                    device_id: Some("dev_deniz"),
                },
                grantee_account_id: "acc_elif",
                now: 1_800_000_000,
                grant: Some(&grant),
                team_policy: None,
                usage: Usage::default(),
                limits: Limits::default(),
            });
            let open = relation == Relation::Teammate
                && matches!(
                    capability,
                    Capability::Discover | Capability::Status | Capability::Ask
                );
            assert_eq!(
                matches!(decision, Decision::Allow { .. }),
                open,
                "{relation:?} {capability:?}"
            );
            if relation == Relation::OwnDevice {
                assert_eq!(
                    decision,
                    deny(Reason::CapabilityUnavailable, Checkpoint::K2)
                );
            }
        }
    }
    for capability in [Capability::View, Capability::Control] {
        assert_eq!(
            check_new_grant(&[capability], Length::Secs(60), None, &Limits::default()),
            Err(GrantError::CapabilityUnavailable(capability))
        );
    }
}

/// The three refusals only the computer can give keep their own names: its own account has to
/// know what to do there.
#[test]
fn the_computers_own_refusals_are_named_to_its_account() {
    for (reason, name) in [
        (Reason::RemoteOff, "remote_off"),
        (Reason::NotPaired, "not_paired"),
        (Reason::NoSign, "no_sign"),
    ] {
        assert_eq!((reason.as_str(), reason.to_sender()), (name, name));
        assert_eq!(serde_json::to_value(reason).unwrap(), name);
    }
}
