//! `weavr` on a pseudo terminal of its own, for tests that look at the screen and click.
#![allow(dead_code)]

use std::path::Path;
use std::time::Duration;

use weavr_session::{CommandSpec, PtyProcess, TermSize};

use super::support::{CORE, TestHome, cli, wait_until};

/// Runs `weavr` with `command` in `cwd` on a terminal of its own. This pseudo terminal marks
/// its program as inside a Weavr session; the mark is taken off unless `env` sets it.
pub fn run_in_terminal(
    home: &TestHome,
    cwd: &Path,
    command: &[&str],
    env: &[(&str, &str)],
) -> PtyProcess {
    let root = home.path().display().to_string();
    let credential = home.path().join("credential.test").display().to_string();
    let base = [
        ("WEAVR_LANG", "en"),
        // No test looks for releases on the internet.
        ("WEAVR_RELEASES_URL", "http://127.0.0.1:9"),
        ("WEAVR_NO_COUNT", "1"),
        ("WEAVR_HOME", root.as_str()),
        ("WEAVR_CORE", CORE),
        ("WEAVR_CREDENTIAL_FILE", credential.as_str()),
        (weavr_session::SESSION_MARKER_ENV, ""),
    ];
    let mut args = vec!["/d".to_owned(), "/c".to_owned()];
    for (name, value) in base.iter().chain(env) {
        args.extend(["set".to_owned(), format!("{name}={value}&&")]);
    }
    args.push(cli().to_owned());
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

/// The rows of the 120-column screen. Its text has a line break only after a row that is not
/// full; full rows follow each other without one.
pub fn rows(screen: &str) -> Vec<String> {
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
pub fn find(screen: &str, text: &str) -> Option<(u16, u16)> {
    rows(screen).iter().enumerate().find_map(|(row, line)| {
        let col = line[..line.find(text)?].chars().count();
        Some((u16::try_from(col).ok()?, u16::try_from(row).ok()?))
    })
}

/// Clicks `text` as a person does: a window that has just changed takes no press yet.
pub fn click_text(view: &PtyProcess, text: &str) {
    std::thread::sleep(Duration::from_millis(600));
    let (col, row) = find(&view.screen_text(), text)
        .unwrap_or_else(|| panic!("no {text:?} in:\n{}", view.screen_text()));
    view.write_input(&click_at(col + 1, row)).unwrap();
}

/// Clicks `text` once it is on the screen.
pub fn click_text_when(view: &PtyProcess, text: &str) {
    assert!(
        wait_until(Duration::from_secs(20), || view
            .screen_text()
            .contains(text)),
        "no {text:?} in:\n{}",
        view.screen_text()
    );
    click_text(view, text);
}

pub fn right_click_at(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<2;{c};{r}M\x1b[<2;{c};{r}m", c = col + 1, r = row + 1).into_bytes()
}

/// SGR mouse report for a left click at 0-based (`col`, `row`), as Windows Terminal sends it.
pub fn click_at(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<0;{c};{r}M\x1b[<0;{c};{r}m", c = col + 1, r = row + 1).into_bytes()
}
