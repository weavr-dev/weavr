//! §3.4 and AC-7 on Windows (ConPTY): Turkish text, resize, long output, Ctrl+C.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use common::*;
use weavr_session::{CommandSpec, ProcessStatus, PtyProcess, SCROLLBACK_LINES, TermSize};

#[test]
fn ac7_turkish_text_round_trips_through_pty() {
    let p = PtyProcess::spawn(&cmd_shell(), size80x24()).unwrap();
    p.write_input("echo çğıöşü ÇĞİÖŞÜ\r".as_bytes()).unwrap();
    let ok = wait_until(secs(10), || {
        p.screen_text().matches("çğıöşü ÇĞİÖŞÜ").count() >= 2
    });
    assert!(ok, "screen:\n{}", p.screen_text());
    p.kill().unwrap();
}

/// Some tools fill every row to its end; the rows must not run into one line (`adapter-2` A-1).
#[test]
fn rows_filled_to_the_edge_stay_apart() {
    let script = "[Console]::Write('ust'.PadRight(80)+'alt'.PadRight(80)); Start-Sleep 30";
    let p = PtyProcess::spawn(&powershell(script), size80x24()).unwrap();
    let rows = || -> Vec<String> {
        let rows = p.screen_rows();
        rows.iter().map(|r| r.trim().to_owned()).collect()
    };
    let ok = wait_until(secs(20), || rows().windows(2).any(|w| w == ["ust", "alt"]));
    assert!(ok, "rows:\n{:?}", rows());
    p.kill().unwrap();
}

#[test]
fn ac7_resize_keeps_process_alive_and_reports_new_width() {
    let script = "while($true){[Console]::WindowWidth; Start-Sleep -Milliseconds 300}";
    let p = PtyProcess::spawn(&powershell(script), size80x24()).unwrap();
    assert!(
        wait_until(secs(20), || last_number(&p.screen_text()) == Some(80)),
        "screen:\n{}",
        p.screen_text()
    );
    p.resize(TermSize {
        cols: 100,
        rows: 30,
    })
    .unwrap();
    assert!(
        wait_until(secs(10), || last_number(&p.screen_text()) == Some(100)),
        "screen:\n{}",
        p.screen_text()
    );
    assert_eq!(p.status(), ProcessStatus::Running);
    p.kill().unwrap();
}

#[test]
fn ac7_long_output_reaches_screen_in_order() {
    let words = [
        "for",
        "/L",
        "%i",
        "in",
        "(1,1,5000)",
        "do",
        "@echo",
        "satir-%i",
    ];
    let p = PtyProcess::spawn(&cmd_run(&words), size80x24()).unwrap();
    assert!(p.wait_exit(secs(60)).is_some(), "still running");
    let expected: Vec<String> = (4978..=5000).map(|i| format!("satir-{i}")).collect();
    let ok = wait_until(secs(5), || {
        let screen = p.screen_text();
        let lines: Vec<&str> = screen
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        lines.len() >= expected.len() && lines[lines.len() - expected.len()..] == expected[..]
    });
    assert!(ok, "screen:\n{}", p.screen_text());
    assert!(p.scrollback_len() > 0);
}

#[test]
fn ac7_ctrl_c_reaches_process() {
    let p = PtyProcess::spawn(&cmd_shell(), size80x24()).unwrap();
    p.write_input(b"ping -n 60 127.0.0.1\r").unwrap();
    assert!(
        wait_until(secs(15), || p.screen_text().matches("127.0.0.1").count()
            >= 3),
        "screen:\n{}",
        p.screen_text()
    );
    p.write_input(&[0x03]).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    p.write_input(b"echo ctrl-c-sonrasi\r").unwrap();
    let ok = wait_until(secs(10), || {
        p.screen_text().matches("ctrl-c-sonrasi").count() >= 2
    });
    assert!(ok, "screen:\n{}", p.screen_text());
    p.kill().unwrap();
}

#[test]
fn exited_process_reports_exit_code() {
    let p = PtyProcess::spawn(&cmd_run(&["exit", "7"]), size80x24()).unwrap();
    assert_eq!(
        p.wait_exit(secs(10)),
        Some(ProcessStatus::Exited { code: Some(7) })
    );
    assert_eq!(p.status(), ProcessStatus::Exited { code: Some(7) });
}

