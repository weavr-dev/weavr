//! What teammates write to each other, locked by the computer of its writer for the computers of
//! its readers (`conversation-10` §4.2). Layout only: nothing here locks or opens anything, and
//! the relay, which passes it on, can do neither.
//!
//! Bytes are written as hexadecimal digits in small letters, so that each value has one form.
//! `is_valid` says whether a body has the right shape and keeps the limits; the side that sends
//! it, the relay and the side that gets it each ask there. Who may write to whom it cannot tell.

use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize};

use crate::is_id;

/// The name of the feature with everything here, in `hello` and `welcome`.
pub const SEALED: &str = "sealed.1";

/// The name of the feature by which the relay holds what is locked for a computer that is away, in
/// `hello` and `welcome` (`conversation-12` 3). A computer that names it takes a message that is up to
/// four days old.
pub const SEALED_HELD: &str = "sealed.held.1";

/// The most entries of a [`HeldNextBody`], and the most that the relay answers it with.
pub const MOST_DONE: usize = 50;
pub const HELD_AT_ONCE: usize = 20;

/// The bytes of a public key.
pub const TEAM_KEY: usize = 32;

/// The bytes of the box that a [`SealedTalkBody`] has for each computer: what Noise adds, the key
/// of the content and the SHA-256 of the content.
pub const TALK_BOX: usize = NOISE_ADDS + 32 + 32;

/// The most boxes in a [`SealedTalkBody`], and the most accounts it names.
pub const MOST_BOXES: usize = 100;
pub const MOST_READERS: usize = 200;

/// The most bytes of a content: the longest text, the line before it, and the seal. How long the
/// text is, only the two ends can tell.
pub const LONGEST_CONTENT: usize = crate::LONGEST_TALK + 512 + SEAL;

/// The most bytes of the message in the box of a [`SealedNoteBody`].
pub const LONGEST_NOTE: usize = 16 * 1024;

/// The most bytes of one message of a [`KeyCheckBody`].
pub const LONGEST_CHECK: usize = 256;

/// Bytes AES-GCM adds.
const SEAL: usize = 16;
/// Bytes a message of `Noise_K` adds: a one-time key and the seal.
const NOISE_ADDS: usize = 32 + SEAL;

/// The computers of the people of one team, or, in an envelope without `team_id`, those of the
/// account of this link. It is always the whole and takes the place of the one before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputersBody {
    pub people: Vec<PersonComputers>,
    /// The next envelope of this kind for the same team goes on with it. Until one comes without
    /// this, the whole is not there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonComputers {
    pub account: String,
    pub login: String,
    pub computers: Vec<ComputerKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputerKey {
    pub device: String,
    pub name: String,
    /// `null`: it has none. That is said and never left out, so that a key which was forgotten is
    /// not taken for a computer without one.
    #[serde(deserialize_with = "said")]
    pub key: Option<String>,
}

/// An `Option` that has to be there (WR-CODE-13).
fn said<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(from)
}

/// A message as its writer's computer sends it. Its id is the envelope's `message_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedTalkBody {
    /// The accounts of all readers, also in the room of the whole team.
    pub to: Vec<String>,
    pub content: String,
    /// The relay passes each to its computer, and drops one for a computer that belongs neither to
    /// an account in `to` nor to the writer.
    pub boxes: Vec<SealedBox>,
    /// The relay may hold it for those of these computers that are away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedBox {
    pub device: String,
    pub r#box: String,
}

/// The same message as one computer gets it: in the same [`crate::Kind::SealedTalk`], with its own
/// box alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedTalkRead {
    pub content: String,
    pub r#box: String,
    /// Only of what was held: how many more come after it in the same answer. After the last one the
    /// computer says with a [`HeldNextBody`] what it is done with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_left: Option<u32>,
}

/// One of the three messages with which two computers compare their keys. Passed on as it is; from
/// whom it comes says the envelope, for `device` is the computer it goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCheckBody {
    pub device: String,
    /// 1 to 3.
    pub step: u8,
    pub data: String,
}

/// Something for one other computer, which the box holds itself. Passed on as [`KeyCheckBody`] is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedNoteBody {
    pub device: String,
    pub r#box: String,
    /// The earlier registration of the same computer whose key locked it (K-3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// As in a [`SealedTalkBody`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
    /// As in a [`SealedTalkRead`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_left: Option<u32>,
}

/// What a computer is done with, of what the relay held for it: it is deleted there. The relay
/// answers with the next of these envelopes, as they were sent, or with nothing if there is no more.
/// A computer asks for the first ones by naming nothing, once it has the lists of people and keys.
/// What it leaves out comes again on its next link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldNextBody {
    pub done: Vec<Held>,
}

/// Ids are their writer's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Held {
    pub author: String,
    pub message_id: String,
}

