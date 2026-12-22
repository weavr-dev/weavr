//! `weavr-core`: the local service, started by the surfaces when none runs. It has no window and
//! no commands; `weavr daemon run` keeps it in the foreground, `weavr daemon stop` ends it.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::process::ExitCode;

use weavr_client::{StatePaths, WITH_PARENT};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (None, _) => {}
        (Some(WITH_PARENT), None) => weavr_core::end_with_parent(),
        (Some("--version"), None) => {
            // The whole build, as the running service names itself: a surface compares them.
            let _ = writeln!(std::io::stdout(), "weavr-core {}", weavr_client::BUILD);
            return ExitCode::SUCCESS;
        }
        _ => return ExitCode::from(2),
    }
    let ran = StatePaths::resolve()
        .map_err(anyhow::Error::from)
        .and_then(|paths| weavr_core::daemon::run(&paths));
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        // Why is in the log.
        Err(_) => ExitCode::FAILURE,
    }
}
