//! Who gets to a shared terminal, and until when; without a network and without a channel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_policy::Capability;
use weavr_types::iso8601_utc;

use super::super::access::tests::{GRANT, account, call_for, home_with};
use super::*;

pub const SHARED: &str = "ses_0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d";

/// What the owner confirmed: deniz, one terminal, for so many seconds.
pub fn held(id: &str, capabilities: &[Capability], secs: i64) -> Held {
    let ends = iso8601_utc(now_ms() + secs * 1000);
    serde_json::from_value(serde_json::json!({
        "id": id,
        "team_id": "team_1",
        "grantee": "deniz",
        "scope": Scope::Session(SHARED.into()),
        "capabilities": capabilities,
        "expires_at": ends,
    }))
    .unwrap()
}

/// AC-12: a program shares nothing live that it does not open, whatever asks for it. A grant
/// with typing in it does not let anybody watch either.
#[cfg(not(feature = "share-to-type"))]
#[test]
fn ac_12_a_program_shares_no_terminal_in_a_way_that_it_does_not_open() {
    let h = home_with(RemoteLimits::default());
    let _window = h.windows.open();
    let watching = &[Capability::View][..];
    let typing = &[Capability::View, Capability::Control][..];
    let closed = match cfg!(feature = "share-to-watch") {
        true => vec![typing],
        false => vec![watching, typing],
    };
    for capabilities in closed {
        let asked = held(GRANT, capabilities, 3600);
        assert!(h.access.share(&account(), &asked).is_err());
        assert!(h.access.admit(&call_for(GRANT)).is_err());
    }
}

#[cfg(feature = "share-to-watch")]
mod live {
    use std::sync::Arc;

    use weavr_policy::Operation::{self, Other, Type, Watch};
    use weavr_protocol::remote::{ByeReason, Purpose, RefuseReason};

    use super::super::super::access::tests::{Home, call};
    use super::super::super::access::{PairError, Ticket};
    use super::super::super::noise::psk_from_code;
    use super::*;
    use crate::credentials;
    use crate::ipc::{PairCode, PairState, RemoteShared, SignWindow};

    const OTHER_GRANT: &str = "grt_5152535455565758595a5b5c";
    const KEY: [u8; 32] = [7; 32];
    const STRANGER: [u8; 32] = [8; 32];
    const VIEW: &[Capability] = &[Capability::View];
    /// Whether this build opens typing too.
    const TYPES: bool = cfg!(feature = "share-to-type");
    /// The widest choice of this build.
    const BOTH: &[Capability] = match TYPES {
        true => &[Capability::View, Capability::Control],
        false => VIEW,
    };
    /// The most that it lets somebody do.
    const MOST: Operation = if TYPES { Type } else { Watch };

    fn psk(code: &PairCode) -> [u8; 32] {
        psk_from_code(&weavr_protocol::remote::parse_pair_code(&code.0).unwrap())
    }

    fn share(h: &Home, id: &str, capabilities: &[Capability], secs: i64) -> [u8; 32] {
        let code = h.access.share(&account(), &held(id, capabilities, secs));
        psk(&code.unwrap())
    }

    /// The browser `key` uses the code.
    fn pairs(h: &Home, id: &str, code: &[u8; 32], key: [u8; 32]) -> Ticket {
        let ticket = h.access.admit(&call_for(id)).unwrap();
        assert_eq!(ticket.pair_begin(), Some(*code));
        ticket.pair_done(code, key, "Firefox").unwrap();
        assert_eq!(ticket.proved(&key), Ok(()));
        ticket
    }

    /// The computer with a window open, and `GRANT` shared with a browser that is connected.
    fn shared(capabilities: &[Capability]) -> (Home, SignWindow, Ticket) {
        let h = home_with(RemoteLimits::default());
        let window = h.windows.open();
        let code = share(&h, GRANT, capabilities, 3600);
        let ticket = pairs(&h, GRANT, &code, KEY);
        (h, window, ticket)
    }

    fn why(ticket: &Ticket) -> Option<ByeReason> {
        *ticket.cut().borrow()
    }

