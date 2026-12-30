//! That the list of known computers decides whom a message is for, who wrote one, and whether it may
//! go without a lock: also where the server says one thing now and another on the next link.

use super::*;

fn unlocked(w: &World, device: &str) -> Vec<Envelope> {
    let all = held(&w.pc(device).sent);
    all.iter()
        .filter(|e| e.kind == Kind::Talk)
        .cloned()
        .collect()
}

/// A message that was not locked, as the server passes it on.
fn plain(account: &str, device: &str, login: &str, to_all: bool, text: &str) -> Envelope {
    let body = json!({"from": {"login": login, "device": "pc"}, "text": text, "to_all": to_all,
        "to": ["acc_elif"]});
    let id = crate::conversation::new_id("msg");
    let mut e = from_relay(Kind::Talk, id, "2026-12-29T09:15:00Z".into(), body);
    stamp_sender(&mut e, account, device);
    e.team_id = Some(TEAM.into());
    e
}

// ---- Under which name -----------------------------------------------------------------------

#[test]
fn n_11_people_have_the_login_of_the_list_whatever_the_server_calls_them() {
    let w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        without("mert", "dev_m"),
    ]);
    let elif = &w.pc("dev_e").talk;
    let mut members = json!([
        {"account_id": "acc_elif", "login": "elif", "role": "owner"},
        {"account_id": "acc_deniz", "login": "Deniz"},
        {"account_id": "acc_mert", "login": "deniz"},
        {"account_id": "acc_can", "login": "can"},
        7]);
    elif.name_members(&mut members);
    assert_eq!(
        members,
        json!([
            {"account_id": "acc_elif", "login": "elif", "role": "owner"},
            {"account_id": "acc_deniz", "login": "deniz"},
            {"account_id": "acc_mert", "login": "mert", "called_is_another": true},
            {"account_id": "acc_can", "login": "can", "known": false},
            7])
    );
    // The room says it, and says who it was.
    let mut lines = w.pc("dev_e").lines().into_iter();
    let line = lines.rfind(|l| l.case == LineCase::OtherLogin);
    let line = line.unwrap();
    assert_eq!(
        (line.account.as_deref(), line.login.as_deref()),
        (Some("acc_mert"), Some("deniz"))
    );
    assert_eq!(line.other.as_deref(), Some("mert"));

    // Somebody who took another name.
    let mut members = json!([{"account_id": "acc_mert", "login": "mert-k"},
        {"account_id": "acc_deniz", "login": "elif"}]);
    elif.name_members(&mut members);
    assert_eq!(
        members,
        json!([{"account_id": "acc_mert", "login": "mert", "called": "mert-k"},
            {"account_id": "acc_deniz", "login": "deniz", "called_is_another": true}])
    );
}

/// As long as nobody was ever named here, all is as it was.
#[test]
fn n_11_without_a_list_people_have_the_login_that_the_server_says() {
    let w = World::of(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")], false);
    let said = json!([{"account_id": "acc_deniz", "login": "deniz"}, {"account_id": "x"}]);
    let mut members = said.clone();
    w.pc("dev_e").talk.name_members(&mut members);
    assert_eq!(members, said);
}

/// A login that goes to the server has to say there whom somebody means here.
#[test]
fn n_11_a_login_of_two_people_or_of_nobody_any_more_names_nobody() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("mert", "dev_m"),
    ]);
    let says = |w: &World| {
        let is = |login: &str| w.pc("dev_e").talk.is_one_person(login);
        ["deniz", "Mert", "mert-k", "can"].map(is)
    };
    assert_eq!(says(&w), [true; 4]);
    w.calls = vec![("mert", "mert-k")];
    w.links(0);
    assert_eq!(says(&w), [true, false, true, true]);
    let its = w.pc("dev_e").talk.logins_of("mert-k");
    assert!(its.contains(&"mert".to_owned()) && its.contains(&"mert-k".to_owned()));
    assert_eq!(w.pc("dev_e").talk.logins_of("can"), ["can"]);
    w.calls = vec![("mert", "deniz")];
    w.links(0);
    assert_eq!(says(&w), [false, false, true, true]);
}

#[test]
fn n_11_a_message_is_for_the_person_whose_name_its_writer_saw() {
    let w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("mert", "dev_m"),
    ]);
    let elif = w.pc("dev_e");
    let write = |to: &str, seen| elif.talk.send_to(TEAM, Some(to), seen, "only for you");
    let refused = |code: &str| crate::ipc::refusal(code);
    assert_eq!(write("acc_mert", Some("deniz")), refused("other_person"));
    assert_eq!(write("acc_can", Some("can")), refused("person_not_known"));
    assert_eq!(write("acc_can", None), refused("person_not_known"));
    assert!(elif.views().is_empty() && held(&elif.sent).is_empty());
    assert_eq!(write("acc_mert", Some("Mert")), Response::Saved);
    assert_eq!(write("acc_mert", None), Response::Saved);
    assert_eq!(elif.views().len(), 2);
}

