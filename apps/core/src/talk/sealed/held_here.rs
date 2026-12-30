//! What waited at the server for this computer (`conversation-12` 3.2): it asks for it once it knows who
//! is who, and says what it is done with. Only then the server deletes it.

use serde_json::json;
use weavr_client::now_ms;
use weavr_protocol::sealed::{Held, HeldNextBody, MOST_DONE};
use weavr_protocol::{Envelope, Kind};

use super::super::{Talk, from_here, held};
use super::Sealing;

/// What became of something that came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Came {
    /// This computer has it, or can never take it.
    Done,
    /// Not now. It comes again on the next link.
    NotYet,
}

impl Sealing {
    pub fn does_hold(&self) -> bool {
        held(&self.holds).does
    }
}

#[cfg(test)]
impl Talk {
    /// Whether the relay of this link holds what is for a computer that is away.
    pub(crate) fn is_held_for_others(&self) -> bool {
        self.seal.as_ref().is_some_and(Sealing::does_hold)
    }
}

impl Talk {
    /// Asks for what waits, once on a link and not before the server named one's own computers. `now`:
    /// also if it named no team yet; what comes from somebody who is not named then waits a moment.
    pub(in crate::talk) fn ask_for_held(&self, now: bool) {
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return;
        };
        let Ok(look) = seal.look(&me) else { return };
        let mut teams = look.known.people.iter().flat_map(|p| p.teams.keys());
        let is_told = seal.is_told_own() && (now || teams.any(|team| seal.is_told(team.as_ref())));
        {
            let mut holds = held(&seal.holds);
            if !holds.does || holds.asked || !is_told {
                return;
            }
            holds.asked = true;
        }
        self.next_held(&me.account_id, Vec::new());
    }

    /// One of what was held came to its end here. `left`: how many come after it in this answer; `None`:
    /// it did not wait at the server.
    pub(super) fn held_came(&self, e: &Envelope, left: Option<u32>, came: Came) {
        let (Some(seal), Some(left), Some(me)) = (&self.seal, left, self.account()) else {
            return;
        };
        let done = {
            let mut holds = held(&seal.holds);
            let author = e.sender_account_id.clone();
            if let (Came::Done, Some(author)) = (came, author) {
                let message_id = e.message_id.clone();
                holds.done.push(Held { author, message_id });
            }
            if left > 0 && holds.done.len() < MOST_DONE {
                return;
            }
            std::mem::take(&mut holds.done)
        };
        self.next_held(&me.account_id, done);
    }

    fn next_held(&self, account: &str, done: Vec<Held>) {
        let id = crate::conversation::new_id("msg");
        let body = json!(HeldNextBody { done });
        let next = from_here(Kind::HeldNext, id, None, now_ms(), body);
        (self.carry)(account, &next);
    }
}
