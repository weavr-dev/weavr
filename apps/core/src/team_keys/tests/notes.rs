//! What computers tell each other by themselves.

use serde_json::json;
use weavr_protocol::sealed::{ComputerKey, LONGEST_NOTE, PersonComputers};

use super::*;

/// The notes of the examples, in their order.
fn expected() -> [Note; 3] {
    let key = |name: &str| Some(String::from(there(name).key));
    let named = |device: &str, name: &str, key| ComputerKey {
        device: device.into(),
        name: name.into(),
        key,
    };
    [
        Note::Kept {
            message_id: MessageId::read("msg_b001").unwrap(),
        },
        Note::Introduction {
            n: 3,
            here: vec![Introduced {
                device: DeviceId::read("dev_d2").unwrap(),
                name: "deniz-laptop".into(),
                key: there("deniz_laptop").key,
            }],
            gone: vec![DeviceId::read("dev_d9").unwrap()],
        },
        Note::Known {
            people: vec![PersonComputers {
                account: "acc_deniz".into(),
                login: "deniz".into(),
                computers: vec![
                    named("dev_d", "deniz-desktop", key("deniz")),
                    named("dev_d3", "deniz-old", None),
                ],
            }],
        },
    ]
}

/// A box with `body` inside, from deniz for elif, as no version here would lock it.
fn boxed(about: &About, body: &[u8], purpose: Purpose) -> String {
    let (deniz, elif) = (here("deniz"), there("elif"));
    let named = prologue(purpose, about, &deniz.computer, &elif.computer);
    hex(&lock_box(&deniz.key, &elif.key, &named, body, (&Chance::System, 0)).unwrap())
}

#[test]
fn ac_2_the_examples_of_notes_come_out_byte_for_byte_and_open() {
    let vectors = vectors();
    let cases = list(&vectors["notes"]);
    assert_eq!(cases.len(), 3);
    for (case, note) in cases.iter().zip(expected()) {
        let (writer, reader) = (text(&case["writer"]), text(&case["reader"]));
        let about = envelope(case);
        let chance = fixed([0; 32], vec![key(&case["one_time_private_hex"])]);
        let locked = here(writer).lock_note_by(&about, &there(reader), &note, &chance);
        assert_eq!(
            locked.as_deref(),
            Ok(text(&case["box_hex"])),
            "{}",
            case["why"]
        );
        let opened = here(reader).open_note(&about, &there(writer), text(&case["box_hex"]));
        assert!(opened == Ok(note), "{}", case["why"]);
    }
}

#[test]
fn ac_3_ac_4_the_notes_that_have_to_be_refused_are() {
    let vectors = vectors();
    let refused = list(&vectors["refused"]).iter();
    let mut seen = 0;
    for case in refused.filter(|case| case["what"] == "note") {
        let (writer, reader) = (there(text(&case["writer"])), here(text(&case["reader"])));
        let opened = reader.open_note(&envelope(case), &writer, text(&case["box_hex"]));
        assert!(opened == Err(NotOpened), "{}", case["why"]);
        seen += 1;
    }
    assert_eq!(seen, 10);
}

#[test]
fn ac_3_a_changed_note_or_one_from_elsewhere_does_not_open() {
    let about = super::about(None, "msg_b101");
    let note = &expected()[0];
    let locked = here("deniz")
        .lock_note(&about, &there("elif"), note)
        .unwrap();
    let open = |about: &About, from: &str, locked: &str| {
        here("elif").open_note(about, &there(from), locked)
    };
    assert!(open(&about, "deniz", &locked) == Ok(note.clone()));
    for at in 0..locked.len() / 2 {
        let bad = talks::changed(&locked, at);
        assert!(open(&about, "deniz", &bad) == Err(NotOpened), "byte {at}");
    }
    for bad in [
        "",
        "00",
        &locked[..94],
        &locked[..96],
        &locked.to_uppercase(),
        &locked[1..],
    ] {
        assert!(open(&about, "deniz", bad) == Err(NotOpened), "{bad}");
    }
    assert!(open(&about, "deniz_laptop", &locked) == Err(NotOpened));
    let in_a_team = super::about(Some("team_shop"), "msg_b101");
    assert!(open(&in_a_team, "deniz", &locked) == Err(NotOpened));
    assert!(here("deniz").open_note(&about, &there("elif"), &locked) == Err(NotOpened));
}

/// T-6: what a note is about cannot be seen from outside: "I have it" is as long as "I read these".
#[test]
fn a_note_that_something_was_read_is_as_long_as_one_that_it_arrived() {
    let about = super::about(None, "msg_b101");
    let id = |n: usize| MessageId::read(&format!("msg_{n:032x}")).unwrap();
    let read = |many: usize| Note::Read {
        message_ids: (0..many).map(id).collect(),
    };
    let lock = |note: &Note| here("deniz").lock_note(&about, &there("elif"), note);
    let kept = Note::Kept { message_id: id(1) };
    let long = lock(&kept).unwrap();
    for note in [read(1), read(10)] {
        let locked = lock(&note).unwrap();
        assert_eq!(locked.len(), long.len());
        assert!(here("elif").open_note(&about, &there("deniz"), &locked) == Ok(note));
    }
    let twice = Note::Read {
        message_ids: vec![id(1), id(1)],
    };
    for bad in [read(0), read(101), twice] {
        assert_eq!(lock(&bad), Err(NotLocked::Note));
    }
}

/// WR-CODE-18: a newer version may tell more. That is no box somebody made up.
#[test]
fn a_note_of_a_kind_from_later_opens_as_that_and_is_never_locked() {
    let about = super::about(None, "msg_b101");
    let later = json!({"type": "renewed", "key": 7}).to_string();
    let more = json!({"type": "kept", "message_id": "msg_b001", "at": 7}).to_string();
    let open = |body: &str| {
        let locked = boxed(&about, body.as_bytes(), Purpose::Note);
        here("elif").open_note(&about, &there("deniz"), &locked)
    };
    assert!(open(&later) == Ok(Note::Later));
    assert!(open(&more) == Ok(expected()[0].clone()));
    let locked = here("elif").lock_note(&about, &there("deniz"), &Note::Later);
    assert_eq!(locked, Err(NotLocked::Note));
}

/// What would be refused there is not locked here either.
#[test]
fn a_note_is_locked_only_as_it_can_be_opened() {
    let about = super::about(None, "msg_b101");
    let lock = |to: &str, note: &Note| here("elif").lock_note(&about, &there(to), note);
    let gone = |n: usize| Note::Introduction {
        n: 1,
        here: Vec::new(),
        gone: (0..n)
            .map(|i| DeviceId::read(&format!("dev_{i:059}")).unwrap())
            .collect(),
    };
    // `{"type":"introduction","n":1,"here":[],"gone":[]}`, and 66 bytes for each with its comma.
    let fits = (LONGEST_NOTE - 50 + 1) / 66;
    let locked = lock("deniz", &gone(fits)).unwrap();
    assert!(here("deniz").open_note(&about, &there("elif"), &locked) == Ok(gone(fits)));
    assert_eq!(lock("deniz", &gone(fits + 1)), Err(NotLocked::TooLong));
    let twice = DeviceId::read("dev_d9").unwrap();
    let twice = Note::Introduction {
        n: 1,
        here: Vec::new(),
        gone: vec![twice.clone(), twice],
    };
    assert_eq!(lock("deniz", &twice), Err(NotLocked::Note));
    assert_eq!(lock("elif", &expected()[0]), Err(NotLocked::Readers));
}
