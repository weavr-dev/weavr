//! What is its own on Linux and macOS. OQ-19: the approval commands know a program started from a
//! session even after it left the session's process tree. (On Windows: `grants.rs`, by the session
//! job.) And the tools of a person whose Weavr was started outside a shell.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use cli::cli;
use weavr_client::{Connection, Request, Response, StatePaths};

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
            .env("WEAVR_NO_COUNT", "1")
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

/// Another program writes it. A test beside this one that starts a program would take the open file
/// along for a moment, and Linux starts nothing that is open for writing.
fn write_program(file: &Path, script: &str) {
    let written = Command::new("/bin/sh")
        .args([
            "-c",
            "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
            "sh",
        ])
        .arg(format!("#!/bin/sh\n{script}\n"))
        .arg(file)
        .status();
    assert!(written.unwrap().success());
}

/// An app that was started from its icon has only the folders of the system on its `PATH`. A tool
/// that the person's shell knows is found all the same, and in every terminal.
#[test]
fn a_tool_that_only_the_persons_shell_knows_is_found_and_reaches_terminals() {
    let home = Home(tempfile::tempdir().unwrap());
    let person = tempfile::tempdir().unwrap();
    let tools = person.path().join("my tools");
    std::fs::create_dir(&tools).unwrap();
    write_program(&tools.join("claude"), "exit 0");
    // Its own files may print something, which is not the answer.
    let shell = person.path().join("shell");
    let line = format!("PATH='{}':$PATH", tools.display());
    write_program(&shell, &format!("echo Hello\n{line}\neval \"$4\""));
    let weavr = |args: &[&str]| {
        let mut command = home.command(args);
        command
            .stdin(std::process::Stdio::null())
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("SHELL", &shell)
            .env("WEAVR_USER_HOME", person.path())
            .env_remove("CLAUDE_CONFIG_DIR");
        command.output().unwrap()
    };

    let places = weavr(&["skill", "--json"]);
    let places: serde_json::Value = serde_json::from_slice(&places.stdout).unwrap();
    assert_eq!(places[0]["tools"][0], "claude-code", "{places}");

    let told = person.path().join("told");
    let line = format!("(command -v claude; echo exit=$?) > '{}'", told.display());
    let started = weavr(&[
        "session", "start", "--name", "api", "--", "/bin/sh", "-c", &line,
    ]);
    assert!(started.status.success());
    let expected = format!("{}\nexit=0", tools.join("claude").display());
    assert_eq!(wait_for(&told).trim(), expected);
}

