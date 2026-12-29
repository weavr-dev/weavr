//! Computers, their ids and their keys. Each type is made in one place, which refuses what does
//! not fit, so whoever has one need not ask again.

use serde::{Deserialize, Serialize};
use weavr_protocol::is_id;
use weavr_protocol::sealed::is_team_key;

use crate::exchange::{public_of, weak};

/// No id, key or code of the right form, or a key that protects nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not valid")]
pub(crate) struct NotValid;

/// Ids that cannot stand in each other's place. None has a line end in it: in a prologue it would
/// run into the next.
macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident $prefix:literal)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub(crate) struct $name(String);

        impl $name {
            pub(crate) fn read(text: &str) -> Result<Self, NotValid> {
                Self::try_from(text.to_owned())
            }

            pub(crate) fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = NotValid;

            fn try_from(text: String) -> Result<Self, NotValid> {
                if is_id(&text, $prefix) { Ok($name(text)) } else { Err(NotValid) }
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }
    )*};
}

ids! {
    AccountId "acc_"
    DeviceId "dev_"
    TeamId "team_"
    /// Of an envelope.
    MessageId "msg_"
}

/// `Debug` without what is inside (WR-SEC-07).
macro_rules! says_nothing {
    ($($name:ident)*) => {$(
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "(..)"))
            }
        }
    )*};
}
pub(super) use says_nothing;

/// Bytes that are overwritten when they are dropped. They stay in one place in the memory, so
/// that moving the value leaves none behind. As far as that goes without code of the kind that
/// WR-RS-08 forbids; the copies `snow` makes while it works are not overwritten.
pub(super) struct Hidden<const N: usize>(Box<[u8; N]>);

impl<const N: usize> Hidden<N> {
    pub(super) fn empty() -> Self {
        Hidden(Box::new([0; N]))
    }

    /// From the operating system's random source.
    pub(super) fn random() -> Option<Self> {
        let mut hidden = Hidden::empty();
        getrandom::fill(hidden.bytes_mut()).ok()?;
        Some(hidden)
    }

    pub(super) fn bytes(&self) -> &[u8; N] {
        &self.0
    }

    pub(super) fn bytes_mut(&mut self) -> &mut [u8; N] {
        &mut self.0
    }
}

impl<const N: usize> Drop for Hidden<N> {
    fn drop(&mut self) {
        overwrite(self.bytes_mut());
    }
}

pub(super) fn overwrite(bytes: &mut [u8]) {
    bytes.fill(0);
    // Nobody reads them again, which would be a reason to leave the line above out.
    std::hint::black_box(bytes);
}

/// The public key of a computer. There is none with which every exchange gives zero: whoever
/// learns, locks for or opens from one has it from here.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct PublicKey([u8; 32]);

impl PublicKey {
    /// As it stands in an envelope.
    pub(crate) fn read(text: &str) -> Result<Self, NotValid> {
        let bytes = Some(text).filter(|t| is_team_key(t)).and_then(unhex);
        let bytes = bytes.and_then(|b| b.try_into().ok()).ok_or(NotValid)?;
        PublicKey::checked(bytes)
    }

    fn checked(bytes: [u8; 32]) -> Result<Self, NotValid> {
        if weak(&bytes) {
            return Err(NotValid);
        }
        Ok(PublicKey(bytes))
    }

    pub(super) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl TryFrom<String> for PublicKey {
    type Error = NotValid;

    fn try_from(text: String) -> Result<Self, NotValid> {
        PublicKey::read(&text)
    }
}

impl From<PublicKey> for String {
    fn from(key: PublicKey) -> String {
        hex(&key.0)
    }
}

/// The key of this computer for one registration. It has no `Clone`.
pub(crate) struct TeamKey {
    private: Hidden<32>,
    public: PublicKey,
}

impl TeamKey {
    /// A new one, from the operating system's random source.
    pub(crate) fn generate() -> Result<Self, NotValid> {
        TeamKey::of(Hidden::random().ok_or(NotValid)?)
    }

    /// The one kept in the secure store.
    pub(crate) fn from_private(private: &[u8; 32]) -> Result<Self, NotValid> {
        let mut own = Hidden::empty();
        own.bytes_mut().copy_from_slice(private);
        TeamKey::of(own)
    }

    fn of(private: Hidden<32>) -> Result<Self, NotValid> {
        let public = PublicKey::checked(public_of(private.bytes()).ok_or(NotValid)?)?;
        Ok(TeamKey { private, public })
    }

    pub(crate) fn public(&self) -> &PublicKey {
        &self.public
    }

    /// For the lock and the secure store.
    pub(crate) fn private(&self) -> &[u8; 32] {
        self.private.bytes()
    }
}

says_nothing!(PublicKey TeamKey);

/// Which computer, and whose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Computer {
    pub(crate) account: AccountId,
    pub(crate) device: DeviceId,
}

/// This computer, for one of its accounts. To introduce the next registration (K-3) it is the
/// earlier one, with the key of that.
#[derive(Debug)]
pub(crate) struct Here {
    pub(crate) computer: Computer,
    pub(crate) key: TeamKey,
}

/// Another computer, with the key that the list here has for it. Never with one that came with
/// what is to be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct There {
    pub(crate) computer: Computer,
    pub(crate) key: PublicKey,
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes that [`hex`] wrote this way, and no other way.
pub(super) fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let bytes = pairs
        .iter()
        .map(|[a, b]| Some(digit(*a)? << 4 | digit(*b)?));
    bytes.collect::<Option<_>>().filter(|_| rest.is_empty())
}
