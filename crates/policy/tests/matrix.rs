//! The permission matrix (`policy-1` §10, WR-TEST-07): every surface asks `decide`, so these
//! cases hold for the CLI, MCP and web alike (AC-9).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const NOW: i64 = 1_800_000_000;

const FRONTEND: Place<'static> = Place {
    session_id: "ses_frontend",
    workspace_id: Some("wsp_site"),
    device_id: Some("dev_deniz"),
};

fn grant(caps: &[Capability], expires_at: i64) -> Grant {
    Grant {
        id: "grt_1".into(),
        team_id: "team_1".into(),
        owner_account_id: "acc_deniz".into(),
        owner_device_id: "dev_deniz".into(),
        grantee_account_id: Some("acc_elif".into()),
        scope: Scope::Session("ses_frontend".into()),
        capabilities: caps.to_vec(),
        mode: ApprovalMode::Manual,
        expires_at: Some(expires_at),
        revoked: false,
        voided: false,
    }
}

fn request(capability: Capability, g: Option<&Grant>) -> Request<'_> {
    Request {
        authenticated: true,
        relation: Relation::Teammate,
        capability,
        place: FRONTEND,
        grantee_account_id: "acc_elif",
        now: NOW,
        grant: g,
        team_policy: None,
        usage: Usage::default(),
        limits: Limits::default(),
    }
}

fn denied(d: Decision) -> Reason {
    match d {
        Decision::Deny { reason, .. } => reason,
        Decision::Allow { .. } => panic!("allowed"),
    }
}

#[test]
fn decide_matrix() {
    let ask = grant(
        &[Capability::Discover, Capability::Status, Capability::Ask],
        NOW + 3600,
    );

    // A valid ask grant lets a teammate discover, see status and ask; it names its grant (D-10).
    for c in [Capability::Discover, Capability::Status, Capability::Ask] {
        assert_eq!(
            decide(&request(c, Some(&ask))),
            Decision::Allow {
                grant_id: "grt_1".into()
            },
            "{c:?}"
        );
    }

    // AC-2 · WR-SEC-03: an ask grant never opens task, view or control. Those are closed in
    // this slice, so they are refused for the product, before any grant is looked at.
    for c in [Capability::Task, Capability::View, Capability::Control] {
        assert_eq!(
            denied(decide(&request(c, Some(&ask)))),
            Reason::CapabilityUnavailable,
            "{c:?}"
        );
    }

    // AC-1: no grant, and the answer to the sender is the same as for a session that does not
    // exist (D-9).
    let none = denied(decide(&request(Capability::Ask, None)));
    assert_eq!(none, Reason::NoGrant);
    assert_eq!(none.to_sender(), "not_available");

    // K1, K2: who asks comes first.
    let mut r = request(Capability::Ask, Some(&ask));
    r.authenticated = false;
    assert_eq!(denied(decide(&r)), Reason::Unauthenticated);
    let mut r = request(Capability::Ask, Some(&ask));
    r.relation = Relation::Outsider;
    assert_eq!(denied(decide(&r)), Reason::NotMember);
    assert_eq!(Reason::NotMember.to_sender(), "not_available");
    // AC-15: one's own other device has no capability access in this slice.
    let mut r = request(Capability::Ask, Some(&ask));
    r.relation = Relation::OwnDevice;
    assert_eq!(denied(decide(&r)), Reason::CapabilityUnavailable);

    // A grant for someone else or for another session is no grant at all.
    let mut other = ask.clone();
    other.grantee_account_id = Some("acc_mert".into());
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&other)))),
        Reason::NoGrant
    );
    let mut other = ask.clone();
    other.scope = Scope::Session("ses_backend".into());
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&other)))),
        Reason::NoGrant
    );
    // A grant without the capability asked for.
    let discover_only = grant(&[Capability::Discover], NOW + 3600);
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&discover_only)))),
        Reason::NoGrant
    );

    // AC-3: valid just before its end, not at it and not after.
    assert!(matches!(
        decide(&request(
            Capability::Ask,
            Some(&grant(&[Capability::Ask], NOW + 1))
        )),
        Decision::Allow { .. }
    ));
    assert_eq!(
        denied(decide(&request(
            Capability::Ask,
            Some(&grant(&[Capability::Ask], NOW))
        ))),
        Reason::Expired
    );
    assert_eq!(
        denied(decide(&request(
            Capability::Ask,
            Some(&grant(&[Capability::Ask], NOW - 1))
        ))),
        Reason::Expired
    );

    let mut revoked = ask.clone();
    revoked.revoked = true;
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&revoked)))),
        Reason::Revoked
    );
    let mut voided = ask.clone();
    voided.voided = true;
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&voided)))),
        Reason::Voided
    );
    for reason in [
        Reason::Expired,
        Reason::Revoked,
        Reason::Voided,
        Reason::NoGrant,
    ] {
        assert_eq!(reason.to_sender(), "not_available", "{reason:?}");
    }

    // Team policy narrows (§5); its refusal also looks like nothing to the sender.
    let mut r = request(Capability::Ask, Some(&ask));
    let closed = TeamPolicy {
        disabled: vec![Capability::Ask],
        ..TeamPolicy::default()
    };
    r.team_policy = Some(&closed);
    assert_eq!(denied(decide(&r)), Reason::TeamPolicyDenied);
    assert_eq!(Reason::TeamPolicyDenied.to_sender(), "not_available");

    // K5: limits per grant.
    let mut r = request(Capability::Ask, Some(&ask));
    r.usage = Usage {
        concurrent: 2,
        last_hour: 0,
    };
    assert_eq!(denied(decide(&r)), Reason::LimitExceeded);
    let mut r = request(Capability::Ask, Some(&ask));
    r.usage = Usage {
        concurrent: 0,
        last_hour: 30,
    };
    assert_eq!(denied(decide(&r)), Reason::LimitExceeded);
    assert_eq!(Reason::LimitExceeded.to_sender(), "limit_exceeded");
    // Discovery and status are not questions: they are not counted against the limits.
    let mut r = request(Capability::Status, Some(&ask));
    r.usage = Usage {
        concurrent: 9,
        last_hour: 99,
    };
    assert!(matches!(decide(&r), Decision::Allow { .. }));
}