/// It was written before the server had named anybody, and the list has somebody else there.
#[test]
fn n_11_a_message_from_before_the_list_goes_only_to_whom_its_writer_saw() {
    for (seen, goes) in [("deniz", false), ("mert", true)] {
        let mut w = World::of(vec![], true);
        w.pcs = vec![keyed("elif", "dev_e"), keyed("mert", "dev_m")];
        w.team = vec!["elif", "mert"];
        let elif = w.pc("dev_e");
        elif.keys
            .begins_with(&account("elif", "dev_e"), elif.own.clone());
        let to = Some("acc_mert");
        // What has no name to compare is not taken yet.
        let without = elif.talk.send_to(TEAM, to, None, "x");
        assert_eq!(without, crate::ipc::refusal("person_not_known"));
        let written = elif.talk.send_to(TEAM, to, Some(seen), "marked for you");
        assert_eq!(written, Response::Saved);
        (0..2).for_each(|at| w.links(at));
        w.pump();
        let state = w.pc("dev_e").views().remove(0).state;
        let refused = TalkState::Refused("other_person".into());
        assert_eq!(state, if goes { TalkState::Sent } else { refused });
        assert_eq!(w.pc("dev_m").texts().len(), usize::from(goes));
        assert!(!format!("{:?}", w.got).contains("marked"));
    }
}

// ---- Without a lock ---------------------------------------------------------------------------

/// A server from before, and nobody ever named: as it was, in both directions.
#[test]
fn ac_19_with_an_older_server_from_the_beginning_nothing_changes() {
    let mut w = World::of(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")], false);
    w.pc("dev_e").write(None, "to all");
    w.pc("dev_e").write(Some("deniz"), "to you");
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["to all", "to you"]);
    let views = w.pc("dev_e").views();
    assert!(views.iter().all(|v| v.waits_for.is_empty()));
    let from = &w.pc("dev_d").views()[0];
    assert_eq!((&*from.login, from.locked), ("elif", Some(false)));
}

/// One thing on one link and another on the next: that nobody else is in the team, and then that
/// there is no feature.
#[test]
fn ac_19_two_links_that_say_different_things_open_no_way() {
    let steps: [&[fn(&mut World)]; 4] = [
        &[|w| w.team = vec!["elif"], |w| w.seals = false],
        &[|w| w.seals = false, |w| w.team = vec!["elif"]],
        &[|w| w.hides = vec!["dev_d"], |w| w.seals = false],
        &[
            |w| w.team = vec!["elif"],
            |w| (w.seals, w.hides) = (false, vec!["dev_d"]),
            |w| (w.seals, w.team) = (true, vec!["elif", "deniz"]),
            |w| w.seals = false,
        ],
    ];
    for (n, steps) in steps.into_iter().enumerate() {
        let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
        for step in steps {
            step(&mut w);
            w.links(0);
            w.pc("dev_e").write(None, "marked for all");
            let to = Some("acc_deniz");
            w.pc("dev_e").talk.send(TEAM, to, "marked for you");
            assert!(unlocked(&w, "dev_e").is_empty(), "{n}");
        }
        assert!(!format!("{:?}", held(&w.pc("dev_e").sent)).contains("marked"));
        // It is not lost: with a server that names everybody all of it comes.
        (w.team, w.seals, w.hides) = (vec!["elif", "deniz"], true, vec![]);
        (0..2).for_each(|at| w.links(at));
        w.pump();
        assert!(!w.pc("dev_d").texts().is_empty(), "{n}");
    }
}

/// Over a restart in between, too.
#[test]
fn ac_19_a_restart_between_the_two_links_opens_no_way_either() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.pc("dev_e").write(None, "first");
    w.pump();
    w.team = vec!["elif"];
    w.links(0);
    w.seals = false;
    w.restarts("dev_e");
    w.pc("dev_e").write(None, "marked");
    assert!(unlocked(&w, "dev_e").is_empty());
}

/// A team that no list was ever told of, with a server that names nobody.
#[test]
fn ac_19_to_a_team_that_was_never_named_nothing_goes_unlocked() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.seals = false;
    w.links(0);
    let elif = w.pc("dev_e");
    let sent = elif.talk.send("team_other", None, "marked");
    assert_eq!(sent, Response::Saved);
    assert!(unlocked(&w, "dev_e").is_empty());
    assert_eq!(elif.views()[0].state, TalkState::Sending, "it waits");
}