/// Whether `text` is the form of a public key. Whether it is one of the few that protect nothing,
/// only somebody who computes with it can tell.
pub fn is_team_key(text: &str) -> bool {
    has_bytes(text, TEAM_KEY, TEAM_KEY)
}

/// Whether `text` stands for `least` to `most` bytes.
fn has_bytes(text: &str, least: usize, most: usize) -> bool {
    let digit = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    let (bytes, half) = (text.len() / 2, text.len() % 2);
    half == 0 && (least..=most).contains(&bytes) && text.bytes().all(digit)
}

/// Whether these are ids with `prefix`, none of them twice.
fn are_ids<'a>(ids: impl IntoIterator<Item = &'a String>, prefix: &str) -> bool {
    let mut seen = BTreeSet::new();
    ids.into_iter()
        .all(|id| is_id(id, prefix) && seen.insert(id))
}

impl ComputersBody {
    /// Each account and each computer stands there once. Of one envelope: what is there twice in
    /// two that belong together, only who joins them can see.
    pub fn is_valid(&self) -> bool {
        let computers = || self.people.iter().flat_map(|p| &p.computers);
        let mut keys = computers().filter_map(|c| c.key.as_deref());
        are_ids(self.people.iter().map(|p| &p.account), "acc_")
            && are_ids(computers().map(|c| &c.device), "dev_")
            && keys.all(is_team_key)
    }
}

impl SealedTalkBody {
    pub fn is_valid(&self) -> bool {
        (1..=MOST_READERS).contains(&self.to.len())
            && are_ids(&self.to, "acc_")
            && (1..=MOST_BOXES).contains(&self.boxes.len())
            && are_ids(self.boxes.iter().map(|b| &b.device), "dev_")
            && self.boxes.iter().all(|b| is_talk_box(&b.r#box))
            && is_content(&self.content)
    }
}

impl SealedTalkRead {
    pub fn is_valid(&self) -> bool {
        is_content(&self.content) && is_talk_box(&self.r#box)
    }
}

fn is_content(text: &str) -> bool {
    has_bytes(text, SEAL + 1, LONGEST_CONTENT)
}

fn is_talk_box(text: &str) -> bool {
    has_bytes(text, TALK_BOX, TALK_BOX)
}

impl KeyCheckBody {
    pub fn is_valid(&self) -> bool {
        is_id(&self.device, "dev_")
            && (1..=3).contains(&self.step)
            && has_bytes(&self.data, 1, LONGEST_CHECK)
    }
}

impl HeldNextBody {
    pub fn is_valid(&self) -> bool {
        let mut seen = BTreeSet::new();
        let one = |held: &Held| is_id(&held.author, "acc_") && is_id(&held.message_id, "msg_");
        self.done.len() <= MOST_DONE && self.done.iter().all(|held| one(held) && seen.insert(held))
    }
}

impl SealedNoteBody {
    pub fn is_valid(&self) -> bool {
        is_id(&self.device, "dev_")
            && has_bytes(&self.r#box, NOISE_ADDS + 1, NOISE_ADDS + LONGEST_NOTE)
            && self.by.as_deref().is_none_or(|by| is_id(by, "dev_"))
    }
}

/// Why a message does not leave, or waits, as the computer of its writer tells its surfaces
/// (§4.3). These never stand in an `error` envelope. There, what is not valid is
/// `invalid_envelope`; a message to a team its writer is not in, and a note or a check for a
/// computer they may not reach, is `not_available`. A box for a computer that belongs neither to
/// an account in `to` nor to the writer is no error: the relay drops that box alone, and answers
/// with the receipt also where none is left (R-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSealed {
    /// The secure store does not answer.
    KeyUnreadable,
    /// It has no key for this registration any more: a new login is needed.
    KeyLost,
    /// The list of known computers cannot be read.
    ListUnreadable,
    /// This system keeps no key, and its person has another computer that does.
    NotSentHere,
    /// This system keeps no key, and the last day is over.
    NoKeyHere,
    /// The relay does not name [`SEALED`], and a key of a reader is known.
    ServerTooOld,
    /// All computers of this person wait for a confirmation.
    NotConfirmed,
    /// The last day is over, and this person has no computer with a key.
    ReaderTooOld,
    /// More than [`MOST_BOXES`] computers would have to read it.
    TooManyComputers,
}

impl NotSealed {
    pub fn as_str(self) -> &'static str {
        match self {
            NotSealed::KeyUnreadable => "key_unreadable",
            NotSealed::KeyLost => "key_lost",
            NotSealed::ListUnreadable => "list_unreadable",
            NotSealed::NotSentHere => "not_sent_here",
            NotSealed::NoKeyHere => "no_key_here",
            NotSealed::ServerTooOld => "server_too_old",
            NotSealed::NotConfirmed => "not_confirmed",
            NotSealed::ReaderTooOld => "reader_too_old",
            NotSealed::TooManyComputers => "too_many_computers",
        }
    }
}
