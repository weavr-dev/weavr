//! A teammate's browser at a shared terminal (`remote-2`, AC-1, AC-8, AC-12). Each of the two
//! choices has a build feature that opens it, `share-to-watch` and `share-to-type`, so these tests
//! run without both, with the first and with the second, which holds the first.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const NOW: i64 = 1_800_000_000;
const HOUR: i64 = 3600;
const FRONTEND: &str = "ses_frontend";

/// The rows of "What the computer accepts from the teammate's browser".
const ROWS: [(&str, &str, Operation); 6] = [
    ("hello, ack, pong, bye", FRONTEND, Operation::Watch),
    ("attach, detach for this one", FRONTEND, Operation::Watch),
    ("attach for any other", "ses_other", Operation::Watch),
    ("input", FRONTEND, Operation::Type),
    ("resize, release", FRONTEND, Operation::Type),
    ("start, rename, terminate", FRONTEND, Operation::Other),
];

fn grant(capabilities: &[Capability]) -> Grant {
    Grant {
        id: "grt_1".into(),
        team_id: "team_1".into(),
        owner_account_id: "acc_deniz".into(),
        owner_device_id: "dev_deniz".into(),
        grantee_account_id: Some("acc_elif".into()),
        scope: Scope::Session(FRONTEND.into()),
        capabilities: capabilities.to_vec(),
        mode: ApprovalMode::Manual,
        expires_at: Some(NOW + 900),
        revoked: false,
        voided: false,
    }
}

/// Elif's browser, which proved the key that was paired for this grant.
fn request(grant: Option<&Grant>, operation: Operation) -> SharedRequest<'_> {
    SharedRequest {
        grant,
        account_id: "acc_elif",
        session_id: FRONTEND,
        operation,
        paired_grant_id: Some("grt_1"),
        now: NOW,
    }
}

/// The answer for each of [`ROWS`]. `None`: allowed.
type Answers = [Option<Reason>; 6];

/// Every grant of AC-1, and those that should not exist.
fn grants() -> Vec<(&'static str, Option<Grant>, Answers)> {
    use Reason::*;
    let never = Some(CapabilityUnavailable);
    let other = Some(SessionNotNamed);
    // The same answer to everything about the shared terminal.
    let all = |reason| {
        let r = Some(reason);
        [r, r, other, r, r, never]
    };
    // The same answer whatever terminal it is about.
    let any = |reason| {
        let r = Some(reason);
        [r, r, r, r, r, never]
    };
    let view = grant(&[Capability::View]);
    let both = grant(&[Capability::View, Capability::Control]);
    let but = |change: fn(&mut Grant)| {
        let mut changed = both.clone();
        change(&mut changed);
        Some(changed)
    };
    let watching = Some(CapabilityNotGranted);
    vec![
        ("no grant", None, any(NoGrant)),
        (
            "view",
            Some(view),
            [None, None, other, watching, watching, never],
        ),
        (
            "view with control",
            Some(both.clone()),
            [None, None, other, None, None, never],
        ),
        ("ended", but(|g| g.expires_at = Some(NOW)), all(Expired)),
        (
            "ended with its session",
            but(|g| g.voided = true),
            all(Voided),
        ),
        ("taken back", but(|g| g.revoked = true), all(Revoked)),
        (
            "another person",
            but(|g| g.grantee_account_id = Some("acc_mert".into())),
            any(PersonNotNamed),
        ),
        (
            "another session",
            but(|g| g.scope = Scope::Session("ses_backend".into())),
            any(SessionNotNamed),
        ),
        // None of these can be saved (AC-8). A copy that holds one opens nothing.
        (
            "everyone on the team",
            but(|g| g.grantee_account_id = None),
            any(PersonNotNamed),
        ),
        (
            "a workspace",
            but(|g| g.scope = Scope::Workspace("wsp_site".into())),
            any(SessionNotNamed),
        ),
        (
            "the whole computer",
            but(|g| g.scope = Scope::Device),
            any(SessionNotNamed),
        ),
        ("no end", but(|g| g.expires_at = None), all(EndNotAllowed)),
        (
            "more than an hour",
            but(|g| g.expires_at = Some(NOW + HOUR + 1)),
            all(EndNotAllowed),
        ),
        (
            "control without view",
            Some(grant(&[Capability::Control])),
            all(CapabilityNotGranted),
        ),
        (
            "ask",
            Some(grant(&[
                Capability::Discover,
                Capability::Status,
                Capability::Ask,
            ])),
            all(CapabilityNotGranted),
        ),
    ]
}

