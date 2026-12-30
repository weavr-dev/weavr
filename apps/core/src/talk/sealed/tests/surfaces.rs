//! What the service tells its surfaces: what a message may start, and the lines of a room (4.4).

use super::*;

const HOUR: i64 = 3600 * SECOND;

fn may(pc: &Pc) -> Vec<Option<bool>> {
    pc.views().iter().map(|v| v.may_run).collect()
}

/// The press on the message with this text.
fn press(pc: &Pc, text: &str) {
    let view = pc.views().into_iter().find(|v| v.text == text).unwrap();
    pc.talk.given(&view.id, view.account.as_deref());
}

/// AC-17: from somebody known and from another computer of one's own.
#[test]
fn ac_17_a_command_runs_by_itself_only_from_a_computer_whose_card_was_pressed() {
    for from in ["dev_d", "dev_e2"] {
        let mut w = four();
        for _ in 0..2 {
            w.pc(from).write(None, "/review");
        }
        w.pump();
        assert_eq!(may(w.pc("dev_e")), [Some(false); 2], "{from}");
        press(w.pc("dev_e"), "/review");
        assert_eq!(may(w.pc("dev_e")), [Some(true); 2], "{from}");
        // Not from another computer of the same person, nor from one's own.
        let other = if from == "dev_d" { "dev_d2" } else { "dev_d" };
        w.pc(other).write(None, "/review too");
        w.pump();
        let of_other = |w: &World| {
            let views = w.pc("dev_e").views().into_iter();
            { views }.find(|v| v.text == "/review too").unwrap().may_run
        };
        assert_eq!(of_other(&w), Some(false));
        // It holds over a restart.
        w.restarts("dev_e");
        assert_eq!(of_other(&w), Some(false));
        let allowed = may(w.pc("dev_e")).into_iter().filter(|m| *m == Some(true));
        assert_eq!(allowed.count(), 2);
    }
}

/// `conversation-12` L-3 (AC-8): what was written more than an hour before it came shows its card. That
/// it was in time when it came stays, however late somebody asks.
#[test]
fn l_3_a_command_that_comes_late_does_not_run_by_itself() {
    for from in ["dev_d", "dev_e2"] {
        for (late, runs) in [(HOUR - 5 * SECOND, true), (HOUR + 5 * SECOND, false)] {
            let mut w = four();
            w.pc(from).write(None, "/first");
            w.pump();
            press(w.pc("dev_e"), "/first");
            w.pc("dev_e").ahead.store(late, Ordering::Relaxed);
            w.pc(from).write(None, "/review");
            w.pump();
            let of = |w: &World, text: &str| {
                let views = w.pc("dev_e").views();
                views.iter().find(|v| v.text == text).unwrap().may_run
            };
            assert_eq!(of(&w, "/review"), Some(runs), "{from} {late}");
            w.restarts("dev_e");
            w.pc("dev_e").ahead.store(5 * HOUR, Ordering::Relaxed);
            assert_eq!(of(&w, "/review"), Some(runs), "{from} {late}, later");
            assert_eq!(of(&w, "/first"), Some(true));
        }
    }
}

/// What is written here stays as it is; what is not locked never runs, also after a press on it.
#[test]
fn ac_17_what_is_not_locked_never_runs_by_itself() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), without("mert", "dev_m")]);
    w.pc("dev_m").write(None, "/review");
    w.pc("dev_e").write(None, "/review here");
    w.pump();
    let views = w.pc("dev_e").views();
    let of = |mine: bool| views.iter().find(|v| v.mine == mine).unwrap();
    assert_eq!((of(true).may_run, of(false).may_run), (None, Some(false)));
    assert_eq!(of(false).account, None, "who it is only the server says");
    let id = &of(false).id;
    for account in [None, Some("acc_mert")] {
        w.pc("dev_e").talk.given(id, account);
    }
    assert!(may(w.pc("dev_e")).contains(&Some(false)));
}

/// The press is for a computer with its key: once that one is not known any more, or where another
/// person's message with the same id was meant, nothing runs.
#[test]
fn m_8_a_press_is_for_the_computer_that_wrote_it() {
    let mut w = four();
    w.pc("dev_d").write(None, "/review");
    w.pump();
    let id = w.pc("dev_e").views()[0].id.clone();
    for account in [None, Some("acc_mert"), Some("acc_elif")] {
        w.pc("dev_e").talk.given(&id, account);
    }
    w.pc("dev_e").talk.given("msg_other", Some("acc_deniz"));
    assert_eq!(may(w.pc("dev_e")), [Some(false)]);
    press(w.pc("dev_e"), "/review");
    assert_eq!(may(w.pc("dev_e")), [Some(true)]);
    // Its person took it out of their account.
    change_list(w.pc("dev_e"), |computer| {
        if computer["device"] == "dev_d" {
            computer["way"] = json!("gone");
        }
    });
    w.restarts("dev_e");
    assert_eq!(may(w.pc("dev_e")), [Some(false)]);
}

/// AC-18.
#[test]
fn ac_18_an_app_from_before_gets_no_message_that_could_start_something() {
    let mut w = four();
    let theirs = [
        "hello",
        "please /review",
        "1/2 is done",
        "look:\n/deploy now",
    ];
    for text in theirs {
        w.pc("dev_d").write(None, text);
    }
    w.pc("dev_e").write(None, "/mine");
    w.pump();
    let texts = |sealed| {
        let list = w.pc("dev_e").list(sealed).messages.unwrap();
        let mut all: Vec<_> = list.into_iter().map(|v| v.text).collect();
        all.sort();
        all
    };
    assert_eq!(texts(true).len(), 5);
    assert_eq!(texts(false), ["/mine", "1/2 is done", "hello"]);
    press(w.pc("dev_e"), "please /review");
    assert_eq!(texts(false).len(), 5, "now they may run");
}

