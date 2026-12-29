//! Two computers compare their keys by a code that a person carries from one to the other
//! (`conversation-10` N-5, N-6): the three messages of `Noise_XXpsk0`. The one at which the code
//! is typed begins.
//!
//! Each side compares the key it received with the one its list has. A side that was told `Ok`
//! knows that the key in its own list is right, and nothing of what the other one found.

use sha2::{Digest, Sha256};
use weavr_protocol::remote::parse_pair_code;
use weavr_protocol::sealed::LONGEST_CHECK;

use super::lock::{Chance, LOCK, NotLocked, SEAL};
use super::who::{Computer, Here, Hidden, NotValid, PublicKey, There, hex, says_nothing, unhex};
use crate::exchange::weak;

const CHECK_PROTOCOL: &str = "Noise_XXpsk0_25519_AESGCM_SHA256";

/// The sixteen characters. How long they live and how often they may be tried is up to whoever
/// shows them.
pub(crate) struct Code(Hidden<16>);

impl Code {
    /// As a person types it: any case, with spaces or dashes.
    pub(crate) fn read(text: &str) -> Result<Self, NotValid> {
        let code = parse_pair_code(text).ok_or(NotValid)?;
        let mut own = Hidden::empty();
        own.bytes_mut().copy_from_slice(&code);
        Ok(Code(own))
    }

    /// The pre-shared key it stands for.
    pub(super) fn key(&self) -> Hidden<32> {
        let mut hash = Sha256::new();
        hash.update(LOCK);
        hash.update(b" code\n");
        hash.update(self.0.bytes());
        let mut key = Hidden::empty();
        key.bytes_mut().copy_from_slice(&hash.finalize());
        key
    }
}

/// Why two computers have not compared. For the person at this one; the other gets no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NotCompared {
    #[error("the code or a message of the other computer is not right")]
    Failed,
    /// The code was right, so this is the key of the computer that has it, and the list here has
    /// another one: somebody stands between the two.
    #[error("the key of the other computer is not the one known here")]
    OtherKey,
}

/// The computer at which the code is typed, after the first message.
pub(crate) struct Typing(Side);

/// The computer that shows the code, after the second message.
pub(crate) struct Showing(Side);

says_nothing!(Code Typing Showing);

/// What both ends have to agree on: which two computers, first the one at which the code is typed.
pub(super) fn prologue(typed: &Computer, shown: &Computer) -> Vec<u8> {
    let parts = [
        LOCK,
        "check",
        typed.account.as_str(),
        typed.device.as_str(),
        shown.account.as_str(),
        shown.device.as_str(),
    ];
    parts.join("\n").into_bytes()
}

struct Side {
    state: Box<snow::HandshakeState>,
    /// The key that the list here has for the other computer.
    listed: PublicKey,
}

impl Side {
    fn begin(
        here: &Here,
        there: &There,
        code: &Code,
        types: bool,
        chance: &Chance,
    ) -> Result<Side, snow::Error> {
        let named = if types {
            prologue(&here.computer, &there.computer)
        } else {
            prologue(&there.computer, &here.computer)
        };
        let key = code.key();
        let builder = snow::Builder::new(CHECK_PROTOCOL.parse()?)
            .prologue(&named)?
            .local_private_key(here.key.private())?
            .psk(0, key.bytes())?;
        let builder = chance.tune(builder, 0);
        let state = if types {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        Ok(Side {
            state: Box::new(state),
            listed: there.key.clone(),
        })
    }

    /// The next message of this side. None of them carries anything.
    fn write(&mut self) -> Result<String, snow::Error> {
        // Two keys and two seals at most.
        let mut message = [0; 2 * (32 + SEAL)];
        let n = self.state.write_message(&[], &mut message)?;
        Ok(hex(&message[..n]))
    }

    fn read(&mut self, data: &str) -> Result<(), NotCompared> {
        let message = unhex(data).filter(|m| m.len() <= LONGEST_CHECK);
        let message = message.ok_or(NotCompared::Failed)?;
        let mut inside = vec![0; message.len()];
        match self.state.read_message(&message, &mut inside) {
            Ok(0) => Ok(()),
            _ => Err(NotCompared::Failed),
        }
    }

    /// Whether the key that came is the one of the list.
    fn compare(&self) -> Result<(), NotCompared> {
        match self.state.get_remote_static() {
            Some(key) if key == self.listed.bytes() => Ok(()),
            Some(_) => Err(NotCompared::OtherKey),
            None => Err(NotCompared::Failed),
        }
    }
}

/// The first and the second message start with a one-time public key. `snow` would go on with
/// one that protects nothing.
fn starts_well(data: &str) -> Result<(), NotCompared> {
    let message = unhex(data).ok_or(NotCompared::Failed)?;
    if message.first_chunk().is_none_or(weak) {
        return Err(NotCompared::Failed);
    }
    Ok(())
}

impl Typing {
    /// Gives the first message.
    pub(crate) fn begin(
        here: &Here,
        there: &There,
        code: &Code,
    ) -> Result<(String, Typing), NotLocked> {
        Typing::begin_by(here, there, code, &Chance::System)
    }

    pub(super) fn begin_by(
        here: &Here,
        there: &There,
        code: &Code,
        chance: &Chance,
    ) -> Result<(String, Typing), NotLocked> {
        let begin = || {
            let mut side = Side::begin(here, there, code, true, chance)?;
            Ok((side.write()?, Typing(side)))
        };
        begin().map_err(|_: snow::Error| NotLocked::Setup)
    }

    /// Takes the second message. If the key in it is the one of the list, the two have compared
    /// as far as this side goes, and the third message, which this gives, goes to the other one.
    pub(crate) fn finish(mut self, second: &str) -> Result<String, NotCompared> {
        starts_well(second)?;
        self.0.read(second)?;
        self.0.compare()?;
        self.0.write().map_err(|_| NotCompared::Failed)
    }
}

impl Showing {
    /// Takes the first message and gives the second. If it fails, somebody tried the code.
    pub(crate) fn answer(
        here: &Here,
        there: &There,
        code: &Code,
        first: &str,
    ) -> Result<(String, Showing), NotCompared> {
        Showing::answer_by(here, there, code, first, &Chance::System)
    }

    pub(super) fn answer_by(
        here: &Here,
        there: &There,
        code: &Code,
        first: &str,
        chance: &Chance,
    ) -> Result<(String, Showing), NotCompared> {
        starts_well(first)?;
        let side = Side::begin(here, there, code, false, chance);
        let mut side = side.map_err(|_| NotCompared::Failed)?;
        side.read(first)?;
        let second = side.write().map_err(|_| NotCompared::Failed)?;
        Ok((second, Showing(side)))
    }

    /// Takes the third message. `Ok`: the key in it is the one of the list.
    pub(crate) fn finish(mut self, third: &str) -> Result<(), NotCompared> {
        self.0.read(third)?;
        self.0.compare()
    }
}
