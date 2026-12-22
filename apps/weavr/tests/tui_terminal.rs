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
    let work = work.display().to_string();
    run_in_terminal(home, home.path(), &["workspace", "open", &work], false)
}

/// Runs `weavr` with `command` in `cwd` on a terminal of its own; `inside` leaves the mark of
/// a Weavr session in place, which this pseudo terminal otherwise sets.
fn run_in_terminal(home: &TestHome, cwd: &Path, command: &[&str], inside: bool) -> PtyProcess {
    let mark = format!(
        "{}={}&&",
        weavr_session::SESSION_MARKER_ENV,
        if inside { "1" } else { "" }
    );
    let mut args: Vec<String> = ["/d", "/c", "set", "WEAVR_LANG=en&&", "set"]
        .map(str::to_owned)
        .to_vec();
    args.push(format!("WEAVR_HOME={}&&", home.path().display()));
    args.extend(["set".to_owned(), mark]);
    args.push(env!("CARGO_BIN_EXE_weavr").to_owned());
    args.extend(command.iter().map(|s| (*s).to_owned()));
    let spec = CommandSpec {
        program: Some("cmd.exe".into()),
        args,
        cwd: cwd.to_path_buf(),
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

/// The rows of the 120-column screen. Its text has a line break only after a row that is not
/// full; full rows follow each other without one.
fn rows(screen: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for line in screen.split('\n') {
        let cells: Vec<char> = line.chars().collect();
        if cells.is_empty() {
            rows.push(String::new());
        }
        rows.extend(cells.chunks(120).map(|r| r.iter().collect::<String>()));
    }
    rows
}

/// Where `text` is on the screen, as (col, row).
fn find(screen: &str, text: &str) -> Option<(u16, u16)> {
    rows(screen).iter().enumerate().find_map(|(row, line)| {
        let col = line[..line.find(text)?].chars().count();
        Some((u16::try_from(col).ok()?, u16::try_from(row).ok()?))
    })
}

fn click_text(view: &PtyProcess, text: &str) {
    let (col, row) = find(&view.screen_text(), text)
        .unwrap_or_else(|| panic!("no {text:?} in:\n{}", view.screen_text()));
    view.write_input(&click_at(col + 1, row)).unwrap();
}

fn right_click_at(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<2;{c};{r}M\x1b[<2;{c};{r}m", c = col + 1, r = row + 1).into_bytes()
}

/// SGR mouse report for a left click at 0-based (`col`, `row`), as Windows Terminal sends it.
fn click_at(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<0;{c};{r}M\x1b[<0;{c};{r}m", c = col + 1, r = row + 1).into_bytes()
}

#[test]
fn mouse_clicks_split_open_tabs_and_leave_in_a_real_terminal() {
    use ratatui::layout::Rect;
    use weavr_cli::messages::Messages;
    use weavr_cli::tui::hits::{Labels, Target, pane_buttons, status_button_rects};

    let home = TestHome::new();
    let work = home.path().join("fare");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("1 running")),
        "screen:\n{}",
        screen()
    );
    assert!(screen().contains("[Leave]"), "screen:\n{}", screen());
    std::thread::sleep(Duration::from_secs(1));

    // The terminal is 120x32; the only pane is right of the 22-column
    // sidebar and under the tab row.
    let labels = Labels::from_messages(&Messages::for_language("en"));
    let whole = Rect::new(0, 0, 120, 32);
    let pane = Rect::new(22, 1, 98, 30);
    let split = pane_buttons(pane, weavr_session::PaneId(0), &labels)
        .into_iter()
        .find(|(_, t)| matches!(t, Target::SplitSide(_)))
        .unwrap()
        .0;
    view.write_input(&click_at(split.x + 1, split.y)).unwrap();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("2 running")),
        "clicking [|] splits the pane:\n{}",
        screen()
    );

    click_text(&view, "[+ New tab]");
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("3 running")),
        "clicking the new-tab button opens a tab:\n{}",
        screen()
    );

    // Mouse reports never reach the shell as typed text.
    view.write_input("echo fareden-sonra\r".as_bytes()).unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || screen()
            .matches("fareden-sonra")
            .count()
            >= 2),
        "screen:\n{}",
        screen()
    );
    assert!(!screen().contains("[<0;"), "screen:\n{}", screen());

    let leave = status_button_rects(whole, &labels)
        .into_iter()
        .find(|(_, t)| *t == Target::Quit)
        .unwrap()
        .0;
    view.write_input(&click_at(leave.x + 1, leave.y)).unwrap();
    assert!(
        matches!(
            view.wait_exit(Duration::from_secs(10)),
            Some(ProcessStatus::Exited { code: Some(0) })
        ),
        "clicking [Leave] leaves the interface:\n{}",
        screen()
    );
    assert_eq!(home.sessions_json().len(), 3, "the sessions keep running");
}

