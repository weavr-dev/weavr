//! What waits at the server (`conversation-12` 3), as the computers on both sides see it. The server of
//! these tests holds what it may, and gives it out until it hears that somebody is done with it.

use weavr_client::TalkSign;

use super::*;

const HOUR: i64 = 3600 * SECOND;

/// elif's two computers and deniz's one, and a server that holds. deniz is away.
fn held_world() -> World {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("elif", "dev_e2"),
        keyed("deniz", "dev_d"),
    ]);
    w.holds = true;
    for at in 0..3 {
        w.links(at);
    }
    w.pump();
    w.turns_off("dev_d");
    w
}

fn sign(w: &World) -> Option<TalkSign> {
    w.pc("dev_e").views()[0].sign
}

/// AC-1: never on together, in both directions.
#[test]
fn ac_1_two_people_who_are_never_there_together_reach_each_other() {
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Server));
    assert_eq!(w.held.borrow().len(), 1);
    w.turns_off("dev_e");
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["hello"]);
    // The message is gone there, and the word that it arrived waits in its place.
    let kinds = |w: &World| {
        w.held
            .borrow()
            .iter()
            .map(|(_, e, _)| e.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(&w), [Kind::SealedNote]);
    w.turns_off("dev_d");
    w.got.clear();
    w.links(w.at("dev_e"));
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    assert!(w.pc("dev_e").views()[0].waits_for.is_empty());
}

/// H-3: also one's own other computer that was off.
#[test]
fn h_3_ones_own_other_computer_gets_what_was_written_while_it_was_off() {
    let mut w = held_world();
    w.turns_off("dev_e2");
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    w.turns_off("dev_e");
    w.links(w.at("dev_e2"));
    w.pump();
    assert_eq!(w.pc("dev_e2").texts(), ["hello"]);
    assert!(w.held.borrow().iter().all(|(to, ..)| to == "dev_d"));
}

/// AC-4: what is not taken yet is not named, and comes again on the next link; what can never be read
/// is named.
#[test]
fn ac_4_only_what_came_to_its_end_is_named() {
    // The clocks differ too much.
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    let ahead = &w.pc("dev_d").ahead;
    ahead.store(6 * DAY_MS, Ordering::Relaxed);
    w.links(w.at("dev_d"));
    w.pump();
    assert!(w.pc("dev_d").texts().is_empty());
    assert_eq!(w.held.borrow().len(), 1);
    w.pc("dev_d").ahead.store(0, Ordering::Relaxed);
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["hello"]);
    assert!(w.held.borrow().is_empty());
    // It cannot be opened.
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    w.held.borrow_mut()[0].1.body["content"] = json!("ab".repeat(60));
    w.turns_off("dev_e");
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").cases(), [LineCase::NotOpened]);
    assert!(w.held.borrow().is_empty());
}

/// AC-4: a computer that waits for a confirmation is not known, so what it wrote stays there.
#[test]
fn ac_4_what_an_unconfirmed_computer_wrote_stays_at_the_server() {
    let mut w = held_world();
    w.pcs.push(keyed("elif", "dev_e3"));
    let at = w.at("dev_e3");
    w.links(w.at("dev_d"));
    w.pump();
    w.links(at);
    w.names_all();
    w.pump();
    w.turns_off("dev_d");
    w.pc("dev_e3").write(None, "from a new one");
    w.pump();
    w.turns_off("dev_e3");
    w.links(w.at("dev_d"));
    w.pump();
    assert!(w.pc("dev_d").texts().is_empty());
    assert!(w.held.borrow().iter().any(|(to, ..)| to == "dev_d"));
}

/// More than one answer has room for, with one among them that stays.
#[test]
fn many_come_in_parts_and_one_that_stays_stops_none() {
    let mut w = held_world();
    for n in 0..45 {
        w.pc("dev_e").write(None, &format!("n{n}"));
    }
    w.pump();
    assert_eq!(w.held.borrow().len(), 45);
    // It is said to be from a computer that nobody knows.
    w.held.borrow_mut()[3].1.sender_device_id = Some("dev_nobody".into());
    w.turns_off("dev_e");
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").texts().len(), 44);
    let kept: Vec<Kind> = w.held.borrow().iter().map(|(_, e, _)| e.kind).collect();
    let talks = kept.iter().filter(|k| **k == Kind::SealedTalk).count();
    assert_eq!(talks, 1);
}