/// Whether this build knows nothing of it: what the operation needs is closed, or the grant holds
/// something that is.
#[cfg(feature = "share-to-watch")]
fn closed(grant: Option<&Grant>, operation: Operation) -> bool {
    let needs = match operation {
        Operation::Watch => Capability::View,
        Operation::Type | Operation::Other => Capability::Control,
    };
    let held = grant.iter().flat_map(|g| &g.capabilities);
    !needs.is_open() || held.into_iter().any(|c| c.is_live() && !c.is_open())
}

/// AC-1, AC-11 · WR-SEC-01, 02: every row, grant and key. A browser that proved no key, the key
/// of another sharing or that of the owner's own access reaches nothing, and what is refused
/// anyway is refused for the same reason with any key.
#[cfg(feature = "share-to-watch")]
#[test]
fn only_the_named_person_with_the_paired_browser_reaches_the_named_session() {
    let keys = [Some("grt_1"), None, Some("grt_2"), Some(OWN_DEVICE)];
    let mut allowed = Vec::new();
    for (name, grant, answers) in grants() {
        for ((row, session_id, operation), answer) in ROWS.into_iter().zip(answers) {
            let unknown = closed(grant.as_ref(), operation);
            let answer = unknown.then_some(Reason::CapabilityUnavailable).or(answer);
            for paired_grant_id in keys {
                let decision = decide_shared(&SharedRequest {
                    session_id,
                    paired_grant_id,
                    ..request(grant.as_ref(), operation)
                });
                let paired = paired_grant_id == Some("grt_1");
                let refused = answer.or((!paired).then_some(Reason::NotPaired));
                let expected = match refused {
                    None => Decision::Allow {
                        grant_id: "grt_1".into(),
                    },
                    Some(reason) => Decision::Deny {
                        reason,
                        checkpoint: match reason {
                            Reason::CapabilityUnavailable => Checkpoint::K3,
                            _ => Checkpoint::K4,
                        },
                    },
                };
                assert_eq!(decision, expected, "{name} · {row} · {paired_grant_id:?}");
                if refused.is_none() {
                    allowed.push((name, row));
                }
            }
        }
    }
    let rows = ROWS.map(|(row, ..)| row);
    let watching = [rows[0], rows[1]].map(|row| ("view", row));
    let typing = [rows[0], rows[1], rows[3], rows[4]].map(|row| ("view with control", row));
    let typing = if cfg!(feature = "share-to-type") {
        &typing[..]
    } else {
        &[]
    };
    assert_eq!(allowed, [&watching[..], typing].concat());
}

/// AC-12, WR-SEC-03: where only watching is open, nobody types, whatever they hold. A grant that
/// says so opens nothing, not even the watching in it, and none can be made.
#[cfg(all(feature = "share-to-watch", not(feature = "share-to-type")))]
#[test]
fn a_build_that_only_lets_watch_lets_nobody_type() {
    assert!(Capability::View.is_open() && !Capability::Control.is_open());
    let one = Scope::Session(FRONTEND.into());
    for set in 0..1 << Capability::ALL.len() {
        let held: Vec<Capability> = (0..Capability::ALL.len())
            .filter(|i| set & (1 << i) != 0)
            .map(|i| Capability::ALL[i])
            .collect();
        let grant = grant(&held);
        for operation in [Operation::Watch, Operation::Type, Operation::Other] {
            let decision = decide_shared(&request(Some(&grant), operation));
            let watches = operation == Operation::Watch
                && held.contains(&Capability::View)
                && !held.contains(&Capability::Control);
            let allowed = matches!(decision, Decision::Allow { .. });
            assert_eq!(allowed, watches, "{held:?} {operation:?}");
        }
        if held.contains(&Capability::Control) {
            let (elif, limits) = (Some("acc_elif"), Limits::default());
            let new = check_new_grant(&held, &one, elif, Length::Secs(900), None, &limits);
            let refused = matches!(new, Err(GrantError::CapabilityUnavailable(_)));
            assert!(refused, "{held:?}: {new:?}");
        }
    }
}

