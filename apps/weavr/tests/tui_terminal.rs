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

/// SGR mouse report for a left click at 0-based (`col`, `row`), as Windows Terminal sends it.
fn click_at(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<0;{c};{r}M\x1b[<0;{c};{r}m", c = col + 1, r = row + 1).into_bytes()
}

#[test]
fn mouse_clicks_split_open_tabs_and_leave_in_a_real_terminal() {
    use ratatui::layout::Rect;
    use weavr_cli::messages::Messages;
    use weavr_cli::tui::hits::{
        Labels, Target, pane_buttons, sidebar_targets, status_button_rects,
    };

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

    // The terminal is 120x32; the only pane fills the area right of the 22-column sidebar.
    let labels = Labels::from_messages(&Messages::for_language("en"));
    let whole = Rect::new(0, 0, 120, 32);
    let pane = Rect::new(22, 0, 98, 31);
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

    let new_tab = sidebar_targets(Rect::new(0, 0, 22, 31), 1, 0)
        .into_iter()
        .find(|(_, t)| *t == Target::NewTab)
        .unwrap()
        .0;
    view.write_input(&click_at(new_tab.x + 2, new_tab.y))
        .unwrap();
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
    // Left pane (22,0,49,31): click inside it, then type there.
    view.write_input(&click_at(40, 15)).unwrap();
    view.write_input(b"echo SOLPANEL-METNI\r").unwrap();
    // Every row of the interface is full, so the screen text has no line breaks: cut it
    // into rows of the terminal's 120 columns.
    let row_of_output = || {
        let chars: Vec<char> = screen().chars().filter(|c| *c != '\n').collect();
        chars.chunks(120).position(|row| {
            row.iter()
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
        let chars: Vec<char> = screen().chars().filter(|c| *c != '\n').collect();
        for (i, r) in chars.chunks(120).enumerate() {
            eprintln!("DBG {i:02} {}", r.iter().collect::<String>());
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
    view.write_input(b"\x1b[<2;60;15M\x1b[<2;60;15m").unwrap();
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
    // Sidebar rows: tab (1), new tab (2), heading (3), the background session (4).
    view.write_input(&click_at(4, 4)).unwrap();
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
    // Sidebar rows: tab (1), new tab (2), heading (3), the background session (4).
    view.write_input(&click_at(4, 4)).unwrap();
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
    let chars: Vec<char> = screen().chars().filter(|c| *c != '\n').collect();
    let pane: Vec<String> = chars
        .chunks(120)
        .map(|row| {
            row.iter()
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
