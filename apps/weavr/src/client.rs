//! Connecting surfaces to the local service, starting it on first use (§3.1 item 1).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::ipc::{self, ConnectError, Connection};
use crate::paths::StatePaths;

/// How long a command waits for a freshly started service.
const START_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// Set on every service process this module starts, to the state directory it serves.
/// A process carrying it for the same directory never starts another service, so a mistake
/// that makes a started process run client code again cannot grow into a chain of processes.
pub const SPAWNED_MARKER: &str = "WEAVR_SPAWNED_DAEMON";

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
    if std::env::var_os(SPAWNED_MARKER).is_some_and(|root| Path::new(&root) == paths.root) {
        return Err(ConnectError::NotRunning);
    }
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
        // The service must serve exactly the directory this client connects to.
        .env("WEAVR_HOME", &paths.root)
        .env(SPAWNED_MARKER, &paths.root)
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
