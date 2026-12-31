//! Claude Code always with its history in the terminal (`session-14`): the owner's switch, and what the
//! terminals that start here are told of it.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use weavr_adapter::CLASSIC_SCREEN;
use weavr_session::{SESSION_MARKER_ENV, SessionRegistry};

use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;

/// It is the computer's, not an account's: terminals need none (WR-PRD-01).
pub(super) struct Switch {
    paths: StatePaths,
    found: Found,
    on: Mutex<bool>,
}

/// The variable as this service has it in its own environment, and would hand on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Nothing,
    /// The person set it. Theirs counts (D-3).
    Theirs,
    /// The service was started from inside a terminal of Weavr, which had been told it.
    Ours,
}

impl Found {
    fn of(value: Option<OsString>, in_session: bool) -> Found {
        match value {
            None => Found::Nothing,
            Some(value) if in_session && value == CLASSIC_SCREEN.1 => Found::Ours,
            Some(_) => Found::Theirs,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    on: bool,
}

impl Switch {
    /// New terminals of `registry` follow it.
    pub fn load(paths: &StatePaths, registry: &SessionRegistry) -> Switch {
        let in_session = std::env::var_os(SESSION_MARKER_ENV).is_some();
        let found = Found::of(std::env::var_os(CLASSIC_SCREEN.0), in_session);
        Switch::of(paths, registry, found)
    }

    /// On without a file. One that cannot be read may say off, so it counts as that.
    fn of(paths: &StatePaths, registry: &SessionRegistry, found: Found) -> Switch {
        let on = match std::fs::read(file(paths)) {
            Ok(text) => serde_json::from_slice::<Kept>(&text).is_ok_and(|kept| kept.on),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        let switch = Switch {
            paths: paths.clone(),
            found,
            on: Mutex::new(on),
        };
        switch.tell(registry, on);
        switch
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.on.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn view(&self, on: bool) -> Response {
        Response::HistoryBar {
            on,
            own_variable: self.found == Found::Theirs,
        }
    }

    pub fn is_on(&self) -> bool {
        *self.lock()
    }

    pub fn status(&self) -> Response {
        self.view(*self.lock())
    }

    /// It holds only once it is written down: otherwise it would be another after a restart.
    pub fn set(&self, on: bool, registry: &SessionRegistry) -> Response {
        let mut now = self.lock();
        if let Err(e) = self.save(on) {
            tracing::warn!(kind = ?e.kind(), on, "the switch for the history bar could not be saved");
            return refusal("history_bar_not_saved");
        }
        *now = on;
        self.tell(registry, on);
        self.view(on)
    }

    /// Off, a terminal gets what the person has set, as if there were no switch.
    fn tell(&self, registry: &SessionRegistry, on: bool) {
        let one =
            |value: Option<&str>| vec![(CLASSIC_SCREEN.0.to_owned(), value.map(str::to_owned))];
        registry.tell_new_ones(match (self.found, on) {
            (Found::Theirs, _) | (Found::Nothing, false) => Vec::new(),
            (_, true) => one(Some(CLASSIC_SCREEN.1)),
            (Found::Ours, false) => one(None),
        });
    }

    fn save(&self, on: bool) -> std::io::Result<()> {
        self.paths.ensure_root()?;
        let text = serde_json::to_vec_pretty(&Kept { on }).map_err(std::io::Error::other)?;
        crate::files::write(&file(&self.paths), &text)
    }
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("history-bar.json")
}

#[cfg(test)]
mod tests;
