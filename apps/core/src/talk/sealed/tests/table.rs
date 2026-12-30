//! The table of 3.5 cell by cell, the last day (AC-19, AC-20), and computers without a key (K-5).

use super::*;

fn plain(w: &mut World) -> Vec<Envelope> {
    w.takes(Kind::Talk)
}

/// The first thing that has to hold: whatever the server says of a key that is known, nothing goes
/// to its person as before.
#[test]
fn ac_19_with_a_known_key_nothing_leaves_unlocked() {
    let lies: [fn(&mut World); 4] = [
        // It says that there is no key.
        |w| w.lies = vec![("dev_d", None)],
        // It does not name the computer any more.
        |w| w.hides = vec!["dev_d"],
        // It names another key.
        |w| w.lies = vec![("dev_d", w.pc("dev_e").public())],
        // It does not name the feature any more.
        |w| w.seals = false,
    ];
    for (n, lie) in lies.into_iter().enumerate() {
        let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
        lie(&mut w);
        w.links(0);
        w.pc("dev_e").write(Some("deniz"), "marked text");
        w.pc("dev_e").write(None, "marked text for all");
        w.pump();
        let unlocked = w.got.iter().filter(|e| e.kind == Kind::Talk).count();
        assert_eq!(unlocked, 0, "lie {n}");
        let wire = format!("{:?}", w.got);
        assert!(!wire.contains("marked"), "lie {n}");
        // The first lie changes nothing: the key that is known is the one that counts.
        let arrived = usize::from(n == 0) * 2;
        assert_eq!(w.pc("dev_d").texts().len(), arrived, "lie {n}");
        let views = w.pc("dev_e").views();
        let all_there = views.iter().all(|v| v.waits_for.is_empty());
        assert_eq!(all_there, n == 0, "lie {n}");
    }
}

/// The same the other way round: nothing is shown that comes unlocked in deniz's name.
#[test]
fn ac_19_nothing_is_shown_that_comes_unlocked_from_somebody_with_a_key() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    let elif = w.pc("dev_e");
    let hears = |from: &str, device: &str| {
        let body =
            json!({"from": {"login": from, "device": "pc"}, "text": "made up", "to_all": true});
        let id = crate::conversation::new_id("msg");
        let mut e = from_relay(Kind::Talk, id, "2026-12-29T09:15:00Z".into(), body);
        stamp_sender(&mut e, &acc(from), device);
        e.team_id = Some(TEAM.into());
        assert!(elif.talk.on_envelope(&e));
    };
    // By whatever computer the server says it is.
    for device in ["dev_d", "dev_x"] {
        hears("deniz", device);
    }
    assert!(elif.texts().is_empty());
    let line = elif.lines().remove(0);
    assert_eq!(
        (line.case, line.room.as_deref()),
        (LineCase::RefusedNotLocked, Some(TEAM))
    );
    assert_eq!(line.login.as_deref(), Some("deniz"));
    // In one's own name it is not shown either, and that says nothing about anybody.
    hears("elif", "dev_e2");
    assert!(elif.texts().is_empty());
    assert_eq!(elif.cases(), [LineCase::RefusedNotLocked]);
    assert!(
        held(&elif.sent).is_empty(),
        "nobody is told that it arrived"
    );
    // As soon as something locked comes from deniz, the line goes.
    w.pc("dev_d").write(None, "hello");
    w.pump();
    assert_eq!(w.pc("dev_e").texts(), ["hello"]);
    assert!(w.pc("dev_e").cases().is_empty());
}

/// Rows 1 and 2, until the last day: each reader for themselves, and one's own others locked.
#[test]
fn ac_19_until_the_last_day_only_whoever_has_no_key_gets_it_unlocked() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("elif", "dev_e2"),
        keyed("deniz", "dev_d"),
        without("mert", "dev_m"),
    ]);
    let room = |l: &TalkLine| (l.case, l.room.clone().unwrap(), l.login.clone().unwrap());
    let lines: Vec<_> = w.pc("dev_e").lines().iter().map(room).collect();
    let not_locked = |room: &str| (LineCase::NotLocked, room.to_owned(), "mert".to_owned());
    assert_eq!(lines, [not_locked("acc_mert"), not_locked(TEAM)]);

    w.pc("dev_e").write(None, "to all");
    w.pump();
    for device in ["dev_e", "dev_e2", "dev_d", "dev_m"] {
        assert_eq!(w.pc(device).texts(), ["to all"], "{device}");
    }
    let marks = |device: &str| w.pc(device).views()[0].locked;
    let all = ["dev_e", "dev_e2", "dev_d", "dev_m"].map(marks);
    assert_eq!(all, [Some(false), Some(true), Some(true), Some(false)]);
    let own = w.pc("dev_e").views().remove(0);
    assert_eq!((own.state, own.waits_for), (TalkState::Sent, vec![]));
    let cases = w.pc("dev_e2").cases();
    assert_eq!(cases, [LineCase::NotLocked; 2], "no line about oneself");
    let sent = plain(&mut w);
    assert_eq!((sent.len(), &sent[0].body["to"]), (1, &json!(["acc_mert"])));
}

