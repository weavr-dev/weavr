//! What this computer knows about updates: whether they come by themselves, when it last
//! looked, and what it installed.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Outcome, UpdateError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    pub commit: String,
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Turned off by the person: new releases are installed only when asked for.
    pub off: bool,
    /// Milliseconds since the Unix epoch; 0: never.
    pub checked_at_ms: i64,
    /// The last update that was installed here.
    pub installed: Option<Installed>,
    /// It is not used yet: the running programs are older.
    pub waiting: bool,
    /// The code of what went wrong the last time, if it did.
    pub problem: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Store {
    file: PathBuf,
}

impl Store {
    /// `folder`: where Weavr keeps its state.
    pub fn new(folder: &Path) -> Store {
        Store {
            file: folder.join("update.json"),
        }
    }

    /// The saved state; the defaults when there is none or it cannot be read.
    pub fn load(&self) -> State {
        std::fs::read(&self.file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, state: &State) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
        let new = self.file.with_extension("json.new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, &self.file)
    }

    /// The programs in place are the ones that run now.
    pub fn started(&self) -> io::Result<()> {
        let state = self.load();
        if !state.waiting {
            return Ok(());
        }
        self.save(&State {
            waiting: false,
            ..state
        })
    }

    pub fn set_off(&self, off: bool) -> io::Result<()> {
        self.save(&State { off, ..self.load() })
    }

    /// Only one program updates at a time. The system gives the lock back however it ends.
    pub(crate) fn lock(&self) -> Result<File, UpdateError> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let file = File::create(self.file.with_extension("lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(UpdateError::Busy),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    pub(crate) fn note(&self, done: &Result<Outcome, UpdateError>) -> io::Result<()> {
        let mut state = self.load();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        state.checked_at_ms = now.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        state.problem = done.as_ref().err().map(|e| e.code().to_owned());
        if let Ok(Outcome::Updated(release)) = done {
            state.installed = Some(Installed {
                version: release.version.clone(),
                commit: release.commit.clone(),
                date: release.date.clone(),
            });
            state.waiting = true;
        }
        self.save(&state)
    }
}