    /// WR-SEC-02: only what one person may do in one session, and with an end.
    #[test]
    fn only_a_whole_grant_for_a_live_terminal_is_shared() {
        let good = held(GRANT, VIEW, 3600);
        let is_shared = |held: &Held| {
            let h = home_with(RemoteLimits::default());
            h.access.share(&account(), held).is_ok()
        };
        type Change = fn(&mut Held);
        let changes: [(&str, Change); 12] = [
            ("everyone", |g| g.grantee = None),
            ("every session", |g| g.scope = Some(Scope::Device)),
            ("a folder", |g| g.scope = Some(Scope::Workspace("w".into()))),
            ("nothing", |g| g.scope = None),
            ("asking", |g| g.capabilities = vec![Capability::Ask]),
            ("typing unseen", |g| {
                g.capabilities = vec![Capability::Control]
            }),
            ("no end", |g| g.expires_at = None),
            ("no end at all", |g| {
                g.expires_at = None;
                g.unlimited = true;
            }),
            ("over", |g| g.expires_at = Some(iso8601_utc(now_ms() - 1))),
            ("too long", |g| {
                g.expires_at = Some(iso8601_utc(now_ms() + 3_700_000));
            }),
            ("no id", |g| g.id = String::new()),
            ("an odd id", |g| g.id = "grt_1\nshare".into()),
        ];
        for (what, change) in changes {
            let mut held = good.clone();
            change(&mut held);
            assert!(!is_shared(&held), "{what}");
        }
        assert!(is_shared(&good));
        assert!(is_shared(&held(GRANT, BOTH, 3600)));
    }

    /// The grant was asked for as another account or device than the one that is here now.
    #[test]
    fn nothing_is_shared_for_an_account_that_left() {
        let h = home_with(RemoteLimits::default());
        let mut before = account();
        before.device_id = "dev_ffffffffffffffffffffffff".into();
        let good = held(GRANT, VIEW, 3600);
        assert!(h.access.share(&before, &good).is_err());
        h.access.removed();
        assert!(h.access.share(&account(), &good).is_err());
    }

    /// Two sharings under one id would let the browser of one into the other.
    #[test]
    fn an_id_is_shared_once() {
        let (h, _window, ticket) = shared(VIEW);
        assert!(h.access.share(&account(), &held(GRANT, BOTH, 60)).is_err());
        assert_eq!(ticket.gate().may(Watch, None), Ok(()));
        assert_eq!(ticket.gate().may(Type, None), Err(ByeReason::Invalid));
    }

    /// AC-11.
    #[test]
    fn ac_11_the_code_of_a_sharing_opens_that_sharing_and_nothing_else() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let own = psk(&h.access.offer_code().unwrap().code);
        let first = share(&h, GRANT, VIEW, 3600);
        let second = share(&h, OTHER_GRANT, VIEW, 3600);
        let call_of = |id: &str| h.access.admit(&call_for(id)).unwrap();

        // Each stream only ever gets the code of what it was opened for.
        let ticket = h.access.admit(&call()).unwrap();
        assert_eq!(ticket.pair_begin(), Some(own));
        assert_eq!(ticket.pair_done(&first, KEY, "x"), Err(PairError::CodeOver));
        drop(ticket);
        let ticket = call_of(OTHER_GRANT);
        assert_eq!(ticket.pair_begin(), Some(second));
        assert_eq!(ticket.pair_done(&first, KEY, "x"), Err(PairError::CodeOver));
        assert_eq!(ticket.pair_done(&own, KEY, "x"), Err(PairError::CodeOver));
        drop(ticket);