/// AC-1, WR-SEC-03: whatever else a grant holds, typing takes both `view` and `control`, and
/// watching takes `view`. No other capability stands in for one of them.
#[cfg(feature = "share-to-type")]
#[test]
fn watching_never_becomes_typing() {
    for set in 0..1 << Capability::ALL.len() {
        let held: Vec<Capability> = (0..Capability::ALL.len())
            .filter(|i| set & (1 << i) != 0)
            .map(|i| Capability::ALL[i])
            .collect();
        let grant = grant(&held);
        let allows = |operation| {
            let decision = decide_shared(&request(Some(&grant), operation));
            matches!(decision, Decision::Allow { .. })
        };
        let view = held.contains(&Capability::View);
        let control = held.contains(&Capability::Control);
        assert_eq!(allows(Operation::Watch), view, "{held:?}");
        assert_eq!(allows(Operation::Type), view && control, "{held:?}");
        assert!(!allows(Operation::Other), "{held:?}");
    }
}

/// AC-1, WR-TEST-02: until its end and not at it, and never for longer than an hour from now,
/// also when the clock of the computer was set back.
#[cfg(feature = "share-to-watch")]
#[test]
fn a_shared_terminal_closes_at_its_end() {
    let (whole, operations): (_, &[Operation]) = match Capability::Control.is_open() {
        true => (
            grant(&[Capability::View, Capability::Control]),
            &[Operation::Watch, Operation::Type],
        ),
        false => (grant(&[Capability::View]), &[Operation::Watch]),
    };
    let edges = [
        (NOW - 1, Some(Reason::Expired)),
        (NOW, Some(Reason::Expired)),
        (NOW + 1, None),
        (NOW + HOUR, None),
        (NOW + HOUR + 1, Some(Reason::EndNotAllowed)),
        (i64::MAX, Some(Reason::EndNotAllowed)),
    ];
    for (end, refused) in edges {
        let grant = Grant {
            expires_at: Some(end),
            ..whole.clone()
        };
        for operation in operations.iter().copied() {
            let reason = match decide_shared(&request(Some(&grant), operation)) {
                Decision::Allow { .. } => None,
                Decision::Deny { reason, .. } => Some(reason),
            };
            assert_eq!(reason, refused, "{operation:?} {end}");
        }
    }
    // A clock that is far off is no way in either.
    let endless = Grant {
        expires_at: Some(i64::MAX),
        ..whole
    };
    let decision = decide_shared(&SharedRequest {
        now: -1,
        ..request(Some(&endless), Operation::Watch)
    });
    let refused = Decision::Deny {
        reason: Reason::EndNotAllowed,
        checkpoint: Checkpoint::K4,
    };
    assert_eq!(decision, refused);
}

/// D-3 (founder, 2026-12-25): the owner's yes when it is shared is the one approval, so no mode
/// adds a gate and none can be chosen.
#[test]
fn sharing_a_terminal_is_the_only_approval() {
    let modes = [
        ApprovalMode::ManualBoth,
        ApprovalMode::Manual,
        ApprovalMode::AutoIntake,
        ApprovalMode::Auto,
    ];
    for c in [Capability::View, Capability::Control] {
        assert!(allowed_modes(c).is_empty(), "{c:?}");
        for mode in modes {
            let (intake, release) = (Gate::None, Gate::None);
            let plan = gate_plan(c, mode);
            assert_eq!(plan, GatePlan { intake, release }, "{c:?} {mode:?}");
        }
    }
    // Giving work keeps both of its gates.
    assert_eq!(allowed_modes(Capability::Task), [ApprovalMode::Manual]);
}

