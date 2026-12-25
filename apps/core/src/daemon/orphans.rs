//! What the sessions leave behind on Linux (ADR-0010). A program whose parent ended comes below the
//! service, so that it stays known as one from a session, whatever it did to look like another.
//! The service is its parent from then on and has to collect it once it ends.

use std::collections::HashMap;
use std::time::Duration;

use super::DaemonHandler;
use crate::platform;

const LOOK_EVERY: Duration = Duration::from_secs(10);
/// At so many looks in a row a child was there, and had ended.
const LOOKS: u32 = 3;

/// The children that ended, by process id and start, and at how many looks in a row.
#[derive(Default)]
struct Ended(HashMap<(u32, u64), u32>);

impl Ended {
    /// Those that nobody asks about. Linux does not say which child was taken in and which one the
    /// service started, and whose exit status somebody here waits for. But whoever waits does it
    /// all the time or asks ten times a second: who still lies there after [`LOOKS`] is nobody's.
    fn nobodys(&mut self, ended: impl Iterator<Item = (u32, u64)>) -> Vec<u32> {
        let seen = |child| self.0.get(&child).map_or(1, |looks| looks + 1);
        self.0 = ended.map(|child| (child, seen(child))).collect();
        let long = self.0.iter().filter(|(_, looks)| **looks >= LOOKS);
        long.map(|((pid, _), _)| *pid).collect()
    }

    /// One look. The programs in `sessions` are left alone however long it takes.
    fn look(&mut self, sessions: &[u32]) {
        let children = platform::children().into_iter();
        let ended = children.filter(|(pid, child)| child.ended && !sessions.contains(pid));
        for pid in self.nobodys(ended.map(|(pid, child)| (pid, child.started))) {
            platform::collect(pid);
        }
    }
}