fn read_clipboard() -> String {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ])
        .creation_flags(0x0800_0000)
        .output()
        .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .trim_end_matches(['\r', '\n'])
        .to_owned()
}

/// The founder's report: selecting in one pane also selected the next one. Writes the real
/// clipboard, so it runs only on request (`-- --ignored`); the previous text is put back.
#[test]
#[ignore = "changes the user's clipboard"]
fn dragging_across_panes_copies_only_the_pane_where_it_started() {
    let home = TestHome::new();
    let work = home.path().join("secim");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    std::thread::sleep(Duration::from_secs(1));
    view.write_input(b"\x02%").unwrap();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("2 running")));
    std::thread::sleep(Duration::from_secs(1));
    // Left pane (22,1,49,30): click inside it, then type there.
    view.write_input(&click_at(40, 15)).unwrap();
    view.write_input(b"echo SOLPANEL-METNI\r").unwrap();
    let row_of_output = || {
        rows(&screen()).iter().position(|row| {
            row.chars()
                .skip(23)
                .collect::<String>()
                .starts_with("SOLPANEL-METNI ")
        })
    };
    assert!(
        wait_until(Duration::from_secs(15), || row_of_output().is_some()),
        "{}",
        screen()
    );
    view.write_input(b"\x02%").unwrap(); // something different in the right pane's neighbourhood
    assert!(wait_until(Duration::from_secs(20), || screen().contains("3 running")));
    std::thread::sleep(Duration::from_secs(1));
    let row = u16::try_from(row_of_output().unwrap()).unwrap();

    let before = read_clipboard();
    let drag = format!(
        "\x1b[<0;24;{r}M\x1b[<32;60;{r}M\x1b[<32;110;{r}M\x1b[<0;110;{r}m",
        r = row + 1
    );
    view.write_input(drag.as_bytes()).unwrap();
    let copied = wait_until(Duration::from_secs(10), || {
        screen().contains("Copied 14 characters.")
    });
    if !copied {
        for (i, r) in rows(&screen()).iter().enumerate() {
            eprintln!("DBG {i:02} {r}");
        }
        eprintln!("DBG row={row} clipboard={:?}", read_clipboard());
    }
    let clipboard = read_clipboard();
    use std::io::Write;
    let mut restore = std::process::Command::new("clip.exe")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let units: Vec<u8> = before.encode_utf16().flat_map(u16::to_le_bytes).collect();
    restore.stdin.take().unwrap().write_all(&units).unwrap();
    restore.wait().unwrap();
    view.write_input(b"\x02d").unwrap();
    let _ = view.wait_exit(Duration::from_secs(10));

    assert!(copied, "{}", screen());
    assert_eq!(clipboard, "SOLPANEL-METNI");
}

/// Right click pastes the clipboard into the pane. Writes the real clipboard, so it runs
/// only on request (`-- --ignored`); the previous text is put back.
#[test]
#[ignore = "changes the user's clipboard"]
fn right_click_pastes_the_clipboard_into_the_pane() {
    let home = TestHome::new();
    let work = home.path().join("sagtik");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    std::thread::sleep(Duration::from_secs(1));

    let before = read_clipboard();
    let set = |text: &str| {
        use std::io::Write;
        let mut clip = std::process::Command::new("clip.exe")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        clip.stdin.take().unwrap().write_all(&units).unwrap();
        clip.wait().unwrap();
    };
    set("echo SAGTIK-YAPISTIR\r\n");
    view.write_input(&right_click_at(60, 15)).unwrap();
    let menu = wait_until(Duration::from_secs(5), || screen().contains("  Paste"));
    assert!(menu, "{}", screen());
    click_text(&view, "Paste");
    let pasted = wait_until(Duration::from_secs(15), || {
        screen().matches("SAGTIK-YAPISTIR").count() >= 2
    });
    set(&before);
    view.write_input(b"\x02d").unwrap();
    let _ = view.wait_exit(Duration::from_secs(10));
    assert!(pasted, "{}", screen());
}

