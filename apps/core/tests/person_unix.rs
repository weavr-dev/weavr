//! OQ-19 on Linux and macOS: the approval commands know a program started from a session even
//! after it left the session's process tree. (On Windows: `grants.rs`, by the session job.)
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use cli::cli;

struct Home(tempfile::TempDir);

impl Home {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(cli());
        command
            .args(args)
            .env("WEAVR_HOME", self.0.path())
            .env(
                "WEAVR_CREDENTIAL_FILE",
                self.0.path().join("credential.test"),
            )
            .env("WEAVR_CORE", cli::CORE)
            .env("WEAVR_LANG", "en");
        command
    }

    fn weavr(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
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

/// A plain question to an agent here gets its answer: the check on who asks (`adapter-3` K-8)
/// knows an ordinary caller on this system too.
#[test]
fn a_person_asks_an_agent_on_this_computer() {
    let home = Home(tempfile::tempdir().unwrap());
    let fake = Path::new(cli())
        .with_file_name("examples")
        .join("fake_provider");
    let claude = home.0.path().join("claude");
    std::fs::copy(&fake, &claude).unwrap();
    let weavr = |args: &[&str]| {
        let mut command = home.command(args);
        command.env("WEAVR_PROVIDER_CLAUDE_CODE", &claude);
        command.output().unwrap()
    };
    let agent = claude.display().to_string();
    let started = weavr(&["session", "start", "--name", "api", "--", &agent]);
    assert!(started.status.success());
    // It is a person, too, who says what a session is for (`session-5` K-3).
    let told = weavr(&["session", "describe", "api", "Ödeme servisi"]);
    let error = String::from_utf8_lossy(&told.stderr).into_owned();
    assert!(told.status.success(), "{error}");
    let start = Instant::now();
    let answer = loop {
        let answer = weavr(&["ask", "api", "Hangi port?"]);
        if answer.status.success() || start.elapsed() > Duration::from_secs(20) {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let said = String::from_utf8_lossy(&answer.stdout).into_owned();
    let error = String::from_utf8_lossy(&answer.stderr);
    assert!(said.contains("FAKE ANSWER: Hangi port?"), "{said}{error}");
}

#[test]
fn a_program_in_a_session_cannot_describe_one() {
    let home = Home(tempfile::tempdir().unwrap());
    let result = home.0.path().join("inside.txt");
    let script = format!(
        "{weavr} session describe ajan baska > {out}.tmp 2>&1; echo \"exit=$?\" >> {out}.tmp; \
         mv {out}.tmp {out}",
        weavr = cli(),
        out = result.display()
    );
    let start = [
        "session", "start", "--name", "ajan", "--", "sh", "-c", &script,
    ];
    assert!(home.weavr(&start).status.success());
    let text = wait_for(&result);
    assert!(text.contains("exit=3"), "{text}");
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
        "(trap '' HUP; sleep 1; {weavr} inbox accept req_1 > {out}.tmp 2>&1; \
         echo \"exit=$?\" >> {out}.tmp; mv {out}.tmp {out}) & trap '' HUP; sleep 0.2",
        weavr = cli(),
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
