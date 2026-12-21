//! ADR-0007: the only module allowed to contain unsafe code (WR-RS-08).
//!
//! Windows passes an "ignore Ctrl+C" attribute from a process to every process it starts.
//! A service started in a new process group, or from a tool that ignores Ctrl+C, would hand
//! that attribute to every session, and Ctrl+C typed in a session would never stop its
//! program (§3.4). Clearing it once, before the first session starts, restores normal
//! Ctrl+C handling for the sessions.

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