/// To mert alone: elif's other computer still gets its locked copy, though no reader has a box. The
/// receipt for that names mert as missing, and the one for the other copy as reached.
#[test]
fn ac_19_ones_own_other_computer_gets_a_locked_copy_where_no_reader_can() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("elif", "dev_e2"),
        without("mert", "dev_m"),
    ]);
    w.pc("dev_e").write(Some("mert"), "only for you");
    let kinds: Vec<Kind> = held(&w.pc("dev_e").sent).iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [Kind::SealedTalk, Kind::Talk]);
    w.pump();
    let copy = w.pc("dev_e2").views().remove(0);
    assert_eq!(
        (copy.text.as_str(), copy.room.as_str()),
        ("only for you", "acc_mert")
    );
    assert_eq!((copy.mine, copy.locked), (true, Some(true)));
    assert_eq!(w.pc("dev_e2").texts().len(), 1, "not the unlocked one, too");
    assert_eq!(w.pc("dev_m").texts(), ["only for you"]);
    let own = w.pc("dev_e").views().remove(0);
    assert_eq!((own.state, own.waits_for), (TalkState::Sent, vec![]));
    assert_eq!(plain(&mut w).len(), 1);

    // It is over: no turn and no return of mert's sends it again.
    w.pc("dev_e").talk.update(|all| {
        all.iter_mut().for_each(|k| k.tried_ms = 0);
        true
    });
    w.pc("dev_e").talk.turn();
    w.names_all();
    w.links(w.at("dev_m"));
    w.pump();
    assert!(plain(&mut w).is_empty());
    assert_eq!(w.pc("dev_m").texts().len(), 1);

    // The receipts in the other order.
    w.turns_off("dev_m");
    w.pc("dev_e").write(Some("mert"), "again for you");
    w.pump();
    let waits = |w: &World| w.pc("dev_e").views()[1].waits_for.clone();
    assert_eq!(waits(&w), ["acc_mert"]);
    let id = w.pc("dev_e").views()[1].id.clone();
    let says = |body: Value| w.receipt_of(w.pc("dev_e"), &id, body);
    says(json!({"message_id": id, "state": "sent", "reached": ["acc_mert"]}));
    says(json!({"message_id": id, "state": "sent", "missing": ["acc_mert"]}));
    assert!(waits(&w).is_empty());
}

/// The clock of whoever locked a message that was taken: at most a day ahead of this one.
#[test]
fn ac_20_a_time_inside_a_message_ends_it_too() {
    // Nearly a day ahead has to be tomorrow.
    while now_ms() % DAY_MS < 90_000 {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let soon = weavr_types::iso8601_utc(now_ms());
    let of = |login, device| Pc::new(login, device, with_key(login, device), &soon[..10]);
    let mut w = World::new(vec![of("elif", "dev_e"), of("deniz", "dev_d")]);
    let is_over = |w: &World| w.pc("dev_e").talk.seal.as_ref().unwrap().day.is_over();
    w.pc("dev_d")
        .ahead
        .store(DAY_MS - 60_000, Ordering::Relaxed);
    assert!(!is_over(&w));
    // One that is not taken says nothing: deniz is not in the team, as far as elif was told.
    w.team = vec!["elif"];
    w.names(0);
    w.team.push("deniz");
    w.pc("dev_d").write(None, "from tomorrow");
    w.pump();
    assert!(!is_over(&w) && w.pc("dev_e").texts().is_empty());
    w.links(0);
    w.pump();
    assert!(is_over(&w));
    assert_eq!(w.pc("dev_e").texts(), ["from tomorrow"]);
}

#[test]
fn ac_19_after_the_last_day_nothing_unlocked_goes_or_is_taken() {
    let elif = Pc::new("elif", "dev_e", with_key("elif", "dev_e"), PAST);
    let mut w = World::new(vec![elif, without("mert", "dev_m")]);
    w.pc("dev_e").write(None, "is it over?");
    w.pc("dev_m").write(None, "I did not hear of it");
    w.pump();
    assert_eq!(w.pc("dev_e").texts(), ["is it over?"]);
    assert_eq!(w.pc("dev_m").texts(), ["I did not hear of it"]);
    let own = w.pc("dev_e").views().remove(0);
    let waits = vec!["acc_mert".to_owned()];
    assert_eq!((own.state, own.waits_for), (TalkState::Sent, waits));
    assert_eq!(own.locked, None);
    let cases = w.pc("dev_e").cases();
    assert_eq!(
        cases,
        [LineCase::NoKey, LineCase::NoKey, LineCase::RefusedNotLocked]
    );
}

/// The last row: a server that does not know the feature.
#[test]
fn ac_19_a_server_from_before_carries_what_needs_no_lock() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        without("mert", "dev_m"),
    ]);
    w.seals = false;
    (0..3).for_each(|at| w.links(at));
    let has = |case| w.pc("dev_e").cases().contains(&case);
    assert!(has(LineCase::ServerTooOld) && has(LineCase::NotLocked));
    w.got.clear();
    w.pc("dev_e").write(None, "to all");
    w.pump();
    assert_eq!(w.pc("dev_m").texts(), ["to all"]);
    assert!(w.pc("dev_d").texts().is_empty());
    assert_eq!(plain(&mut w)[0].body["to"], json!(["acc_mert"]));
    assert_eq!(w.pc("dev_e").views()[0].waits_for, ["acc_deniz"]);
    // The server is brought up to date.
    w.seals = true;
    (0..3).for_each(|at| w.links(at));
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["to all"]);
    assert_eq!(w.pc("dev_m").texts().len(), 1);
    assert!(w.pc("dev_e").views()[0].waits_for.is_empty());
}

