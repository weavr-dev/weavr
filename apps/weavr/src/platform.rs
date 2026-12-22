//! ADR-0010: one of the modules allowed to contain unsafe code (WR-RS-08): which process is at
//! the other end of the local endpoint, and whether it was started from a session.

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

/// ADR-0010 · OQ-19: the process at the other end of a connection, looked at when it connects and
/// held for as long as the connection lasts: a process id alone could come to mean another
/// program meanwhile.
pub(crate) struct ClientProcess {
    pid: u32,
    /// While it is open, Windows gives the id to no other process.
    #[cfg(windows)]
    handle: std::os::windows::io::OwnedHandle,
    /// What was known when it connected.
    #[cfg(not(windows))]
    from_session: Option<bool>,
}

impl ClientProcess {
    /// `None` if the process cannot be looked at, or is gone already.
    pub(crate) fn open(pid: u32) -> Option<ClientProcess> {
        #[cfg(windows)]
        let opened = ClientProcess {
            pid,
            handle: session_job::open_client(pid)?,
        };
        #[cfg(not(windows))]
        let opened = ClientProcess {
            pid,
            from_session: marked(pid),
        };
        Some(opened)
    }

    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether it was started from one of this service's sessions, as far as the system knows;
    /// `None` when that cannot be told, as of a process that ended.
    #[cfg(windows)]
    pub(crate) fn in_session(&self) -> Option<bool> {
        match session_job::contains(&self.handle)? {
            true => Some(true),
            false => session_job::runs(&self.handle).then_some(false),
        }
    }

    /// As above, by the mark every session's environment carries: it survives `setsid`, `nohup`
    /// and a parent that exits, which the process tree does not. It counts if it was there when
    /// the process connected or is there now. A program that clears its environment on purpose
    /// and leaves the tree is still missed; there is no session job here.
    #[cfg(not(windows))]
    pub(crate) fn in_session(&self) -> Option<bool> {
        match (self.from_session, marked(self.pid)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        }
    }
}

/// ADR-0010 · review I-1: every session process goes into one job of this service. Windows keeps
/// a process's children in its job whatever happens to their parents, so a program started from
/// a session stays recognisable even after the shell between them exits.
#[cfg(windows)]
mod session_job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, WaitForSingleObject,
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
    fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
        // SAFETY: opening a process by id has no preconditions; a null handle means failure.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        // SAFETY: a handle just opened, and owned by nobody else.
        (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// Enough to ask about the process, not to do anything to it.
    pub fn open_client(pid: u32) -> Option<OwnedHandle> {
        open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)
    }

    #[allow(unsafe_code)]
    pub fn mark(pid: u32) -> bool {
        let (Some(job), Some(process)) = (job(), open(pid, PROCESS_SET_QUOTA | PROCESS_TERMINATE))
        else {
            return false;
        };
        // SAFETY: both handles are valid; the job lives as long as this process and `process`
        // until the end of this function.
        unsafe { AssignProcessToJobObject(job, process.as_raw_handle()) != 0 }
    }

    #[allow(unsafe_code)]
    pub fn contains(process: &OwnedHandle) -> Option<bool> {
        let job = job()?;
        let mut inside = 0;
        // SAFETY: both handles are valid for the call; `inside` is written by it.
        let ok = unsafe { IsProcessInJob(process.as_raw_handle(), job, &raw mut inside) };
        (ok != 0).then_some(inside != 0)
    }

    /// Whether the process has not ended. Its exit code would not tell: any may be chosen.
    #[allow(unsafe_code)]
    pub fn runs(process: &OwnedHandle) -> bool {
        // SAFETY: a valid handle opened with the right to wait; no time is spent waiting.
        unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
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

/// Whether `pid` carries the mark of a session in the environment it was started with; `None`
/// when that cannot be read, or is empty as that of a process that ended.
#[cfg(not(windows))]
fn marked(pid: u32) -> Option<bool> {
    let mark = format!("{}=1", weavr_session::SESSION_MARKER_ENV);
    let environment = environment_of(pid).filter(|e| !e.is_empty())?;
    Some(
        environment
            .split(|b| *b == 0 || b.is_ascii_whitespace())
            .any(|entry| entry == mark.as_bytes()),
    )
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
