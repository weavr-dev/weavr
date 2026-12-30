//! What one computer tells another by itself, inside a box.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use weavr_protocol::sealed::{ComputersBody, PersonComputers};

use super::who::{DeviceId, MessageId, PublicKey, says_nothing};

/// What stands in a note. Whether its writer may say it, the list of known computers decides.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Note {
    /// A message or another note arrived.
    Kept { message_id: MessageId },
    /// A person read these messages (`conversation-12` 4.4).
    Read { message_ids: Vec<MessageId> },
    /// The word of a computer about the others of its account.
    Introduction {
        /// Rises with each one from that computer.
        n: u64,
        here: Vec<Introduced>,
        gone: Vec<DeviceId>,
    },
    /// The list of an earlier computer, for a new one of the same account.
    Known { people: Vec<PersonComputers> },
    /// Of a kind that this version does not know. It cannot be locked.
    #[serde(other, skip_serializing)]
    Later,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Introduced {
    pub(crate) device: DeviceId,
    pub(crate) name: String,
    pub(crate) key: PublicKey,
}

says_nothing!(Note Introduced);

/// The most messages in one note that they were read. This version puts fewer into one.
const MOST_READ: usize = 100;
/// So long are notes about messages, in bytes, whether something arrived or was read: only the lock
/// may say which.
pub(crate) const FILLED: usize = 512;

impl Note {
    /// To how many bytes it is filled up.
    pub(super) fn fill(&self) -> usize {
        match self {
            Note::Kept { .. } | Note::Read { .. } => FILLED,
            _ => 0,
        }
    }

    /// Whether it says each thing once, and names no key that protects nothing.
    pub(super) fn is_valid(&self) -> bool {
        match self {
            Note::Kept { .. } | Note::Later => true,
            Note::Read { message_ids } => {
                let mut seen = BTreeSet::new();
                (1..=MOST_READ).contains(&message_ids.len())
                    && message_ids.iter().all(|id| seen.insert(id))
            }
            Note::Introduction { here, gone, .. } => {
                let mut seen = BTreeSet::new();
                let named = here.iter().map(|c| &c.device).chain(gone);
                named.into_iter().all(|device| seen.insert(device))
            }
            Note::Known { people } => {
                let list = ComputersBody {
                    people: people.clone(),
                    more: false,
                };
                let computers = people.iter().flat_map(|p| &p.computers);
                let mut keys = computers.filter_map(|c| c.key.as_deref());
                list.is_valid() && keys.all(|key| PublicKey::read(key).is_ok())
            }
        }
    }
}