/// AC-8: one session, one person, an end within the hour or within what the team allows; each
/// with a reason of its own.
#[cfg(feature = "share-to-watch")]
#[test]
fn a_live_terminal_is_shared_with_one_person_for_an_hour_at_most() {
    use GrantError::{Duration, NotOnePerson, NotOneSession};
    let one = Scope::Session(FRONTEND.into());
    let workspace = Scope::Workspace("wsp_site".into());
    let elif = Some("acc_elif");
    let too_long = Err(Duration { max_secs: HOUR });
    let cases = [
        (&one, elif, Length::Secs(1), Ok(())),
        (&one, elif, Length::Secs(900), Ok(())),
        (&one, elif, Length::Secs(HOUR), Ok(())),
        (&one, elif, Length::Secs(HOUR + 1), too_long),
        (&one, elif, Length::Secs(0), too_long),
        (&one, elif, Length::Unlimited, too_long),
        (&one, None, Length::Secs(900), Err(NotOnePerson)),
        (&workspace, elif, Length::Secs(900), Err(NotOneSession)),
        (&Scope::Device, elif, Length::Secs(900), Err(NotOneSession)),
    ];
    let limits = Limits::default();
    // `control` asked for alone, and either of them beside other capabilities, is held to it too.
    let asked = [
        vec![Capability::View],
        vec![Capability::Control],
        vec![Capability::Ask, Capability::View],
        bundle("control").unwrap(),
    ];
    let open = |caps: &&Vec<Capability>| caps.iter().all(|c| c.is_open());
    for caps in asked.iter().filter(open) {
        for (scope, grantee, length, expected) in cases {
            let result = check_new_grant(caps, scope, grantee, length, None, &limits);
            assert_eq!(
                result, expected,
                "{caps:?} {scope:?} {grantee:?} {length:?}"
            );
        }
        // The team only narrows. Closing `view` closes `control`, which does not exist without it.
        let shorter = TeamPolicy {
            max_secs: vec![(Capability::View, 600)],
            ..TeamPolicy::default()
        };
        let under = |team| {
            let quarter = Length::Secs(900);
            check_new_grant(caps, &one, elif, quarter, Some(team), &limits)
        };
        assert_eq!(under(&shorter), Err(Duration { max_secs: 600 }), "{caps:?}");
        let closed = TeamPolicy {
            disabled: vec![Capability::View],
            ..TeamPolicy::default()
        };
        let refused = Err(GrantError::TeamPolicy(Capability::View));
        assert_eq!(under(&closed), refused, "{caps:?}");
    }
}

/// AC-12: without a build feature both are closed: nothing can be shared, and a grant that is
/// there anyway opens nothing, whoever asks for what with whichever key.
#[cfg(not(feature = "share-to-watch"))]
#[test]
fn a_released_program_refuses_both() {
    for (name, grant, _) in grants() {
        for (row, session_id, operation) in ROWS {
            for paired_grant_id in [Some("grt_1"), None] {
                let decision = decide_shared(&SharedRequest {
                    session_id,
                    paired_grant_id,
                    ..request(grant.as_ref(), operation)
                });
                let closed = Decision::Deny {
                    reason: Reason::CapabilityUnavailable,
                    checkpoint: Checkpoint::K3,
                };
                assert_eq!(decision, closed, "{name} · {row} · {paired_grant_id:?}");
            }
        }
    }
    let one = Scope::Session(FRONTEND.into());
    for c in [Capability::View, Capability::Control] {
        assert!(!c.is_open(), "{c:?}");
        let quarter = Length::Secs(900);
        assert_eq!(
            check_new_grant(
                &[c],
                &one,
                Some("acc_elif"),
                quarter,
                None,
                &Limits::default()
            ),
            Err(GrantError::CapabilityUnavailable(c))
        );
    }
}

/// `policy-1` D-9, WR-CODE-17: the reasons are for the owner and the decision record. The
/// teammate cannot tell a sharing that is over from one that never was.
#[test]
fn what_is_wrong_with_a_grant_is_not_told_to_the_teammate() {
    for (reason, name) in [
        (Reason::PersonNotNamed, "person_not_named"),
        (Reason::SessionNotNamed, "session_not_named"),
        (Reason::CapabilityNotGranted, "capability_not_granted"),
        (Reason::EndNotAllowed, "end_not_allowed"),
    ] {
        assert_eq!(reason.as_str(), name);
        assert_eq!(serde_json::to_value(reason).unwrap(), name);
        assert_eq!(reason.to_sender(), "not_available", "{name}");
    }
}