/// 4.4: the number of the list rises with every line, permission and mark that changes, and not
/// otherwise.
#[test]
fn a_surface_hears_of_every_change_and_of_nothing_else() {
    let mut w = four();
    w.pc("dev_d").write(None, "/review");
    w.pump();
    let number = |w: &World| w.pc("dev_e").list(true).revision;
    let first = number(&w);
    assert_eq!(number(&w), first);
    let quiet = w.pc("dev_e").talk.list_for(Some(first), true);
    let Response::Talk(quiet) = quiet else {
        panic!("{quiet:?}")
    };
    assert!(quiet.messages.is_none() && quiet.lines.is_none());
    press(w.pc("dev_e"), "/review");
    let pressed = number(&w);
    assert!(pressed > first);
    w.lies = vec![("dev_d2", w.pc("dev_e").public())];
    w.names(0);
    let lied = number(&w);
    assert!(lied > pressed);
    let line = w.pc("dev_e").lines().remove(0);
    let named = (line.room.as_deref(), line.device.as_deref());
    assert_eq!(line.case, LineCase::OtherKey);
    assert_eq!(named, (Some("acc_deniz"), Some("dev_d2")));
    assert_eq!(line.computer.as_deref(), Some("dev_d2"));
    w.names(0);
    assert_eq!(number(&w), lied, "named again, nothing new");
    // Lines are always there, also none.
    let lines = w.pc("dev_d").list(true).lines.unwrap();
    let own = |l: &TalkLine| l.case == LineCase::OwnFirstSeen;
    assert!(lines.iter().all(own), "{lines:?}");
}

/// AC-3, M-4: the line comes once in an hour, and goes after a day.
#[test]
fn m_4_the_room_says_once_in_an_hour_that_something_did_not_open() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.meddles = Box::new(|e| {
        if e.kind == Kind::SealedTalk {
            let mut sealed = e.body["box"].as_str().unwrap().to_owned();
            let last = sealed.pop();
            sealed.push(if last == Some('0') { '1' } else { '0' });
            e.body["box"] = json!(sealed);
        }
    });
    let at = |w: &World| {
        let lines = w.pc("dev_e").lines();
        lines.iter().map(|l| l.at_ms).collect::<Vec<_>>()
    };
    let clock = |w: &World, ahead: i64| w.pc("dev_e").ahead.store(ahead, Ordering::Relaxed);
    let comes = |w: &mut World, ahead: i64| {
        clock(w, ahead);
        w.pc("dev_d").write(None, "hello");
        w.pump();
    };
    comes(&mut w, 0);
    let first = at(&w);
    assert_eq!(first.len(), 1);
    assert_eq!(w.pc("dev_e").cases(), [LineCase::NotOpened]);
    comes(&mut w, HOUR - 60 * SECOND);
    assert_eq!(at(&w), first);
    comes(&mut w, HOUR + SECOND);
    let second = at(&w);
    assert!(second.len() == 1 && second[0] > first[0]);
    clock(&w, HOUR + DAY_MS - 60 * SECOND);
    assert_eq!(at(&w), second);
    clock(&w, HOUR + DAY_MS + 60 * SECOND);
    assert!(at(&w).is_empty());
    assert!(w.pc("dev_e").texts().is_empty());
}

/// N-2, N-9, N-11: what the server says of people, with the login that the list has for them.
#[test]
fn the_room_says_who_is_new_who_is_called_otherwise_and_what_is_not_named() {
    let mut w = four();
    let of = |w: &World, case| {
        let mut lines = w.pc("dev_e").lines().into_iter();
        lines.find(|l| l.case == case).unwrap()
    };
    w.pcs.push(keyed("mert", "dev_m"));
    w.team.push("mert");
    w.links(0);
    let new = of(&w, LineCase::NewPerson);
    assert_eq!(
        (new.login.as_deref(), new.room.as_deref()),
        (Some("mert"), Some(TEAM))
    );
    w.hides = vec!["dev_d2"];
    w.names(0);
    let hidden = of(&w, LineCase::ComputerNotNamed);
    let named = (hidden.account.as_deref(), hidden.computer.as_deref());
    assert_eq!(named, (Some("acc_deniz"), Some("dev_d2")));
    let mut deniz = w.person("deniz");
    deniz["login"] = json!("deniz-k");
    let team = w.computers(Some(TEAM), vec![w.person("elif"), deniz, w.person("mert")]);
    assert!(w.pc("dev_e").keys.on_envelope(&team));
    w.pc("dev_e").talk.computers_changed();
    let other = of(&w, LineCase::OtherLogin);
    let named = (other.login.as_deref(), other.other.as_deref());
    assert_eq!(named, (Some("deniz-k"), Some("deniz")));
    // They stand for two weeks: somebody who was away still sees them.
    let clock = |ahead| w.pc("dev_e").ahead.store(ahead, Ordering::Relaxed);
    clock(14 * DAY_MS - HOUR);
    assert_eq!(w.pc("dev_e").cases().len(), 3);
    clock(14 * DAY_MS + HOUR);
    assert!(w.pc("dev_e").cases().is_empty());
}
