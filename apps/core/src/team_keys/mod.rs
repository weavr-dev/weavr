//! What teammates write to each other, locked by the computer of its writer for the computers of
//! its readers (`conversation-10`, ADR-0028): the lock (§4.1), the key of this computer (§3.1) and
//! the list of the others that are known (§3.2).
//!
//! [`Here`] is this computer with its own key, [`There`] another one with the key that the list
//! of known computers has for it. Whatever is locked or opened says from which to which, so
//! neither can be taken for the other. What does not open gives [`NotOpened`] and no reason.
//!
//! The lock knows neither the disk, the network nor the clock. Left to whoever calls it: which
//! computers are known, that an id comes once, that the clocks agree, and how long a code lives.
//! [`Keeper`] and [`Keys`] answer the first of these, from the secure store and one file.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the parts of `conversation-10` that call it come after it"
    )
)]

mod check;
mod joining;
mod key;
mod known;
mod lock;
mod named;
mod note;
mod shown;
mod who;
mod word;

#[cfg(test)]
mod tests;

pub(crate) use {
    joining::Moment,
    key::{Keeper, Own},
    known::{Doubt, Known, KnownComputer, Person, Way as KnownWay},
    named::Keys,
};

#[cfg(test)]
pub(crate) use known::while_nobody_else;

#[cfg_attr(not(test), expect(unused_imports, reason = "as above"))]
pub(crate) use {
    check::{Code, NotCompared, Showing, Typing},
    lock::{About, LockedTalk, NotLocked, NotOpened, Room, Talk},
    note::{Introduced, Note},
    who::{
        AccountId, Computer, DeviceId, Here, MessageId, NotValid, PublicKey, TeamId, TeamKey, There,
    },
};
