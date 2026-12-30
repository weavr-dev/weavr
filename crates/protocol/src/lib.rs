//! Envelopes carried between devices and the relay (`protocol-1`). The relay writes the
//! sender fields itself; whatever a client puts there is ignored (WR-CODE-14).

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod remote;
pub mod sealed;
pub use remote::{RefuseReason, RemoteOpenBody, RemoteRefuseBody, RemoteSwitchBody};
pub use sealed::{
    ComputerKey, ComputersBody, KeyCheckBody, PersonComputers, SEALED, SealedBox, SealedNoteBody,
    SealedTalkBody, SealedTalkRead,
};

/// The contract version this build speaks.
pub const VERSION: u32 = 1;
/// Every version this build accepts.
pub const SUPPORTED: &[u32] = &[1];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Hello,
    Welcome,
    Receipt,
    Error,
    Question,
    Answer,
    Decline,
    Cancel,
    StatusQuery,
    Status,
    /// A device's directory of its shared sessions (R-7): alias, provider, state; no content.
    Sessions,
    /// The relay calls a device to one remote stream (`remote-1` §3.9).
    RemoteOpen,
    /// The device's answer when it will not join that stream.
    RemoteRefuse,
    /// Whether remote access is on at the device (`remote-5`). Only to a relay that named
    /// [`remote::SWITCH_FEATURE`].
    RemoteSwitch,
    /// What a person writes to their team, or to one of it (`conversation-4`). Only between
    /// sides that named [`TALK`].
    Talk,
    /// A teammate's device has just linked, and can take what waits for them.
    Present,
    /// Which team commands a device shows to its owner's teammates, by name alone
    /// (`conversation-5`). Only between sides that named [`TALK_COMMANDS`].
    TalkCommands,
    /// The relay says whether a phone of the owner wants notices (`notify-1`). Only between sides
    /// that named [`PHONE_NOTICE`], as the next one.
    Phones,
    /// An agent of this device has finished, or waits for its owner. Which one is not said.
    Notice,
    /// The computers of a team or of the own account, and their public keys (`conversation-10`).
    /// Only between sides that named [`SEALED`], as the next three.
    Computers,
    /// A [`Kind::Talk`] that only the computers of its readers can open.
    SealedTalk,
    /// Two computers compare their keys.
    KeyCheck,
    /// What one computer tells another, locked for that one.
    SealedNote,
    /// A computer is done with what the relay held for it, and asks for more (`conversation-12`). Only
    /// between sides that named [`SEALED_HELD`].
    HeldNext,
}

/// The name of the feature with [`Kind::Phones`] and [`Kind::Notice`], in `hello` and `welcome`. A
/// relay names it only while it can reach phones.
pub const PHONE_NOTICE: &str = "phone.notice.1";

/// The name of the feature with [`Kind::Talk`] and [`Kind::Present`], in `hello` and `welcome`.
pub const TALK: &str = "talk";

/// The name of the feature by which a reader's device says itself that it has a [`Kind::Talk`], in
/// `hello` and `welcome`: a receipt with the state [`STATE_KEPT`]. Without it a message counts as there
/// once a device was sent it, also one that fell asleep and never took it.
pub const TALK_KEPT: &str = "talk.kept";

/// The name of the feature with [`Kind::TalkCommands`], in `hello` and `welcome`.
pub const TALK_COMMANDS: &str = "talk.commands";

/// The state of a receipt for a [`Kind::Talk`] that is written down where its reader is.
pub const STATE_KEPT: &str = "kept";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u32,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub message_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_session_id: Option<String>,
    pub sent_at: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub body: Value,
}

