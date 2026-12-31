//! `weavr-core`: the local service, started by the surfaces when none runs. It has no window and
//! no commands; `weavr daemon run` keeps it in the foreground, `weavr daemon stop` ends it.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::process::ExitCode;

use weavr_client::{STATUS_LINE, StatePaths, UPDATE_ALONE, WITH_PARENT};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (None, _) => weavr_core::keep_nothing_of_the_starter(),
        (Some(WITH_PARENT), None) => {
            weavr_core::keep_nothing_of_the_starter();
            weavr_core::end_with_parent();
        }
        (Some("--version"), None) => {
            // The whole build, as the running service names itself: a surface compares them.
            let _ = writeln!(std::io::stdout(), "weavr-core {}", weavr_client::BUILD);
            return ExitCode::SUCCESS;
        }
        (Some(STATUS_LINE), None) => {
            // Whatever comes of it, nothing is shown there.
            weavr_core::hand_on_limits();
            return ExitCode::SUCCESS;
        }
        (Some(UPDATE_ALONE), None) => {
            let done = StatePaths::resolve().ok();
            let done = done.and_then(|paths| weavr_core::update_alone(&paths));
            let said = done.and_then(|view| serde_json::to_string(&view).ok());
            return match said {
                Some(said) if writeln!(std::io::stdout(), "{said}").is_ok() => ExitCode::SUCCESS,
                _ => ExitCode::FAILURE,
            };
        }
        _ => return ExitCode::from(2),
    }
    let Ok(paths) = StatePaths::resolve() else {
        return ExitCode::FAILURE;
    };
    if weavr_core::daemon::run(&paths).is_ok() {
        return ExitCode::SUCCESS;
    }
    // Why is in the log. A newer version may start where this one does not.
    weavr_core::look_for_a_cure(&paths);
    ExitCode::FAILURE
}
