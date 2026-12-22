//! OQ-19 on Linux and macOS: the approval commands know a program started from a session even
//! after it left the session's process tree. (On Windows: `grants.rs`, by the session job.)
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_weavr");

struct Home(tempfile::TempDir);

impl Home {
    fn weavr(&self, args: &[&str]) -> Output {
        Command::new(EXE)
            .args(args)
            .env("WEAVR_HOME", self.0.path())
            .env("WEAVR_LANG", "en")
            .output()
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.weavr(&["daemon", "stop", "--yes"]);
    }
}

fn wait_for(file: &Path) -> String {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if let Ok(text) = std::fs::read_to_string(file)
            && text.contains("exit=")
        {
            return text;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("no result in {}", file.display());
}

#[test]
fn an_orphan_from_a_session_cannot_pass_the_gates() {
    let home = Home(tempfile::tempdir().unwrap());
    // From a person's own shell the command gets past the check: there is no such question.
    let person = home.weavr(&["inbox", "accept", "req_1"]);
    let said = String::from_utf8_lossy(&person.stderr).into_owned();
    assert_ne!(person.status.code(), Some(3), "{said}");

    // The pane's shell leaves a program behind and exits: its parent is gone when it asks.
    let result = home.0.path().join("orphan.txt");
    let script = format!(
        "(trap '' HUP; sleep 1; {EXE} inbox accept req_1 > {out}.tmp 2>&1; \
         echo \"exit=$?\" >> {out}.tmp; mv {out}.tmp {out}) & trap '' HUP; sleep 0.2",
        out = result.display()
    );
    let started = home.weavr(&[
        "session", "start", "--name", "orphan", "--", "sh", "-c", &script,
    ]);
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let text = wait_for(&result);
    assert!(text.contains("exit=3"), "refused as not a person: {text}");
}
