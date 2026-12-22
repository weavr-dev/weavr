//! Connecting surfaces to the local service, starting it on first use (§3.1 item 1).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use weavr_types::{ANSWERING_ENV, SERVICE_MARKER_ENV};

use crate::connection::{ConnectError, Connection, connect};
use crate::paths::StatePaths;

/// How long a command waits for a freshly started service.
const START_TIMEOUT: Duration = Duration::from_secs(15);
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// Connects to the local service; if none runs, starts one in the background, without a window,
/// and connects. `program` is the path of the running program: the service is looked for next
/// to it.
pub async fn connect_or_start(
    paths: &StatePaths,
    program: &Path,
) -> Result<Connection, ConnectError> {
    match connect(paths).await {
        Err(ConnectError::NotRunning) => {}
        other => return other,
    }
    // Set on every service this function starts: such a process never starts a service itself, so
    // a mistake that makes it run client code again cannot grow into a chain of processes.
    // Sessions do not inherit it.
    if std::env::var_os(SERVICE_MARKER_ENV).is_some() {
        return Err(ConnectError::NotRunning);
    }
    paths.ensure_root().map_err(ConnectError::Io)?;
    spawn_daemon(&service_program(program), paths).map_err(ConnectError::Io)?;
    let started = Instant::now();
    loop {
        match connect(paths).await {
            Err(ConnectError::NotRunning) if started.elapsed() < START_TIMEOUT => {
                tokio::time::sleep(RETRY_EVERY).await
            }
            other => return other,
        }
    }
}

/// The program that holds the service: `weavr` next to the running program, which is `weavr`
/// itself on the command line.
fn service_program(program: &Path) -> PathBuf {
    let beside = program.with_file_name(format!("weavr{}", std::env::consts::EXE_SUFFIX));
    if beside.is_file() {
        beside
    } else {
        program.to_path_buf()
    }
}

fn daemon_command(program: &Path, paths: &StatePaths) -> Command {
    let mut command = Command::new(program);
    command
        .args(["daemon", "run"])
        // Not the caller's folder: the service must not keep it in use.
        .current_dir(&paths.root)
        // The service must serve exactly the directory this client connects to.
        .env("WEAVR_HOME", &paths.root)
        .env(SERVICE_MARKER_ENV, &paths.root)
        // The service outlives the run that happened to start it.
        .env_remove(ANSWERING_ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(windows)]
fn spawn_daemon(program: &Path, paths: &StatePaths) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    // Otherwise the service would hold this command's output pipe open (ADR-0008).
    crate::platform::stop_std_handle_inheritance();
    // Leaving the terminal's job keeps sessions alive when the terminal window closes;
    // some jobs forbid it, so try again without.
    match daemon_command(program, paths)
        .creation_flags(base | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(_) => daemon_command(program, paths)
            .creation_flags(base)
            .spawn()
            .map(|_| ()),
    }
}

#[cfg(unix)]
fn spawn_daemon(program: &Path, paths: &StatePaths) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    daemon_command(program, paths)
        .process_group(0)
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_service_is_looked_for_next_to_the_running_program() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("another-surface");
        assert_eq!(service_program(&app), app, "nothing beside it");
        let weavr = dir
            .path()
            .join(format!("weavr{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&weavr, "").unwrap();
        assert_eq!(service_program(&app), weavr);
    }
}
