//! The computer stays awake while an agent works (`session-17`): when that is, its owner's switch,
//! and who asks the system for it.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use weavr_types::{SessionId, SessionState, Stage};

use super::DaemonHandler;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;

/// How often the agents are looked at.
const LOOK: Duration = Duration::from_secs(10);
/// So long after the last one worked (A-2).
const AFTERWARDS: Duration = Duration::from_secs(10 * 60);
/// One whose screen has not changed for so long does not count (A-3).
const STILL: Duration = Duration::from_secs(60 * 60);
/// A system that refused is asked again after this.
const AGAIN: Duration = Duration::from_secs(10 * 60);

/// One agent, as one look found it.
#[derive(Debug, Clone)]
struct Look {
    session: String,
    works: bool,
    /// What its screen shows, as a number.
    shows: u64,
}

#[derive(Debug, Default)]
struct Watch {
    /// What each showed last, and since when.
    shown: HashMap<String, (u64, Instant)>,
    worked: Option<Instant>,
}

impl Watch {
    /// Takes one look at all of them, and says whether the computer is to stay awake.
    fn wants(&mut self, now: Instant, looks: &[Look]) -> bool {
        self.shown
            .retain(|id, _| looks.iter().any(|look| look.session == *id));
        for look in looks {
            let shown = self.shown.entry(look.session.clone());
            let shown = shown.or_insert((look.shows, now));
            if shown.0 != look.shows {
                *shown = (look.shows, now);
            }
            if look.works && now.saturating_duration_since(shown.1) < STILL {
                self.worked = Some(now);
            }
        }
        let since = self.worked.map(|at| now.saturating_duration_since(at));
        since.is_some_and(|since| since < AFTERWARDS)
    }
}

/// Holds the system awake as long as it is there.
#[derive(Debug, Default)]
struct Held {
    holder: Option<holder::Holder>,
    /// When the system refused.
    refused: Option<Instant>,
}

impl Held {
    fn is_held(&mut self) -> bool {
        let Some(holder) = &mut self.holder else {
            return false;
        };
        if holder.holds() {
            return true;
        }
        // It ends by itself only where it could not do it.
        self.holder = None;
        self.refused = Some(Instant::now());
        tracing::warn!("this system does not let Weavr keep it awake");
        false
    }

    fn hold(&mut self) {
        // The first may be what says that it was refused.
        if self.is_held() || self.refused.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        match holder::Holder::new() {
            Ok(holder) => (self.holder, self.refused) = (Some(holder), None),
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "nothing here keeps the computer awake");
                self.refused = Some(Instant::now());
            }
        }
    }

    fn release(&mut self) {
        self.holder = None;
    }
}

/// Windows is asked by a thread of its own (ADR-0032): the wish ends with that.
#[cfg(windows)]
mod holder {
    use std::sync::mpsc::{Sender, channel};
    use std::thread::JoinHandle;

    use crate::platform::keep_awake;

    #[derive(Debug)]
    pub(super) struct Holder {
        /// The thread ends when this is gone.
        ends: Option<Sender<()>>,
        thread: Option<JoinHandle<()>>,
    }

    impl Holder {
        pub fn new() -> std::io::Result<Holder> {
            let (ends, end) = channel::<()>();
            let waits = move || {
                if keep_awake(true) {
                    let _ = end.recv();
                    keep_awake(false);
                }
            };
            let thread = std::thread::Builder::new().name("awake".to_owned());
            Ok(Holder {
                ends: Some(ends),
                thread: Some(thread.spawn(waits)?),
            })
        }

        pub fn holds(&mut self) -> bool {
            self.thread.as_ref().is_some_and(|t| !t.is_finished())
        }
    }

