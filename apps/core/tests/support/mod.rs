#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(windows)]

mod cli;
mod relay;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub use cli::{CORE, cli};
use weavr_client as ipc;

/// Console programs started by tests open no window, even when the test runner has no console.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A private `WEAVR_HOME`; stops its local service when dropped.
pub struct TestHome {
    pub dir: tempfile::TempDir,
}

impl TestHome {
    pub fn new() -> TestHome {
        let home = TestHome::fresh();
        let seen = r#"{"welcomed":true}"#;
        std::fs::write(home.path().join("settings.json"), seen).unwrap();
        // No helper for each of the many services (`session-17`).
        std::fs::write(home.path().join("awake.json"), r#"{"on":false}"#).unwrap();
        home
    }

    /// As on a computer where Weavr was never used: the interface greets.
    pub fn fresh() -> TestHome {
        TestHome {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(cli());
        cmd.creation_flags(CREATE_NO_WINDOW)
            .args(args)
            .env("WEAVR_HOME", self.path())
            // Not what the computer that runs the tests has besides.
            .env("WEAVR_ONLY_PATH", "1")
            .env("WEAVR_LANG", "en")
            .env("WEAVR_CORE", CORE)
            // The service keeps the credential, whichever command starts it: never in the real
            // secure store of who runs the tests.
            .env("WEAVR_CREDENTIAL_FILE", self.path().join("credential.test"))
            // No test looks for releases on the internet, or replaces the programs under test.
            .env("WEAVR_RELEASES_URL", "http://127.0.0.1:9")
            // Nor is anybody asked about the daily count while a test looks at the screen.
            .env("WEAVR_NO_COUNT", "1")
            // A test's service opens no window on the screen of who runs it.
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    /// Runs `weavr` without a terminal on stdin.
    pub fn weavr(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    pub fn daemon_pid(&self) -> u32 {
        let text = std::fs::read_to_string(self.path().join("daemon.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        u32::try_from(json["pid"].as_u64().unwrap()).unwrap()
    }

    pub fn sessions_json(&self) -> Vec<serde_json::Value> {
        let out = self.weavr(&["sessions", "--json"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// Starts a long-running shell session and returns its id.
    pub fn start_shell(&self, name: &str, cwd: Option<&Path>) -> String {
        let mut args = vec!["session", "start", "--json", "--name", name];
        let cwd_text;
        if let Some(cwd) = cwd {
            cwd_text = cwd.to_string_lossy().into_owned();
            args.extend(["--cwd", cwd_text.as_str()]);
        }
        args.extend(["--", "cmd.exe", "/d", "/q", "/k"]);
        let out = self.weavr(&args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        json["id"].as_str().unwrap().to_owned()
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        let out = self.weavr(&["daemon", "stop", "--yes"]);
        if !out.status.success() {
            eprintln!(
                "cleanup: `weavr daemon stop` failed ({:?}): {}",
                out.status.code(),
                text(&out.stderr)
            );
        }
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn process_alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    text(&out.stdout).contains(&pid.to_string())
}

pub fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    cond()
}

pub fn state_of(home: &TestHome, id: &str) -> Option<String> {
    home.sessions_json()
        .into_iter()
        .find(|s| s["id"] == id)
        .map(|s| s["state"].as_str().unwrap().to_owned())
}

/// The stand-in for an AI tool, an example of this package.
pub fn fake_provider() -> PathBuf {
    let exe = Path::new(CORE)
        .with_file_name("examples")
        .join("fake_provider.exe");
    assert!(exe.exists(), "build it first: cargo build --examples");
    exe
}

/// A relay with development login on a fresh database; `None` (with a note) without the settings
/// that `relay.rs` names.
pub async fn test_relay() -> Option<String> {
    relay::fresh().await
}

/// Says that the running test did not look at anything. Straight to the output: the test runner
/// keeps back what a test that passes prints the usual way.
pub fn skipped(why: &str) {
    use std::io::Write;
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("a test");
    let _ = writeln!(std::io::stderr(), "SKIPPED: {test}: {why}");
}

pub fn weavr(home: &TestHome, args: &[&str]) -> std::process::Output {
    home.weavr(args)
}

pub fn ok(home: &TestHome, args: &[&str]) -> String {
    let out = weavr(home, args);
    assert!(
        out.status.success(),
        "{args:?}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout)
}

pub fn json(home: &TestHome, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&ok(home, args)).unwrap()
}

pub fn login(home: &TestHome, server: &str, account: &str) {
    ok(
        home,
        &[
            "login", "--server", server, "--dev", account, "--name", account,
        ],
    );
}

/// A connection that says and hears plain JSON, as a program built from other sources does.
pub async fn plain_connection(home: &Path) -> (ipc::transport::ClientStream, serde_json::Value) {
    let daemon = std::fs::read(home.join("daemon.json")).unwrap();
    let daemon: ipc::DaemonFile = serde_json::from_slice(&daemon).unwrap();
    let mut pipe = ipc::transport::connect_raw(&daemon.endpoint).await.unwrap();
    let hello = serde_json::json!({"type": "Hello", "protocol": 1, "client_version": "0.1.0",
        "cookie": daemon.cookie});
    let welcome = said(&mut pipe, &hello).await;
    (pipe, welcome)
}

pub async fn said(
    pipe: &mut ipc::transport::ClientStream,
    request: &serde_json::Value,
) -> serde_json::Value {
    ipc::send_control(pipe, request).await.unwrap();
    ipc::read_control(pipe).await.unwrap()
}