/// `policy-2` AC-1: every scope, for one person and for the whole team, with and without an
/// end, against sessions inside and outside it.
#[test]
fn scopes_cover_exactly_their_sessions() {
    let places = [
        FRONTEND,
        // Opened later in the same workspace.
        Place {
            session_id: "ses_later",
            ..FRONTEND
        },
        Place {
            session_id: "ses_other",
            workspace_id: Some("wsp_other"),
            ..FRONTEND
        },
        // Another device that names the same workspace.
        Place {
            session_id: "ses_theirs",
            device_id: Some("dev_mert"),
            ..FRONTEND
        },
        // Not shown by any device: only a grant for the session itself can reach it.
        Place {
            session_id: "ses_frontend",
            workspace_id: None,
            device_id: None,
        },
    ];
    let cases = [
        (
            Scope::Session("ses_frontend".into()),
            [true, false, false, false, true],
        ),
        (
            Scope::Workspace("wsp_site".into()),
            [true, true, false, false, false],
        ),
        (Scope::Device, [true, true, true, false, false]),
    ];
    for (scope, covered) in cases {
        for whole_team in [false, true] {
            for end in [Some(NOW + 60), None] {
                let g = Grant {
                    scope: scope.clone(),
                    grantee_account_id: (!whole_team).then(|| "acc_elif".into()),
                    expires_at: end,
                    ..grant(&[Capability::Discover, Capability::Ask], 0)
                };
                for (place, covered) in places.iter().zip(covered) {
                    for who in ["acc_elif", "acc_mert"] {
                        let expected = covered && (whole_team || who == "acc_elif");
                        let mut r = request(Capability::Ask, Some(&g));
                        r.place = *place;
                        r.grantee_account_id = who;
                        let allowed = matches!(decide(&r), Decision::Allow { .. });
                        assert_eq!(allowed, expected, "{who} {place:?} {g:?}");
                        // What was not granted stays closed in every scope.
                        r.capability = Capability::Status;
                        assert!(matches!(decide(&r), Decision::Deny { .. }));
                    }
                }
                // Taken back, or no longer on the team: nothing is left.
                let gone = Grant {
                    revoked: true,
                    ..g.clone()
                };
                assert!(matches!(
                    decide(&request(Capability::Ask, Some(&gone))),
                    Decision::Deny { .. }
                ));
                let mut left = request(Capability::Ask, Some(&g));
                left.relation = Relation::Outsider;
                assert_eq!(denied(decide(&left)), Reason::NotMember);
            }
        }
    }
}

