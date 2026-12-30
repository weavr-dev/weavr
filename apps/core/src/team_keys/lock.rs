//! The box, the content and the note: `Noise_K` from the key of the writer's computer to that of
//! a reader's, revision 34 of the framework, as `snow` has it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use snow::params::CipherChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::types::Cipher;
use weavr_protocol::LONGEST_TALK;
use weavr_protocol::sealed::{LONGEST_NOTE, MOST_BOXES, SealedBox, SealedTalkRead, TALK_BOX};
use weavr_types::{iso8601_utc, ms_of_iso8601};

use super::note::Note;
use super::who::{
    AccountId, Computer, Here, Hidden, MessageId, PublicKey, TeamId, TeamKey, There, hex,
    says_nothing, unhex,
};
use crate::exchange::weak;

/// This version of the lock. Another one has another name here.
pub(super) const LOCK: &str = "weavr-team/1";
const BOX_PROTOCOL: &str = "Noise_K_25519_AESGCM_SHA256";
/// Bytes AES-GCM adds.
pub(super) const SEAL: usize = 16;
/// What is in the box of a message: the key of the content and the SHA-256 of the locked content.
const INSIDE: usize = 32 + 32;
/// Bytes a box adds to what is in it: a one-time key and the seal.
const BOX_ADDS: usize = 32 + SEAL;
const _: () = assert!(TALK_BOX == INSIDE + BOX_ADDS);

/// Why something was not locked. For this computer only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NotLocked {
    /// Nobody, one computer twice, this one itself, or one that a message to one person is not for.
    #[error("it cannot be locked for these computers")]
    Readers,
    #[error("too many computers would have to read it")]
    TooManyComputers,
    #[error("it is too long")]
    TooLong,
    #[error("the note says something twice, or is of no kind that is known here")]
    Note,
    #[error("the encryption could not be set up")]
    Setup,
}

/// It was not locked by that computer for this one, for this envelope, or somebody changed it.
/// Which of these is not said: the other side could learn from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("it does not open")]
pub(crate) struct NotOpened;

/// The envelope that something stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct About {
    /// `None`: it belongs to no team, as between two computers of one account.
    pub(crate) team: Option<TeamId>,
    pub(crate) message: MessageId,
}

/// Where a message stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Room {
    Everyone,
    /// The room of its writer and this one person, its reader.
    With(AccountId),
}

/// What a person wrote. Times are milliseconds since the Unix epoch, carried in whole seconds.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Talk {
    pub(crate) room: Room,
    pub(crate) written_at: i64,
    pub(crate) locked_at: i64,
    /// Its writer wants to know when it was read (`conversation-12` 4.4).
    pub(crate) asks_read: bool,
    pub(crate) text: String,
}

/// A message as it stands in a `sealed_talk`, for the server to pass on.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LockedTalk {
    pub(crate) content: String,
    pub(crate) boxes: Vec<SealedBox>,
}

says_nothing!(Talk LockedTalk);

/// The line before the text.
#[derive(Serialize, Deserialize)]
struct Line {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    to_all: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<AccountId>,
    written_at: String,
    locked_at: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    asks_read: bool,
}

/// Where random bytes come from. In a program there is only one way; a test can fix them.
pub(super) enum Chance {
    System,
    #[cfg(test)]
    Fixed {
        content: [u8; 32],
        /// Of the first box, the second and so on.
        one_time: Vec<[u8; 32]>,
    },
}

impl Chance {
    fn content_key(&self) -> Result<Hidden<32>, NotLocked> {
        match self {
            Chance::System => Hidden::random().ok_or(NotLocked::Setup),
            #[cfg(test)]
            Chance::Fixed { content, .. } => {
                let mut key = Hidden::empty();
                key.bytes_mut().copy_from_slice(content);
                Ok(key)
            }
        }
    }

    /// `snow` makes a new one-time key for each handshake; only a test gives it one.
    pub(super) fn tune<'a>(&'a self, builder: snow::Builder<'a>, _at: usize) -> snow::Builder<'a> {
        match self {
            Chance::System => builder,
            #[cfg(test)]
            Chance::Fixed { one_time, .. } => {
                builder.fixed_ephemeral_key_for_testing_only(&one_time[_at])
            }
        }
    }
}

/// What a box is for. One for the other purpose does not open.
#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Talk,
    Note,
}

/// What both ends have to agree on before a box opens. The ids are checked ones.
pub(super) fn prologue(
    purpose: Purpose,
    about: &About,
    writer: &Computer,
    reader: &Computer,
) -> Vec<u8> {
    let purpose = match purpose {
        Purpose::Talk => "talk",
        Purpose::Note => "note",
    };
    let team = about.team.as_ref().map_or("-", TeamId::as_str);
    let parts = [
        LOCK,
        purpose,
        team,
        writer.account.as_str(),
        writer.device.as_str(),
        reader.account.as_str(),
        reader.device.as_str(),
        about.message.as_str(),
    ];
    parts.join("\n").into_bytes()
}

