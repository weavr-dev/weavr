//! What teammates write to each other, locked by the computer of its writer for the computers of
//! its readers (`conversation-10` §4.1, ADR-0028).
//!
//! [`Here`] is this computer with its own key, [`There`] another one with the key that the list
//! of known computers has for it. Whatever is locked or opened says from which to which, so
//! neither can be taken for the other. What does not open gives [`NotOpened`] and no reason.
//!
//! Knows neither the disk, the network nor the clock. Left to whoever calls it: which computers
//! are known, that an id comes once, that the clocks agree, and how long a code lives.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the parts of `conversation-10` that call it come after it"
    )
)]

mod check;
mod lock;
mod note;
mod who;

#[cfg(test)]
mod tests;

#[cfg_attr(not(test), expect(unused_imports, reason = "as above"))]
pub(crate) use {
    check::{Code, NotCompared, Showing, Typing},
    lock::{About, LockedTalk, NotLocked, NotOpened, Room, Talk},
    note::{Introduced, Note},
    who::{
        AccountId, Computer, DeviceId, Here, MessageId, NotValid, PublicKey, TeamId, TeamKey, There,
    },
};
