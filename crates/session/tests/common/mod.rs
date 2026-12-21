#![allow(dead_code)]

use std::time::{Duration, Instant};

use weavr_session::{CommandSpec, TermSize};

pub fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

pub fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub fn size80x24() -> TermSize {
    TermSize { cols: 80, rows: 24 }
}

/// Integer value of the last non-empty line on the screen.
pub fn last_number(screen: &str) -> Option<u32> {
    screen
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .and_then(|l| l.trim().parse().ok())
}

fn spec(program: &str, args: &[&str]) -> CommandSpec {
    CommandSpec {
        program: Some(program.to_owned()),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: std::env::temp_dir(),
    }
}

/// An interactive `cmd.exe` without AutoRun and without echoing its own commands.
pub fn cmd_shell() -> CommandSpec {
    spec("cmd.exe", &["/d", "/q", "/k"])
}

/// `cmd.exe /d /c` followed by the given words (kept as separate arguments so nothing is quoted).
pub fn cmd_run(words: &[&str]) -> CommandSpec {
    let mut args = vec!["/d", "/c"];
    args.extend_from_slice(words);
    spec("cmd.exe", &args)
}

pub fn powershell(script: &str) -> CommandSpec {
    spec(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}
