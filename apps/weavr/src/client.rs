//! Connecting surfaces to the local service, starting it on first use (§3.1 item 1).

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::ipc::{self, ConnectError, Connection};
use crate::paths::StatePaths;

/// How long a command waits for a freshly started service.
const START_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// Connects; if no service runs, starts one in the background and connects to it.
pub async fn connect_or_start(paths: &StatePaths) -> Result<Connection, ConnectError> {
    match ipc::connect(paths).await {
        Err(ConnectError::NotRunning) => {}
        other => return other,
    }
    spawn_daemon().map_err(ConnectError::Io)?;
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

fn daemon_command() -> std::io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["daemon", "run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

#[cfg(windows)]
fn spawn_daemon() -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    // Otherwise the service would hold this command's output pipe open (ADR-0008).
    crate::platform::stop_std_handle_inheritance();
    // Leaving the terminal's job keeps sessions alive when the terminal window closes;
    // some jobs forbid it, so try again without.
    match daemon_command()?
        .creation_flags(base | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(_) => daemon_command()?.creation_flags(base).spawn().map(|_| ()),
    }
}

#[cfg(unix)]
fn spawn_daemon() -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    daemon_command()?.process_group(0).spawn().map(|_| ())
}