/// Nor does such an app have a terminal to pass on: its sessions say themselves what they are.
#[test]
fn a_session_of_an_app_started_from_its_icon_knows_its_terminal() {
    let home = Home(tempfile::tempdir().unwrap());
    let told = home.0.path().join("told");
    let line = format!(
        "(echo \"$TERM $COLORTERM $LANG\"; echo exit=$?) > '{}'",
        told.display()
    );
    let mut start = home.command(&[
        "session", "start", "--name", "api", "--", "/bin/sh", "-c", &line,
    ]);
    for name in ["TERM", "COLORTERM", "LANG"] {
        start.env_remove(name);
    }
    assert!(start.output().unwrap().status.success());
    let expected = "xterm-256color truecolor C.UTF-8\nexit=0";
    assert_eq!(wait_for(&told).trim(), expected);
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

/// What `command` says when a pane's shell leaves it behind and exits: its parent is gone when it
/// asks.
fn said_by_an_orphan(home: &Home, command: &str) -> String {
    let result = home.0.path().join("orphan.txt");
    let script = format!(
        "(trap '' HUP; sleep 1; {command} > {out}.tmp 2>&1; \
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
    wait_for(&result)
}

#[test]
fn an_orphan_from_a_session_cannot_pass_the_gates() {
    let home = Home(tempfile::tempdir().unwrap());
    // From a person's own shell the command gets past the check: there is no such question.
    let person = home.weavr(&["inbox", "accept", "req_1"]);
    let said = String::from_utf8_lossy(&person.stderr).into_owned();
    assert_ne!(person.status.code(), Some(3), "{said}");

    let text = said_by_an_orphan(&home, &format!("{} inbox accept req_1", cli()));
    assert!(text.contains("exit=3"), "refused as not a person: {text}");
}

/// The same with nothing of the session left on it (ADR-0010). Only Linux gives the service what
/// left one of its sessions.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_left_the_tree_and_cleared_its_environment_is_refused() {
    let home = Home(tempfile::tempdir().unwrap());
    let command = format!(
        "env -i WEAVR_HOME={} {} inbox accept req_1",
        home.0.path().display(),
        cli()
    );
    let text = said_by_an_orphan(&home, &command);
    assert!(text.contains("exit=3"), "refused as not a person: {text}");
}

/// What a person leaves running from a session, as a terminal multiplexer does, is no answer to a
/// teammate's question: it goes on reaching what every program in a session reaches.
#[test]
fn an_orphan_from_a_session_is_not_taken_for_an_answer() {
    let home = Home(tempfile::tempdir().unwrap());
    let text = said_by_an_orphan(&home, &format!("{} inbox", cli()));
    assert!(text.contains("exit=0"), "{text}");
}

/// Says what an interface says that shows who is connected. The window is open while the
/// connection is kept.
async fn window(home: &Path) -> (Connection, Response) {
    let mut conn = weavr_client::connect(&StatePaths::at(home)).await.unwrap();
    let reply = conn.call(Request::ShowsSign).await.unwrap();
    (conn, reply)
}

/// Not a test of its own: the test below runs it inside a session.
#[tokio::test]
#[ignore = "run inside a session by the test below"]
async fn says_that_it_shows_the_sign() {
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let home = Path::new(&home);
    let (_conn, reply) = window(home).await;
    std::fs::write(home.join("said.part"), format!("{reply:?} exit=0")).unwrap();
    std::fs::rename(home.join("said.part"), home.join("said.txt")).unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
}

/// `remote-2` AC-6 on these systems; on Windows it is in `interface.rs`.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_counts_while_it_is_open_and_a_program_in_a_session_is_none() {
    let home = Home(tempfile::tempdir().unwrap());
    let this = std::env::current_exe().unwrap();
    let started = home.weavr(&[
        "session",
        "start",
        "--",
        this.to_str().unwrap(),
        "says_that_it_shows_the_sign",
        "--exact",
        "--ignored",
    ]);
    assert!(started.status.success());
    let said = wait_for(&home.0.path().join("said.txt"));
    assert!(said.contains("refused_from_session"), "{said}");

    // That one is still there, and a person's are the only ones.
    let (first, reply) = window(home.0.path()).await;
    assert_eq!(reply, Response::Counted { windows: 1 });
    let (_second, reply) = window(home.0.path()).await;
    assert_eq!(reply, Response::Counted { windows: 2 });
    drop(first);
    let start = Instant::now();
    loop {
        let (next, reply) = window(home.0.path()).await;
        if reply == (Response::Counted { windows: 2 }) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{reply:?}");
        drop(next);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// `remote-2` R-15, AC-6 on these systems; on Windows it is in `interface.rs`: a window counts for
/// as long as its program goes on asking who is there, and no longer when it does not, though its
/// connection stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_counts_while_its_program_asks_who_is_there() {
    let home = Home(tempfile::tempdir().unwrap());
    assert!(home.weavr(&["sessions"]).status.success());
    let (_window, reply) = window(home.0.path()).await;
    assert_eq!(reply, Response::Counted { windows: 1 });
    let paths = StatePaths::at(home.0.path());
    let mut asks = weavr_client::connect(&paths).await.unwrap();
    // Longer than a window counts by itself.
    for _ in 0..8 {
        let told = asks.call(Request::RemoteStatus {}).await.unwrap();
        assert!(matches!(told, Response::Remote(_)), "{told:?}");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // Only a new window hears the number, and it counts itself.
    let (next, reply) = window(home.0.path()).await;
    assert_eq!(reply, Response::Counted { windows: 2 });
    drop(next);
    tokio::time::sleep(Duration::from_secs(14)).await;
    let (_next, reply) = window(home.0.path()).await;
    assert_eq!(reply, Response::Counted { windows: 1 });
}
