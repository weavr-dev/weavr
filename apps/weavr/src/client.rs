//! Connecting surfaces to the local service, starting it on first use (§3.1 item 1).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::ipc::{self, ConnectError, Connection};
use crate::paths::StatePaths;

/// How long a command waits for a freshly started service.
const START_TIMEOUT: Duration = Duration::from_secs(15);
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// Set on every service process this module starts. A process carrying it never starts a
/// service itself, so a mistake that makes a started process run client code again cannot
/// grow into a chain of processes. Sessions do not inherit it (`weavr-session` strips it).
pub use weavr_session::SERVICE_MARKER_ENV as SPAWNED_MARKER;

/// Connects; if no service runs, starts `program daemon run` in the background and connects.
/// `program` must be the `weavr` executable (the CLI passes its own path).
pub async fn connect_or_start(
    paths: &StatePaths,
    program: &Path,
) -> Result<Connection, ConnectError> {
    match ipc::connect(paths).await {
        Err(ConnectError::NotRunning) => {}
        other => return other,
    }
    if std::env::var_os(SPAWNED_MARKER).is_some() {
        return Err(ConnectError::NotRunning);
    }
    paths.ensure_root().map_err(ConnectError::Io)?;
    spawn_daemon(program, paths).map_err(ConnectError::Io)?;
    let started = Instant::now();
    loop {
        match ipc::connect(paths).await {
            Err(ConnectError::NotRunning) if started.elapsed() < START_TIMEOUT => {
                tokio::time::sleep(RETRY_EVERY).await
            }
            other => return other,
        }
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
        .env(SPAWNED_MARKER, &paths.root)
        // The service outlives the run that happened to start it.
        .env_remove(weavr_adapter::ANSWERING_ENV)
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