#[test]
fn a_closed_pane_can_be_brought_back_from_the_sidebar() {
    let home = TestHome::new();
    let work = home.path().join("geri");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    std::thread::sleep(Duration::from_secs(1));
    view.write_input(b"\x02%").unwrap();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("2 running")));
    std::thread::sleep(Duration::from_secs(1));
    view.write_input("echo arka-plan-oturumu\r".as_bytes())
        .unwrap();
    assert!(wait_until(Duration::from_secs(15), || screen()
        .matches("arka-plan-oturumu")
        .count()
        >= 2));
    view.write_input(b"\x02x").unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || screen().contains("Background:")
            && screen().contains("1 running")),
        "{}",
        screen()
    );
    assert_eq!(screen().matches("arka-plan-oturumu").count(), 0);
    // The session is on the row under the heading.
    let (_, heading) = find(&screen(), "Background:").unwrap();
    view.write_input(&click_at(4, heading + 1)).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || screen().contains("2 running")
            && screen().matches("arka-plan-oturumu").count() >= 2),
        "the session comes back with its screen:\n{}",
        screen()
    );
    assert_eq!(home.sessions_json().len(), 2, "no new session was started");
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

#[test]
fn sessions_started_elsewhere_in_the_folder_are_listed_as_background() {
    let home = TestHome::new();
    let work = home.path().join("disari");
    std::fs::create_dir_all(&work).unwrap();
    let other = home.path().join("baska");
    std::fs::create_dir_all(&other).unwrap();
    let start = |name: &str, cwd: &std::path::Path| {
        let out = home.weavr(&[
            "session",
            "start",
            "--name",
            name,
            "--cwd",
            &cwd.display().to_string(),
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    start("cli-oturumu", &work);
    start("baska-klasor", &other);

    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    assert!(
        wait_until(Duration::from_secs(10), || screen().contains("Background:")
            && screen().contains("cli-oturumu")),
        "{}",
        screen()
    );
    assert!(
        !screen().contains("baska-klasor"),
        "only this folder's sessions:\n{}",
        screen()
    );
    // The session is on the row under the heading.
    let (_, heading) = find(&screen(), "Background:").unwrap();
    view.write_input(&click_at(4, heading + 1)).unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || screen().contains("2 running")
            && screen().contains(" cli-oturumu ")),
        "the session opens in a pane:\n{}",
        screen()
    );
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

#[test]
fn reopening_a_workspace_brings_the_history_back_for_the_wheel() {
    let home = TestHome::new();
    let work = home.path().join("gecmis");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    std::thread::sleep(Duration::from_secs(1));
    view.write_input(b"for /L %i in (1,1,80) do @echo satir-%i\r")
        .unwrap();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("satir-80")),
        "{}",
        screen()
    );
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());

    let again = open_in_terminal(&home, &work);
    let screen = || again.screen_text();
    assert!(
        wait_until(Duration::from_secs(20), || screen().contains("satir-80")),
        "{}",
        screen()
    );
    std::thread::sleep(Duration::from_millis(500));
    for _ in 0..25 {
        again.write_input(b"\x1b[<64;60;15M").unwrap();
    }
    assert!(
        wait_until(Duration::from_secs(10), || screen().contains("satir-2 ")),
        "the oldest lines are in the reopened pane's history:\n{}",
        screen()
    );
    // Scrolled back so that history and screen meet inside the pane: the numbered lines
    // must follow each other with no blank row between them.
    for _ in 0..25 {
        again.write_input(b"\x1b[<65;60;15M").unwrap();
    }
    std::thread::sleep(Duration::from_millis(300));
    again
        .write_input(b"\x1b[<64;60;15M\x1b[<64;60;15M\x1b[<64;60;15M")
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let pane: Vec<String> = rows(&screen())
        .iter()
        .map(|row| {
            row.chars()
                .skip(23)
                .take(90)
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .collect();
    let numbered: Vec<usize> = pane
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("satir-"))
        .map(|(i, _)| i)
        .collect();
    assert!(numbered.len() > 3, "{pane:#?}");
    let (first, last) = (numbered[0], *numbered.last().unwrap());
    assert_eq!(
        last - first + 1,
        numbered.len(),
        "a gap between history and screen:\n{pane:#?}"
    );
    again.write_input(b"\x02d").unwrap();
    assert!(again.wait_exit(Duration::from_secs(10)).is_some());
}