impl DaemonHandler {
    /// Collects what was left behind and ended, as long as the service runs.
    pub(super) fn collect_orphans(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            let mut ended = Ended::default();
            loop {
                tokio::time::sleep(LOOK_EVERY).await;
                let Some(h) = me.upgrade() else { return };
                let look = move || {
                    ended.look(&h.session_pids());
                    ended
                };
                let Ok(looked) = tokio::task::spawn_blocking(look).await else {
                    return;
                };
                ended = looked;
            }
        });
    }
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::Path;
    use std::process::{Child, Command};
    use std::sync::Arc;
    use std::time::Instant;

    use weavr_session::{
        CommandSpec, ProcessStatus, PtyProcess, RandomIds, SessionRegistry, Store, SystemClock,
        TermSize,
    };

    use super::super::Answers;
    use super::*;
    use crate::ipc::{Caller, Response};

    const SIZE: TermSize = TermSize { cols: 80, rows: 24 };

    fn wait_for<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
        let begun = Instant::now();
        loop {
            if let Some(found) = found() {
                return found;
            }
            assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn only_who_was_seen_three_times_in_a_row_is_nobodys() {
        let mut ended = Ended::default();
        let mut look = |now: &[(u32, u64)]| ended.nobodys(now.iter().copied());
        assert!(look(&[(7, 1), (8, 1)]).is_empty());
        assert!(look(&[(7, 1), (8, 1)]).is_empty());
        // The parent of 8 asked, and its number went to another one.
        assert_eq!(look(&[(7, 1), (8, 2)]), [7]);
        assert!(look(&[(8, 2)]).is_empty());
        // A break in between starts the count again.
        assert!(look(&[]).is_empty());
        assert!(look(&[(8, 2)]).is_empty());
        assert!(look(&[(8, 2)]).is_empty());
        assert_eq!(look(&[(8, 2)]), [8]);
    }

    /// Many of both kinds end at the same moment. Every exit status that somebody here waits for
    /// arrives, whether they ask again and again or wait in a thread, and nothing is left there.
    #[test]
    fn collecting_takes_no_exit_status_that_somebody_waits_for() {
        const EACH: i32 = 25;
        platform::adopt_orphans().unwrap();
        let dir = tempfile::tempdir().unwrap();
        // All of them read from it, and end when its last writer is gone.
        let gate = dir.path().join("gate");
        assert!(
            Command::new("mkfifo")
                .arg(&gate)
                .status()
                .unwrap()
                .success()
        );
        let open = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&gate)
            .unwrap();
        let ready = dir.path().join("ready");
        std::fs::create_dir(&ready).unwrap();
        let waits = |name: &str, code: i32| {
            let (gate, ready) = (gate.display(), ready.display());
            format!("exec 3<{gate}; echo $$ > {ready}/{name}{code}; read _ <&3; exit {code}")
        };

        let polled: Vec<(i32, Child)> = (0..EACH)
            .map(|code| (code, sh(&waits("polled", code)).spawn().unwrap()))
            .collect();
        let blocked: Vec<_> = (0..EACH)
            .map(|code| {
                let mut command = sh(&waits("blocked", code));
                std::thread::spawn(move || (code, command.output().unwrap().status.code()))
            })
            .collect();
        let terminals: Vec<(i32, PtyProcess)> = (0..EACH)
            .map(|code| {
                let spec = CommandSpec {
                    program: Some("/bin/sh".into()),
                    args: vec!["-c".into(), waits("terminal", code)],
                    cwd: dir.path().to_owned(),
                };
                (code, PtyProcess::spawn(&spec, SIZE).unwrap())
            })
            .collect();
        // Nobody asks about this one before the end; it stands for the program of a session.
        let mut asked_late = sh("exit 7").spawn().unwrap();
        let mut known: Vec<u32> = terminals.iter().filter_map(|(_, t)| t.pid()).collect();
        known.push(asked_late.id());
        for code in 0..EACH {
            let left = format!("/bin/sh -c '{}' & exit 0", waits("left", code));
            assert!(sh(&left).status().unwrap().success());
        }
        let numbers = |of: &str| -> Option<Vec<u32>> {
            let of = (0..EACH).map(|code| ready.join(format!("{of}{code}")));
            let number = |file| std::fs::read_to_string(file).ok()?.trim().parse().ok();
            of.map(number).collect()
        };
        for kind in ["polled", "blocked", "terminal"] {
            wait_for(kind, || numbers(kind));
        }
        let left = wait_for("left", || numbers("left"));
        let there: Vec<u32> = platform::children().iter().map(|(pid, _)| *pid).collect();
        assert!(left.iter().all(|pid| there.contains(pid)), "taken in");

        let polling: Vec<_> = polled
            .into_iter()
            .map(|(code, mut child)| {
                std::thread::spawn(move || {
                    // As the run that answers a question is waited for.
                    loop {
                        if let Some(status) = child.try_wait().unwrap() {
                            return (code, status.code());
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                })
            })
            .collect();
        drop(open);
        // Twenty times as fast as the service looks, and still slower than anybody here asks.
        let mut ended = Ended::default();
        for _ in 0..5 {
            ended.look(&known);
            std::thread::sleep(LOOK_EVERY / 20);
        }
        for waiting in polling.into_iter().chain(blocked) {
            let (code, status) = waiting.join().unwrap();
            assert_eq!(status, Some(code));
        }
        for (code, terminal) in &terminals {
            let status = terminal.wait_exit(Duration::from_secs(20)).unwrap();
            assert_eq!(status, ProcessStatus::Exited { code: Some(*code) });
        }
        assert_eq!(asked_late.wait().unwrap().code(), Some(7));
        let there = platform::children();
        let still = there.iter().filter(|(pid, _)| left.contains(pid)).count();
        assert_eq!(still, 0, "nobody collected them");
    }

    /// A new terminal, and two programs it left behind that this process took in: one as it was
    /// started there, one that cleared its environment.
    pub fn leaves_two_behind(handler: &DaemonHandler, dir: &Path) -> (String, Vec<u32>) {
        platform::adopt_orphans().unwrap();
        let numbers = dir.join("numbers");
        let script = format!(
            "(sleep 60 & echo $!; env -i /bin/sleep 60 & echo $!) > {file}.part; \
             mv {file}.part {file}; exec sleep 60",
            file = numbers.display(),
        );
        let spec = CommandSpec {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), script],
            cwd: dir.to_owned(),
        };
        let session = match handler.start_session(None, spec, SIZE) {
            Response::Session { session } => session.id,
            other => panic!("{other:?}"),
        };
        let left: Vec<u32> = wait_for("both were left behind", || {
            let said = std::fs::read_to_string(&numbers).ok()?;
            Some(said.lines().map(|n| n.parse().unwrap()).collect())
        });
        wait_for("both were taken in", || {
            let here = platform::children();
            let taken = |pid| here.iter().any(|(child, _)| child == pid);
            left.iter().all(taken).then_some(())
        });
        (session, left)
    }

    /// What a session left behind and the run that answers a question both stand below the
    /// service. Only the second one is part of an answer, unless the session answers just then.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_session_left_behind_is_no_answer() {
        platform::adopt_orphans().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::StatePaths::at(dir.path());
        paths.ensure_root().unwrap();
        let runtime = tokio::runtime::Handle::current();
        let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
        let registry = SessionRegistry::new(
            Store::open_in_memory().unwrap(),
            Arc::new(RandomIds),
            Arc::new(SystemClock),
            "test".into(),
        );
        let handler = DaemonHandler::new(&paths, registry, Arc::default(), &link, runtime);

        let (session, left) = leaves_two_behind(&handler, dir.path());
        let answers = |pid| handler.answers(&Caller::of(Some(pid)));
        for pid in &left {
            assert_eq!(answers(*pid), Answers::No);
        }
        let mut run = Command::new("sleep").arg("60").spawn().unwrap();
        assert_eq!(answers(run.id()), Answers::Yes);

        handler.conversations.takes(&session);
        for pid in left {
            assert_eq!(answers(pid), Answers::Yes);
        }
        run.kill().unwrap();
        run.wait().unwrap();
        let id = weavr_session::SessionId::parse(&session).unwrap();
        handler.registry.terminate(&id).unwrap();
    }
}
