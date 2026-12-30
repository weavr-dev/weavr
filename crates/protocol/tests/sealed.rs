//! The envelopes of messages that only the computers of their readers can open
//! (`conversation-10` §4.2), against the examples both sides copy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use weavr_protocol::sealed::*;
use weavr_protocol::{Envelope, ErrorCode, HelloBody, Kind, ReceiptBody, WelcomeBody, parse};

fn contract(name: &str) -> Value {
    let path = format!("{}/contract/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The example as an envelope and as its body, both of which are written back as they were.
fn read<T: Serialize + DeserializeOwned>(name: &str, kind: Kind) -> (Envelope, T) {
    let example = contract(&format!("v1/{name}"));
    let envelope = parse(&example.to_string()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert_eq!(envelope.kind, kind, "{name}");
    assert_eq!(serde_json::to_value(&envelope).unwrap(), example, "{name}");
    let body: T = serde_json::from_value(envelope.body.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        envelope.body,
        "{name}"
    );
    (envelope, body)
}

/// What each side does with the body of an envelope before it acts on it.
fn is_taken(kind: Kind, to_server: bool, body: &Value) -> bool {
    fn fits<T: DeserializeOwned>(body: &Value, valid: fn(&T) -> bool) -> bool {
        serde_json::from_value(body.clone()).is_ok_and(|read| valid(&read))
    }
    match kind {
        Kind::Hello => fits(body, |b: &HelloBody| {
            b.team_key.as_deref().is_none_or(is_team_key)
        }),
        Kind::Computers => fits(body, ComputersBody::is_valid),
        Kind::SealedTalk if to_server => fits(body, SealedTalkBody::is_valid),
        Kind::SealedTalk => fits(body, SealedTalkRead::is_valid),
        Kind::KeyCheck => fits(body, KeyCheckBody::is_valid),
        Kind::SealedNote => fits(body, SealedNoteBody::is_valid),
        other => panic!("{other:?} has nothing to do with this"),
    }
}

#[test]
fn the_sealed_envelopes_read_the_same_at_both_ends() {
    let (_, hello) = read::<HelloBody>("hello-team-key", Kind::Hello);
    assert!(hello.features.contains(&SEALED.to_owned()));
    assert!(is_team_key(&hello.team_key.unwrap()));
    let (_, welcome) = read::<WelcomeBody>("welcome-sealed", Kind::Welcome);
    assert!(welcome.features.contains(&SEALED.to_owned()));

    let (envelope, team) = read::<ComputersBody>("computers", Kind::Computers);
    assert!(envelope.team_id.is_some() && team.more && team.is_valid());
    let (envelope, own) = read::<ComputersBody>("computers-own", Kind::Computers);
    assert!(envelope.team_id.is_none() && !own.more && own.is_valid());

    let (sent, talk) = read::<SealedTalkBody>("sealed-talk", Kind::SealedTalk);
    let (got, mine) = read::<SealedTalkRead>("sealed-talk-read", Kind::SealedTalk);
    assert!(talk.is_valid() && mine.is_valid());
    assert_eq!(
        (sent.message_id, &talk.content),
        (got.message_id, &mine.content)
    );
    assert_eq!(talk.boxes[0].r#box, mine.r#box);

    let (_, check) = read::<KeyCheckBody>("key-check", Kind::KeyCheck);
    assert!(check.is_valid());
    let (_, note) = read::<SealedNoteBody>("sealed-note", Kind::SealedNote);
    assert!(note.is_valid() && note.by.is_none());
    let (_, note) = read::<SealedNoteBody>("sealed-note-earlier", Kind::SealedNote);
    assert!(note.is_valid() && note.by.is_some());
}

/// R-6: the receipt has nothing new.
#[test]
fn the_receipt_of_a_sealed_message_is_that_of_any_message() {
    let (_, body) = read::<ReceiptBody>("receipt-sealed", Kind::Receipt);
    assert_eq!(body.state, "sent");
    assert_eq!((body.on_the_way.len(), body.missing.len()), (1, 1));
}

/// WR-CODE-18: a side may say more than the other knows.
#[test]
fn a_field_that_is_not_known_changes_nothing() {
    let later = contract("v1/sealed-talk-later");
    let body: SealedTalkBody = serde_json::from_value(later["body"].clone()).unwrap();
    let (_, known) = read::<SealedTalkBody>("sealed-talk", Kind::SealedTalk);
    assert_eq!(body, known);
    assert!(parse(&later.to_string()).is_ok());
}

/// AC-22: a device from before the field says nothing of a key.
#[test]
fn ac_22_a_hello_without_a_key_reads_and_is_written_as_before() {
    let (_, hello) = read::<HelloBody>("hello", Kind::Hello);
    assert_eq!(hello.team_key, None);
}

/// WR-CODE-13. Every example is one that `is_taken` would take but for what `why` says.
#[test]
fn what_does_not_follow_the_contract_is_refused() {
    let examples = contract("conversation-10/refused");
    let refused = examples["refused"].as_array().unwrap();
    assert!(refused.len() > 30);
    for example in refused {
        let envelope = parse(&example["envelope"].to_string()).unwrap();
        let to_server = example["to"] == "server";
        let taken = is_taken(envelope.kind, to_server, &envelope.body);
        assert!(!taken, "{}", example["why"]);
        let answered = to_server && envelope.kind != Kind::Hello;
        let answer = if answered {
            json!("invalid_envelope")
        } else {
            Value::Null
        };
        assert_eq!(example["answer"], answer, "{}", example["why"]);
    }
}

/// R-3: such a box is no fault of the message. The others go on, and the answer is a receipt also
/// where none is left, so that the writer can lock it again.
#[test]
fn r_3_a_box_for_a_computer_of_nobody_named_is_dropped_alone() {
    let examples = contract("conversation-10/boxes");
    let cases = examples["cases"].as_array().unwrap();
    for case in cases {
        let sent = parse(&case["sent"].to_string()).unwrap();
        let body: SealedTalkBody = serde_json::from_value(sent.body.clone()).unwrap();
        assert!(body.is_valid(), "{}", case["why"]);
        let team = examples["computers_now"][sent.team_id.unwrap()].clone();
        let writer = sent.sender_account_id.unwrap();
        let has = |account: &String, device: &str| {
            let computers = team.get(account).and_then(Value::as_array);
            computers.is_some_and(|all| all.iter().any(|d| d == device))
        };
        let goes = |device: &str| body.to.iter().chain([&writer]).any(|a| has(a, device));
        let passed: Vec<&String> = body.boxes.iter().map(|b| &b.device).collect();
        let passed: Vec<_> = passed.into_iter().filter(|d| goes(d)).collect();
        assert_eq!(json!(passed), case["passed_on"], "{}", case["why"]);

        let receipt: ReceiptBody = serde_json::from_value(case["receipt"].clone()).unwrap();
        assert_eq!(json!(receipt), case["receipt"], "{}", case["why"]);
        assert_eq!(
            (receipt.message_id, receipt.state),
            (sent.message_id, "sent".into())
        );
        let got = |a: &&String| passed.iter().any(|d| has(a, d));
        let named = |wanted: &dyn Fn(&&String) -> bool| -> Vec<String> {
            body.to.iter().filter(wanted).cloned().collect()
        };
        let is_member = |a: &&String| team.get(a.as_str()).is_some();
        assert_eq!(receipt.on_the_way, named(&got), "{}", case["why"]);
        assert_eq!(
            receipt.missing,
            named(&|a| is_member(a) && !got(a)),
            "{}",
            case["why"]
        );
        assert_eq!(receipt.gone, named(&|a| !is_member(a)), "{}", case["why"]);
    }
    assert!(cases.iter().any(|case| case["passed_on"] == json!([])));
}

/// AC-4, the part of this crate: such a key has the right form, so whoever computes with keys has to
/// look for it.
#[test]
fn ac_4_a_weak_key_is_not_known_by_its_form() {
    let examples = contract("conversation-10/refused");
    let weak = examples["weak_keys"].as_array().unwrap();
    assert!(weak.iter().all(|key| is_team_key(key.as_str().unwrap())));
}

/// The edges of every limit (WR-TEST-02). The examples of what is refused are one above each.
#[test]
fn each_limit_is_kept_to_the_byte() {
    let bytes = |n: usize| "0a".repeat(n);
    let (_, talk) = read::<SealedTalkBody>("sealed-talk", Kind::SealedTalk);
    let with = |change: &dyn Fn(&mut SealedTalkBody)| {
        let mut talk = talk.clone();
        change(&mut talk);
        talk.is_valid()
    };
    for (n, fits) in [(0, false), (1, true), (99, true), (100, true), (101, false)] {
        let boxes = |i| SealedBox {
            device: format!("dev_{i}"),
            r#box: bytes(112),
        };
        assert_eq!(
            with(&|t| t.boxes = (0..n).map(boxes).collect()),
            fits,
            "{n}"
        );
    }
    for (n, fits) in [(0, false), (1, true), (200, true), (201, false)] {
        let to = |t: &mut SealedTalkBody| t.to = (0..n).map(|i| format!("acc_{i}")).collect();
        assert_eq!(with(&to), fits, "{n}");
    }
    let content = 8 * 1024 + 512 + 16;
    for (n, fits) in [
        (16, false),
        (17, true),
        (content, true),
        (content + 1, false),
    ] {
        assert_eq!(with(&|t| t.content = bytes(n)), fits, "{n}");
    }
    for (n, fits) in [(111, false), (112, true), (113, false)] {
        assert_eq!(with(&|t| t.boxes[0].r#box = bytes(n)), fits, "{n}");
    }

    let (_, note) = read::<SealedNoteBody>("sealed-note", Kind::SealedNote);
    let most = 48 + 16 * 1024;
    for (n, fits) in [(48, false), (49, true), (most, true), (most + 1, false)] {
        let note = SealedNoteBody {
            hold: false,
            held_left: None,
            r#box: bytes(n),
            ..note.clone()
        };
        assert_eq!(note.is_valid(), fits, "{n}");
    }
    let (_, check) = read::<KeyCheckBody>("key-check", Kind::KeyCheck);
    for (n, fits) in [(0, false), (1, true), (256, true), (257, false)] {
        let check = KeyCheckBody {
            data: bytes(n),
            ..check.clone()
        };
        assert_eq!(check.is_valid(), fits, "{n}");
    }
    for (step, fits) in [(0, false), (1, true), (3, true), (4, false)] {
        assert_eq!(
            KeyCheckBody {
                step,
                ..check.clone()
            }
            .is_valid(),
            fits,
            "{step}"
        );
    }
    for (n, fits) in [(31, false), (32, true), (33, false)] {
        assert_eq!(is_team_key(&bytes(n)), fits, "{n}");
    }
}

/// §4.3: a link takes no message of more than 64 KiB, and ids can have 64 letters.
#[test]
fn the_largest_message_and_the_largest_note_fit_into_one_envelope() {
    let id = |prefix: &str, i: usize| format!("{prefix}{i:060}");
    let (mut envelope, mut talk) = read::<SealedTalkBody>("sealed-talk", Kind::SealedTalk);
    talk.to = (0..MOST_READERS).map(|i| id("acc_", i)).collect();
    talk.content = "0a".repeat(LONGEST_CONTENT);
    let boxes = |i| SealedBox {
        device: id("dev_", i),
        r#box: "0a".repeat(TALK_BOX),
    };
    talk.boxes = (0..MOST_BOXES).map(boxes).collect();
    let (_, mut note) = read::<SealedNoteBody>("sealed-note-earlier", Kind::SealedNote);
    note.device = id("dev_", 1);
    note.by = Some(id("dev_", 2));
    note.r#box = "0a".repeat(48 + LONGEST_NOTE);
    assert!(talk.is_valid() && note.is_valid());
    for name in [
        &mut envelope.message_id,
        envelope.team_id.as_mut().unwrap(),
        envelope.sender_device_id.as_mut().unwrap(),
        envelope.sender_account_id.as_mut().unwrap(),
    ] {
        *name = id("xxx_", 0);
    }
    for body in [json!(talk), json!(note)] {
        envelope.body = body;
        let length = serde_json::to_string(&envelope).unwrap().len();
        assert!(length <= 64 * 1024, "{length}");
    }
}

/// The codes that surfaces have words for. None is a word that a relay says.
#[test]
fn the_reasons_why_a_message_waits_are_no_errors_of_an_envelope() {
    let codes = [
        (NotSealed::KeyUnreadable, "key_unreadable"),
        (NotSealed::KeyLost, "key_lost"),
        (NotSealed::ListUnreadable, "list_unreadable"),
        (NotSealed::NotSentHere, "not_sent_here"),
        (NotSealed::NoKeyHere, "no_key_here"),
        (NotSealed::ServerTooOld, "server_too_old"),
        (NotSealed::NotConfirmed, "not_confirmed"),
        (NotSealed::ReaderTooOld, "reader_too_old"),
        (NotSealed::TooManyComputers, "too_many_computers"),
    ];
    for (code, word) in codes {
        assert_eq!(code.as_str(), word);
        assert!(serde_json::from_value::<ErrorCode>(json!(word)).is_err());
    }
}