    impl Drop for Holder {
        fn drop(&mut self) {
            self.ends = None;
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// Elsewhere a program that the system brings for this is asked, and runs as long as it is needed.
#[cfg(not(windows))]
mod holder {
    use std::process::{Child, Command, Stdio};

    #[derive(Debug)]
    pub(super) struct Holder(Child);

    /// `-s` holds only while the computer is plugged in; `-w` ends it with this service.
    #[cfg(target_os = "macos")]
    fn command() -> Command {
        let mut command = Command::new("/usr/bin/caffeinate");
        command.args(["-s", "-w", &std::process::id().to_string()]);
        command
    }

    /// `cat` ends when its input does, which is when this service is gone.
    #[cfg(not(target_os = "macos"))]
    fn command() -> Command {
        let mut command = Command::new("systemd-inhibit");
        let why = ["--what=idle", "--who=Weavr", "--why=An agent is working"];
        command.args(why).args(["--mode=block", "cat"]);
        command
    }

    impl Holder {
        pub fn new() -> std::io::Result<Holder> {
            let mut command = command();
            command.stdin(Stdio::piped()).stdout(Stdio::null());
            command.stderr(Stdio::null()).spawn().map(Holder)
        }

        pub fn holds(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(None))
        }
    }

    impl Drop for Holder {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// Whether the computer runs on its battery.
#[cfg(windows)]
fn on_battery() -> bool {
    crate::platform::on_battery()
}

/// On a Mac the program itself sees to that.
#[cfg(not(windows))]
fn on_battery() -> bool {
    let supplies = std::fs::read_dir("/sys/class/power_supply");
    let online = supplies.into_iter().flatten().flatten().filter_map(|one| {
        let kind = std::fs::read_to_string(one.path().join("type")).ok()?;
        let online = std::fs::read_to_string(one.path().join("online")).ok()?;
        (kind.trim() == "Mains").then(|| online.trim() == "1")
    });
    let online: Vec<bool> = online.collect();
    !online.is_empty() && !online.contains(&true)
}

/// The owner's switch, and what holds the computer awake now.
pub(super) struct Awake {
    paths: StatePaths,
    on: Mutex<bool>,
    held: Mutex<Held>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    on: bool,
}

impl Awake {
    /// On without a file. One that cannot be read may say off, so it counts as that.
    pub fn load(paths: &StatePaths) -> Awake {
        let on = match std::fs::read(file(paths)) {
            Ok(text) => serde_json::from_slice::<Kept>(&text).is_ok_and(|kept| kept.on),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        Awake {
            paths: paths.clone(),
            on: Mutex::new(on),
            held: Mutex::default(),
        }
    }

    fn on(&self) -> MutexGuard<'_, bool> {
        self.on.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn status(&self) -> Response {
        let on = *self.on();
        let mut held = self.held();
        Response::Awake {
            on,
            now: held.is_held(),
            possible: held.refused.is_none(),
        }
    }

    /// Off holds at once, also where it cannot be saved; on holds only once it is.
    pub fn set(&self, on: bool) -> Response {
        {
            let mut now = self.on();
            if !on {
                *now = false;
                self.held().release();
            }
            if let Err(e) = self.save(on) {
                tracing::warn!(kind = ?e.kind(), on, "the switch for staying awake could not be saved");
                return refusal("awake_not_saved");
            }
            *now = on;
        }
        self.status()
    }

    fn save(&self, on: bool) -> std::io::Result<()> {
        self.paths.ensure_root()?;
        let text = serde_json::to_vec_pretty(&Kept { on }).map_err(std::io::Error::other)?;
        crate::files::write(&file(&self.paths), &text)
    }

    /// Nobody turns the switch while this decides.
    fn keep(&self, wanted: bool) {
        let on = self.on();
        match *on && wanted {
            true => self.held().hold(),
            false => self.held().release(),
        }
    }
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("awake.json")
}

impl DaemonHandler {
    pub(super) fn keep_awake_while_they_work(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            let mut watch = Watch::default();
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(h) = me.upgrade() else { return };
                let turn = tokio::task::spawn_blocking(move || {
                    let on = *h.awake.on();
                    let counts = h.tokens.counts();
                    let looks = match on || counts {
                        true => h.looks_at_work(),
                        false => Vec::new(),
                    };
                    let agents = looks.iter().map(|look| (look.session.as_str(), look.works));
                    h.tokens.looked(agents);
                    let wants = watch.wants(Instant::now(), &looks);
                    h.awake.keep(wants && !on_battery());
                    watch
                });
                watch = turn.await.unwrap_or_default();
            }
        });
    }

    fn looks_at_work(&self) -> Vec<Look> {
        let sessions = self.registry.list();
        if !sessions.iter().any(|s| s.state == SessionState::Running) {
            return Vec::new();
        }
        let seen = self.agents_seen().unwrap_or_default();
        let agents = self.staged(seen).into_iter().map(|agent| {
            let behind = agent.background.is_some_and(|work| !work.is_empty());
            Look {
                works: agent
                    .stage
                    .is_some_and(|s| s.busy() || (s == Stage::Idle && behind)),
                shows: self.shows(&agent.session_id),
                session: agent.session_id,
            }
        });
        agents.collect()
    }

    /// What a session shows, as a number: its screen, or how far its chat is.
    fn shows(&self, session: &str) -> u64 {
        let mut hash = DefaultHasher::new();
        let process = || self.registry.process(&SessionId::parse(session).ok()?);
        if let Some(chat) = self.chats.of(session) {
            chat.revision().hash(&mut hash);
        } else if let Some(process) = process() {
            process.screen_rows().hash(&mut hash);
        }
        hash.finish()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn look(works: bool, shows: u64) -> Look {
        Look {
            session: "ses_1".into(),
            works,
            shows,
        }
    }

    /// AC-1.
    #[test]
    fn it_stays_awake_while_one_works_and_ten_minutes_longer() {
        let (start, mut watch) = (Instant::now(), Watch::default());
        assert!(!watch.wants(start, &[look(false, 1)]), "nobody worked");
        assert!(watch.wants(start + MINUTE, &[look(true, 2)]));
        assert!(watch.wants(start + 10 * MINUTE, &[look(false, 3)]));
        assert!(!watch.wants(start + 11 * MINUTE, &[look(false, 3)]));
        assert!(watch.wants(start + 12 * MINUTE, &[look(true, 4)]), "again");
        assert!(watch.wants(start + 13 * MINUTE, &[]), "it ended just now");
        assert!(!watch.wants(start + 22 * MINUTE, &[]));
    }

    /// AC-1, A-3.
    #[test]
    fn one_that_shows_nothing_new_for_an_hour_does_not_count() {
        let (start, mut watch) = (Instant::now(), Watch::default());
        for minute in 0..60 {
            assert!(watch.wants(start + minute * MINUTE, &[look(true, 1)]));
        }
        assert!(!watch.wants(start + 70 * MINUTE, &[look(true, 1)]));
        assert!(
            watch.wants(start + 71 * MINUTE, &[look(true, 2)]),
            "it moves"
        );
    }

    /// AC-2.
    #[test]
    fn the_switch_is_kept_and_what_cannot_be_read_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let on = |awake: &Awake| matches!(awake.status(), Response::Awake { on: true, .. });
        let awake = Awake::load(&paths);
        assert!(on(&awake), "at first");
        awake.set(false);
        assert!(!on(&awake) && !on(&Awake::load(&paths)));
        awake.set(true);
        assert!(on(&Awake::load(&paths)));
        std::fs::write(file(&paths), "ş").unwrap();
        assert!(!on(&Awake::load(&paths)));
    }
}