/// One message of `Noise_K`. `at`: which box of a message this is.
pub(super) fn lock_box(
    own: &TeamKey,
    to: &PublicKey,
    prologue: &[u8],
    inside: &[u8],
    (chance, at): (&Chance, usize),
) -> Result<Vec<u8>, NotLocked> {
    let lock = || {
        let builder = snow::Builder::new(BOX_PROTOCOL.parse()?)
            .prologue(prologue)?
            .local_private_key(own.private())?
            .remote_public_key(to.bytes())?;
        let mut state = chance.tune(builder, at).build_initiator()?;
        let mut locked = vec![0; BOX_ADDS + inside.len()];
        let n = state.write_message(inside, &mut locked)?;
        locked.truncate(n);
        Ok(locked)
    };
    lock().map_err(|_: snow::Error| NotLocked::Setup)
}

/// Puts what is in a box into `inside` and gives its length.
pub(super) fn open_box(
    own: &TeamKey,
    from: &PublicKey,
    prologue: &[u8],
    locked: &[u8],
    inside: &mut [u8],
) -> Result<usize, NotOpened> {
    // It starts with the one-time public key. `snow` would go on with one that protects nothing.
    if locked.first_chunk().is_none_or(weak) {
        return Err(NotOpened);
    }
    let mut open = || {
        snow::Builder::new(BOX_PROTOCOL.parse()?)
            .prologue(prologue)?
            .local_private_key(own.private())?
            .remote_public_key(from.bytes())?
            .build_responder()?
            .read_message(locked, inside)
    };
    open().map_err(|_: snow::Error| NotOpened)
}

/// AES-256-GCM as `snow` has it: its number 0 is a nonce of 12 zero bytes.
fn content_cipher(key: &[u8; 32]) -> Option<Box<dyn Cipher>> {
    let mut cipher = DefaultResolver.resolve_cipher(&CipherChoice::AESGCM)?;
    cipher.set(key);
    Some(cipher)
}

/// The locked content of a message. The key is for this one only, so the nonce can be zero.
pub(super) fn seal_content(key: &[u8; 32], inside: &[u8]) -> Result<Vec<u8>, NotLocked> {
    let cipher = content_cipher(key).ok_or(NotLocked::Setup)?;
    let mut content = vec![0; inside.len() + SEAL];
    cipher.encrypt(0, &[], inside, &mut content);
    Ok(content)
}

fn open_content(key: &[u8; 32], content: &[u8]) -> Result<Vec<u8>, NotOpened> {
    let cipher = content_cipher(key).ok_or(NotOpened)?;
    let mut inside = vec![0; content.len().checked_sub(SEAL).ok_or(NotOpened)?];
    let opened = cipher.decrypt(0, &[], content, &mut inside);
    opened.map(|_| inside).map_err(|_| NotOpened)
}

impl Talk {
    fn to_bytes(&self) -> Result<Vec<u8>, NotLocked> {
        if self.text.len() > LONGEST_TALK {
            return Err(NotLocked::TooLong);
        }
        let to = match &self.room {
            Room::Everyone => None,
            Room::With(account) => Some(account.clone()),
        };
        let line = Line {
            to_all: to.is_none(),
            to,
            written_at: iso8601_utc(self.written_at),
            locked_at: iso8601_utc(self.locked_at),
            asks_read: self.asks_read,
        };
        let mut inside = serde_json::to_vec(&line).map_err(|_| NotLocked::Setup)?;
        inside.push(b'\n');
        inside.extend_from_slice(self.text.as_bytes());
        Ok(inside)
    }

    fn from_bytes(inside: Vec<u8>) -> Option<Self> {
        let inside = String::from_utf8(inside).ok()?;
        let (line, text) = inside.split_once('\n')?;
        let line: Line = serde_json::from_str(line).ok()?;
        let room = match (line.to_all, line.to) {
            (true, None) => Room::Everyone,
            (false, Some(account)) => Room::With(account),
            _ => return None,
        };
        let talk = Talk {
            room,
            written_at: ms_of_iso8601(&line.written_at)?,
            locked_at: ms_of_iso8601(&line.locked_at)?,
            asks_read: line.asks_read,
            text: text.to_owned(),
        };
        (text.len() <= LONGEST_TALK).then_some(talk)
    }

    /// Whether it may go from the account `writer` to a computer of the account `reader` (M-3).
    fn is_between(&self, writer: &AccountId, reader: &AccountId) -> bool {
        match &self.room {
            Room::Everyone => true,
            Room::With(account) => account == reader || writer == reader,
        }
    }
}

impl Here {
    /// Locks a message for all of `readers`, with a new key each time.
    pub(crate) fn lock_talk(
        &self,
        about: &About,
        readers: &[There],
        talk: &Talk,
    ) -> Result<LockedTalk, NotLocked> {
        self.lock_talk_by(about, readers, talk, &Chance::System)
    }