/// A new login of the same name under another account, on a server that names nobody any more.
#[test]
fn ac_19_another_account_of_the_same_login_opens_no_way() {
    let w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    let mut new = account("elif", "dev_e9");
    new.account_id = "acc_elif9".into();
    let pc = w.pc("dev_e");
    let file = pc.dir.path().join("account.json");
    std::fs::write(file, serde_json::to_vec(&new).unwrap()).unwrap();
    let computer = Computer {
        account: AccountId::read("acc_elif9").unwrap(),
        device: DeviceId::read("dev_e9").unwrap(),
    };
    let key = TeamKey::generate().unwrap();
    let own = Own::Ready(Arc::new(Here { computer, key }));
    pc.keys.begins_with(&new, own);
    held(&pc.sent).clear();
    pc.talk.linked(&[TALK.to_owned(), TALK_KEPT.to_owned()]);
    pc.write(None, "marked for all");
    pc.talk.send(TEAM, Some("acc_deniz"), "marked for you");
    assert!(unlocked(&w, "dev_e").is_empty());
}

/// Nor to somebody who came with the login of a known person and has no computer here.
#[test]
fn ac_19_nothing_goes_unlocked_to_a_second_person_of_one_login() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.pcs.push(without("mert", "dev_m"));
    w.team.push("mert");
    w.calls = vec![("mert", "deniz")];
    w.hides = vec!["dev_m"];
    w.links(0);
    w.pc("dev_e").talk.send(TEAM, Some("acc_mert"), "marked");
    w.pc("dev_e").write(None, "marked");
    assert!(unlocked(&w, "dev_e").is_empty());
    let made_up = plain("acc_mert", "dev_m", "deniz", true, "made up");
    w.pc("dev_e").talk.on_envelope(&made_up);
    assert!(!w.pc("dev_e").texts().contains(&"made up".to_owned()));
}

/// It was written before anybody was named, and the list that came then does not have its reader.
#[test]
fn ac_19_what_was_written_before_the_list_does_not_go_unlocked_after_it() {
    let mut w = World::of(vec![], true);
    w.pcs = vec![keyed("elif", "dev_e"), keyed("mert", "dev_m")];
    w.team = vec!["elif"];
    let elif = w.pc("dev_e");
    elif.keys
        .begins_with(&account("elif", "dev_e"), elif.own.clone());
    let to = Some("acc_mert");
    let written = elif.talk.send_to(TEAM, to, Some("mert"), "marked");
    assert_eq!(written, Response::Saved);
    w.links(0);
    w.seals = false;
    w.links(0);
    assert!(unlocked(&w, "dev_e").is_empty());
    (w.seals, w.team) = (true, vec!["elif", "mert"]);
    (0..2).for_each(|at| w.links(at));
    w.pump();
    assert_eq!(w.pc("dev_m").texts(), ["marked"]);
}

// ---- What comes in ------------------------------------------------------------------------------

#[test]
fn m_3_what_is_not_locked_has_the_name_of_the_list_and_comes_only_from_there() {
    let w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        without("mert", "dev_m"),
    ]);
    let elif = w.pc("dev_e");
    let hears = |account: &str, to_all| {
        held(&elif.sent).clear();
        let e = plain(account, "dev_m", "deniz", to_all, "made up");
        assert!(elif.talk.on_envelope(&e));
        let logins = elif.views().into_iter().map(|v| v.login);
        (logins.collect::<Vec<_>>(), held(&elif.sent).len())
    };
    for to_all in [true, false] {
        let nobody = hears("acc_nobody", to_all);
        assert_eq!(nobody, (vec!["mert".to_owned(); usize::from(!to_all)], 0));
        let (logins, words) = hears("acc_mert", to_all);
        assert!(logins.iter().all(|login| login == "mert"));
        assert_eq!(words, 1);
    }
    assert_eq!(elif.views().len(), 2);
    let refused = |l: &TalkLine| l.case == LineCase::RefusedNotLocked;
    assert!(!elif.lines().iter().any(refused), "there is no name to say");
}

/// Two links: first the team without its people, then a server that names nobody.
#[test]
fn m_3_nor_from_somebody_unknown_with_a_server_that_names_nobody_any_more() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.team = vec!["elif"];
    w.links(0);
    w.seals = false;
    w.links(0);
    for account in ["acc_nobody", "acc_deniz"] {
        let e = plain(account, "dev_x", "deniz", true, "made up");
        w.pc("dev_e").talk.on_envelope(&e);
    }
    assert!(w.pc("dev_e").texts().is_empty());
}

