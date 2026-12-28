//! What the owner's phones hear of the agents here (`notify-1`): that one has finished, or waits.
//! Never which one, and nothing at all before a phone asked for it on the link that stands.

mod agents;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use weavr_protocol::{Envelope, Kind, NoticeBody, NoticeKind, PhonesBody, RELAY_ACCOUNT};
use weavr_session::{IdSource, RandomIds};

use self::agents::{Agents, Look};
use super::{DaemonHandler, to_relay};
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;
use crate::sizes::Viewer;

/// How often the agents are looked at while a phone wants to hear of them.
const LOOK: Duration = Duration::from_secs(2);

/// The owner's switch at this computer (N-6). It is the computer's, not an account's: off stays
/// off whoever logs in next.
pub(super) struct Switch {
    paths: StatePaths,
    on: Mutex<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    on: bool,
}

impl Switch {
    /// On without a file. One that cannot be read may say off, so it counts as that.
    pub fn load(paths: &StatePaths) -> Switch {
        let on = match std::fs::read(file(paths)) {
            Ok(text) => serde_json::from_slice::<Kept>(&text).is_ok_and(|kept| kept.on),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        Switch {
            paths: paths.clone(),
            on: Mutex::new(on),
        }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.on.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_on(&self) -> bool {
        *self.lock()
    }

    /// Off holds at once, also where it cannot be saved; on holds only once it is.
    pub fn set(&self, on: bool) -> Response {
        let mut now = self.lock();
        if !on {
            *now = false;
        }
        match self.save(on) {
            Ok(()) => {
                *now = on;
                Response::Saved
            }
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), on, "the switch for phones could not be saved");
                refusal(match on {
                    true => "remote_notices_failed",
                    false => "remote_notices_not_saved",
                })
            }
        }
    }

    fn save(&self, on: bool) -> std::io::Result<()> {
        self.paths.ensure_root()?;
        let text = serde_json::to_vec_pretty(&Kept { on }).map_err(std::io::Error::other)?;
        crate::files::write(&file(&self.paths), &text)
    }
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("notices.json")
}

/// The agents as they are followed for one wish of a phone. With another one it begins anew, so
/// that nothing from before is told.
#[derive(Default)]
struct Following {
    wish: Option<u64>,
    agents: Agents,
}

impl DaemonHandler {
    /// The relay's word on whether a phone of the owner wants notices. What cannot be read is no
    /// wish.
    pub(super) fn phones(&self, envelope: Envelope) {
        if envelope.sender_account_id.as_deref() != Some(RELAY_ACCOUNT) {
            return;
        }
        let body = serde_json::from_value::<PhonesBody>(envelope.body);
        self.link.phones_want(body.is_ok_and(|body| body.wanted));
    }

    pub(super) fn follow_for_phones(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            let mut following = Following::default();
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(h) = me.upgrade() else { return };
                let turn = tokio::task::spawn_blocking(move || {
                    h.look_for_phones(&mut following, || {
                        let now = Instant::now();
                        Some((now, h.looks(now)?))
                    });
                    following
                });
                following = turn.await.unwrap_or_default();
            }
        });
    }

    /// One look, which is not even taken while nobody wants to hear of it.
    fn look_for_phones(
        &self,
        following: &mut Following,
        look: impl FnOnce() -> Option<(Instant, Vec<Look>)>,
    ) {
        let wish = self.link.wish().filter(|_| self.notices.is_on());
        if following.wish != wish {
            *following = Following {
                wish,
                ..Following::default()
            };
        }
        let Some(wish) = wish else { return };
        let Some((now, looks)) = look() else { return };
        for kind in following.agents.see(now, &looks) {
            // Looking takes a moment, and the owner may have turned it off meanwhile.
            if self.notices.is_on() {
                self.link.notify(wish, &notice(kind));
            }
        }
    }

    /// The agents in the owner's own terminals. Not among them: one that another terminal
    /// started, whose end is that one's business, and one that a teammate's question is typed
    /// into now. A separate run for a question is in no terminal at all.
    fn looks(&self, now: Instant) -> Option<Vec<Look>> {
        let seen = self.agents_seen().ok()?;
        let answering = self.conversations.answering();
        let own = seen.iter().filter(|a| {
            let id = &a.session.id;
            a.session.started_by.is_none() && !answering.contains(id)
        });
        let own: std::collections::HashMap<String, u32> =
            own.map(|a| (a.session.id.clone(), a.pid)).collect();
        let looks = self.staged(seen).into_iter().filter_map(|agent| {
            Some(Look {
                pid: *own.get(&agent.session_id)?,
                stage: agent.stage,
                background: agent.background.map(|work| !work.is_empty()),
                in_front: self.in_front(&agent.session_id, now),
                session: agent.session_id,
            })
        });
        Some(looks.collect())
    }

    /// Whether the owner has this terminal in front of them (N-3): open in a browser or on a
    /// phone, or in a program here that they used within the last two minutes and whose window is
    /// not hidden. One that only stands open does not count: they may have left the desk.
    fn in_front(&self, session: &str, now: Instant) -> bool {
        let viewers = self.sizes.viewers(session);
        viewers.into_iter().any(|viewer| match viewer {
            Viewer::Here(program) => {
                self.sizes.presence().is_there(program, now) && !self.windows.hidden(program)
            }
            Viewer::Browser => true,
            Viewer::Teammate => false,
        })
    }
}

/// The kind and nothing else (D-2), under an id of its own.
fn notice(kind: NoticeKind) -> Envelope {
    let id = RandomIds.hex128().unwrap_or_default();
    let body = NoticeBody { kind };
    to_relay(Kind::Notice, &format!("msg_{id}"), &body)
}

#[cfg(test)]
mod tests;
