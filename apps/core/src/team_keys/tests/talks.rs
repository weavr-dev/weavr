//! Messages: the box and the content (AC-2, AC-3, AC-4).

use weavr_protocol::LONGEST_TALK;
use weavr_protocol::sealed::{MOST_BOXES, SealedTalkRead, TALK_BOX};
use weavr_types::ms_of_iso8601;

use super::super::lock::seal_content;
use super::*;

pub(super) fn to_everyone(text: &str) -> Talk {
    Talk {
        room: Room::Everyone,
        written_at: ms_of_iso8601("2026-12-29T09:15:00Z").unwrap(),
        locked_at: ms_of_iso8601("2026-12-29T09:16:30Z").unwrap(),
        asks_read: false,
        text: text.into(),
    }
}

fn to(account: &str, text: &str) -> Talk {
    Talk {
        room: Room::With(AccountId::read(account).unwrap()),
        ..to_everyone(text)
    }
}

/// The message as the computer at `at` in the list of readers gets it.
fn read_by(locked: &LockedTalk, at: usize) -> SealedTalkRead {
    SealedTalkRead {
        held_left: None,
        content: locked.content.clone(),
        r#box: locked.boxes[at].r#box.clone(),
    }
}

/// A message of elif for deniz, in every test the same envelope.
fn sent(talk: &Talk) -> (About, SealedTalkRead) {
    let about = about(Some("team_shop"), "msg_b001");
    let locked = here("elif").lock_talk(&about, &[there("deniz")], talk);
    let read = read_by(&locked.unwrap(), 0);
    (about, read)
}

/// `text` with one bit of the byte at `at` changed.
pub(super) fn changed(text: &str, at: usize) -> String {
    let mut bytes = unhex(text).unwrap();
    bytes[at] ^= 1 << (at % 8);
    hex(&bytes)
}