#[test]
fn output_flood_without_subscriber_keeps_scrollback_bounded() {
    let words = [
        "for",
        "/L",
        "%i",
        "in",
        "(1,1,20000)",
        "do",
        "@echo",
        "flood-%i",
    ];
    let p = PtyProcess::spawn(&cmd_run(&words), size80x24()).unwrap();
    assert!(p.wait_exit(secs(60)).is_some(), "still running");
    let last = || p.screen_text().contains("flood-20000");
    assert!(wait_until(secs(10), last), "{}", p.screen_text());
    assert_eq!(p.scrollback_len(), SCROLLBACK_LINES);
}

#[test]
fn subscriber_receives_live_output() {
    let p = PtyProcess::spawn(&cmd_shell(), size80x24()).unwrap();
    let mut rx = p.subscribe();
    p.write_input(b"echo canli-cikti\r").unwrap();
    let mut seen = Vec::new();
    let ok = wait_until(secs(10), || {
        while let Ok(chunk) = rx.try_recv() {
            seen.extend_from_slice(&chunk);
        }
        String::from_utf8_lossy(&seen).contains("canli-cikti")
    });
    assert!(ok);
    p.kill().unwrap();
}

#[test]
fn snapshot_and_subscribe_split_output_without_gap_or_overlap() {
    let p = PtyProcess::spawn(&cmd_shell(), size80x24()).unwrap();
    p.write_input(b"echo once-yazilan\r").unwrap();
    assert!(wait_until(secs(10), || p
        .screen_text()
        .matches("once-yazilan")
        .count()
        >= 2));
    let (snapshot, mut rx) = p.snapshot_and_subscribe();
    let snapshot = String::from_utf8_lossy(&snapshot).into_owned();
    assert!(snapshot.contains("once-yazilan"), "{snapshot}");
    assert!(!snapshot.contains("sonra-yazilan"));
    p.write_input(b"echo sonra-yazilan\r").unwrap();
    let mut live = Vec::new();
    assert!(wait_until(secs(10), || {
        while let Ok(chunk) = rx.try_recv() {
            live.extend_from_slice(&chunk);
        }
        String::from_utf8_lossy(&live).contains("sonra-yazilan")
    }));
    assert!(!String::from_utf8_lossy(&live).contains("once-yazilan"));
    p.kill().unwrap();
}

#[test]
fn a_screen_snapshot_has_no_history_and_the_full_one_has() {
    let words = [
        "for",
        "/L",
        "%i",
        "in",
        "(1,1,200)",
        "do",
        "@echo",
        "satir-%i",
    ];
    let p = PtyProcess::spawn(&cmd_run(&words), size80x24()).unwrap();
    assert!(p.wait_exit(secs(60)).is_some(), "still running");
    assert!(wait_until(secs(5), || p
        .screen_text()
        .contains("satir-200")));
    let full = String::from_utf8_lossy(&p.snapshot()).into_owned();
    assert!(
        full.contains("satir-1\x1b[m") || full.contains("satir-1\r"),
        "history is in the full snapshot"
    );
    let (screen, _) = p.view_screen_and_subscribe();
    let screen = String::from_utf8_lossy(&screen).into_owned();
    assert!(screen.contains("satir-200"));
    assert!(
        !screen.contains("satir-10\x1b") && !screen.contains("satir-100\r"),
        "no history when catching up"
    );
}

