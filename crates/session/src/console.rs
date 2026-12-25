//! ADR-0007: the only module allowed to contain unsafe code (WR-RS-08).
//!
//! Windows passes an "ignore Ctrl+C" attribute from a process to every process it starts.
//! A service started in a new process group, or from a tool that ignores Ctrl+C, would hand
//! that attribute to every session, and Ctrl+C typed in a session would never stop its
//! program (§3.4). Clearing it once, before the first session starts, restores normal
//! Ctrl+C handling for the sessions.
//!
//! The other call decides where Windows looks for libraries, see [`load_only_from_windows`].

use std::io;
use std::sync::Once;

static ENABLE: Once = Once::new();

/// Lets processes started from now on receive Ctrl+C. Idempotent; a no-op outside Windows.
pub(crate) fn enable_ctrl_c_for_children() {
    ENABLE.call_once(clear_ignore_ctrl_c);
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn clear_ignore_ctrl_c() {
    // SAFETY: a null handler routine passes no pointer; with `add = FALSE` the call only
    // resets this process's Ctrl+C attribute. A failure leaves the attribute unchanged,
    // which is the state we started in, so the result is deliberately ignored.
    let _ = unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
}

#[cfg(not(windows))]
fn clear_ignore_ctrl_c() {}

/// From now on this process takes a library that is asked for by its bare name from Windows' own
/// folder only. `portable-pty` asks for `conpty.dll` that way when the first terminal is opened,
/// and Windows would also look in the program's folder, the current one and those of `PATH`.
///
/// It holds for the whole process and cannot be taken back; the programs in the terminals do not
/// inherit it. A library that is asked for by its full path is found as before. Idempotent.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn load_only_from_windows() -> io::Result<()> {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    // SAFETY: the call takes a flag and no pointer; it only changes where this process looks.
    match unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
pub(crate) fn load_only_from_windows() -> io::Result<()> {
    Ok(())
}