/// Before the server has named who reads there, everything waits.
#[test]
fn r_5_nothing_goes_before_the_server_named_both_the_team_and_ones_own() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), without("mert", "dev_m")]);
    let elif = w.pc("dev_e");
    elif.keys
        .begins_with(&account("elif", "dev_e"), elif.own.clone());
    elif.write(None, "wait");
    let own = w.computers(None, vec![w.person("elif")]);
    let team = w.computers(Some(TEAM), vec![w.person("elif"), w.person("mert")]);
    assert!(elif.keys.on_envelope(&team));
    elif.talk.computers_changed();
    assert!(held(&elif.sent).is_empty());
    assert_eq!(elif.views()[0].state, TalkState::Sending);
    assert!(elif.keys.on_envelope(&own));
    elif.talk.computers_changed();
    assert_eq!(held(&elif.sent).len(), 1);
    w.pump();
    assert_eq!(w.pc("dev_m").texts(), ["wait"]);
}

/// Nobody is named in a team: this account left it. That is no list without people.
#[test]
fn whoever_left_the_team_hears_that_their_message_does_not_go() {
    let away = || {
        let mut w = four();
        w.turns_off("dev_d");
        w.turns_off("dev_d2");
        w.pc("dev_e").write(Some("deniz"), "one more thing");
        w.pump();
        w
    };
    let mut w = away();
    w.team.retain(|login| *login != "elif");
    w.links(0);
    let own = w.pc("dev_e").views().remove(0);
    assert_eq!(own.state, TalkState::Refused("not_available".into()));
    // And whoever stays sees that deniz left.
    let mut w = away();
    w.team.retain(|login| *login != "deniz");
    w.names_all();
    let own = w.pc("dev_e").views().remove(0);
    let left = vec!["acc_deniz".to_owned()];
    assert_eq!((own.waits_for, own.left), (vec![], left));
}

/// K-5: a computer that keeps no key reads and writes as before until the last day.
#[test]
fn k_5_a_computer_without_a_key_goes_on_until_the_last_day() {
    let mut w = World::new(vec![keyed("deniz", "dev_d"), without("can", "dev_c")]);
    assert_eq!(w.pc("dev_c").cases(), [LineCase::NotLockedHere]);
    w.pc("dev_d").write(None, "/review for can");
    w.pc("dev_c").write(None, "from can");
    w.pump();
    let of_can = w.pc("dev_c").views();
    assert_eq!(of_can.len(), 2);
    let got = of_can.iter().find(|v| !v.mine).unwrap();
    // With the mark, and it starts nothing by itself.
    assert_eq!((got.locked, got.may_run), (Some(false), Some(false)));
    assert_eq!(w.pc("dev_d").texts().len(), 2);

    // can has another computer, with a key: everybody refuses what comes unlocked from can. What
    // others write still comes.
    let mut w = World::new(vec![
        keyed("deniz", "dev_d"),
        without("mert", "dev_m"),
        without("can", "dev_c"),
        keyed("can", "dev_c2"),
    ]);
    assert_eq!(w.pc("dev_c").cases(), [LineCase::NotSentHere]);
    w.pc("dev_c").write(None, "from can");
    w.pump();
    assert!(plain(&mut w).is_empty());
    assert_eq!(
        w.pc("dev_c").views()[0].waits_for,
        ["acc_deniz", "acc_mert"]
    );
    assert!(!w.pc("dev_d").cases().contains(&LineCase::RefusedNotLocked));
    w.pc("dev_m").write(Some("can"), "for can");
    w.pump();
    assert_eq!(w.pc("dev_c").texts(), ["from can", "for can"]);

    // Also what can writes at the other computer to somebody without a key. It starts nothing.
    w.pc("dev_c2")
        .write(Some("mert"), "/review from the other one");
    w.pump();
    let own = w.pc("dev_c").views().pop().unwrap();
    assert_eq!(own.text, "/review from the other one");
    let said = (own.mine, own.locked, own.may_run);
    assert_eq!(said, (true, Some(false), Some(false)));

    // After the last day.
    let can = Pc::new("can", "dev_c", Own::NotKept, PAST);
    let mut w = World::new(vec![keyed("deniz", "dev_d"), can]);
    assert_eq!(w.pc("dev_c").cases(), [LineCase::NoKeyHere]);
    w.pc("dev_c").write(None, "from can");
    w.pc("dev_d").write(None, "for can");
    w.pump();
    assert_eq!(w.pc("dev_c").texts(), ["from can"]);
    assert_eq!(w.pc("dev_d").texts(), ["for can"]);
}