#[test]
fn a_grant_without_an_end_lasts_until_it_is_taken_back() {
    let mut g = grant(&[Capability::Ask], 0);
    g.expires_at = None;
    assert_eq!(g.state(i64::MAX), GrantState::Active);
    assert!(TeamPolicy::default().admits(&g, NOW));
    let capped = TeamPolicy {
        max_secs: vec![(Capability::Ask, 3600)],
        ..TeamPolicy::default()
    };
    assert!(!capped.admits(&g, NOW), "a new team maximum ends it");
    // Only what the catalog lets run on: a live terminal never stays open for good.
    let endless = [Capability::Discover, Capability::Status, Capability::Ask];
    for c in Capability::ALL {
        assert_eq!(c.may_be_unlimited(), endless.contains(&c), "{c:?}");
    }
}

/// A new grant for one session and one person.
fn check(caps: &[Capability], length: Length, team: Option<&TeamPolicy>) -> Result<(), GrantError> {
    let scope = Scope::Session("ses_frontend".into());
    let elif = Some("acc_elif");
    check_new_grant(caps, &scope, elif, length, team, &Limits::default())
}

#[test]
fn granting_is_checked_before_anything_is_saved() {
    // AC-11: closed capabilities cannot be granted.
    for c in Capability::ALL.into_iter().filter(|c| !c.is_open()) {
        assert_eq!(
            check(&[c], Length::Secs(3600), None),
            Err(GrantError::CapabilityUnavailable(c))
        );
    }
    assert_eq!(check(&[], Length::Secs(3600), None), Err(GrantError::Empty));
    for secs in [0, LONGEST_SECS + 1] {
        assert_eq!(
            check(&[Capability::Ask], Length::Secs(secs), None),
            Err(GrantError::Duration {
                max_secs: LONGEST_SECS
            })
        );
    }
    assert_eq!(
        check(
            &[Capability::Ask, Capability::Status],
            Length::Unlimited,
            None
        ),
        Ok(())
    );
    // `policy-2` P-1, P-3: a question may be allowed for more than one session or person.
    for scope in [Scope::Workspace("wsp_site".into()), Scope::Device] {
        for grantee in [Some("acc_elif"), None] {
            let ask = &[Capability::Ask];
            let new =
                |length| check_new_grant(ask, &scope, grantee, length, None, &Limits::default());
            assert_eq!(new(Length::Unlimited), Ok(()), "{scope:?} {grantee:?}");
        }
    }
    // AC-8: a capability the team closed cannot be granted; a team maximum shortens the limit.
    let team = TeamPolicy {
        disabled: vec![Capability::Status],
        max_secs: vec![(Capability::Ask, 4 * 3600)],
    };
    assert_eq!(
        check(&[Capability::Status], Length::Secs(60), Some(&team)),
        Err(GrantError::TeamPolicy(Capability::Status))
    );
    assert_eq!(
        check(&[Capability::Ask], Length::Secs(5 * 3600), Some(&team)),
        Err(GrantError::Duration { max_secs: 4 * 3600 })
    );
    assert_eq!(
        check(&[Capability::Ask], Length::Secs(3600), Some(&team)),
        Ok(())
    );
    // P-2: a team maximum leaves no room for a grant without an end.
    assert_eq!(
        check(&[Capability::Ask], Length::Unlimited, Some(&team)),
        Err(GrantError::Duration { max_secs: 4 * 3600 })
    );
}