/// H-1: not without a server that does it, and not what goes unlocked.
#[test]
fn h_1_nothing_is_to_be_held_where_the_server_does_not_do_it() {
    for holds in [false, true] {
        let mut w = held_world();
        w.holds = holds;
        w.links(w.at("dev_e"));
        w.pump();
        w.got.clear();
        w.pc("dev_e").write(None, "hello");
        w.pump();
        let sent = w.takes(Kind::SealedTalk);
        assert_eq!(sent[0].body.get("hold").is_some(), holds);
        let then = if holds {
            TalkSign::Server
        } else {
            TalkSign::Here
        };
        assert_eq!(sign(&w), Some(then));
        assert!(w.takes(Kind::HeldNext).is_empty());
    }
}

/// H-4: for three days from the first time on, and then only as before.
#[test]
fn h_4_after_three_days_it_is_not_to_be_held_again() {
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    for (ahead, hold) in [(3 * DAY_MS - HOUR, true), (3 * DAY_MS + HOUR, false)] {
        w.pc("dev_e").ahead.store(ahead, Ordering::Relaxed);
        w.got.clear();
        w.links(w.at("dev_e"));
        w.pump();
        let sent = w.takes(Kind::SealedTalk);
        assert_eq!(sent[0].body.get("hold").is_some(), hold, "{ahead}");
    }
    assert_eq!(sign(&w), Some(TalkSign::Late));
}

/// While it waits there it is not sent again as soon as its reader is back: they get it from there.
#[test]
fn what_waits_there_does_not_go_twice() {
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    w.got.clear();
    w.links(w.at("dev_d"));
    w.pump();
    assert!(w.takes(Kind::SealedTalk).is_empty());
    assert_eq!(w.pc("dev_d").texts(), ["hello"]);
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

/// AC-12: at the server means for everybody who does not have it.
#[test]
fn ac_12_what_the_server_has_for_one_of_two_is_still_here() {
    let mut w = held_world();
    w.pcs.push(keyed("ada", "dev_a"));
    w.team.push("ada");
    w.links(3);
    w.names_all();
    w.pump();
    w.turns_off("dev_a");
    w.pc("dev_e").write(None, "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Server));
    // For ada there is no room any more.
    let id = w.pc("dev_e").views()[0].id.clone();
    let body =
        json!({"message_id": id, "state": "sent", "missing": ["acc_ada"], "held": ["acc_deniz"]});
    w.receipt_of(w.pc("dev_e"), &id, body);
    assert_eq!(sign(&w), Some(TalkSign::Here));
}

/// AC-11: a server that lost what it held, or has no room any more, says who is missing.
#[test]
fn ac_11_what_the_server_lost_goes_as_before() {
    let mut w = held_world();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    w.held.borrow_mut().clear();
    w.holds = false;
    w.links(w.at("dev_e"));
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Here));
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["hello"]);
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

/// Before the server has named who is who, nothing is asked for.
#[test]
fn r_4_what_waits_is_asked_for_once_and_not_before_the_lists() {
    let mut w = held_world();
    w.got.clear();
    let deniz = w.pc("dev_d");
    deniz
        .keys
        .begins_with(&account("deniz", "dev_d"), deniz.own.clone());
    let features = [TALK, TALK_KEPT, SEALED, SEALED_HELD].map(str::to_owned);
    deniz.talk.linked(&features);
    let asked = || {
        let sent = held(&w.pc("dev_d").sent);
        sent.iter().filter(|e| e.kind == Kind::HeldNext).count()
    };
    assert_eq!(asked(), 0);
    w.pc("dev_d").talk.turn();
    assert_eq!(asked(), 0, "also not at a turn");
    w.names(w.at("dev_d"));
    assert_eq!(asked(), 1);
    w.names(w.at("dev_d"));
    w.pc("dev_d").talk.turn();
    assert_eq!(asked(), 1);
}
