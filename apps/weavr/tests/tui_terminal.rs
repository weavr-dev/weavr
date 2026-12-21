//! `weavr workspace open` inside a real pseudo terminal (Windows). Stands in for the manual
//! check of PR-5: typing, splitting, leaving and reopening the same layout.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::Path;
use std::time::Duration;

use support::*;
use weavr_session::{CommandSpec, ProcessStatus, PtyProcess, TermSize};

fn open_in_terminal(home: &TestHome, work: &Path) -> PtyProcess {
    let args = vec![
        "/d".to_owned(),
        "/c".to_owned(),
        "set".to_owned(),
        "WEAVR_LANG=en&&".to_owned(),
        "set".to_owned(),
        format!("WEAVR_HOME={}&&", home.path().display()),
        env!("CARGO_BIN_EXE_weavr").to_owned(),
        "workspace".to_owned(),
        "open".to_owned(),
        work.display().to_string(),
    ];
    let spec = CommandSpec {
        program: Some("cmd.exe".into()),
        args,
        cwd: home.path().to_path_buf(),
    };
    PtyProcess::spawn(
        &spec,
        TermSize {
            cols: 120,
            rows: 32,
        },
    )
    .unwrap()
}

#[test]
fn tui_in_a_real_terminal_types_splits_detaches_and_reopens() {
    let home = TestHome::new();
    let work = home.path().join("proje");
    std::fs::create_dir_all(&work).unwrap();

    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("1 running")),
        "screen:\n{}",
        screen()
    );
    std::thread::sleep(Duration::from_secs(1));
    view.write_input("echo tuiden-gelen çğış\r".as_bytes())
        .unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || screen()
            .matches("tuiden-gelen çğış")
            .count()
            >= 2),
        "screen:\n{}",
        screen()
    );

    view.write_input(b"\x02%").unwrap();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("2 running")),
        "screen:\n{}",
        screen()
    );
    assert_eq!(home.sessions_json().len(), 2);

    view.write_input(b"\x02d").unwrap();
    assert!(
        matches!(
            view.wait_exit(Duration::from_secs(10)),
            Some(ProcessStatus::Exited { code: Some(0) })
        ),
        "screen:\n{}",
        screen()
    );

    let again = open_in_terminal(&home, &work);
    let screen = || again.screen_text();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("2 running")),
        "screen:\n{}",
        screen()
    );
    assert_eq!(
        home.sessions_json().len(),
        2,
        "reopening must not start new sessions"
    );
    again.write_input(b"\x02d").unwrap();
    assert!(again.wait_exit(Duration::from_secs(10)).is_some());
}
