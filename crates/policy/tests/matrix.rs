//! The permission matrix (`policy-1` §10, WR-TEST-07): every surface asks `decide`, so these
//! cases hold for the CLI, MCP and web alike (AC-9).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::*;

const NOW: i64 = 1_800_000_000;

fn grant(caps: &[Capability], expires_at: i64) -> Grant {
    Grant {
        id: "grt_1".into(),
        team_id: "team_1".into(),
        owner_account_id: "acc_deniz".into(),
        owner_device_id: "dev_deniz".into(),
        grantee_account_id: "acc_elif".into(),
        target_session_id: "ses_frontend".into(),
        capabilities: caps.to_vec(),
        expires_at,
        revoked: false,
        voided: false,
    }
}

fn request(capability: Capability, g: Option<&Grant>) -> Request<'_> {
    Request {
        authenticated: true,
        relation: Relation::Teammate,
        capability,
        target_session_id: "ses_frontend",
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
    other.grantee_account_id = "acc_mert".into();
    assert_eq!(
        denied(decide(&request(Capability::Ask, Some(&other)))),
        Reason::NoGrant
    );
    let mut other = ask.clone();
    other.target_session_id = "ses_backend".into();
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

#[test]
fn granting_is_checked_before_anything_is_saved() {
    let limits = Limits::default();
    // AC-11: closed capabilities cannot be granted.
    for c in [Capability::Task, Capability::View, Capability::Control] {
        assert_eq!(
            check_new_grant(&[c], 3600, None, &limits),
            Err(GrantError::CapabilityUnavailable(c))
        );
    }
    assert_eq!(
        check_new_grant(&[], 3600, None, &limits),
        Err(GrantError::Empty)
    );
    assert_eq!(
        check_new_grant(&[Capability::Ask], 0, None, &limits),
        Err(GrantError::Duration { max_secs: 86_400 })
    );
    assert_eq!(
        check_new_grant(&[Capability::Ask], 86_401, None, &limits),
        Err(GrantError::Duration { max_secs: 86_400 })
    );
    assert_eq!(
        check_new_grant(
            &[Capability::Ask, Capability::Status],
            86_400,
            None,
            &limits
        ),
        Ok(())
    );
    // AC-8: a capability the team closed cannot be granted; a team maximum shortens the limit.
    let team = TeamPolicy {
        disabled: vec![Capability::Status],
        max_secs: vec![(Capability::Ask, 4 * 3600)],
    };
    assert_eq!(
        check_new_grant(&[Capability::Status], 60, Some(&team), &limits),
        Err(GrantError::TeamPolicy(Capability::Status))
    );
    assert_eq!(
        check_new_grant(&[Capability::Ask], 5 * 3600, Some(&team), &limits),
        Err(GrantError::Duration { max_secs: 4 * 3600 })
    );
    assert_eq!(
        check_new_grant(&[Capability::Ask], 3600, Some(&team), &limits),
        Ok(())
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
    // Ask: the owner accepts the question and approves the answer (manual only in B4, D-6).
    assert_eq!(
        gate_plan(Capability::Ask),
        GatePlan {
            intake: Gate::Human,
            release: Gate::Human
        }
    );
    assert_eq!(
        gate_plan(Capability::Discover),
        GatePlan {
            intake: Gate::None,
            release: Gate::None
        }
    );
    assert_eq!(allowed_modes(Capability::Ask), &[ApprovalMode::Manual]);
}

#[test]
fn names_round_trip() {
    for c in Capability::ALL {
        assert_eq!(Capability::parse(c.as_str()), Some(c));
        assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
    }
    assert_eq!(Capability::parse("teleport"), None);
}
