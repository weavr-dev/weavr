//! The lock against published examples, against our own (which another program made), and against
//! whoever stands between two computers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod check;
mod notes;
mod random;
mod talks;

use serde_json::Value;

use super::lock::{Chance, Purpose, lock_box, open_box, prologue};
use super::who::{hex, overwrite, unhex};
use super::*;

fn contract(name: &str) -> Value {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/protocol/contract/conversation-10"
    );
    let text = std::fs::read_to_string(format!("{folder}/{name}.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn vectors() -> Value {
    contract("vectors")
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap()
}

fn bytes(value: &Value) -> Vec<u8> {
    unhex(text(value)).unwrap()
}

fn key(value: &Value) -> [u8; 32] {
    bytes(value).try_into().unwrap()
}

fn computer(account: &str, device: &str) -> Computer {
    Computer {
        account: AccountId::read(account).unwrap(),
        device: DeviceId::read(device).unwrap(),
    }
}

/// One of the example's computers, as it knows itself.
fn here(name: &str) -> Here {
    let one = &vectors()["computers"][name];
    let own = TeamKey::from_private(&key(&one["private_hex"])).unwrap();
    assert_eq!(hex(own.public().bytes()), text(&one["public_hex"]));
    Here {
        computer: computer(text(&one["account"]), text(&one["device"])),
        key: own,
    }
}

/// The same one, as the others know it.
fn there(name: &str) -> There {
    let one = here(name);
    There {
        key: one.key.public().clone(),
        computer: one.computer,
    }
}

fn about(team: Option<&str>, message: &str) -> About {
    About {
        team: team.map(|t| TeamId::read(t).unwrap()),
        message: MessageId::read(message).unwrap(),
    }
}

/// The envelope that an example names.
fn envelope(case: &Value) -> About {
    about(case["team_id"].as_str(), text(&case["message_id"]))
}

fn fixed(content: [u8; 32], one_time: Vec<[u8; 32]>) -> Chance {
    Chance::Fixed { content, one_time }
}

/// What is in a box, below everything that looks at it.
fn inside(own: &Here, from: &There, prologue: &[u8], locked: &[u8]) -> Result<Vec<u8>, NotOpened> {
    let mut inside = vec![0; locked.len()];
    let n = open_box(&own.key, &from.key, prologue, locked, &mut inside)?;
    inside.truncate(n);
    Ok(inside)
}

/// AC-2: vectors of others, both ways.
#[test]
fn ac_2_a_published_vector_of_k_opens() {
    let vectors = vectors();
    let published = list(&vectors["published_k"]);
    assert_eq!(published.len(), 2);
    for case in published {
        let [writer, reader] = ["writer_private_hex", "reader_private_hex"]
            .map(|name| TeamKey::from_private(&key(&case[name])).unwrap());
        let (about, locked) = (bytes(&case["prologue_hex"]), bytes(&case["box_hex"]));
        let mut out = vec![0; locked.len()];
        let n = open_box(&reader, writer.public(), &about, &locked, &mut out);
        assert_eq!(n.map(|n| &out[..n]), Ok(&bytes(&case["inside_hex"])[..]));
        let chance = fixed([0; 32], vec![key(&case["one_time_private_hex"])]);
        let again = lock_box(
            &writer,
            reader.public(),
            &about,
            &bytes(&case["inside_hex"]),
            (&chance, 0),
        );
        assert_eq!(again, Ok(locked), "{}", case["source"]);
    }
}

/// AC-4: such a key cannot even be written down here, so nothing is locked for it and nothing
/// opened from it. Also with the last bit set, which the exchange does not look at.
#[test]
fn ac_4_a_key_that_protects_nothing_is_none() {
    let weak = contract("refused")["weak_keys"].clone();
    assert_eq!(list(&weak).len(), 7);
    for key in list(&weak) {
        let mut high = bytes(key);
        high[31] |= 0x80;
        for key in [text(key).to_owned(), hex(&high)] {
            assert_eq!(PublicKey::read(&key), Err(NotValid), "{key}");
            let read = serde_json::from_value::<PublicKey>(key.clone().into());
            assert!(read.is_err(), "{key}");
        }
    }
    let good = String::from(there("elif").key);
    assert!(PublicKey::read(&good).is_ok());
    for bad in [&good[2..], &good.to_uppercase(), &format!("{good}00"), ""] {
        assert_eq!(PublicKey::read(bad), Err(NotValid), "{bad}");
    }
}

/// A line end or a `-` in an id would make two prologues alike.
#[test]
fn an_id_is_only_what_an_id_can_be() {
    assert!(TeamId::read("team_shop").is_ok());
    for bad in ["-", "", "team_", "team_a\nacc_b", "acc_elif", "team_ş"] {
        assert_eq!(TeamId::read(bad), Err(NotValid), "{bad:?}");
    }
    assert_eq!(AccountId::read("dev_e"), Err(NotValid));
    assert_eq!(DeviceId::read("acc_elif"), Err(NotValid));
    assert_eq!(MessageId::read("msg_1\nmsg_2"), Err(NotValid));
    assert!(serde_json::from_str::<MessageId>(r#""team_shop""#).is_err());
}

/// WR-SEC-07: marked text, names and keys are in nothing that a log could get.
#[test]
fn wr_sec_07_debug_output_has_no_key_and_no_text() {
    let (elif, deniz) = (here("elif"), there("deniz"));
    let talk = talks::to_everyone("marked text");
    let about = about(Some("team_shop"), "msg_b001");
    let locked = elif.lock_talk(&about, std::slice::from_ref(&deniz), &talk);
    let code = Code::read("7K3M-Q2XV-9TBD-H4NE").unwrap();
    let introduced = Introduced {
        device: deniz.computer.device.clone(),
        name: "marked name".into(),
        key: deniz.key.clone(),
    };
    let note = Note::Introduction {
        n: 1,
        here: vec![introduced.clone()],
        gone: Vec::new(),
    };
    let typing = Typing::begin(&elif, &deniz, &code).unwrap().1;
    let shown = format!(
        "{elif:?} {deniz:?} {talk:?} {locked:?} {code:?} {introduced:?} {note:?} {typing:?}"
    );
    assert_eq!(
        shown,
        "Here { computer: Computer { account: AccountId(\"acc_elif\"), device: DeviceId(\"dev_e\") }, \
         key: TeamKey(..) } There { computer: Computer { account: AccountId(\"acc_deniz\"), \
         device: DeviceId(\"dev_d\") }, key: PublicKey(..) } Talk(..) Ok(LockedTalk(..)) Code(..) \
         Introduced(..) Note(..) Typing(..)"
    );
    for why in [NotOpened.to_string(), NotValid.to_string()] {
        assert!(["it does not open", "not valid"].contains(&why.as_str()));
    }
}

#[test]
fn a_private_key_is_overwritten() {
    let mut key = [7; 32];
    overwrite(&mut key);
    assert_eq!(key, [0; 32]);
    let (one, two) = (TeamKey::generate().unwrap(), TeamKey::generate().unwrap());
    assert!(one.private() != two.private() && one.public() != two.public());
    let kept = TeamKey::from_private(one.private()).unwrap();
    assert_eq!(kept.public(), one.public());
}