/// Error codes (§3.4). Stable; the text beside them may change (WR-CODE-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnsupportedVersion,
    InvalidEnvelope,
    Unauthenticated,
    NotAvailable,
    CapabilityUnavailable,
    LimitExceeded,
    TargetOffline,
    Expired,
    DuplicateMismatch,
    AdapterUnsupported,
    Internal,
    /// A newer link of the same device took over; this one is closed.
    Superseded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloBody {
    pub client_version: String,
    pub versions: Vec<u32>,
    /// What else this device can do (`remote-1` §3.9); older devices send nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// The public key of this device for this registration (`conversation-10`). One that is not
    /// valid is not taken, and the link goes on without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WelcomeBody {
    pub version: u32,
    pub server_time: String,
    pub account_id: String,
    pub device_id: String,
    /// What else the relay can do; one from before it says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptBody {
    pub message_id: String,
    pub state: String,
    /// Of a [`Kind::Talk`]: the accounts of which a device took it, and the teammates of whom
    /// none is linked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reached: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// To a sender that named [`TALK_KEPT`]: the accounts it was sent to, of which a device will
    /// say itself that it has it. They are in `reached` of a later receipt, with [`STATE_KEPT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_the_way: Vec<String>,
    /// Of a [`Kind::SealedTalk`] that may be held: the accounts for a computer of which the relay
    /// holds it. They are in neither of the two above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<String>,
    /// Those the message names who are not in the team any more: nobody waits for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// From a reader's device: the account that wrote the message, for ids are its writer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

/// The longest text of a [`TalkBody`], in bytes.
pub const LONGEST_TALK: usize = 8 * 1024;

/// What a person wrote. Its id is the envelope's `message_id`, also when it is sent again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkBody {
    pub text: String,
    /// It stands in the room of the whole team, also when it is sent again to some of them.
    pub to_all: bool,
    /// The accounts it goes to; with `to_all`, none means everybody.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// Written by the relay, never taken from the sender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<From>,
}

/// The most names in a [`TalkCommandsBody`], and the most letters of one.
pub const MOST_COMMANDS: usize = 50;
pub const LONGEST_COMMAND: usize = 32;

/// The names of all team commands that the sender's device shows now; none is a list, too. It
/// takes the place of what that device said before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkCommandsBody {
    pub names: Vec<String>,
    /// The one account it is for; `None`: every teammate. Not there for a reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// Whether `names` can stand in a [`TalkCommandsBody`]. The device that sends them, the relay and
/// the device that gets them each ask here.
pub fn are_command_names(names: &[String]) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    let fits = |n: &String| (1..=LONGEST_COMMAND).contains(&n.len()) && n.bytes().all(plain);
    names.len() <= MOST_COMMANDS && names.iter().all(fits)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentBody {
    pub account: String,
}

/// Whether at least one phone of the account of this link wants notices. Until it was said on a
/// link, none does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhonesBody {
    pub wanted: bool,
}

/// All that a device says for its owner's phones. It never gets a field that tells which agent,
/// terminal or project it is about (`notify-1` D-2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeBody {
    pub kind: NoticeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    AgentDone,
    AgentWaiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

/// A question's body. `from` is written by the relay, never taken from the sender.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionBody {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<From>,
}

/// Who sent a routed request, as the relay knows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct From {
    pub login: String,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerBody {
    pub text: String,
    /// `live_session`, `separate_call` or `owner` (conversation-1 §3.4).
    pub source: String,
}

/// A shared session in a device's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedSession {
    pub session_id: String,
    pub alias: String,
    /// What it looks after, in its owner's words: one line, at most 160 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// `busy`, `idle` or `unknown`.
    pub state: String,
    /// The shared workspace it is in: an id that says nothing about the folder. Only for a
    /// session a workspace grant reaches (`policy-2` P-6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionsBody {
    pub sessions: Vec<PublishedSession>,
    /// Sessions that had grants and are gone: their grants are void (WR-SEC-02).
    #[serde(default)]
    pub ended: Vec<String>,
}

/// The highest version both sides support (§3.5).
pub fn negotiate(client: &[u32]) -> Option<u32> {
    client
        .iter()
        .copied()
        .filter(|v| SUPPORTED.contains(v))
        .max()
}

/// Reads one envelope, refusing it before anything acts on it (WR-CODE-13).
pub fn parse(text: &str) -> Result<Envelope, ErrorCode> {
    let value: Value = serde_json::from_str(text).map_err(|_| ErrorCode::InvalidEnvelope)?;
    // The version is checked first: a newer peer may use types this build does not know.
    match value.get("version").and_then(Value::as_u64) {
        Some(v) if SUPPORTED.iter().any(|s| u64::from(*s) == v) => {}
        Some(_) => return Err(ErrorCode::UnsupportedVersion),
        None => return Err(ErrorCode::InvalidEnvelope),
    }
    let envelope: Envelope =
        serde_json::from_value(value).map_err(|_| ErrorCode::InvalidEnvelope)?;
    if envelope.message_id.trim().is_empty() || envelope.sent_at.trim().is_empty() {
        return Err(ErrorCode::InvalidEnvelope);
    }
    Ok(envelope)
}

/// What the relay does to every envelope it accepts: the sender is who the link says.
pub fn stamp_sender(envelope: &mut Envelope, account_id: &str, device_id: &str) {
    envelope.sender_account_id = Some(account_id.to_owned());
    envelope.sender_device_id = Some(device_id.to_owned());
}