#[test]
fn ac_2_our_own_examples_come_out_byte_for_byte_and_open() {
    let vectors = vectors();
    let expected = [
        to_everyone("The till test fails.\nWho has seen it? ş"),
        to("acc_deniz", "only for you"),
    ];
    let cases = list(&vectors["talks"]);
    assert_eq!(cases.len(), expected.len());
    for (case, talk) in cases.iter().zip(expected) {
        let (writer, about) = (text(&case["writer"]), envelope(case));
        let boxes = list(&case["boxes"]);
        let readers: Vec<_> = boxes.iter().map(|b| there(text(&b["reader"]))).collect();
        let one_time = boxes.iter().map(|b| key(&b["one_time_private_hex"]));
        let chance = fixed(key(&case["content_key_hex"]), one_time.collect());
        let own = here(writer);
        let locked = own.lock_talk_by(&about, &readers, &talk, &chance).unwrap();
        assert_eq!(
            locked.content,
            text(&case["content_hex"]),
            "{}",
            case["why"]
        );
        for (at, (expected, reader)) in boxes.iter().zip(&readers).enumerate() {
            let got = &locked.boxes[at];
            assert_eq!(got.r#box, text(&expected["box_hex"]), "{}", case["why"]);
            assert_eq!(got.device, reader.computer.device.as_str());
            assert_eq!(got.r#box.len(), 2 * TALK_BOX);
            let said = prologue(Purpose::Talk, &about, &own.computer, &reader.computer);
            assert_eq!(said, text(&expected["prologue"]).as_bytes());
            let mine = here(text(&expected["reader"]));
            let read = mine.open_talk(&about, &there(writer), &read_by(&locked, at));
            assert!(read == Ok(talk.clone()), "{}", case["why"]);
        }
    }
}

/// What another program locked with the right keys, but not as 4.1 says.
#[test]
fn ac_3_ac_4_the_examples_that_have_to_be_refused_are() {
    let vectors = vectors();
    let refused = list(&vectors["refused"]).iter();
    let mut seen = 0;
    for case in refused.filter(|case| case["what"] == "talk") {
        let read = SealedTalkRead {
            held_left: None,
            content: text(&case["content_hex"]).into(),
            r#box: text(&case["box_hex"]).into(),
        };
        let (writer, reader) = (there(text(&case["writer"])), here(text(&case["reader"])));
        let opened = reader.open_talk(&envelope(case), &writer, &read);
        assert!(opened == Err(NotOpened), "{}", case["why"]);
        seen += 1;
    }
    assert_eq!(seen, 20);
}

#[test]
fn ac_3_with_any_byte_changed_nothing_opens() {
    let talk = to_everyone("look at the till");
    let (about, good) = sent(&talk);
    let (deniz, elif) = (here("deniz"), there("elif"));
    assert!(deniz.open_talk(&about, &elif, &good) == Ok(talk));
    let refused = |read: SealedTalkRead, what: &str| {
        let opened = deniz.open_talk(&about, &elif, &read);
        assert!(opened == Err(NotOpened), "{what}");
    };
    for at in 0..TALK_BOX {
        let r#box = changed(&good.r#box, at);
        refused(
            SealedTalkRead {
                held_left: None,
                r#box,
                ..good.clone()
            },
            &format!("box {at}"),
        );
    }
    for at in 0..good.content.len() / 2 {
        let content = changed(&good.content, at);
        refused(
            SealedTalkRead {
                held_left: None,
                content,
                ..good.clone()
            },
            &format!("content {at}"),
        );
    }
    let cut = |text: &str| text[..text.len() - 2].to_owned();
    for r#box in [
        cut(&good.r#box),
        good.r#box.clone() + "00",
        String::new(),
        good.r#box.to_uppercase(),
    ] {
        refused(
            SealedTalkRead {
                held_left: None,
                r#box,
                ..good.clone()
            },
            "the form of the box",
        );
    }
    for content in [
        cut(&good.content),
        good.content.clone() + "00",
        String::new(),
        good.content.to_uppercase(),
    ] {
        refused(
            SealedTalkRead {
                held_left: None,
                content,
                ..good.clone()
            },
            "the form of the content",
        );
    }
}

/// Everything the prologue names, one after the other, and what a server could say instead.
#[test]
fn ac_3_a_box_opens_for_nothing_but_what_it_names() {
    let (about, read) = sent(&to_everyone("look at the till"));
    let (deniz, elif) = (|| here("deniz"), there("elif"));
    let refused = |own: Here, about: &About, from: &There, what: &str| {
        let opened = own.open_talk(about, from, &read);
        assert!(opened == Err(NotOpened), "{what}");
    };
    assert!(deniz().open_talk(&about, &elif, &read).is_ok());
    let team = |team: Option<&str>| super::about(team, "msg_b001");
    refused(deniz(), &team(Some("team_other")), &elif, "another team");
    refused(deniz(), &team(None), &elif, "no team");
    let other = super::about(Some("team_shop"), "msg_b002");
    refused(deniz(), &other, &elif, "another message");
    // The keys stay the right ones, so that only the names tell.
    let named = |account: &str, device: &str| computer(account, device);
    let writer = |computer: Computer| There {
        computer,
        ..elif.clone()
    };
    refused(
        deniz(),
        &about,
        &writer(named("acc_mert", "dev_e")),
        "another writer",
    );
    refused(
        deniz(),
        &about,
        &writer(named("acc_elif", "dev_m")),
        "another computer of the writer",
    );
    let reader = |computer: Computer| Here {
        computer,
        ..deniz()
    };
    refused(
        reader(named("acc_mert", "dev_d")),
        &about,
        &elif,
        "another reader",
    );
    refused(
        reader(named("acc_deniz", "dev_d2")),
        &about,
        &elif,
        "another computer of the reader",
    );
    let mert = There {
        computer: there("mert").computer,
        ..elif.clone()
    };
    refused(
        deniz(),
        &about,
        &mert,
        "shown as mert's, whose key would be elif's",
    );
    // And the keys alone.
    let false_key = There {
        key: there("mert").key,
        ..elif.clone()
    };
    refused(deniz(), &about, &false_key, "another key of the writer");
    refused(
        here("deniz_laptop"),
        &about,
        &elif,
        "another reader with a key of their own",
    );
}

/// The purpose alone, below everything else that would find it out.
#[test]
fn ac_3_a_box_for_one_purpose_opens_for_no_other() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let about = about(Some("team_shop"), "msg_b001");
    let named = |purpose| prologue(purpose, &about, &elif.computer, &deniz.computer);
    for (made, meant) in [
        (Purpose::Talk, Purpose::Note),
        (Purpose::Note, Purpose::Talk),
    ] {
        let chance = (&Chance::System, 0);
        let locked = lock_box(
            &elif.key,
            deniz.key.public(),
            &named(made),
            &[7; 64],
            chance,
        );
        let locked = locked.unwrap();
        assert_eq!(
            inside(&deniz, &there("elif"), &named(made), &locked),
            Ok(vec![7; 64])
        );
        assert_eq!(
            inside(&deniz, &there("elif"), &named(meant), &locked),
            Err(NotOpened)
        );
    }
}

/// A server gives a box back to whoever wrote it, as if their reader had sent it.
#[test]
fn ac_3_a_box_does_not_come_back_to_its_writer() {
    let (about, read) = sent(&to_everyone("look at the till"));
    let elif = here("elif");
    for from in ["deniz", "elif"] {
        assert!(elif.open_talk(&about, &there(from), &read) == Err(NotOpened));
    }
    // Even with the very names it was locked with.
    let own = prologue(
        Purpose::Talk,
        &about,
        &elif.computer,
        &there("deniz").computer,
    );
    let locked = unhex(&read.r#box).unwrap();
    assert_eq!(
        inside(&elif, &there("deniz"), &own, &locked),
        Err(NotOpened)
    );
    assert!(inside(&here("deniz"), &there("elif"), &own, &locked).is_ok());
}

/// Another reader has the key of the content too and could lock another text with it.
#[test]
fn ac_3_a_content_locked_by_another_reader_is_not_the_writers() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let about = about(Some("team_shop"), "msg_b001");
    let known = [9; 32];
    let chance = fixed(known, vec![[3; 32]]);
    let talk = to_everyone("pay 10");
    let locked = elif
        .lock_talk_by(&about, &[there("deniz")], &talk, &chance)
        .unwrap();
    let good = read_by(&locked, 0);
    let line =
        r#"{"to_all":true,"written_at":"2026-12-29T09:15:00Z","locked_at":"2026-12-29T09:16:30Z"}"#;
    let same = seal_content(&known, format!("{line}\npay 10").as_bytes()).unwrap();
    assert_eq!(hex(&same), good.content, "this is how it is locked");
    let other = seal_content(&known, format!("{line}\npay 99").as_bytes()).unwrap();
    let forged = SealedTalkRead {
        held_left: None,
        content: hex(&other),
        ..good
    };
    assert!(deniz.open_talk(&about, &there("elif"), &forged) == Err(NotOpened));
}

/// M-3: who a message to one person is for stands inside, and it is this account or somebody it
/// was written to from another computer of this account.
#[test]
fn m_3_a_message_to_one_person_opens_for_them_and_for_its_writers_own_computers() {
    let about = about(Some("team_shop"), "msg_b001");
    let readers = ["deniz", "elif_laptop"].map(there);
    let talk = to("acc_deniz", "only for you");
    let locked = here("elif").lock_talk(&about, &readers, &talk).unwrap();
    let opens =
        |at: usize, name: &str| here(name).open_talk(&about, &there("elif"), &read_by(&locked, at));
    assert!(opens(0, "deniz") == Ok(talk.clone()));
    assert!(opens(1, "elif_laptop") == Ok(talk.clone()));
    // Nor is it locked for anybody else by mistake. That it would not open either is among the
    // examples that have to be refused.
    let mistaken = ["deniz", "mert"].map(there);
    let locked = here("elif").lock_talk(&about, &mistaken, &talk);
    assert!(locked == Err(NotLocked::Readers));
}

#[test]
fn m_2_each_locking_is_a_new_one() {
    let talk = to_everyone("look at the till");
    let (about, one) = sent(&talk);
    let (_, two) = sent(&talk);
    assert_ne!(one.content, two.content);
    assert_ne!(one.r#box[..64], two.r#box[..64], "the one-time key");
    let both = SealedTalkRead {
        held_left: None,
        content: two.content.clone(),
        r#box: one.r#box.clone(),
    };
    assert!(here("deniz").open_talk(&about, &there("elif"), &both) == Err(NotOpened));
    // In one message each box has a one-time key of its own.
    let readers = ["deniz", "deniz_laptop"].map(there);
    let locked = here("elif").lock_talk(&about, &readers, &talk).unwrap();
    assert_ne!(locked.boxes[0].r#box[..64], locked.boxes[1].r#box[..64]);
}

#[test]
fn a_text_of_8_kib_fits_and_one_byte_more_does_not() {
    let talk = to_everyone(&"x".repeat(LONGEST_TALK));
    let (about, read) = sent(&talk);
    assert!(here("deniz").open_talk(&about, &there("elif"), &read) == Ok(talk));
    let longer = to_everyone(&"x".repeat(LONGEST_TALK + 1));
    let locked = here("elif").lock_talk(&about, &[there("deniz")], &longer);
    assert!(locked == Err(NotLocked::TooLong));
}

/// AC-8, of what the lock knows: for how many, and for whom.
#[test]
fn ac_8_a_message_is_locked_for_1_to_100_other_computers() {
    let about = about(Some("team_shop"), "msg_b001");
    let many = |n: usize| -> Vec<There> {
        let one = |i| computer("acc_deniz", &format!("dev_{i}"));
        let reader = |i| There {
            computer: one(i),
            ..there("deniz")
        };
        let first = reader(0);
        let next = |i| There {
            computer: one(i),
            ..first.clone()
        };
        (0..n).map(next).collect()
    };
    let lock = |readers: &[There]| {
        let locked = here("elif").lock_talk(&about, readers, &to_everyone("hi"));
        locked.map(|l| l.boxes.len())
    };
    assert_eq!(lock(&many(MOST_BOXES)), Ok(100));
    assert_eq!(
        lock(&many(MOST_BOXES + 1)),
        Err(NotLocked::TooManyComputers)
    );
    assert_eq!(lock(&[]), Err(NotLocked::Readers));
    assert_eq!(
        lock(&[there("deniz"), there("deniz")]),
        Err(NotLocked::Readers)
    );
    assert_eq!(
        lock(&[there("deniz"), there("elif")]),
        Err(NotLocked::Readers)
    );
}

/// Not a limit, a number for the pull request: `-- --ignored --nocapture`, with
/// `CARGO_PROFILE_DEV_OPT_LEVEL=3`. A release build refuses the feature.
#[test]
#[ignore = "measures how long 100 boxes take"]
fn how_long_100_boxes_take() {
    let about = about(Some("team_shop"), "msg_b001");
    let elif = here("elif");
    let deniz = there("deniz");
    let reader = |i| There {
        computer: computer("acc_deniz", &format!("dev_{i}")),
        ..deniz.clone()
    };
    let readers: Vec<There> = (0..MOST_BOXES).map(reader).collect();
    let talk = to_everyone(&"x".repeat(LONGEST_TALK));
    let mut lock = Vec::new();
    let mut open = Vec::new();
    for _ in 0..50 {
        let now = std::time::Instant::now();
        let locked = elif.lock_talk(&about, &readers, &talk).unwrap();
        lock.push(now.elapsed());
        let read = read_by(&locked, 7);
        let own = Here {
            computer: readers[7].computer.clone(),
            ..here("deniz")
        };
        let now = std::time::Instant::now();
        assert!(own.open_talk(&about, &there("elif"), &read).is_ok());
        open.push(now.elapsed());
    }
    lock.sort();
    open.sort();
    println!(
        "100 boxes and 8 KiB: median {:?}, slowest {:?}",
        lock[25], lock[49]
    );
    println!("opening one: median {:?}, slowest {:?}", open[25], open[49]);
}
