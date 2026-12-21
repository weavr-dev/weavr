//! The local service and the session commands, end to end through the `weavr` binary (Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;

#[test]
fn ac2_commands_work_without_account() {
    let home = TestHome::new();
    let out = home.weavr(&["sessions"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("No sessions."),
        "{}",
        text(&out.stdout)
    );
    assert!(!text(&out.stderr).to_lowercase().contains("login"));
    assert!(!text(&out.stdout).to_lowercase().contains("login"));
}

#[test]
fn autostart_through_a_pipe_does_not_keep_the_pipe_open() {
    let home = TestHome::new();
    let mut child = home.command(&["sessions"]).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut text);
        let _ = done.send(text);
    });
    assert!(child.wait().unwrap().success());
    // The reader sees the end of the output once `weavr` exits, although the
    // service it started keeps running.
    let text = finished
        .recv_timeout(Duration::from_secs(15))
        .expect("pipe still held open by the service");
    assert!(text.contains("No sessions."));
    assert!(process_alive(home.daemon_pid()));
}

#[test]
fn a_started_service_never_starts_another() {
    // A process started as the service carries a marker; if it ever ran client code that
    // tried to start a service for the same state directory, the attempt stops there.
    let home = TestHome::new();
    let out = home
        .command(&["sessions"])
        .env("WEAVR_SPAWNED_DAEMON", home.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(
        !home.path().join("daemon.json").exists(),
        "a service was started"
    );
}

#[test]
fn a_session_may_start_a_service_for_another_state_directory() {
    let home = TestHome::new();
    let other = TestHome::new();
    let out = home
        .command(&["sessions"])
        .env("WEAVR_SPAWNED_DAEMON", other.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(home.path().join("daemon.json").exists());
}

#[test]
fn daemon_autostarts_on_first_command() {
    let home = TestHome::new();
    assert!(!home.path().join("daemon.json").exists());
    assert!(home.weavr(&["sessions"]).status.success());
    assert!(process_alive(home.daemon_pid()));
}

#[test]
fn concurrent_first_commands_start_one_daemon() {
    let home = TestHome::new();
    let children: Vec<_> = (0..5)
        .map(|_| home.command(&["sessions"]).spawn().unwrap())
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap();
    assert_eq!(log.matches("local service started").count(), 1, "{log}");
    assert!(process_alive(home.daemon_pid()));
}

#[test]
fn ac4_restart_with_same_alias_gets_new_id() {
    let home = TestHome::new();
    let first = home.start_shell("api", None);
    assert!(
        home.weavr(&["session", "terminate", "api", "--yes"])
            .status
            .success()
    );
    let second = home.start_shell("api", None);
    assert_ne!(first, second);
    assert_eq!(state_of(&home, &first).as_deref(), Some("exited"));
    assert_eq!(state_of(&home, &second).as_deref(), Some("running"));
}

#[test]
fn ac5_ambiguous_alias_lists_candidates_without_tty() {
    let home = TestHome::new();
    let (a_dir, b_dir) = (home.path().join("a"), home.path().join("b"));
    std::fs::create_dir_all(&a_dir).unwrap();
    std::fs::create_dir_all(&b_dir).unwrap();
    let a = home.start_shell("api", Some(&a_dir));
    let b = home.start_shell("api", Some(&b_dir));
    let out = home.weavr(&["session", "terminate", "api", "--yes"]);
    assert_eq!(out.status.code(), Some(2));
    let err = text(&out.stderr);
    for expected in [
        a.as_str(),
        b.as_str(),
        &a_dir.to_string_lossy(),
        &b_dir.to_string_lossy(),
    ] {
        assert!(err.contains(expected), "missing {expected} in:\n{err}");
    }
    assert_eq!(state_of(&home, &a).as_deref(), Some("running"));
    assert_eq!(state_of(&home, &b).as_deref(), Some("running"));
}

#[test]
fn ac3_terminate_requires_confirmation_without_tty() {
    let home = TestHome::new();
    let id = home.start_shell("api", None);
    let out = home.weavr(&["session", "terminate", "api"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("--yes"), "{}", text(&out.stderr));
    assert_eq!(state_of(&home, &id).as_deref(), Some("running"));
    assert!(
        home.weavr(&["session", "terminate", "api", "--yes"])
            .status
            .success()
    );
    assert_eq!(state_of(&home, &id).as_deref(), Some("exited"));
}

#[test]
fn unknown_target_exits_with_4() {
    let home = TestHome::new();
    let out = home.weavr(&["session", "terminate", "yok", "--yes"]);
    assert_eq!(out.status.code(), Some(4));
}

#[test]
fn rename_keeps_id() {
    let home = TestHome::new();
    let id = home.start_shell("api", None);
    assert!(
        home.weavr(&["session", "rename", "api", "backend"])
            .status
            .success()
    );
    let sessions = home.sessions_json();
    let renamed = sessions.iter().find(|s| s["id"] == id.as_str()).unwrap();
    assert_eq!(renamed["alias"], "backend");
}

#[test]
fn session_starts_in_turkish_named_folder() {
    let home = TestHome::new();
    let dir = home.path().join("ön-yüz çalışma");
    std::fs::create_dir_all(&dir).unwrap();
    let id = home.start_shell("ön-yüz", Some(&dir));
    let sessions = home.sessions_json();
    let s = sessions.iter().find(|s| s["id"] == id.as_str()).unwrap();
    assert_eq!(s["workspace"].as_str().unwrap(), dir.to_string_lossy());
    assert_eq!(s["alias"], "ön-yüz");
}

#[test]
fn json_list_has_contract_fields() {
    let home = TestHome::new();
    home.start_shell("api", None);
    let s = &home.sessions_json()[0];
    for field in [
        "id",
        "alias",
        "workspace",
        "state",
        "started_at",
        "exit_code",
    ] {
        assert!(s.get(field).is_some(), "missing {field}: {s}");
    }
    assert!(s["started_at"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn daemon_crash_reports_lost_sessions_once() {
    let home = TestHome::new();
    home.start_shell("kayip", None);
    let pid = home.daemon_pid();
    let killed = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output()
        .unwrap();
    assert!(killed.status.success());
    assert!(wait_until(Duration::from_secs(10), || !process_alive(pid)));
    let first = home.weavr(&["sessions"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(
        text(&first.stderr).contains("kayip"),
        "{}",
        text(&first.stderr)
    );
    let second = home.weavr(&["sessions"]);
    assert!(
        !text(&second.stderr).contains("kayip"),
        "{}",
        text(&second.stderr)
    );
}

#[test]
fn daemon_stop_needs_confirmation_when_sessions_run() {
    let home = TestHome::new();
    home.start_shell("api", None);
    let pid = home.daemon_pid();
    let out = home.weavr(&["daemon", "stop"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(process_alive(pid));
    assert!(home.weavr(&["daemon", "stop", "--yes"]).status.success());
    assert!(wait_until(Duration::from_secs(10), || !process_alive(pid)));
}
