//! Honest use in which something is new or old: a list that comes later than a message, a login
//! after every restart, another name, a server that knows nobody.

use super::*;

/// The first list had no key of the writer yet, and the message is faster than the next one: at one's
/// own other computer alone, where nobody asks for it again, and also at a teammate's.
#[test]
fn m_3_a_message_that_comes_before_the_key_of_its_writer_is_there_with_the_key() {
    for late in [&["dev_e2"][..], &["dev_e2", "dev_d"]] {
        let mut w = World::of(vec![], true);
        w.pcs = vec![
            keyed("elif", "dev_e"),
            keyed("elif", "dev_e2"),
            keyed("deniz", "dev_d"),
        ];
        w.team = vec!["elif", "deniz"];
        w.lies = vec![("dev_e", None)];
        (1..3).for_each(|at| w.links(at));
        w.lies.clear();
        w.links(0);
        if !late.contains(&"dev_d") {
            w.names(2);
        }
        w.pc("dev_e").write(None, "good morning");
        w.pump();
        for device in ["dev_e2", "dev_d"] {
            let there = w.pc(device).texts().len();
            assert_eq!(there, usize::from(!late.contains(&device)), "{device}");
            assert!(!w.pc(device).cases().contains(&LineCase::NotOpened));
        }
        let waits = |w: &World| w.pc("dev_e").views()[0].waits_for.len();
        assert_eq!(waits(&w), late.len() - 1, "nobody said that it is there");
        for device in late {
            w.names(w.at(device));
            assert_eq!(w.pc(device).texts(), ["good morning"], "{device}");
            assert!(!w.pc(device).talk.computers_changed(), "no new link");
        }
        w.pump();
        assert_eq!(waits(&w), 0);
    }
}

fn early(w: &World) -> usize {
    held(&w.pc("dev_e").talk.seal.as_ref().unwrap().early).len()
}

/// N-3: whose computer waits for a confirmation, of that nothing is kept, also of one's own. It is
/// not shown when the server names it, either.
#[test]
fn n_3_what_comes_early_from_a_computer_that_then_waits_is_not_shown() {
    for (login, case) in [
        ("deniz", LineCase::NewComputer),
        ("elif", LineCase::OwnNewComputer),
    ] {
        let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
        // Not the first day any more: a new link.
        w.links(0);
        w.pcs.push(keyed(login, "dev_n"));
        w.hides = vec!["dev_n"];
        w.links(2);
        w.pc("dev_n").write(None, "from a new one");
        w.pump();
        assert_eq!(early(&w), 1, "{login}");
        w.hides.clear();
        w.names(0);
        assert_eq!(early(&w), 0, "{login}");
        assert!(w.pc("dev_e").texts().is_empty(), "{login}");
        assert!(held(&w.pc("dev_e").sent).is_empty(), "no word of it");
        assert!(w.pc("dev_e").cases().contains(&case), "{login}");
        // What it writes from now on is not kept at all.
        w.pc("dev_n").write(None, "once more");
        w.pump();
        assert_eq!(early(&w), 0, "{login}");
        assert!(w.pc("dev_e").texts().is_empty(), "{login}");
    }
}

/// It is asked for the same as a message that comes then: here, whether deniz is in the team.
#[test]
fn m_3_what_came_early_is_looked_at_as_if_it_came_then() {
    let mut w = World::of(vec![], true);
    w.pcs = vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")];
    w.team = vec!["elif", "deniz"];
    w.lies = vec![("dev_d", None)];
    w.links(0);
    w.lies.clear();
    w.links(1);
    w.pc("dev_d").write(None, "/review");
    w.pump();
    assert_eq!(early(&w), 1);
    // The key comes with the list of a time after deniz left.
    let own = w.computers(None, vec![w.person("elif")]);
    let mut other = w.computers(
        Some("team_other"),
        vec![w.person("elif"), w.person("deniz")],
    );
    let team = w.computers(Some(TEAM), vec![w.person("elif")]);
    other.message_id = "msg_o".into();
    let elif = w.pc("dev_e");
    for e in [own, team, other] {
        assert!(elif.keys.on_envelope(&e));
    }
    elif.talk.computers_changed();
    assert_eq!(early(&w), 0);
    assert!(elif.texts().is_empty());
    // There again, it comes from its writer, and its command waits for a press.
    w.links(0);
    w.pump();
    let view = w.pc("dev_e").views().remove(0);
    assert_eq!((&*view.text, view.may_run), ("/review", Some(false)));
    assert!(w.pc("dev_d").views()[0].waits_for.is_empty());
}

