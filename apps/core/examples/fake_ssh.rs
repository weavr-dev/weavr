//! Stands in for `ssh` in tests: runs what `weavr` was asked there with the state folder in `FAKE_SSH_HOME`,
//! or ends as `ssh` does for a server that is named after what is wrong with it.

use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.iter().skip_while(|a| *a != "--").nth(1);
    // Every time it was asked for a server, for a test that counts.
    let calls =
        std::env::var_os("FAKE_SSH_HOME").map(|home| std::path::Path::new(&home).join("calls"));
    let calls = calls.and_then(|f| {
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(f)
            .ok()
    });
    if let (Some(mut calls), Some(name)) = (calls, name) {
        let _ = std::io::Write::write_all(&mut calls, format!("{name}\n").as_bytes());
    }
    let (say, code) = match name.map(String::as_str) {
        Some("asks") => ("elif@asks: Permission denied (publickey).", 255),
        Some("away") => (
            "ssh: connect to host away port 22: Connection timed out",
            255,
        ),
        Some("bare") => ("sh: 1: exec: weavr: not found", 127),
        Some("old") => ("error: unrecognized subcommand 'relay-stdio'", 2),
        _ => {
            let set = |name: &str| std::env::var_os(name).unwrap_or_default();
            let mut weavr = Command::new(set("FAKE_SSH_WEAVR"));
            // The words after `exec weavr`, as the shell there would read them.
            let asked = args.last().map(String::as_str).unwrap_or_default();
            let asked = asked.split_once("exec weavr ").map_or("", |(_, rest)| rest);
            weavr.args(asked.trim_end_matches('\'').split_whitespace());
            weavr
                .env("WEAVR_HOME", set("FAKE_SSH_HOME"))
                .env_remove("WEAVR_IN_SESSION");
            // What the service that started this was told about itself.
            weavr.env_remove("WEAVR_SPAWNED_DAEMON");
            println!("Hoş geldin");
            let ended = weavr.status().ok().and_then(|status| status.code());
            return ExitCode::from(ended.and_then(|c| u8::try_from(c).ok()).unwrap_or(1));
        }
    };
    eprintln!("{say}");
    ExitCode::from(code)
}