/// To everybody in a team writes only whoever is there. What somebody else writes is not lost: it
/// comes once the server names them.
#[test]
fn m_3_a_message_to_everybody_comes_from_somebody_in_the_team() {
    for mert in [keyed("mert", "dev_m"), without("mert", "dev_m")] {
        let has_key = matches!(mert.own, Own::Ready(_));
        let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d"), mert]);
        w.team = vec!["elif", "deniz"];
        w.names(0);
        w.team.push("mert");
        w.pc("dev_m").write(None, "to all");
        w.pc("dev_m").write(Some("elif"), "to you");
        w.pump();
        let there = w.pc("dev_e").texts();
        assert_eq!(there, ["to you"], "{has_key}");
        assert_eq!(w.pc("dev_m").views()[0].waits_for, ["acc_elif"]);
        // A locked one is asked for once, by a new link, as soon as the server names mert there.
        let people = ["elif", "deniz", "mert"].map(|login| w.person(login));
        let named = w.computers(Some(TEAM), people.to_vec());
        let elif = w.pc("dev_e");
        assert!(!elif.talk.computers_changed());
        assert!(elif.keys.on_envelope(&named));
        assert_eq!(elif.talk.computers_changed(), has_key);
        assert!(!elif.talk.computers_changed());
        w.links(0);
        w.pump();
        assert_eq!(w.pc("dev_e").texts().len(), 2, "{has_key}");
        assert!(w.pc("dev_m").views()[0].waits_for.is_empty());
    }
}

/// The clock of whoever locked a message counts only where the message was taken.
#[test]
fn ac_20_a_message_that_is_not_taken_does_not_end_it() {
    let w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    let (elif, deniz) = (w.pc("dev_e"), w.pc("dev_d"));
    let (Own::Ready(here), Own::Ready(to)) = (&deniz.own, &elif.own) else {
        panic!()
    };
    let there = There {
        computer: to.computer.clone(),
        key: to.key.public().clone(),
    };
    let id = "msg_0a";
    let letter = crate::team_keys::Talk {
        room: crate::team_keys::Room::Everyone,
        written_at: now_ms(),
        locked_at: weavr_types::ms_of_iso8601("3000-01-01T00:00:00Z").unwrap(),
        asks_read: false,
        text: "x".into(),
    };
    let about = about(Some(TEAM), id).unwrap();
    let locked = here.lock_talk(&about, &[there], &letter).unwrap();
    let body = json!({"content": locked.content, "box": locked.boxes[0].r#box});
    let mut e = from_relay(
        Kind::SealedTalk,
        id.into(),
        "2026-12-29T09:15:00Z".into(),
        body,
    );
    stamp_sender(&mut e, "acc_deniz", "dev_d");
    e.team_id = Some(TEAM.into());
    elif.talk.on_envelope(&e);
    assert!(elif.texts().is_empty());
    assert_eq!(elif.cases(), [LineCase::ClocksDiffer]);
    assert!(!elif.talk.seal.as_ref().unwrap().day.is_over());
    assert!(!elif.dir.path().join("only-locked.json").exists());
}

/// S-6, S-7: also here the word is said only of what is there, and what found no place can still
/// come later.
#[test]
fn s_6_a_locked_message_that_found_no_place_is_not_confirmed() {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("mert", "dev_m"),
    ]);
    w.turns_off("dev_e");
    w.pc("dev_d").write(Some("elif"), "from deniz");
    w.pc("dev_m").write(Some("elif"), "from mert");
    w.pump();
    // Meanwhile mert wrote more than is kept.
    let at = now_ms() + 60_000;
    w.pc("dev_e").talk.update(|all| {
        for n in 0..super::super::super::KEPT {
            let view = json!({"id": format!("msg_f{n:x}"), "team": TEAM, "room": TEAM,
                "login": "mert", "text": "more", "at_ms": at});
            let view = serde_json::from_value(view).unwrap();
            all.push(Kept::new("acc_elif".into(), view));
        }
        true
    });
    w.links(w.at("dev_e"));
    w.pump();
    let has = |w: &World, text: &str| w.pc("dev_e").texts().iter().any(|t| t == text);
    let waits = |w: &World, device: &str| w.pc(device).views()[0].waits_for.len();
    assert!(has(&w, "from deniz") && !has(&w, "from mert"));
    assert_eq!((waits(&w, "dev_d"), waits(&w, "dev_m")), (0, 1));
    // There is room again.
    w.pc("dev_e").talk.update(|all| {
        all.retain(|k| k.view.text != "more");
        true
    });
    w.links(w.at("dev_e"));
    w.pump();
    assert!(has(&w, "from mert"));
    assert_eq!(waits(&w, "dev_m"), 0);
}