/// For ten minutes, and only for the account it came for.
#[test]
fn m_3_what_came_early_does_not_stay_for_long() {
    for (minutes, is_there) in [(9, true), (11, false)] {
        let mut w = World::of(vec![], true);
        w.pcs = vec![
            keyed("elif", "dev_e"),
            keyed("elif", "dev_e2"),
            keyed("deniz", "dev_d"),
        ];
        w.team = vec!["elif", "deniz"];
        w.lies = vec![("dev_e2", None)];
        w.links(0);
        w.lies.clear();
        w.links(1);
        w.pc("dev_e2").write(None, "good morning");
        w.pump();
        assert_eq!(early(&w), 1);
        let elif = w.pc("dev_e");
        elif.ahead.store(minutes * 60_000, Ordering::Relaxed);
        w.names(0);
        assert_eq!(!elif.texts().is_empty(), is_there, "{minutes}");
        assert_eq!(early(&w), 0);
    }
    let w = World::new(vec![keyed("elif", "dev_e")]);
    let seal = w.pc("dev_e").talk.seal.as_ref().unwrap();
    let e = w.computers(None, vec![]);
    seal.keeps_early(&account("elif", "dev_e"), "dev_a", &e);
    let mert = account("mert", "dev_m");
    seal.keeps_early(&mert, "dev_a", &e);
    assert_eq!(seal.takes_early(&mert, |_| true).len(), 1);
}

/// Whoever fills the room takes the place of their own.
#[test]
fn m_3_one_computer_does_not_push_out_what_another_one_wrote() {
    let w = World::new(vec![keyed("elif", "dev_e")]);
    let me = account("elif", "dev_e");
    let seal = w.pc("dev_e").talk.seal.as_ref().unwrap();
    let e = |n: usize| {
        let mut e = w.computers(None, vec![]);
        e.message_id = format!("msg_{n}");
        e
    };
    seal.keeps_early(&me, "dev_a", &e(0));
    for n in 1..=MOST_EARLY + 20 {
        seal.keeps_early(&me, "dev_b", &e(n));
    }
    assert_eq!(early(&w), MOST_EARLY);
    let of = |device: &str| {
        let taken = seal.takes_early(&me, |d| d == device).into_iter();
        taken.map(|e| e.message_id).collect::<Vec<_>>()
    };
    assert_eq!(of("dev_a"), ["msg_0"]);
    let theirs = of("dev_b");
    assert_eq!(theirs.len(), MOST_EARLY - 1);
    assert_eq!(theirs.last(), Some(&format!("msg_{}", MOST_EARLY + 20)));
}

/// can's system forgets the login at each restart: until the last day what can writes is shown with
/// its mark, and nobody is asked about the new computer.
#[test]
fn ac_19_somebody_without_a_key_goes_on_with_a_new_login() {
    for (day, is_shown) in [(FAR, true), (PAST, false)] {
        let of = |login, device, own| Pc::new(login, device, own, day);
        let elif = of("elif", "dev_e", with_key("elif", "dev_e"));
        let mut w = World::new(vec![elif, without("can", "dev_c1")]);
        w.turns_off("dev_c1");
        w.pcs.push(without("can", "dev_c2"));
        w.links(2);
        w.names(0);
        w.pc("dev_c2").write(None, "/review after the restart");
        w.pc("dev_c2").write(Some("elif"), "to you");
        w.pump();
        let views = w.pc("dev_e").views();
        assert_eq!(views.len(), if is_shown { 2 } else { 0 });
        let is_marked = |v: &TalkView| (v.locked, v.may_run) == (Some(false), Some(false));
        assert!(views.iter().all(is_marked));
        let cases = w.pc("dev_e").cases();
        assert_eq!(cases.contains(&LineCase::NewComputerAlone), !is_shown);
        if is_shown {
            assert!(w.pc("dev_c2").views()[0].waits_for.is_empty());
            // With a key it is a new computer as any other.
            w.pcs[2].own = with_key("can", "dev_c2");
            w.names(0);
            assert!(w.pc("dev_e").cases().contains(&LineCase::NewComputerAlone));
            w.pc("dev_c2").write(None, "with a key by now");
            w.pump();
            assert_eq!(w.pc("dev_e").texts().len(), 2);
        }
    }
}