#[test]
fn bundles_list_each_capability_and_control_needs_view() {
    assert_eq!(
        bundle("ask"),
        Some(vec![
            Capability::Discover,
            Capability::Status,
            Capability::Ask
        ])
    );
    assert_eq!(
        bundle("task"),
        Some(vec![
            Capability::Discover,
            Capability::Status,
            Capability::Ask,
            Capability::Task
        ])
    );
    assert_eq!(
        bundle("view"),
        Some(vec![
            Capability::Discover,
            Capability::Status,
            Capability::View
        ])
    );
    assert_eq!(
        bundle("control"),
        Some(vec![
            Capability::Discover,
            Capability::Status,
            Capability::View,
            Capability::Control
        ])
    );
    assert_eq!(bundle("everything"), None);
    // Rule 3: control alone is completed with view, never silently granted without it.
    assert_eq!(
        normalize(&[Capability::Control]),
        vec![Capability::View, Capability::Control]
    );
    assert_eq!(
        normalize(&[Capability::Ask, Capability::Ask]),
        vec![Capability::Ask]
    );
}

#[test]
fn the_preview_says_what_will_and_will_not_be_possible() {
    // AC-10: both lists, every capability in exactly one of them.
    let p = preview(&[Capability::Discover, Capability::Status, Capability::Ask]);
    assert_eq!(
        p.can,
        vec![Capability::Discover, Capability::Status, Capability::Ask]
    );
    assert_eq!(
        p.cannot,
        vec![Capability::Task, Capability::View, Capability::Control]
    );
}

#[test]
fn gates_follow_the_capability() {
    use ApprovalMode::{Auto, AutoIntake, Manual, ManualBoth};
    // `policy-3`: each gate is the owner's or open; for `ask` only.
    let modes = [
        (ManualBoth, Gate::Human, Gate::Human),
        (Manual, Gate::Human, Gate::Auto),
        (AutoIntake, Gate::Auto, Gate::Human),
        (Auto, Gate::Auto, Gate::Auto),
    ];
    assert_eq!(allowed_modes(Capability::Ask), modes.map(|m| m.0));
    for (mode, intake, release) in modes {
        let plan = |c| gate_plan(c, mode);
        assert_eq!(plan(Capability::Ask), GatePlan { intake, release });
        let (none, human) = (Gate::None, Gate::Human);
        for c in [Capability::Discover, Capability::Status] {
            assert_eq!((plan(c).intake, plan(c).release), (none, none), "{c:?}");
        }
        assert_eq!(plan(Capability::Task).intake, human, "{mode:?}");
        assert_eq!(plan(Capability::Task).release, human, "{mode:?}");
    }
}

/// `policy-3` A-3: what was shared before keeps its meaning, also without a mode in it.
#[test]
fn an_earlier_grant_still_sends_the_answer_of_an_accepted_question() {
    let earlier: ApprovalMode = serde_json::from_value("manual".into()).unwrap();
    for mode in [
        earlier,
        ApprovalMode::parse("manual"),
        ApprovalMode::default(),
    ] {
        let plan = gate_plan(Capability::Ask, mode);
        assert_eq!((plan.intake, plan.release), (Gate::Human, Gate::Auto));
    }
}

/// An unknown name asks most. The `auto-accept` of earlier grants is one: it promised a
/// read-only run, so it never becomes a question to the open agent.
#[test]
fn an_unknown_mode_asks_at_both_gates() {
    for name in ["auto-accept", "always", ""] {
        assert_eq!(
            ApprovalMode::parse(name),
            ApprovalMode::ManualBoth,
            "{name}"
        );
        let kept: ApprovalMode = serde_json::from_value(name.into()).unwrap();
        assert_eq!(kept, ApprovalMode::ManualBoth, "{name}");
    }
    for mode in allowed_modes(Capability::Ask) {
        assert_eq!(ApprovalMode::parse(mode.as_str()), *mode);
        assert_eq!(serde_json::to_value(mode).unwrap(), mode.as_str());
    }
}

#[test]
fn names_are_as_agreed_and_round_trip() {
    let names = Capability::ALL.map(Capability::as_str);
    let agreed = ["discover", "status", "ask", "task", "view", "control"];
    assert_eq!(names, agreed);
    for c in Capability::ALL {
        assert_eq!(Capability::parse(c.as_str()), Some(c));
        assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
    }
    assert_eq!(Capability::parse("teleport"), None);
}