#[test]
fn a_browser_view_is_split_from_live_output_without_gap_or_overlap() {
    let p = PtyProcess::spawn(&cmd_shell(), size80x24()).unwrap();
    let both = |word: &str| wait_until(secs(10), || p.screen_text().matches(word).count() >= 2);
    p.write_input(b"echo birinci\r").unwrap();
    assert!(both("birinci"));
    let (start, mut live) = p.view_snapshot_and_subscribe();
    p.write_input(b"echo ikinci\r").unwrap();
    assert!(both("ikinci"));
    let (caught_up, mut later) = p.view_screen_and_subscribe();
    p.write_input(b"echo sonuncu\r").unwrap();
    assert!(both("sonuncu"));

    let shown = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let rest = |rx: &mut tokio::sync::broadcast::Receiver<std::sync::Arc<[u8]>>| {
        let mut bytes = Vec::new();
        while let Ok(chunk) = rx.try_recv() {
            bytes.extend_from_slice(&chunk);
        }
        shown(&bytes)
    };
    let (start, caught_up) = (shown(&start), shown(&caught_up));
    let (live, later) = (rest(&mut live), rest(&mut later));
    assert!(start.contains("birinci") && !start.contains("ikinci"));
    assert!(!live.contains("birinci") && live.contains("ikinci") && live.contains("sonuncu"));
    assert!(caught_up.contains("ikinci") && !caught_up.contains("sonuncu"));
    assert!(!later.contains("ikinci") && later.contains("sonuncu"));
    p.kill().unwrap();
}

/// The folder with a `conpty.dll` that Windows did not bring, for the tests below.
const FOREIGN: &str = "WEAVR_TEST_FOREIGN_FOLDER";

/// The pseudo terminal library looks for a `conpty.dll` once per process, so the look is taken in
/// a process of its own. The file there is a copy of the system's `kernel32.dll`: it has all that
/// is asked of it, so whoever finds it takes it and keeps it, and Windows lets nobody remove a
/// library that is in use. A file that could not do the work would be passed over without a sign.
#[test]
fn the_pseudo_terminal_comes_from_windows_own_folder() {
    let foreign = tempfile::tempdir().unwrap();
    let system = std::env::var_os("SystemRoot").unwrap();
    let real = Path::new(&system).join(r"System32\kernel32.dll");
    std::fs::copy(real, foreign.path().join("conpty.dll")).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let first = [foreign.path().to_owned()];
    let path = std::env::join_paths(first.into_iter().chain(std::env::split_paths(&path)));
    let ran = Command::new(std::env::current_exe().unwrap())
        .args(["opens_a_terminal", "--exact", "--ignored", "--nocapture"])
        .env("PATH", path.unwrap())
        .env(FOREIGN, foreign.path())
        .current_dir(foreign.path())
        .output()
        .unwrap();
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (out, err) = (said(&ran.stdout), said(&ran.stderr));
    assert!(ran.status.success(), "{out}\n{err}");
}

/// Not a test of its own: opens a terminal where another `conpty.dll` lies in the current folder
/// and in one of `PATH`.
#[test]
#[ignore = "run by the test above"]
fn opens_a_terminal() {
    let foreign = std::env::var_os(FOREIGN).unwrap();
    let foreign = Path::new(&foreign);
    let this = std::env::current_exe().unwrap();
    let inside = CommandSpec {
        program: Some(this.to_str().unwrap().to_owned()),
        args: ["finds_libraries_as_ever", "--exact", "--ignored"]
            .map(String::from)
            .to_vec(),
        cwd: foreign.to_owned(),
    };
    let p = PtyProcess::spawn(&inside, size80x24()).unwrap();
    let ended = p.wait_exit(secs(30));
    let well = Some(ProcessStatus::Exited { code: Some(0) });
    assert_eq!(ended, well, "screen:\n{}", p.screen_text());
    // The program in the terminal had it open and may need a moment to be gone.
    let file = foreign.join("conpty.dll");
    let unused = wait_until(secs(5), || std::fs::remove_file(&file).is_ok());
    assert!(unused, "the terminal was opened with {}", file.display());
}

/// Not a test of its own: what Weavr settles for itself is not handed down to the programs in its
/// terminals. This one, without Weavr's part, takes the library of the folder it was started in.
#[test]
#[ignore = "run inside a terminal by the test above"]
fn finds_libraries_as_ever() {
    let foreign = std::env::var_os(FOREIGN).unwrap();
    let size = portable_pty::PtySize::default();
    let pair = portable_pty::native_pty_system().openpty(size).unwrap();
    // Closing it would wait for somebody to read; it ends with this process.
    std::mem::forget(pair);
    let file = Path::new(&foreign).join("conpty.dll");
    assert!(std::fs::remove_file(file).is_err(), "it was not in use");
}
