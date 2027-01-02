//! The remote contract (`remote-1` §3.8, appendices A and B) against the examples both sides
//! copy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;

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
    for name in [
        "remote-1/messages",
        "remote-2/messages",
        "remote-3/messages",
        "remote-7/messages",
        "conversation-6/messages",
        "conversation-9/messages",
    ] {
        every_message_matches(&contract(name));
    }
}

fn every_message_matches(examples: &Value) {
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
    let purposes = [Purpose::Connect, Purpose::Pair];
    example_matches(&example, purposes, b"7K3MQ2XV9TBDH4NE", b"merhaba\r\n");
}

/// `purposes` of connecting and of pairing, the code, and what the terminal shows.
fn example_matches(example: &Value, purposes: [Purpose<'_>; 2], code: &[u8; 16], shown: &[u8]) {
    let (account, device) = (
        example["account_id"].as_str().unwrap(),
        example["device_id"].as_str().unwrap(),
    );
    assert_eq!(
        parse_pair_code(example["pair_code"].as_str().unwrap()).as_ref(),
        Some(code)
    );
    for (name, purpose, first) in [
        ("connect", purposes[0], FrameKind::Connect),
        ("pair", purposes[1], FrameKind::Pair),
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
                    assert_eq!((*view, bytes.as_slice()), (1, shown));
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
        json!({"type": "open", "id": 1}),
        json!({"type": "decide", "id": 1, "request_id": "req_1", "decision": "accept"}),
        json!({"type": "decide", "id": 1, "request_id": "req_1", "rev": 1, "decision": "share"}),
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

/// `conversation-6`, WR-CODE-18: what says nothing of questions is, byte by byte, what it was.
#[test]
fn a_welcome_without_features_and_an_error_without_a_reason_are_written_as_before() {
    for before in [
        r#"{"type":"welcome","id":1,"device_name":"pc","version":"0.1.0"}"#,
        r#"{"type":"error","code":"limit_exceeded","view":1}"#,
        r#"{"type":"error","code":"not_found","id":2,"view":1}"#,
        r#"{"type":"error","code":"unsupported","id":9}"#,
    ] {
        let read: ToBrowser = serde_json::from_str(before).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), before);
    }
}

/// `conversation-6`: a way that a later computer adds leaves the owner their own words.
#[test]
fn an_unknown_way_to_answer_is_the_owners_own() {
    for (word, way) in [
        ("live", AnswerWay::Live),
        ("none", AnswerWay::None),
        ("yourself", AnswerWay::Yourself),
        ("carrier-pigeon", AnswerWay::Yourself),
    ] {
        assert_eq!(
            serde_json::from_value::<AnswerWay>(json!(word)).unwrap(),
            way
        );
    }
}

/// `conversation-9`: a page is asked for with or without a number, and a later computer's word on
/// the relay is no yes.
#[test]
fn what_is_left_out_about_messages_says_the_least() {
    let page = |rest: &str| {
        let json = format!(r#"{{"type":"talk_page","id":1,"room":"team_1"{rest}}}"#);
        from_browser(json.as_bytes()).unwrap().unwrap()
    };
    assert_eq!(page(""), page(r#","before":null"#));
    assert_ne!(page(""), page(r#","before":1"#));
    for (word, carried) in [
        ("yes", Carried::Yes),
        ("no", Carried::No),
        ("unknown", Carried::Unknown),
        ("by-pigeon", Carried::Unknown),
    ] {
        let read: Carried = serde_json::from_value(json!(word)).unwrap();
        assert_eq!(read, carried);
    }
    let nothing = json!({"allowed": false, "carried": "unknown", "rooms": [], "truncated": false});
    assert_eq!(serde_json::to_value(RoomsBody::default()).unwrap(), nothing);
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

/// `remote-2`, AC-3 and AC-11: the first time with the code and coming back without it both name
/// the grant. The published example also lists prologues that must not open its channel.
#[test]
fn a_channel_for_one_grant_has_a_prologue_of_its_own() {
    let example = contract("remote-2/vectors");
    let id = |name: &str| example[name].as_str().unwrap();
    let grant_id = id("grant_id");
    let share = Purpose::Share { grant_id };
    example_matches(&example, [share; 2], b"S4XW8RJD5HGP6CTZ", b"hello\r\n");

    let own = prologue(share, id("account_id"), id("device_id"));
    let refused = list(&example["refused_prologues"]);
    assert_eq!(refused.len(), 3);
    for other in refused {
        let purpose = match (other["purpose"].as_str(), other["grant_id"].as_str()) {
            (Some("share"), Some(grant_id)) => Purpose::Share { grant_id },
            (Some("connect"), None) => Purpose::Connect,
            (Some("pair"), None) => Purpose::Pair,
            _ => panic!("{other}"),
        };
        let made = prologue(purpose, id("account_id"), id("device_id"));
        assert_eq!(made, unhex(other["prologue_hex"].as_str().unwrap()));
        assert_ne!(made, own, "{other}");
    }
}

/// WR-SEC-03: whatever the ids are, two ends that mean another purpose, or another grant, never
/// have the same prologue.
#[test]
fn no_purpose_ever_has_the_prologue_of_another() {
    let mut ids: Vec<String> = [0, 1, 2, 3, 4, 5, 6, 7, 8, 28, 64, 1_000]
        .map(|length| "a".repeat(length))
        .into();
    // Ids are checked before they come here; a purpose stays apart even if they were not.
    ids.extend(
        [
            "connect",
            "pair",
            "share",
            "\n",
            "a\nshare\na",
            "a\nconnect",
        ]
        .map(String::from),
    );
    let (mut connect, mut pair, mut shares) = (HashSet::new(), HashSet::new(), HashSet::new());
    for account in &ids {
        for device in &ids {
            connect.insert(prologue(Purpose::Connect, account, device));
            pair.insert(prologue(Purpose::Pair, account, device));
            let of_grants: HashSet<_> = ids
                .iter()
                .map(|grant_id| prologue(Purpose::Share { grant_id }, account, device))
                .collect();
            assert_eq!(of_grants.len(), ids.len(), "{account:?} {device:?}");
            shares.extend(of_grants);
        }
    }
    assert!(connect.is_disjoint(&pair));
    assert!(connect.is_disjoint(&shares));
    assert!(pair.is_disjoint(&shares));
}

/// WR-CODE-18: the relay's call for the owner's own browser stays as it was, both ways.
#[test]
fn a_call_without_a_grant_reads_and_is_written_as_before() {
    let call = |examples: Value| {
        let bodies = list(&examples["envelope_bodies"]);
        let open = bodies.iter().find(|e| e["type"] == "remote_open");
        open.unwrap()["body"].clone()
    };
    let read = |body: &Value| serde_json::from_value::<RemoteOpenBody>(body.clone());
    let own = call(contract("remote-1/messages"));
    let opened = read(&own).unwrap();
    assert_eq!(opened.grant_id, None);
    assert_eq!(
        serde_json::to_string(&opened).unwrap(),
        r#"{"stream_id":"rst_3132333435363738393a3b3c","expires_in_secs":10}"#
    );

    let mut other = own.clone();
    other["grant_id"] = Value::Null;
    assert_eq!(
        read(&other).unwrap(),
        opened,
        "a missing field reads like null"
    );
    // Nothing that was meant to name a grant is taken for the owner's own.
    other["grant_id"] = json!("");
    assert_ne!(read(&other).unwrap(), opened);
    for broken in [json!(7), json!(["grt_1"]), json!({"id": "grt_1"})] {
        other["grant_id"] = broken;
        assert!(read(&other).is_err(), "{other}");
    }

    // What a computer from before this field makes of a call with it. It cannot tell the two
    // apart, so it is only sent to one that lists the feature.
    #[derive(serde::Deserialize)]
    struct Before {
        stream_id: String,
        expires_in_secs: u32,
    }
    let shared = call(contract("remote-2/messages"));
    let before: Before = serde_json::from_value(shared.clone()).unwrap();
    let now = read(&shared).unwrap();
    assert_eq!(
        now.grant_id.as_deref(),
        Some("grt_4142434445464748494a4b4c")
    );
    assert_eq!(
        (before.stream_id, before.expires_in_secs),
        (now.stream_id, now.expires_in_secs)
    );
}

/// `remote-2`, AC-12: what a computer lists, apart from its owner's own access.
#[test]
fn a_computer_names_sharing_apart_from_its_owners_own_access() {
    let examples = contract("remote-2/messages");
    let hello = &examples["envelope_bodies"][0]["body"];
    assert_eq!(hello["features"], json!([FEATURE, SHARE_FEATURE]));
    assert_ne!(FEATURE, SHARE_FEATURE);
}

/// `remote-2`: a call for a sharing that is over is refused with the word that ends a stream of
/// one, so the relay closes with the code of that name.
#[test]
fn a_sharing_that_is_over_has_a_word_of_its_own() {
    let examples = contract("remote-2/messages");
    let bodies = list(&examples["envelope_bodies"]);
    let refusals = bodies.iter().filter(|e| e["type"] == "remote_refuse");
    let reasons: Vec<_> = refusals
        .map(|e| {
            let body: RemoteRefuseBody = serde_json::from_value(e["body"].clone()).unwrap();
            assert_eq!(json!(body), e["body"]);
            body.reason
        })
        .collect();
    assert_eq!(reasons, [RefuseReason::NoSign, RefuseReason::EndedByOwner]);
    let bye = json!({"type": "bye", "reason": RefuseReason::EndedByOwner});
    let bye: ToBrowser = serde_json::from_value(bye).unwrap();
    let reason = ByeReason::EndedByOwner;
    assert_eq!(bye, ToBrowser::Bye { reason });
}
