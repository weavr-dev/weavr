//! The remote contract (`remote-1` §3.8, appendices A and B) against the examples both sides
//! copy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use weavr_protocol::remote::*;
use weavr_protocol::{HelloBody, Kind};

fn contract(name: &str) -> Value {
    let path = format!("{}/contract/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap()
}

#[test]
fn wr_code_13_every_remote_message_matches_the_contract() {
    let examples = contract("remote-1/messages");
    for example in list(&examples["from_browser"]) {
        let read = from_browser(example.to_string().as_bytes())
            .unwrap_or_else(|e| panic!("{example}: {e}"))
            .unwrap_or_else(|| panic!("{example}: unknown type"));
        assert_eq!(&serde_json::to_value(&read).unwrap(), example);
    }
    for example in list(&examples["to_browser"]) {
        let read: ToBrowser =
            serde_json::from_value(example.clone()).unwrap_or_else(|e| panic!("{example}: {e}"));
        assert_eq!(&serde_json::to_value(&read).unwrap(), example);
    }
    for example in list(&examples["envelope_bodies"]) {
        let kind: Kind = serde_json::from_value(example["type"].clone()).unwrap();
        let body = example["body"].clone();
        let again = match kind {
            Kind::Hello => serde_json::to_value(serde_json::from_value::<HelloBody>(body).unwrap()),
            Kind::RemoteOpen => {
                serde_json::to_value(serde_json::from_value::<RemoteOpenBody>(body).unwrap())
            }
            Kind::RemoteRefuse => {
                serde_json::to_value(serde_json::from_value::<RemoteRefuseBody>(body).unwrap())
            }
            other => panic!("{other:?} is not a remote envelope"),
        };
        assert_eq!(again.unwrap(), example["body"]);
        assert_eq!(serde_json::to_value(kind).unwrap(), example["type"]);
    }
}

/// AC-1, the part without encryption: prologues, the code and every record of the example.
#[test]
fn ac_1_records_and_prologues_match_the_published_example() {
    let example = contract("remote-1/vectors");
    let (account, device) = (
        example["account_id"].as_str().unwrap(),
        example["device_id"].as_str().unwrap(),
    );
    assert_eq!(
        parse_pair_code(example["pair_code"].as_str().unwrap()).as_ref(),
        Some(b"7K3MQ2XV9TBDH4NE")
    );
    for (name, purpose, first) in [
        ("connect", Purpose::Connect, FrameKind::Connect),
        ("pair", Purpose::Pair, FrameKind::Pair),
    ] {
        let part = &example[name];
        assert_eq!(
            prologue(purpose, account, device),
            unhex(part["prologue_hex"].as_str().unwrap()),
            "{name}"
        );
        for frame in list(&part["handshake"]) {
            let frame = unhex(frame["frame_hex"].as_str().unwrap());
            assert_eq!(FrameKind::from_byte(frame[0]), Some(first));
        }
        for item in list(&part["transport"]) {
            let raw = unhex(item["record_hex"].as_str().unwrap());
            let frame = unhex(item["frame_hex"].as_str().unwrap());
            assert_eq!(FrameKind::from_byte(frame[0]), Some(FrameKind::Transport));
            assert_eq!(frame.len(), raw.len() + MAX_FRAME - MAX_RECORD);
            let record = Record::decode(&raw).unwrap();
            assert_eq!(record.encode(), raw);
            match (&record, item["from"].as_str().unwrap()) {
                (Record::Control(text), "browser") => {
                    assert!(from_browser(text).unwrap().is_some());
                }
                (Record::Control(text), _) => {
                    serde_json::from_slice::<ToBrowser>(text).unwrap();
                }
                (Record::Input { view, bytes }, "browser") => {
                    assert_eq!((*view, bytes.as_slice()), (1, b"ls\r".as_slice()));
                }
                (Record::Output { view, bytes }, "device") => {
                    assert_eq!((*view, bytes.as_slice()), (1, b"merhaba\r\n".as_slice()));
                }
                other => panic!("{other:?}"),
            }
        }
    }
    assert_eq!(FrameKind::from_byte(0), None);
    assert_eq!(FrameKind::from_byte(4), None);
}

#[test]
fn records_round_trip_with_their_kind_bytes() {
    let records = [
        (0x01, Record::Control(b"{}".to_vec())),
        (0x02, Record::ControlPart(b"{".to_vec())),
        (
            0x10,
            Record::Output {
                view: 0x0102,
                bytes: b"x".to_vec(),
            },
        ),
        (
            0x11,
            Record::Snapshot {
                view: 0x0102,
                bytes: b"x".to_vec(),
                last: false,
            },
        ),
        (
            0x12,
            Record::Snapshot {
                view: 0x0102,
                bytes: Vec::new(),
                last: true,
            },
        ),
        (
            0x20,
            Record::Input {
                view: 0x0102,
                bytes: b"x".to_vec(),
            },
        ),
    ];
    for (kind, record) in records {
        let raw = record.encode();
        assert_eq!(raw[0], kind);
        if kind >= 0x10 {
            assert_eq!(raw[1..3], [1, 2], "the view is big-endian");
        }
        assert_eq!(Record::decode(&raw), Ok(record));
    }
    // Unknown kinds, nothing at all, and a view cut short.
    for raw in [
        &[][..],
        &[0x00],
        &[0x03, 1],
        &[0x13, 0, 1],
        &[0x21, 0, 1],
        &[0x20],
        &[0x20, 0],
        &[0x10, 1],
    ] {
        assert_eq!(Record::decode(raw), Err(Invalid), "{raw:?}");
    }
}

/// WR-TEST-02: the largest record, and one byte more.
#[test]
fn a_record_may_have_32768_bytes_and_no_more() {
    let mut raw = vec![0u8; MAX_RECORD];
    raw[0] = 0x20;
    raw[2] = 1;
    assert_eq!(raw.len(), 32_768);
    assert!(Record::decode(&raw).is_ok());
    raw.push(0);
    assert_eq!(Record::decode(&raw), Err(Invalid));
    assert_eq!(MAX_FRAME, 32_785);
}

fn read_all(limit: usize, records: &[Record]) -> Result<Vec<Vec<u8>>, Invalid> {
    let mut reader = ControlReader::new(limit);
    let mut out = Vec::new();
    for record in records {
        out.extend(reader.push(record)?);
    }
    Ok(out)
}

#[test]
fn long_messages_travel_in_parts_up_to_their_limit() {
    for (limit, len) in [
        (MAX_CONTROL_DOWN, 262_144),
        (MAX_CONTROL_UP, 8_192),
        (MAX_CONTROL_DOWN, MAX_RECORD - 1),
        (MAX_CONTROL_DOWN, MAX_RECORD),
        (MAX_CONTROL_DOWN, 0),
    ] {
        let json: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let records = control_records(&json);
        assert!(records.iter().all(|r| r.encode().len() <= MAX_RECORD));
        assert_eq!(records.len(), len.div_ceil(MAX_RECORD - 1).max(1));
        assert_eq!(read_all(limit, &records), Ok(vec![json]), "{len}");
    }
    for limit in [MAX_CONTROL_DOWN, MAX_CONTROL_UP] {
        let records = control_records(&vec![b' '; limit + 1]);
        assert_eq!(read_all(limit, &records), Err(Invalid), "{limit}");
        // The parts are counted as they come: nobody has to send the last one.
        let mut reader = ControlReader::new(limit);
        let part = Record::ControlPart(vec![b' '; MAX_RECORD - 1]);
        let refused = (0..limit).position(|_| reader.push(&part).is_err());
        assert_eq!(refused, Some(limit / (MAX_RECORD - 1)));
    }
}

#[test]
fn nothing_may_come_between_the_parts_of_a_message() {
    let part = Record::ControlPart(b"{\"type\":".to_vec());
    let end = Record::Control(b"\"pong\"}".to_vec());
    let output = Record::Output {
        view: 1,
        bytes: b"x".to_vec(),
    };
    assert_eq!(
        read_all(MAX_CONTROL_UP, &[part.clone(), output.clone(), end.clone()]),
        Err(Invalid)
    );
    // Before and after a message it is ordinary, and one message does not leak into the next.
    let whole = b"{\"type\":\"pong\"}".to_vec();
    assert_eq!(
        read_all(
            MAX_CONTROL_UP,
            &[output.clone(), part.clone(), end.clone(), output, part, end]
        ),
        Ok(vec![whole.clone(), whole])
    );
}

/// WR-CODE-18, WR-CODE-13: a newer browser's messages and fields pass; broken ones do not.
#[test]
fn unknown_messages_are_told_apart_from_broken_ones() {
    let read = |v: Value| from_browser(v.to_string().as_bytes());
    assert_eq!(read(json!({"type": "teleport", "id": 7})), Ok(None));
    assert_eq!(
        read(json!({"type": "detach", "view": 3, "later": {"a": 1}})),
        Ok(Some(FromBrowser::Detach { view: 3 }))
    );
    for broken in [
        json!([]),
        json!("hello"),
        json!({"id": 1}),
        json!({"type": 5}),
        json!({"type": "detach"}),
        json!({"type": "detach", "view": "1"}),
        json!({"type": "detach", "view": 65_536}),
        json!({"type": "detach", "view": 0}),
        json!({"type": "hello", "id": 0, "client": "x"}),
        json!({"type": "hello", "id": 4_294_967_296_u64, "client": "x"}),
        json!({"type": "hello", "id": -1, "client": "x"}),
        json!({"type": "resize", "view": 1, "cols": 100}),
    ] {
        assert_eq!(read(broken.clone()), Err(Invalid), "{broken}");
    }
    assert_eq!(from_browser(b"{\"type\":\"pong\"} x"), Err(Invalid));
    assert_eq!(from_browser(b"\xff"), Err(Invalid));
}

/// "ya da null" fields are always written and read the same when missing (§3.8).
#[test]
fn a_missing_field_reads_like_null() {
    let read = |v: Value| serde_json::from_value::<ToBrowser>(v).unwrap();
    assert_eq!(
        read(json!({"type": "ended", "view": 2})),
        read(json!({"type": "ended", "view": 2, "exit_code": null}))
    );
    assert_eq!(
        read(json!({"type": "ok", "id": 2})),
        read(json!({"type": "ok", "id": 2, "session_id": null}))
    );
    let pane: PaneState = serde_json::from_value(json!({"pane": 4})).unwrap();
    assert_eq!(
        serde_json::to_value(pane).unwrap(),
        json!({"pane": 4, "session_id": null})
    );
}

/// The table in §3.8: which codes exist, and which a device may have passed on.
#[test]
fn close_codes_follow_the_table() {
    let device = [4003, 4004, 4005, 4006, 4007, 4009, 4010, 4011, 4012, 4013];
    for code in 3990..4030 {
        let known = CloseCode::from_u16(code);
        assert_eq!(known.is_some(), (4000..=4013).contains(&code), "{code}");
        if let Some(known) = known {
            assert_eq!(known.as_u16(), code);
            assert_eq!(known.device_may_send(), device.contains(&code), "{code}");
        }
    }
    assert_eq!(CloseCode::from_u16(1000), None);
}

#[test]
fn a_pairing_code_is_read_the_way_people_type_it() {
    let code = Some(*b"7K3MQ2XV9TBDH4NE");
    for text in [
        "7K3M-Q2XV-9TBD-H4NE",
        "7k3m q2xv 9tbd h4ne",
        " 7k3mq2xv-9tbdh4ne\n",
    ] {
        assert_eq!(parse_pair_code(text), code, "{text}");
    }
    assert_eq!(
        parse_pair_code("oOiI-lL00-1111-2222"),
        Some(*b"0011110011112222")
    );
    for text in [
        "",
        "7K3M-Q2XV-9TBD-H4N",
        "7K3M-Q2XV-9TBD-H4NEE",
        "UK3M-Q2XV-9TBD-H4NE",
        "uK3M-Q2XV-9TBD-H4NE",
        "7K3M_Q2XV_9TBD_H4NE",
        "7K3M-Q2XV-9TBD-H4Né",
    ] {
        assert_eq!(parse_pair_code(text), None, "{text}");
    }
}

/// WR-CODE-18: devices released before remote access say `hello` without `features`.
#[test]
fn an_older_hello_still_reads_and_writes_the_same() {
    let old = contract("v1/hello");
    let hello: HelloBody = serde_json::from_value(old["body"].clone()).unwrap();
    assert!(hello.features.is_empty());
    assert_eq!(serde_json::to_value(hello).unwrap(), old["body"]);
}

/// Git may change line ends on Windows; everything else has to be the same, byte for byte.
#[test]
fn ac_1_both_copies_of_the_examples_are_equal() {
    let root = env!("CARGO_MANIFEST_DIR");
    let read = |path: String| {
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .replace("\r\n", "\n")
    };
    for name in ["vectors.json", "messages.json"] {
        let contract = read(format!("{root}/contract/remote-1/{name}"));
        let web = read(format!("{root}/../../apps/web/src/remote/{name}"));
        assert!(contract == web, "the web's {name} is not the contract's");
    }
}
