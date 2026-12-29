//! The keys with which the computers of a team lock what they write to each other, and which
//! computers are known (`conversation-10`). Only in a build with `lock-messages`.

mod key;
mod known;
mod named;

pub(crate) use key::Keeper;
pub(crate) use named::Keys;
