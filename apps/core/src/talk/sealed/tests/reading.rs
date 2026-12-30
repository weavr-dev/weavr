//! "Read" (`conversation-12` 4.3 and 4.4): who tells it, who hears it, and what the switch stops.

use weavr_client::TalkSign;

use super::*;
use crate::team_keys::Note;

/// elif at one computer, deniz at two, and ada.
fn people() -> World {
    World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("deniz", "dev_d2"),
        keyed("ada", "dev_a"),
    ])
}

fn sign(w: &World) -> Option<TalkSign> {
    let views = w.pc("dev_e").views();
    views.iter().find(|v| v.mine).unwrap().sign
}

/// Its person opens the room, and what was gathered goes.
fn reads(w: &mut World, device: &str, room: &str) {
    w.pc(device).talk.read(room);
    w.pc(device).talk.tell_read();
    w.pump();
}

fn turns(w: &World, device: &str, on: bool) {
    let set = w.pc(device).talk.set_read_notes(on);
    assert_eq!(set, Response::ReadNotes { on });
    assert_eq!(w.pc(device).talk.read_notes(), set);
}

fn notes(w: &mut World) -> usize {
    w.takes(Kind::SealedNote).len()
}

/// AC-12, D-1, D-4: everybody at one computer of theirs, and nobody before their room was open.
#[test]
fn ac_12_it_is_read_once_everybody_read_it_at_one_of_their_computers() {
    let mut w = people();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    notes(&mut w);
    for device in ["dev_d", "dev_d2", "dev_a"] {
        w.pc(device).talk.tell_read();
        w.pc(device).talk.turn();
    }
    w.pump();
    assert_eq!((notes(&mut w), sign(&w)), (0, Some(TalkSign::Arrived)));
    reads(&mut w, "dev_d2", TEAM);
    assert_eq!(notes(&mut w), 1);
    assert_eq!(sign(&w), Some(TalkSign::Arrived), "ada did not");
    reads(&mut w, "dev_a", TEAM);
    assert_eq!(sign(&w), Some(TalkSign::Read));
    // Once.
    notes(&mut w);
    reads(&mut w, "dev_a", TEAM);
    w.pc("dev_a").talk.turn();
    w.pump();
    assert_eq!(notes(&mut w), 0);
    w.restarts("dev_e");
    assert_eq!(sign(&w), Some(TalkSign::Read));
}

/// D-2: on a phone these messages were on the screen, and no others.
#[test]
fn ac_14_what_was_read_on_a_phone_is_told_by_its_computer() {
    let mut w = people();
    for text in ["one", "two"] {
        w.pc("dev_e").write(Some("deniz"), text);
    }
    w.pump();
    let id = w.pc("dev_d").views()[0].id.clone();
    let these = [(id.clone(), "elif".to_owned())];
    let d = w.pc("dev_d");
    d.talk.read_these(&acc("deniz"), &acc("elif"), &these);
    d.talk.tell_read();
    w.pump();
    let signs = w.pc("dev_e").views().into_iter().map(|v| (v.id, v.sign));
    for (its, sign) in signs {
        let read = its == id;
        let then = if read {
            TalkSign::Read
        } else {
            TalkSign::Arrived
        };
        assert_eq!(sign, Some(then));
    }
}

/// AC-15, T-3: a reader with the switch off tells nothing, also not later what was read meanwhile.
#[test]
fn ac_15_with_the_switch_off_a_reader_tells_nothing() {
    let mut w = people();
    turns(&w, "dev_d", false);
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    notes(&mut w);
    reads(&mut w, "dev_d", &acc("elif"));
    turns(&w, "dev_d", true);
    reads(&mut w, "dev_d", &acc("elif"));
    w.pc("dev_d").talk.turn();
    w.pump();
    assert_eq!((notes(&mut w), sign(&w)), (0, Some(TalkSign::Arrived)));
    // T-5: off before it went.
    w.pc("dev_e").write(Some("deniz"), "again");
    w.pump();
    notes(&mut w);
    w.pc("dev_d").talk.read(&acc("elif"));
    turns(&w, "dev_d", false);
    turns(&w, "dev_d", true);
    w.pc("dev_d").talk.tell_read();
    w.pump();
    assert_eq!(notes(&mut w), 0);
}

/// AC-15, T-4: a writer with the switch off does not ask, so nobody tells; and a note that comes all the
/// same changes nothing.
#[test]
fn ac_15_with_the_switch_off_a_writer_asks_nobody_and_hears_nothing() {
    let mut w = people();
    turns(&w, "dev_e", false);
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    notes(&mut w);
    reads(&mut w, "dev_d", &acc("elif"));
    assert_eq!(notes(&mut w), 0);
    let said = |w: &World, from: &str| {
        let id = MessageId::read(&w.pc("dev_e").views()[0].id).unwrap();
        let note = Note::Read {
            message_ids: vec![id],
        };
        let there = |pc: &Pc| match &pc.own {
            Own::Ready(here) => There {
                computer: here.computer.clone(),
                key: here.key.public().clone(),
            },
            _ => panic!(),
        };
        let Own::Ready(own) = &w.pc(from).own else {
            panic!()
        };
        let about = about(None, "msg_note").unwrap();
        let locked = own.lock_note(&about, &there(w.pc("dev_e")), &note).unwrap();
        let body = json!({"device": "dev_e", "box": locked});
        let mut e = from_relay(Kind::SealedNote, "msg_note".into(), "x".into(), body);
        let from = w.pc(from);
        stamp_sender(&mut e, &acc(from.login), from.device);
        w.pc("dev_e").talk.on_envelope(&e);
    };
    // Neither while it is off, nor of a message that did not ask.
    for on in [false, true] {
        turns(&w, "dev_e", on);
        said(&w, "dev_d");
        assert_eq!(sign(&w), Some(TalkSign::Arrived), "{on}");
    }
    // One that asked, and the switch went off since.
    let mut w = people();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    turns(&w, "dev_e", false);
    said(&w, "dev_d");
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    turns(&w, "dev_e", true);
    said(&w, "dev_a");
    assert_eq!(sign(&w), Some(TalkSign::Arrived), "it was not for ada");
    let knows = |w: &World| held(&w.pc("dev_e").talk.store).messages[0].readers.clone();
    assert!(!knows(&w).contains_key(&acc("ada")));
    said(&w, "dev_d");
    assert_eq!(sign(&w), Some(TalkSign::Read));
    turns(&w, "dev_e", false);
    assert_eq!(sign(&w), Some(TalkSign::Read), "what was told stays");
}

