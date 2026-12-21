//! ADR-0008: the second module allowed to contain unsafe code (WR-RS-08).
//!
//! On Windows every process started by `weavr` inherits all of its inheritable handles, not
//! just the ones passed as its standard input and output. The local service, started in the
//! background, would then keep this command's output pipe open for as long as it runs, and
//! a reader such as `weavr sessions --json | other-program` would never see the end of it.

/// Keeps this process's standard input, output and error out of processes it starts later.
/// A no-op outside Windows, where Rust already marks them close-on-exec for other processes.
pub(crate) fn stop_std_handle_inheritance() {
    clear_inherit_flags();
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn clear_inherit_flags() {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

    let handles = [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    for handle in handles {
        if handle.is_null() {
            continue;
        }
        // SAFETY: the handle comes from the standard library and stays open for the life of
        // the process; the call only clears its inherit flag. A failure (for example a
        // pseudo-handle of a console) leaves the flag as it was, which is the old behavior,
        // so the result is deliberately ignored.
        let _ = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(not(windows))]
fn clear_inherit_flags() {}