/// N-3, in the time before the last day: a computer without a key that is not confirmed is none to
/// which something goes as before. What comes from there is shown, with its mark.
#[test]
fn n_3_nothing_goes_unlocked_to_somebody_of_whom_no_computer_is_confirmed() {
    let mut w = World::new(vec![keyed("elif", "dev_e")]);
    w.team.push("mert");
    w.names(0);
    w.pcs.push(without("mert", "dev_m"));
    w.links(1);
    w.names_all();
    w.pc("dev_e").write(None, "who are you?");
    w.pc("dev_m").write(None, "I am mert");
    w.pump();
    assert!(plain(&mut w).iter().all(|e| e.body["text"] == "I am mert"));
    let views = w.pc("dev_e").views();
    let texts: Vec<_> = views.iter().map(|v| (&*v.text, v.locked)).collect();
    assert_eq!(texts, [("who are you?", None), ("I am mert", Some(false))]);
    assert_eq!(views[0].waits_for, ["acc_mert"]);
}

/// It came as before, the word on it got lost, and by the next try Weavr was updated there.
#[test]
fn ac_6_a_message_that_comes_again_locked_takes_the_place_of_the_first_copy() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), without("deniz", "dev_d")]);
    w.pc("dev_d").write(None, "hello");
    let sent = std::mem::take(&mut *held(&w.pc("dev_d").sent));
    // The server changes what it can read.
    let mut copy = sent[0].clone();
    copy.body["text"] = json!("hell");
    copy.body["from"] = json!({"login": "deniz", "device": "pc"});
    stamp_sender(&mut copy, "acc_deniz", "dev_d");
    assert!(w.pc("dev_e").talk.on_envelope(&copy));
    held(&w.pc("dev_e").sent).clear();
    assert_eq!(w.pc("dev_e").texts(), ["hell"]);
    w.pcs[1].own = with_key("deniz", "dev_d");
    w.links(1);
    w.names(0);
    w.pump();
    w.links(0);
    w.pump();
    let views = w.pc("dev_e").views();
    let all: Vec<_> = views.iter().map(|v| (v.text.as_str(), v.locked)).collect();
    assert_eq!(all, [("hello", Some(true))]);
    assert!(w.pc("dev_d").views()[0].waits_for.is_empty());
}

/// A store that does not answer, or a key that is lost, is not a system that keeps none: nothing
/// goes, nothing unlocked is taken, and the panel says why.
#[test]
fn k_1_a_key_that_is_not_there_now_opens_no_old_way() {
    for (own, case) in [
        (Own::Unreadable, LineCase::KeyUnreadable),
        (Own::Lost, LineCase::KeyLost),
        (Own::ListUnreadable, LineCase::ListUnreadable),
    ] {
        let mut w = World::new(vec![keyed("elif", "dev_e"), without("mert", "dev_m")]);
        let good = std::mem::replace(&mut w.pcs[0].own, own);
        w.links(0);
        w.got.clear();
        w.pc("dev_e").write(None, "wait");
        assert!(held(&w.pc("dev_e").sent).is_empty());
        w.pc("dev_m").write(None, "hello");
        w.pump();
        assert_eq!(w.pc("dev_e").texts(), ["wait"]);
        assert_eq!(w.pc("dev_e").views()[0].state, TalkState::Sending);
        let lines = w.pc("dev_e").lines();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].case, &lines[0].room), (case, &None));
        // The same line, not a new one at each look.
        assert_eq!(w.pc("dev_e").lines(), lines);
        // Once it is there, what waited goes.
        w.pcs[0].own = good;
        w.links(0);
        w.pump();
        assert!(w.pc("dev_m").texts().contains(&"wait".to_owned()));
        assert_ne!(w.pc("dev_e").cases(), [case]);
    }
}