/// Whoever left does not count any more, also when they had it.
#[test]
fn ac_13_who_left_before_they_read_it_does_not_count() {
    let mut w = people();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    reads(&mut w, "dev_a", TEAM);
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    w.team.retain(|login| *login != "deniz");
    w.names_all();
    assert_eq!(sign(&w), Some(TalkSign::Read));
    // Nobody is left who read it.
    let mut w = people();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    w.team.retain(|login| *login == "elif");
    w.names_all();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

/// T-6: gathered for each computer that wrote, never more than fits into notes of one length.
#[test]
fn many_are_told_in_few_notes_of_one_length() {
    let mut w = people();
    for n in 0..25 {
        w.pc("dev_e").write(Some("deniz"), &format!("n{n}"));
    }
    w.pc("dev_a").write(Some("deniz"), "from ada");
    w.pump();
    let kept = w.takes(Kind::SealedNote);
    let long = |e: &Envelope| e.body["box"].as_str().unwrap().len();
    w.pc("dev_d").talk.read(&acc("elif"));
    w.pc("dev_d").talk.read(&acc("ada"));
    assert!(w.pc("dev_d").talk.gathers_read());
    assert!(!w.pc("dev_d").talk.gathers_read(), "one waits already");
    w.pc("dev_d").talk.tell_read();
    assert!(!w.pc("dev_d").talk.gathers_read(), "nothing is left");
    w.pump();
    let told = w.takes(Kind::SealedNote);
    let to = |device: &str| told.iter().filter(|e| e.body["device"] == device).count();
    assert_eq!((to("dev_e"), to("dev_a"), told.len()), (2, 1, 3));
    assert!(told.iter().all(|e| long(e) == long(&kept[0])));
    let views = w.pc("dev_e").views();
    assert!(views.iter().all(|v| v.sign == Some(TalkSign::Read)));
}

/// Read without a link, it is told on the next one; also after a restart. And H-6: it waits at the
/// server for a writer who is away.
#[test]
fn what_was_read_without_a_link_is_told_on_the_next_one() {
    let mut w = people();
    w.holds = true;
    for at in 0..4 {
        w.links(at);
    }
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    w.turns_off("dev_d");
    *held(&w.pc("dev_d").talk.carried) = None;
    w.pc("dev_d").talk.read(&acc("elif"));
    w.pc("dev_d").talk.tell_read();
    assert!(held(&w.pc("dev_d").sent).is_empty());
    w.turns_off("dev_e");
    w.restarts("dev_d");
    w.pc("dev_d").talk.turn();
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    w.links(w.at("dev_e"));
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Read));
}

/// The link broke while it was told: what did not leave is told the next time.
#[test]
fn what_did_not_leave_is_told_the_next_time() {
    let mut w = people();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    let at = w.at("dev_d");
    let as_before = std::mem::replace(&mut w.pcs[at].talk.carry, Box::new(|_, _| false));
    reads(&mut w, "dev_d", &acc("elif"));
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    w.pcs[at].talk.carry = as_before;
    assert!(w.pc("dev_d").talk.gathers_read());
    w.pc("dev_d").talk.tell_read();
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Read));
}

/// The word that it arrived got lost: whoever read it has it.
#[test]
fn whoever_read_it_has_it() {
    let mut w = people();
    w.meddles = Box::new(|e| {
        if e.kind == Kind::SealedNote {
            e.body["box"] = json!("00".repeat(60));
        }
    });
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Here));
    w.meddles = Box::new(|_| {});
    reads(&mut w, "dev_d", &acc("elif"));
    assert_eq!(sign(&w), Some(TalkSign::Read));
    assert!(w.pc("dev_e").views()[0].waits_for.is_empty());
}

/// The switch is the computer's and outlives a restart; a file that cannot be read counts as off.
#[test]
fn the_switch_is_on_at_first_and_written_down() {
    let mut w = people();
    let on = |w: &World| w.pc("dev_d").talk.read_notes() == Response::ReadNotes { on: true };
    let file = w.pc("dev_d").dir.path().join("read-notes.json");
    assert!(on(&w) && !file.exists());
    w.pc("dev_e").write(None, "hello");
    w.pump();
    turns(&w, "dev_d", false);
    w.restarts("dev_d");
    assert!(!on(&w));
    turns(&w, "dev_d", true);
    w.restarts("dev_d");
    assert!(on(&w));
    std::fs::write(&file, "{").unwrap();
    w.restarts("dev_d");
    assert!(!on(&w));
    // What cannot be written down does not hold.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let set = w.pc("dev_d").talk.set_read_notes(true);
    assert_eq!(set, crate::ipc::refusal("read_notes_not_saved"));
    assert!(!on(&w));
}
