//! ADR-0008 and ADR-0010: the second module allowed to contain unsafe code (WR-RS-08).
//!
//! On Windows every process started by `weavr` inherits all of its inheritable handles, not
//! just the ones passed as its standard input and output. The local service, started in the
//! background, would then keep this command's output pipe open for as long as it runs, and
//! a reader such as `weavr sessions --json | other-program` would never see the end of it.

/// Keeps this process's standard input, output and error out of processes it starts later.
/// A no-op outside Windows, where Rust already marks them close-on-exec for other processes.
#[cfg_attr(not(windows), allow(dead_code))]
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
#[allow(dead_code)]
fn clear_inherit_flags() {}

/// ADR-0010 · OQ-19: the process at the other end of the local service's pipe, so the service
/// can refuse approval commands that come from inside one of its own sessions.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn pipe_client_pid(pipe: std::os::windows::io::RawHandle) -> Option<u32> {
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;

    let mut pid: u32 = 0;
    // SAFETY: `pipe` is the server end of a connected named pipe owned by the caller for the
    // duration of the call; the function only writes the client's process id into `pid`.
    let ok = unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) };
    (ok != 0 && pid != 0).then_some(pid)
}

/// ADR-0010 · review I-1: every session process goes into one job of this service. Windows keeps
/// a process's children in its job whatever happens to their parents, so a program started from
/// a session stays recognisable even after the shell between them exits.
#[cfg(windows)]
mod session_job {
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    /// The job's handle as an integer, so it can live in a static; 0 when it could not be made.
    static JOB: OnceLock<usize> = OnceLock::new();

    #[allow(unsafe_code)]
    fn job() -> Option<HANDLE> {
        let raw = *JOB.get_or_init(|| {
            // SAFETY: no security attributes and no name: an anonymous job.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return 0;
            }
            // When the service ends, so does everything its sessions started, even what
            // escaped its parent: a helper left behind could otherwise pass the gates of the
            // next service (review I1).
            // SAFETY: a zeroed structure is a valid "no limits" value; one flag is set on it.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the handle is the job just created; the pointer and size describe
            // `limits`, which lives for the call.
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                        .unwrap_or(0),
                )
            };
            if ok == 0 {
                return 0;
            }
            handle as usize
        });
        (raw != 0).then_some(raw as HANDLE)
    }

    #[allow(unsafe_code)]
    fn open(pid: u32, access: u32) -> Option<HANDLE> {
        // SAFETY: opening a process by id has no preconditions; a null handle means failure.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        (!handle.is_null()).then_some(handle)
    }

    #[allow(unsafe_code)]
    pub fn mark(pid: u32) -> bool {
        let (Some(job), Some(process)) = (job(), open(pid, PROCESS_SET_QUOTA | PROCESS_TERMINATE))
        else {
            return false;
        };
        // SAFETY: both handles are valid and owned here; the process handle is closed after.
        unsafe {
            let ok = AssignProcessToJobObject(job, process) != 0;
            CloseHandle(process);
            ok
        }
    }

    #[allow(unsafe_code)]
    pub fn contains(pid: u32) -> Option<bool> {
        let job = job()?;
        let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut inside = 0;
        // SAFETY: valid handles owned here; `inside` is written by the call.
        let ok = unsafe { IsProcessInJob(process, job, &raw mut inside) };
        // SAFETY: the process handle was opened above and is not used after this.
        unsafe { CloseHandle(process) };
        (ok != 0).then_some(inside != 0)
    }
}

/// This computer's processes: ids, parents and names, without command lines. Cheap enough to
/// ask for every second.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn processes() -> std::io::Result<Vec<weavr_adapter::ProcInfo>> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: a snapshot of all processes has no preconditions; failure is checked below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the structure is plain data for which all zeroes is a valid value.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let mut found = Vec::new();
    // SAFETY: `snapshot` is valid until closed below and `entry` has its size set.
    let mut more = unsafe { Process32FirstW(snapshot, &raw mut entry) } != 0;
    while more {
        let name = &entry.szExeFile;
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        found.push(weavr_adapter::ProcInfo {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&name[..end]),
            command_line: String::new(),
        });
        // SAFETY: as for the first call.
        more = unsafe { Process32NextW(snapshot, &raw mut entry) } != 0;
    }
    // SAFETY: opened above and not used after this.
    unsafe { CloseHandle(snapshot) };
    Ok(found)
}

#[cfg(not(windows))]
pub(crate) fn processes() -> std::io::Result<Vec<weavr_adapter::ProcInfo>> {
    weavr_adapter::process_table()
}

/// Marks a session's process so that it and everything it starts count as "from a session";
/// `false` when it could not be marked (the caller then stops the session).
pub(crate) fn mark_session_process(pid: u32) -> bool {
    #[cfg(windows)]
    return session_job::mark(pid);
    #[cfg(not(windows))]
    {
        let _ = pid;
        true
    }
}

/// Whether `pid` was started from one of this service's sessions, as far as the system knows;
/// `None` when it cannot tell.
///
/// Outside Windows it is the mark every session's environment carries: it survives `setsid`,
/// `nohup` and a parent that exits, which the process tree does not. A program that clears its
/// environment on purpose and leaves the tree is still missed; there is no session job here.
pub(crate) fn started_from_session(pid: u32) -> Option<bool> {
    #[cfg(windows)]
    return session_job::contains(pid);
    #[cfg(not(windows))]
    {
        let mark = format!("{}=1", weavr_session::SESSION_MARKER_ENV);
        let environment = environment_of(pid)?;
        Some(
            environment
                .split(|b| *b == 0 || b.is_ascii_whitespace())
                .any(|entry| entry == mark.as_bytes()),
        )
    }
}

/// The environment `pid` was started with; entries end with a zero byte.
#[cfg(target_os = "linux")]
fn environment_of(pid: u32) -> Option<Vec<u8>> {
    std::fs::read(format!("/proc/{pid}/environ")).ok()
}

/// Without `/proc`, `ps` prints the environment after the command, separated by spaces.
#[cfg(all(unix, not(target_os = "linux")))]
fn environment_of(pid: u32) -> Option<Vec<u8>> {
    let out = std::process::Command::new("ps")
        .args(["-E", "-ww", "-o", "command=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}