/// Whether `text` is an id with `prefix`. Ids of others reach terminals and agents, so they have
/// only letters, digits, `-` and `_`.
pub fn is_id(text: &str, prefix: &str) -> bool {
    let rest = text.strip_prefix(prefix).unwrap_or_default();
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    !rest.is_empty() && text.len() <= 64 && rest.bytes().all(fits)
}

/// An envelope from the relay to a device.
pub fn from_relay(kind: Kind, message_id: String, sent_at: String, body: Value) -> Envelope {
    Envelope {
        version: VERSION,
        kind,
        message_id,
        conversation_id: None,
        request_id: None,
        grant_id: None,
        in_reply_to: None,
        team_id: None,
        sender_device_id: Some(RELAY.to_owned()),
        sender_account_id: Some(RELAY_ACCOUNT.to_owned()),
        target_session_id: None,
        sent_at,
        body,
    }
}

/// Sender ids the relay uses for its own envelopes.
pub const RELAY: &str = "relay";
pub const RELAY_ACCOUNT: &str = "acc_relay";

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn contract(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/contract/v1/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn version_1_contract_examples_parse_and_round_trip() {
        for name in [
            "hello",
            "welcome",
            "error",
            "receipt",
            "talk",
            "talk-commands",
            "present",
            "receipt-talk",
            "receipt-kept",
            "receipt-kept-told",
            "remote-switch",
            "phones",
            "notice",
        ] {
            let text = contract(name);
            let envelope = parse(&text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let again: serde_json::Value = serde_json::to_value(&envelope).unwrap();
            let original: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(again, original, "{name}");
        }
        let hello: HelloBody =
            serde_json::from_value(parse(&contract("hello")).unwrap().body).unwrap();
        assert_eq!(hello.versions, [1]);
        let error: ErrorBody =
            serde_json::from_value(parse(&contract("error")).unwrap().body).unwrap();
        assert_eq!(error.code, ErrorCode::TargetOffline);
        let talk: TalkBody =
            serde_json::from_value(parse(&contract("talk")).unwrap().body).unwrap();
        assert!(talk.to_all && talk.to.is_empty());
        let present: PresentBody =
            serde_json::from_value(parse(&contract("present")).unwrap().body).unwrap();
        assert!(is_id(&present.account, "acc_"));
    }

    /// `remote-5` AC-4.
    #[test]
    fn ac_4_the_word_about_the_switch_reads_the_same_at_both_ends() {
        let envelope = parse(&contract("remote-switch")).unwrap();
        assert_eq!(envelope.kind, Kind::RemoteSwitch);
        let body: RemoteSwitchBody = serde_json::from_value(envelope.body.clone()).unwrap();
        assert_eq!(body, RemoteSwitchBody { on: false });
        assert_eq!(serde_json::to_value(&body).unwrap(), envelope.body);
        for unsaid in ["{}", r#"{"on": null}"#, r#"{"on": "off"}"#] {
            assert!(serde_json::from_str::<RemoteSwitchBody>(unsaid).is_err());
        }
    }

    /// `notify-1` D-2: both ends read the same, and the body has the kind and nothing else.
    #[test]
    fn what_goes_to_phones_reads_the_same_at_both_ends() {
        let envelope = parse(&contract("phones")).unwrap();
        assert_eq!(envelope.kind, Kind::Phones);
        let phones: PhonesBody = serde_json::from_value(envelope.body).unwrap();
        assert!(phones.wanted);
        for unsaid in ["{}", r#"{"wanted": null}"#, r#"{"wanted": "yes"}"#] {
            assert!(serde_json::from_str::<PhonesBody>(unsaid).is_err());
        }

        let envelope = parse(&contract("notice")).unwrap();
        assert_eq!(envelope.kind, Kind::Notice);
        for (kind, word) in [
            (NoticeKind::AgentDone, "agent_done"),
            (NoticeKind::AgentWaiting, "agent_waiting"),
        ] {
            let body = serde_json::json!({ "kind": word });
            assert_eq!(serde_json::to_value(NoticeBody { kind }).unwrap(), body);
            assert_eq!(
                serde_json::from_value::<NoticeBody>(body).unwrap().kind,
                kind
            );
        }
        for unknown in ["{}", r#"{"kind": null}"#, r#"{"kind": "agent_failed"}"#] {
            assert!(serde_json::from_str::<NoticeBody>(unknown).is_err());
        }
    }

    /// `conversation-5` R-2.
    #[test]
    fn the_names_of_commands_are_few_and_short_and_have_plain_letters() {
        let body = parse(&contract("talk-commands")).unwrap().body;
        let body: TalkCommandsBody = serde_json::from_value(body).unwrap();
        assert_eq!(body.names, ["Ship-It", "review"]);
        assert_eq!(body.to.as_deref(), Some("acc_deniz"));
        assert!(serde_json::from_str::<TalkCommandsBody>("{}").is_err());

        let named = |name: &str| are_command_names(&[name.to_owned()]);
        assert!(are_command_names(&body.names) && are_command_names(&[]));
        assert!(named("r") && named("-9Z") && named(&"x".repeat(32)));
        for wrong in ["", "code review", "/review", "re_view", "gözden", "a\u{1b}"] {
            assert!(!named(wrong), "{wrong:?}");
        }
        assert!(!named(&"x".repeat(33)));
        let many = |n: usize| vec!["review".to_owned(); n];
        assert!(are_command_names(&many(50)) && !are_command_names(&many(51)));
    }

    /// The receipts of a message between people. The first example is from before them.
    #[test]
    fn a_receipt_says_who_has_a_message_and_who_is_still_to_get_it() {
        let body = |name: &str| -> ReceiptBody {
            let body = parse(&contract(name)).unwrap().body;
            let read: ReceiptBody = serde_json::from_value(body.clone()).unwrap();
            assert_eq!(serde_json::to_value(&read).unwrap(), body, "{name}");
            read
        };
        let list = |account: &str| vec![account.to_owned()];
        let sent = body("receipt-talk");
        assert_eq!(
            (sent.reached, sent.missing, sent.on_the_way, sent.gone),
            (
                list("acc_can"),
                list("acc_mert"),
                list("acc_deniz"),
                list("acc_ada")
            )
        );
        let kept = body("receipt-kept");
        assert_eq!(
            (kept.state.as_str(), kept.author.as_deref()),
            (STATE_KEPT, Some("acc_elif"))
        );
        let told = body("receipt-kept-told");
        assert_eq!(
            (told.state.as_str(), told.reached),
            (STATE_KEPT, list("acc_deniz"))
        );
        assert_eq!(body("receipt").on_the_way, Vec::<String>::new());
    }

    #[test]
    fn version_is_negotiated() {
        assert_eq!(negotiate(&[1]), Some(1));
        assert_eq!(negotiate(&[1, 2, 7]), Some(1));
        assert_eq!(negotiate(&[2]), None);
        assert_eq!(negotiate(&[]), None);
    }

    #[test]
    fn bad_envelopes_are_refused_before_anything_acts() {
        assert_eq!(parse("not json"), Err(ErrorCode::InvalidEnvelope));
        assert_eq!(
            parse(r#"{"version":1,"type":"hello","sent_at":"x"}"#),
            Err(ErrorCode::InvalidEnvelope),
            "no message_id"
        );
        assert_eq!(
            parse(r#"{"version":1,"type":"hello","message_id":"","sent_at":"x"}"#),
            Err(ErrorCode::InvalidEnvelope)
        );
        assert_eq!(
            parse(r#"{"version":1,"type":"teleport","message_id":"m","sent_at":"x"}"#),
            Err(ErrorCode::InvalidEnvelope)
        );
        assert_eq!(
            parse(r#"{"version":9,"type":"hello","message_id":"m","sent_at":"x"}"#),
            Err(ErrorCode::UnsupportedVersion)
        );
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let text = r#"{"version":1,"type":"receipt","message_id":"m","sent_at":"x","future_field":true,"body":{"message_id":"a","state":"delivered"}}"#;
        assert!(parse(text).is_ok());
    }

    #[test]
    fn server_overwrites_sender_fields() {
        let mut envelope = parse(r#"{"version":1,"type":"receipt","message_id":"m","sent_at":"x","sender_account_id":"acc_mallory","sender_device_id":"dev_fake"}"#).unwrap();
        stamp_sender(&mut envelope, "acc_elif", "dev_a");
        assert_eq!(envelope.sender_account_id.as_deref(), Some("acc_elif"));
        assert_eq!(envelope.sender_device_id.as_deref(), Some("dev_a"));
    }

    #[test]
    fn an_id_is_its_prefix_and_plain_characters() {
        for id in ["req_1", "req_0aF-b_9", &format!("req_{}", "a".repeat(60))] {
            assert!(is_id(id, "req_"), "{id}");
        }
        let long = format!("req_{}", "a".repeat(61));
        for id in [
            "req_",
            "ses_1",
            "req_1] x",
            "req_\u{1b}]0;x\u{7}",
            "req_ı",
            "",
            &long,
        ] {
            assert!(!is_id(id, "req_"), "{id:?}");
        }
    }
}