/// Of somebody with a key nothing unlocked is shown, from whatever computer.
#[test]
fn ac_19_a_new_computer_without_a_key_does_not_speak_for_somebody_with_one() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.pcs.push(without("deniz", "dev_d2"));
    w.names(0);
    let body =
        json!({"from": {"login": "deniz", "device": "pc"}, "text": "made up", "to_all": true});
    let id = "msg_0b".to_owned();
    let mut e = from_relay(Kind::Talk, id, "2026-12-29T09:15:00Z".into(), body);
    stamp_sender(&mut e, "acc_deniz", "dev_d2");
    e.team_id = Some(TEAM.into());
    w.pc("dev_e").talk.on_envelope(&e);
    assert!(w.pc("dev_e").texts().is_empty());
    let cases = w.pc("dev_e").cases();
    assert!(cases.contains(&LineCase::NewComputer), "{cases:?}");
}

/// M-4, N-11: once for each new name, for two weeks.
#[test]
fn n_11_another_login_is_said_once_for_each() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    let said = |w: &World, day: i64| {
        let elif = w.pc("dev_e");
        elif.ahead.store(day * DAY_MS, Ordering::Relaxed);
        // The app asks for the members now and then.
        let called = w.calls.first().map_or("deniz", |(_, called)| called);
        let mut members = json!([{"account_id": "acc_deniz", "login": called}]);
        elif.talk.name_members(&mut members);
        elif.talk.turn();
        let line = elif.lines().into_iter();
        let mut line = line.filter(|l| l.case == LineCase::OtherLogin);
        line.next().map(|l| (l.at_ms, l.login.unwrap()))
    };
    assert_eq!(said(&w, 0), None);
    w.calls = vec![("deniz", "deniz-k")];
    w.links(0);
    let first = said(&w, 0);
    assert!(first.is_some());
    assert_eq!(
        [1, 5, 13].map(|day| said(&w, day)),
        [(); 3].map(|()| first.clone())
    );
    assert_eq!([15, 16, 40].map(|day| said(&w, day)), [None, None, None]);
    w.calls = vec![("deniz", "deniz-b")];
    w.links(0);
    assert_eq!(said(&w, 41).unwrap().1, "deniz-b");
    assert_eq!(said(&w, 56), None);
}

/// 3.5, the last row: nobody was ever named here, so no line of a person can say it.
#[test]
fn ac_19_with_an_older_server_the_field_says_that_nothing_is_locked() {
    for (day, case) in [
        (FAR, LineCase::NotLockedYet),
        (PAST, LineCase::ServerTooOld),
    ] {
        let elif = Pc::new("elif", "dev_e", with_key("elif", "dev_e"), day);
        let mut w = World::of(vec![elif, keyed("deniz", "dev_d")], false);
        let lines = w.pc("dev_e").lines();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].case, &lines[0].room), (case, &None));
        // As soon as people are named, their lines say it.
        w.seals = true;
        w.links(0);
        assert!(w.pc("dev_e").cases().is_empty());
        w.seals = false;
        w.links(0);
        assert!(!w.pc("dev_e").cases().contains(&LineCase::NotLockedYet));
    }
}

/// N-11: whoever took another login is still called by the one that teammates have.
#[test]
fn n_11_a_surface_knows_every_login_of_its_own_person() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("mert", "dev_m"),
    ]);
    let own = |w: &World| w.pc("dev_e").list(true).own_logins;
    assert!(own(&w).is_empty());
    // The server has a new one, and the login here is from before.
    w.calls = vec![("elif", "elif-k")];
    w.links(0);
    assert_eq!(own(&w), ["elif-k"]);
    let revision = w.pc("dev_e").list(true).revision;
    // After a login here it is the other way round.
    let mut new = account("elif", "dev_e");
    new.login = "elif-k".into();
    let file = w.pc("dev_e").dir.path().join("account.json");
    std::fs::write(file, serde_json::to_vec(&new).unwrap()).unwrap();
    assert_eq!(own(&w), ["elif"]);
    assert!(w.pc("dev_e").list(true).revision > revision);
    // Not one that is somebody else's.
    w.calls = vec![("mert", "elif")];
    w.links(0);
    assert!(own(&w).is_empty());
}