        let ticket = pairs(&h, GRANT, &first, KEY);
        assert_eq!(ticket.purpose(true), Purpose::Share { grant_id: GRANT });
        assert_eq!(ticket.purpose(false), Purpose::Share { grant_id: GRANT });
        drop(ticket);
        // It may come back to that one without a code, and to no other.
        assert!(call_of(GRANT).knows(&KEY));
        for ticket in [call_of(OTHER_GRANT), h.access.admit(&call()).unwrap()] {
            assert!(!ticket.knows(&KEY));
            assert_eq!(ticket.proved(&KEY), Err(ByeReason::NotPaired));
            assert!(ticket.gate().may(Watch, None).is_err());
        }
        // The code is used up, also for the browser that used it.
        assert_eq!(call_of(GRANT).pair_begin(), None);
        assert!(!call_of(GRANT).knows(&STRANGER));
        assert_eq!(h.access.browsers(), [], "not one of the owner's");
    }

    /// AC-11: a browser of the owner's own is nobody in a sharing.
    #[test]
    fn ac_11_the_owners_own_browser_gets_into_no_sharing() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let own = psk(&h.access.offer_code().unwrap().code);
        let ticket = h.access.admit(&call()).unwrap();
        ticket.pair_done(&own, KEY, "Chrome").unwrap();
        share(&h, GRANT, BOTH, 3600);
        let ticket = h.access.admit(&call_for(GRANT)).unwrap();
        assert!(!ticket.knows(&KEY));
        assert_eq!(ticket.proved(&KEY), Err(ByeReason::NotPaired));
        assert_eq!(ticket.gate().may(Watch, None), Err(ByeReason::NotPaired));
    }

    /// What is known of the one sharing.
    fn known(h: &Home) -> RemoteShared {
        let mut all = h.access.shared();
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    const SECOND: Duration = Duration::from_secs(1);

    /// AC-14: the code is used from the moment it is, whether its browser goes on or not.
    #[tokio::test(start_paused = true)]
    async fn ac_14_a_used_code_is_told_also_when_its_browser_did_not_go_on() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let code = share(&h, GRANT, VIEW, 3600);
        let before = known(&h);
        assert!(matches!(before.code, PairState::Waiting { .. }));
        assert_eq!((before.used_at_ms, before.visits), (None, 0));
        assert!(!before.on_sign && before.last_here_ms.is_none());

        let ticket = h.access.admit(&call_for(GRANT)).unwrap();
        assert_eq!(ticket.pair_begin(), Some(code));
        assert_eq!(known(&h).visits, 0, "an attempt is no visit");
        ticket.pair_done(&code, KEY, "Firefox").unwrap();
        drop(ticket);
        let after = known(&h);
        assert!(matches!(after.code, PairState::Paired { .. }));
        assert!(after.used_at_ms.is_some() && after.last_here_ms.is_some());
        assert_eq!((after.visits, after.here, after.on_sign), (1, false, true));
        assert_eq!(h.access.watching(), []);
    }

    /// AC-14: the sign stays for ten seconds after the last stream; what is known stays longer.
    #[tokio::test(start_paused = true)]
    async fn ac_14_the_sign_stays_for_a_moment() {
        let (h, _window, ticket) = shared(BOTH);
        let one = known(&h);
        assert_eq!((one.visits, one.here, one.on_sign), (1, true, true));
        assert!(!one.typed);
        ticket.types_in(SHARED);
        assert!(known(&h).typed);
        // It was here for long: that counts from its end, not from when it came.
        tokio::time::advance(60 * SECOND).await;
        drop(ticket);
        tokio::time::advance(9 * SECOND).await;
        let one = known(&h);
        assert_eq!((one.here, one.on_sign, one.typed), (false, true, true));
        tokio::time::advance(SECOND).await;
        let one = known(&h);
        assert!(!one.on_sign && one.typed && one.last_here_ms.is_some());
        assert_eq!(one.visits, 1);
        assert_eq!(h.access.last_arrival(), 0, "no browser of the owner's own");
    }

    /// R-15: a weak connection comes and goes; that is one visit.
    #[tokio::test(start_paused = true)]
    async fn ac_14_who_was_away_for_a_minute_came_anew() {
        let (h, _window, ticket) = shared(VIEW);
        let comes = || {
            let ticket = h.access.admit(&call_for(GRANT)).unwrap();
            assert_eq!(ticket.proved(&KEY), Ok(()));
            ticket
        };
        // Beside the first one, however long that is there.
        tokio::time::advance(120 * SECOND).await;
        drop(comes());
        assert_eq!(known(&h).visits, 1);
        drop(ticket);
        tokio::time::advance(59 * SECOND).await;
        drop(comes());
        assert_eq!(known(&h).visits, 1);
        tokio::time::advance(60 * SECOND).await;
        drop(comes());
        assert_eq!(known(&h).visits, 2);
    }

    /// AC-14: how it ended, for the window that shows the code; for a minute.
    #[tokio::test(start_paused = true)]
    async fn ac_14_what_came_of_a_code_is_told_after_the_sharing_ended() {
        type End = fn(&Home, &Ticket, [u8; 32]);
        let mistyped: End = |h, ticket, code| {
            for _ in 0..5 {
                assert_eq!(ticket.pair_begin(), Some(code));
            }
            let one = known(h);
            assert!(matches!(one.code, PairState::Waiting { .. }), "{one:?}");
        };
        let revoked: End = |h, _, _| {
            h.access.keep_shares(|_| false);
        };
        let used: End = |h, ticket, code| {
            assert_eq!(ticket.pair_begin(), Some(code));
            ticket.pair_done(&code, KEY, "Firefox").unwrap();
            h.access.removed();
        };
        type Is = fn(&PairState) -> bool;
        let ways: [(End, u64, Is); 4] = [
            (mistyped, 0, |code| *code == PairState::UsedUp),
            (|_, _, _| (), 300, |code| *code == PairState::Expired),
            (revoked, 0, |code| *code == PairState::Withdrawn),
            (used, 0, |code| matches!(code, PairState::Paired { .. })),
        ];
        for (end, secs, is) in ways {
            let h = home_with(RemoteLimits::default());
            let _window = h.windows.open();
            let code = share(&h, GRANT, VIEW, 3600);
            let ticket = h.access.admit(&call_for(GRANT)).unwrap();
            end(&h, &ticket, code);
            drop(ticket);
            tokio::time::advance(Duration::from_secs(secs)).await;
            // Nobody has looked since.
            h.access.end_unused();
            let one = known(&h);
            assert!(one.ended && is(&one.code), "{one:?}");
            assert_eq!(one.used_at_ms.is_some(), one.visits == 1);
            tokio::time::advance(59 * SECOND).await;
            assert!(known(&h).ended);
            tokio::time::advance(SECOND).await;
            assert_eq!(h.access.shared(), []);
        }
    }

    /// D-4: five minutes and five attempts, and no second code.
    #[tokio::test(start_paused = true)]
    async fn ac_11_an_old_or_often_missed_code_opens_nothing() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let code = share(&h, GRANT, VIEW, 3600);
        let ticket = h.access.admit(&call_for(GRANT)).unwrap();
        for _ in 0..5 {
            assert_eq!(ticket.pair_begin(), Some(code));
        }
        assert_eq!(ticket.pair_begin(), None);

        let code = share(&h, OTHER_GRANT, VIEW, 3600);
        let ticket = h.access.admit(&call_for(OTHER_GRANT)).unwrap();
        assert_eq!(ticket.pair_begin(), Some(code));
        tokio::time::advance(Duration::from_secs(5 * 60)).await;
        assert_eq!(ticket.pair_begin(), None);
        let late = ticket.pair_done(&code, KEY, "Firefox");
        assert_eq!(late, Err(PairError::CodeOver));
    }

    /// AC-13, D-5: with the code goes what nobody can enter any more. Whoever used it stays.
    #[tokio::test(start_paused = true)]
    async fn ac_13_a_sharing_ends_with_a_code_that_no_browser_used() {
        let minutes = |n: u64| Duration::from_secs(60 * n);
        let (h, _window, ticket) = shared(VIEW);
        drop(ticket);
        tokio::time::advance(minutes(6)).await;
        share(&h, OTHER_GRANT, VIEW, 3600);
        tokio::time::advance(minutes(5) - Duration::from_secs(1)).await;
        assert!(h.access.end_unused().is_empty(), "the code still works");
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(h.access.end_unused(), [OTHER_GRANT]);
        assert!(h.access.end_unused().is_empty(), "it is told once");
        let again = h.access.admit(&call_for(OTHER_GRANT)).err();
        assert_eq!(again, Some(RefuseReason::EndedByOwner));
        assert!(h.access.shares(GRANT));

        // Mistyped too often; the last attempt may still be the right one.
        let code = share(&h, OTHER_GRANT, VIEW, 3600);
        let ticket = h.access.admit(&call_for(OTHER_GRANT)).unwrap();
        for _ in 0..5 {
            assert_eq!(ticket.pair_begin(), Some(code));
        }
        assert!(h.access.end_unused().is_empty(), "somebody is at the door");
        drop(ticket);
        assert_eq!(h.access.end_unused(), [OTHER_GRANT]);
        assert!(h.access.shares(GRANT));
    }

    /// AC-2, AC-7, R-10: what the choice of the owner lets happen, asked each time.
    #[test]
    fn ac_2_watching_is_not_typing_and_one_terminal_is_not_another() {
        let elsewhere = "ses_1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a";
        let no = Err(ByeReason::Invalid);
        for (capabilities, typing) in [(VIEW, no), (BOTH, if TYPES { Ok(()) } else { no })] {
            let (_h, _window, ticket) = shared(capabilities);
            let gate = ticket.gate();
            assert_eq!(gate.may(Watch, None), Ok(()));
            assert_eq!(gate.may(Watch, Some(SHARED)), Ok(()));
            assert_eq!(gate.may(Watch, Some(elsewhere)), no);
            assert_eq!(gate.may(Type, None), typing);
            assert_eq!(gate.may(Type, Some(elsewhere)), no);
            assert_eq!(gate.may(Other, None), no);
        }
    }

    /// The key alone is not enough: the stream has to have shown it.
    #[test]
    fn a_stream_may_do_nothing_before_its_browser_is_proven() {
        let (h, _window, _ticket) = shared(BOTH);
        let second = h.access.admit(&call_for(GRANT)).unwrap();
        assert_eq!(second.gate().may(Watch, None), Err(ByeReason::NotPaired));
        assert_eq!(second.proved(&STRANGER), Err(ByeReason::NotPaired));
        assert_eq!(second.gate().may(Watch, None), Err(ByeReason::NotPaired));
    }

    /// D-1: the rule sees which key it was, too.
    #[test]
    fn another_key_than_the_one_that_used_the_code_decides_nothing() {
        let good = held(GRANT, VIEW, 3600);
        let mut share = Share::new(&good, &account(), RemoteLimits::default()).unwrap();
        let denied = |share: &Share, key: Option<&[u8; 32]>| match share.decide(Watch, None, key) {
            weavr_policy::Decision::Deny { reason, .. } => Some(reason),
            weavr_policy::Decision::Allow { .. } => None,
        };
        assert_eq!(denied(&share, Some(&KEY)), Some(Reason::NotPaired));
        share.browser = Some(Browser::new(KEY, "Firefox", now_ms()).unwrap());
        assert_eq!(denied(&share, Some(&STRANGER)), Some(Reason::NotPaired));
        assert_eq!(denied(&share, None), Some(Reason::NotPaired));
        assert_eq!(denied(&share, Some(&KEY)), None);
    }

    /// R-11: neither switch turns the other.
    #[test]
    fn the_owners_own_access_stays_off() {
        let (h, _window, ticket) = shared(VIEW);
        let kept = h.access.turn_off().0;
        assert!(!kept.used && kept.typed_in.is_empty(), "a teammate's");
        assert_eq!(ticket.gate().may(Watch, None), Ok(()));
        assert_eq!(h.access.admit(&call()).err(), Some(RefuseReason::RemoteOff));
        drop(ticket);
        let back = h.access.admit(&call_for(GRANT)).unwrap();
        assert!(back.knows(&KEY));
        assert_eq!(back.proved(&KEY), Ok(()));
        assert!(!h.access.is_on());

        let code = share(&h, OTHER_GRANT, VIEW, 3600);
        let _other = pairs(&h, OTHER_GRANT, &code, STRANGER);
        assert!(!h.access.is_on() && h.access.browsers().is_empty());
        let nobody = h.access.connected().is_empty() && h.access.last_arrival() == 0;
        assert!(nobody, "not one of the owner's browsers");
    }

    /// AC-6.
    #[test]
    fn nobody_connects_while_no_window_is_open() {
        let h = home_with(RemoteLimits::default());
        share(&h, GRANT, VIEW, 3600);
        let refused = |id: &str| h.access.admit(&call_for(id)).err();
        assert_eq!(refused(GRANT), Some(RefuseReason::NoSign));
        // Whether there is a window is told to nobody else.
        assert_eq!(refused(OTHER_GRANT), Some(RefuseReason::EndedByOwner));
        let window = h.windows.open();
        assert_eq!(refused(GRANT), None);
        drop(window);
        assert_eq!(refused(GRANT), Some(RefuseReason::NoSign));
        assert!(h.access.admit(&call()).is_ok(), "own access needs none");
    }

    /// AC-6: also when the next one opens before anybody looked. That one names nobody whose
    /// connection is over, though the sharing stands and the stream has not gone yet.
    #[tokio::test]
    async fn ac_6_the_last_window_that_closes_ends_the_stream() {
        let (h, window, ticket) = shared(BOTH);
        let there = || h.access.watching().len();
        let second = h.windows.open();
        drop(window);
        assert_eq!(ticket.gate().may(MOST, None), Ok(()));
        assert_eq!(there(), 1);
        drop(second);
        let _later = h.windows.open();
        assert_eq!(ticket.gate().may(Watch, None), Err(ByeReason::NoSign));
        assert_eq!(ticket.gate().may(MOST, None), Err(ByeReason::NoSign));
        assert!(!ticket.knows(&KEY));
        ticket.over().unwrap().await;
        assert_eq!(why(&ticket), Some(ByeReason::NoSign));
        assert_eq!(there(), 0);
        // The sharing stands, and its browser may come back.
        assert!(h.access.shares(GRANT));
        drop(ticket);
        let back = h.access.admit(&call_for(GRANT)).unwrap();
        assert_eq!(back.proved(&KEY), Ok(()));
        assert_eq!(there(), 1);
    }

    /// AC-6: nothing gets paired out of sight of the owner.
    #[test]
    fn ac_6_no_code_is_taken_after_the_last_window_closed() {
        let h = home_with(RemoteLimits::default());
        let window = h.windows.open();
        let code = share(&h, GRANT, VIEW, 3600);
        let ticket = h.access.admit(&call_for(GRANT)).unwrap();
        assert_eq!(ticket.pair_begin(), Some(code));
        drop(window);
        let _later = h.windows.open();
        assert_eq!(ticket.pair_begin(), None);
        let late = ticket.pair_done(&code, KEY, "Firefox");
        assert_eq!(late, Err(PairError::CodeOver));
    }

    /// AC-5: taken back, by whichever way.
    #[test]
    fn ac_5_a_sharing_that_is_taken_back_ends_at_once() {
        let (h, _window, ticket) = shared(BOTH);
        let code = share(&h, OTHER_GRANT, VIEW, 3600);
        let other = pairs(&h, OTHER_GRANT, &code, STRANGER);
        let waits = h.access.admit(&call_for(GRANT)).unwrap();
        h.access.keep_shares(|held| held.id != GRANT);
        for stream in [&ticket, &waits] {
            assert_eq!(why(stream), Some(ByeReason::EndedByOwner));
            assert_eq!(stream.gate().may(Watch, None), Err(ByeReason::EndedByOwner));
            assert_eq!(stream.gate().may(Type, None), Err(ByeReason::EndedByOwner));
            assert!(!stream.knows(&KEY));
            assert_eq!(stream.proved(&KEY), Err(ByeReason::EndedByOwner));
        }
        assert_eq!(why(&other), None);
        assert_eq!(other.gate().may(Watch, None), Ok(()));
        let again = h.access.admit(&call_for(GRANT)).err();
        assert_eq!(again, Some(RefuseReason::EndedByOwner));
    }

    /// AC-5: by the clock of this computer, whatever is on its way.
    #[tokio::test(start_paused = true)]
    async fn ac_5_the_end_of_the_time_ends_it_at_once() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let code = share(&h, GRANT, BOTH, 600);
        let ticket = pairs(&h, GRANT, &code, KEY);
        let over = tokio::spawn(ticket.over().unwrap());
        tokio::time::sleep(Duration::from_secs(590)).await;
        assert_eq!(ticket.gate().may(MOST, None), Ok(()));
        assert_eq!(why(&ticket), None);
        tokio::time::sleep(Duration::from_secs(11)).await;
        over.await.unwrap();
        assert_eq!(why(&ticket), Some(ByeReason::EndedByOwner));
        assert_eq!(ticket.gate().may(MOST, None), Err(ByeReason::EndedByOwner));
        let again = h.access.admit(&call_for(GRANT)).err();
        assert_eq!(again, Some(RefuseReason::EndedByOwner));
    }

    /// AC-5: also if nobody cut the stream yet.
    #[tokio::test(start_paused = true)]
    async fn ac_5_each_decision_looks_at_the_time_itself() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        let code = share(&h, GRANT, BOTH, 600);
        let ticket = pairs(&h, GRANT, &code, KEY);
        tokio::time::advance(Duration::from_secs(600)).await;
        assert_eq!(why(&ticket), None);
        assert_eq!(ticket.gate().may(Watch, None), Err(ByeReason::EndedByOwner));
        assert_eq!(ticket.gate().may(MOST, None), Err(ByeReason::EndedByOwner));
        assert!(!ticket.knows(&KEY));
    }

    /// AC-5: logged out, or logged in as another device.
    #[test]
    fn ac_5_leaving_the_account_ends_every_sharing() {
        for logs_out in [true, false] {
            let (h, _window, ticket) = shared(BOTH);
            if logs_out {
                h.access.removed();
            } else {
                let mut next = account();
                next.device_id = "dev_ffffffffffffffffffffffff".into();
                credentials::save(&h.paths, &next).unwrap();
                h.access.account_changed();
            }
            assert_eq!(why(&ticket), Some(ByeReason::EndedByOwner));
            assert!(ticket.gate().may(Watch, None).is_err());
            assert!(h.access.admit(&call_for(GRANT)).is_err());
        }
    }

    /// K5: two streams at once and thirty an hour, for each sharing.
    #[tokio::test(start_paused = true)]
    async fn a_sharing_has_limits_of_its_own() {
        let h = home_with(RemoteLimits::default());
        let _window = h.windows.open();
        share(&h, GRANT, VIEW, 3600);
        share(&h, OTHER_GRANT, VIEW, 3600);
        let calls = |id: &str| h.access.admit(&call_for(id));
        let two = (calls(GRANT).unwrap(), calls(GRANT).unwrap());
        assert_eq!(calls(GRANT).err(), Some(RefuseReason::LimitExceeded));
        drop(calls(OTHER_GRANT).unwrap());
        drop(two);
        for _ in 2..30 {
            tokio::time::advance(Duration::from_secs(20)).await;
            drop(calls(GRANT).unwrap());
        }
        tokio::time::advance(Duration::from_secs(20)).await;
        assert_eq!(calls(GRANT).err(), Some(RefuseReason::LimitExceeded));
        assert!(calls(OTHER_GRANT).is_ok());
        assert!(h.access.admit(&call()).is_ok());
    }

    /// It leaves nothing on the disk: every session it could be about ends with the service.
    #[test]
    fn a_sharing_is_gone_with_the_service() {
        let (h, _window, ticket) = shared(VIEW);
        let started = super::super::super::access::RemoteAccess::new(
            h.paths.clone(),
            RemoteLimits::default(),
            Arc::default(),
            h.windows.clone(),
        );
        assert!(started.is_on() && started.browsers().is_empty());
        let refused = started.admit(&call_for(GRANT)).err();
        assert_eq!(refused, Some(RefuseReason::EndedByOwner));
        assert_eq!(ticket.gate().may(Watch, None), Ok(()));
    }

    /// What a teammate uses up is not taken from the owner's own browsers, nor the other way
    /// round: each has all of every limit.
    #[tokio::test(start_paused = true)]
    async fn a_teammate_does_not_keep_the_owners_browser_out() {
        let limits = RemoteLimits {
            calls_per_minute: 6,
            handshakes_per_minute: 3,
            ..RemoteLimits::default()
        };
        const THIRD: &str = "grt_6162636465666768696a6b6c";
        for owner_first in [false, true] {
            let h = home_with(limits);
            let _window = h.windows.open();
            for id in [GRANT, OTHER_GRANT, THIRD] {
                let _ = share(&h, id, VIEW, 3600);
            }
            let own = || h.access.admit(&call());
            let theirs = |id| h.access.admit(&call_for(id));
            let shakes = |ticket: &Ticket| (0..9).take_while(|_| ticket.may_shake()).count();
            let own_take_all = || {
                let mut open: Vec<_> = (0..4).map(|_| own().unwrap()).collect();
                assert_eq!(own().err(), Some(RefuseReason::LimitExceeded));
                assert_eq!(shakes(&open[0]), 3);
                assert_eq!(shakes(&open[1]), 0);
                open.pop();
                open.extend(own());
                open.pop();
                open.extend(own());
                assert_eq!(open.len(), 4);
                open.pop();
                assert_eq!(own().err(), Some(RefuseReason::LimitExceeded), "calls");
                open
            };
            let they_take_all = || {
                let ids = [GRANT, GRANT, OTHER_GRANT, OTHER_GRANT];
                let mut open: Vec<_> = ids.map(|id| theirs(id).unwrap()).into();
                assert_eq!(theirs(THIRD).err(), Some(RefuseReason::LimitExceeded));
                assert_eq!(shakes(&open[0]), 3);
                assert_eq!(shakes(&open[2]), 0);
                for _ in 0..2 {
                    open.pop();
                    open.extend(theirs(THIRD));
                }
                assert_eq!(open.len(), 4);
                open.pop();
                let refused = theirs(OTHER_GRANT).err();
                assert_eq!(refused, Some(RefuseReason::LimitExceeded), "calls");
                open
            };
            let _open = match owner_first {
                true => (own_take_all(), they_take_all()),
                false => (they_take_all(), own_take_all()),
            };
        }
    }
}