    pub(super) fn lock_talk_by(
        &self,
        about: &About,
        readers: &[There],
        talk: &Talk,
        chance: &Chance,
    ) -> Result<LockedTalk, NotLocked> {
        if readers.len() > MOST_BOXES {
            return Err(NotLocked::TooManyComputers);
        }
        let mut seen = BTreeSet::from([&self.computer.device]);
        let once = readers.iter().all(|r| seen.insert(&r.computer.device));
        let own = &self.computer.account;
        let meant = |r: &There| talk.is_between(own, &r.computer.account);
        if readers.is_empty() || !once || !readers.iter().all(meant) {
            return Err(NotLocked::Readers);
        }
        let key = chance.content_key()?;
        let content = seal_content(key.bytes(), &talk.to_bytes()?)?;
        let mut inside = Hidden::<INSIDE>::empty();
        inside.bytes_mut()[..32].copy_from_slice(key.bytes());
        inside.bytes_mut()[32..].copy_from_slice(&Sha256::digest(&content));
        let lock = |(at, reader): (usize, &There)| {
            let named = prologue(Purpose::Talk, about, &self.computer, &reader.computer);
            let locked = lock_box(&self.key, &reader.key, &named, inside.bytes(), (chance, at))?;
            Ok(SealedBox {
                device: reader.computer.device.as_str().to_owned(),
                r#box: hex(&locked),
            })
        };
        Ok(LockedTalk {
            content: hex(&content),
            boxes: readers
                .iter()
                .enumerate()
                .map(lock)
                .collect::<Result<_, _>>()?,
        })
    }

    /// Opens a message that `from` locked for this computer.
    pub(crate) fn open_talk(
        &self,
        about: &About,
        from: &There,
        read: &SealedTalkRead,
    ) -> Result<Talk, NotOpened> {
        // A box of any other length than that of a message ends here, too.
        if !read.is_valid() {
            return Err(NotOpened);
        }
        let locked = unhex(&read.r#box).ok_or(NotOpened)?;
        let content = unhex(&read.content).ok_or(NotOpened)?;
        let named = prologue(Purpose::Talk, about, &from.computer, &self.computer);
        let mut inside = Hidden::<INSIDE>::empty();
        open_box(&self.key, &from.key, &named, &locked, inside.bytes_mut())?;
        let (key, digest) = inside.bytes().split_first_chunk().ok_or(NotOpened)?;
        // Every reader has the key of the content, so only this says that it is the writer's.
        if Sha256::digest(&content)[..] != *digest {
            return Err(NotOpened);
        }
        let talk = Talk::from_bytes(open_content(key, &content)?).ok_or(NotOpened)?;
        let meant = talk.is_between(&from.computer.account, &self.computer.account);
        meant.then_some(talk).ok_or(NotOpened)
    }

    /// Locks a note for one other computer; what it gives is the `box` of a `sealed_note`.
    pub(crate) fn lock_note(
        &self,
        about: &About,
        to: &There,
        note: &Note,
    ) -> Result<String, NotLocked> {
        self.lock_filled(about, to, note, note.fill(), &Chance::System)
    }

    /// As it stands, without anything to fill it up.
    #[cfg(test)]
    pub(super) fn lock_note_by(
        &self,
        about: &About,
        to: &There,
        note: &Note,
        chance: &Chance,
    ) -> Result<String, NotLocked> {
        self.lock_filled(about, to, note, 0, chance)
    }

    fn lock_filled(
        &self,
        about: &About,
        to: &There,
        note: &Note,
        fill: usize,
        chance: &Chance,
    ) -> Result<String, NotLocked> {
        if to.computer.device == self.computer.device {
            return Err(NotLocked::Readers);
        }
        let mut inside = serde_json::to_vec(note).map_err(|_| NotLocked::Note)?;
        // Blanks behind it are read by every version, and mean nothing.
        inside.resize(inside.len().max(fill), b' ');
        if !note.is_valid() {
            return Err(NotLocked::Note);
        }
        if inside.len() > LONGEST_NOTE {
            return Err(NotLocked::TooLong);
        }
        let named = prologue(Purpose::Note, about, &self.computer, &to.computer);
        lock_box(&self.key, &to.key, &named, &inside, (chance, 0)).map(|locked| hex(&locked))
    }

    /// Opens a note that `from` locked for this computer.
    pub(crate) fn open_note(
        &self,
        about: &About,
        from: &There,
        locked: &str,
    ) -> Result<Note, NotOpened> {
        if locked.len() > 2 * (BOX_ADDS + LONGEST_NOTE) {
            return Err(NotOpened);
        }
        let locked = unhex(locked).ok_or(NotOpened)?;
        let named = prologue(Purpose::Note, about, &from.computer, &self.computer);
        let mut inside = vec![0; locked.len()];
        let n = open_box(&self.key, &from.key, &named, &locked, &mut inside)?;
        let note: Note = serde_json::from_slice(&inside[..n]).map_err(|_| NotOpened)?;
        note.is_valid().then_some(note).ok_or(NotOpened)
    }
}