#[test]
fn a_session_started_while_the_interface_is_open_appears_in_the_background_list() {
    let home = TestHome::new();
    let work = home.path().join("canli");
    std::fs::create_dir_all(&work).unwrap();
    let view = open_in_terminal(&home, &work);
    let screen = || view.screen_text();
    assert!(wait_until(Duration::from_secs(20), || screen().contains("1 running")));
    let out = home.weavr(&[
        "session",
        "start",
        "--name",
        "sonradan",
        "--cwd",
        &work.display().to_string(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        wait_until(Duration::from_secs(10), || screen().contains("sonradan")),
        "{}",
        screen()
    );
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

#[test]
fn a_plain_weavr_opens_the_interface_and_workspaces_are_switched_with_the_mouse() {
    let home = TestHome::new();
    let first = home.path().join("birinci");
    let second = home.path().join("ikinci");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let view = run_in_terminal(&home, &first, &[], false);
    let screen = || view.screen_text();
    let shows = |text: &str| {
        assert!(
            wait_until(Duration::from_secs(20), || screen().contains(text)),
            "no {text:?} in:\n{}",
            screen()
        );
    };
    shows("1 running");
    shows("▸ birinci");
    std::thread::sleep(Duration::from_secs(1));
    view.write_input(b"echo birinci-alan\r").unwrap();
    shows("birinci-alan");

    // A folder that is not there keeps the window open and says so.
    click_text(&view, "[+ Workspace]");
    shows("New workspace");
    view.write_input(b"yok\r").unwrap();
    shows("There is no such folder.");
    view.write_input(b"\x7f\x7f\x7fikinci\r").unwrap();
    shows("▸ ikinci");
    assert!(
        wait_until(Duration::from_secs(20), || home.sessions_json().len() == 2
            && screen().contains("1 running")),
        "{}",
        screen()
    );
    std::thread::sleep(Duration::from_secs(1));

    // Nothing typed into a menu reaches the shell; the tab gets the name typed in the window.
    let (col, row) = find(&screen(), "[+ New tab]").unwrap();
    view.write_input(&right_click_at(col - 4, row)).unwrap();
    shows("Rename the tab");
    view.write_input(b"exit\r").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    view.write_input(&right_click_at(col - 4, row)).unwrap();
    shows("Rename the tab");
    click_text(&view, "Rename the tab");
    shows("Tab name");
    view.write_input("sunucu günlüğü\r".as_bytes()).unwrap();
    shows("sunucu günlüğü ");

    // Back to the first: its session never stopped and its screen comes back.
    click_text(&view, "  birinci");
    shows("▸ birinci");
    shows("birinci-alan");
    let running = |v: &serde_json::Value| v["state"] == "running";
    assert!(home.sessions_json().iter().filter(|s| running(s)).count() >= 2);

    // A workspace whose sessions run stays on the list, with the reason.
    let (col, row) = find(&screen(), "  ikinci").unwrap();
    view.write_input(&right_click_at(col + 3, row)).unwrap();
    shows("Take off the list");
    click_text(&view, "Take off the list");
    shows("Sessions still run in this workspace.");
    view.write_input(b"\r").unwrap();
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

#[test]
fn a_plain_weavr_inside_a_session_does_not_nest() {
    let home = TestHome::new();
    let view = run_in_terminal(&home, home.path(), &[], true);
    assert!(matches!(
        view.wait_exit(Duration::from_secs(10)),
        Some(ProcessStatus::Exited { code: Some(2) })
    ));
    assert!(
        view.screen_text().contains("already inside Weavr"),
        "{}",
        view.screen_text()
    );
}

#[test]
fn a_plain_weavr_without_a_terminal_prints_the_help() {
    let home = TestHome::new();
    let out = home.weavr(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Usage: weavr"));
    assert!(!home.path().join("daemon.json").exists(), "nothing started");
}
