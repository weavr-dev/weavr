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
    /// Whether it carried the mark of a session when it connected.
    from_session: Option<bool>,
}

impl ClientProcess {
    /// `None` if the process cannot be looked at, or is gone already.
    pub(crate) fn open(pid: u32) -> Option<ClientProcess> {
        Some(ClientProcess {
            pid,
            #[cfg(windows)]
            handle: session_job::open_client(pid)?,
            from_session: marked(pid),
        })
    }

    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether it was started from a session, as far as the system knows; `None` when that
    /// cannot be told, as of a process that ended.
    #[cfg(windows)]
    pub(crate) fn in_session(&self) -> Option<bool> {
        if session_job::contains(&self.handle)? {
            return Some(true);
        }
        if !session_job::runs(&self.handle) {
            return None;
        }
        let marked = self.carries_the_mark();
        session_job::runs(&self.handle).then_some(marked)?
    }

    /// As above; there is no session job here.
    #[cfg(not(windows))]
    pub(crate) fn in_session(&self) -> Option<bool> {
        self.carries_the_mark()
    }

    /// The mark every session's environment carries survives `setsid`, `nohup`, a parent that
    /// exits and a Windows app that is started outside the session's job. It counts if it was
    /// there when the process connected or is there now. A program that clears its environment
    /// on purpose, and left the tree and the job, is still missed.
    fn carries_the_mark(&self) -> Option<bool> {
        match (self.from_session, marked(self.pid)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        }
    }
}

/// ADR-0010: every session process goes into one job of this service. Windows keeps
/// a process's children in its job whatever happens to their parents, so a program started from
/// a session stays recognisable even after the shell between them exits. Windows apps started by
/// their alias are the exception: what they start is known by the mark in its environment.
#[cfg(windows)]
mod session_job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::{Mutex, OnceLock, PoisonError};

    use windows_sys::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, PROCESS_VM_READ, WaitForSingleObject,
    };

    /// The job's handle as an integer, so it can live in a static; 0 when it could not be made.
    static JOB: OnceLock<usize> = OnceLock::new();
    /// One job each for the programs Windows does not let into that one, kept open like it.
    static OWN_JOBS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn job() -> Option<HANDLE> {
        let raw = *JOB.get_or_init(|| new_job().map_or(0, |job| job as usize));
        (raw != 0).then_some(raw as HANDLE)
    }

    /// The handle is never closed: closing it ends what is in the job.
    #[allow(unsafe_code)]
    fn new_job() -> Option<HANDLE> {
        // SAFETY: no security attributes and no name: an anonymous job.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        // When the service ends, so does everything its sessions started, even what
        // escaped its parent: a helper left behind could otherwise pass the gates of the
        // next service.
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
        (ok != 0).then_some(handle)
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

    pub fn mark(pid: u32) -> bool {
        let (Some(job), Some(process)) = (job(), open(pid, PROCESS_SET_QUOTA | PROCESS_TERMINATE))
        else {
            return false;
        };
        assign(job, &process) || mark_alone(pid, &process)
    }

    /// Windows has a job of its own for an app that is started by its alias, and lets it only
    /// into one that is still empty. What it starts then leaves that job, so this is enough
    /// only for a process whose environment can be seen to carry the mark.
    fn mark_alone(pid: u32, process: &OwnedHandle) -> bool {
        if super::marked(pid) != Some(true) {
            return false;
        }
        let Some(job) = new_job() else {
            return false;
        };
        let mut own = OWN_JOBS.lock().unwrap_or_else(PoisonError::into_inner);
        own.push(job as usize);
        assign(job, process)
    }

    #[allow(unsafe_code)]
    fn assign(job: HANDLE, process: &OwnedHandle) -> bool {
        // SAFETY: both handles are valid: a job is never closed, and `process` is borrowed.
        unsafe { AssignProcessToJobObject(job, process.as_raw_handle()) != 0 }
    }

    /// Whether the process is in one of the jobs above; `None` when that cannot be told.
    pub fn contains(process: &OwnedHandle) -> Option<bool> {
        if is_in(job()?, process)? {
            return Some(true);
        }
        let own = OWN_JOBS.lock().unwrap_or_else(PoisonError::into_inner);
        for job in own.iter() {
            if is_in(*job as HANDLE, process)? {
                return Some(true);
            }
        }
        Some(false)
    }

    #[allow(unsafe_code)]
    fn is_in(job: HANDLE, process: &OwnedHandle) -> Option<bool> {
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

    /// Enough to read the process's memory, not to change it.
    pub fn open_to_read(pid: u32) -> Option<OwnedHandle> {
        open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)
    }
}

/// What `pid` was started with. Windows has no call for it: it is read where the process keeps
/// it, at places that have been the same in every 64-bit Windows since Windows 7.
#[cfg(all(windows, target_pointer_width = "64"))]
#[derive(Clone, Copy)]
enum StartedWith {
    CommandLine,
    Environment,
}

#[cfg(all(windows, target_pointer_width = "64"))]
#[allow(unsafe_code)]
fn started_with(pid: u32, what: StartedWith) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::PROCESS_BASIC_INFORMATION;

    /// Where the block with the start parameters is noted, and in it the command line (its
    /// length in bytes, then its address) and the environment.
    const PARAMETERS: usize = 0x20;
    const COMMAND_LINE_SIZE: usize = 0x70;
    const COMMAND_LINE: usize = 0x78;
    const ENVIRONMENT: usize = 0x80;
    const ENVIRONMENT_SIZE: usize = 0x3f0;
    /// Far more than any real one.
    const MOST: usize = 4 * 1024 * 1024;

    let process = session_job::open_to_read(pid)?;
    let read = |at: usize, size: usize| {
        let mut bytes = vec![0_u8; size];
        let mut done = 0;
        // SAFETY: the handle may read memory; an address that is not the process's makes the
        // call fail. It writes at most `size` bytes, into a buffer of that size.
        let ok = unsafe {
            ReadProcessMemory(
                process.as_raw_handle(),
                at as *const _,
                bytes.as_mut_ptr().cast(),
                size,
                &raw mut done,
            )
        };
        (ok != 0 && done == size).then_some(bytes)
    };
    let number = |at: usize| Some(usize::from_ne_bytes(read(at, 8)?.try_into().ok()?));

    // SAFETY: the structure is plain data for which all zeroes is a valid value.
    let mut basic: PROCESS_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let size = u32::try_from(std::mem::size_of_val(&basic)).ok()?;
    // SAFETY: the pointer and size describe `basic`, which lives for the call.
    let status = unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessBasicInformation,
            (&raw mut basic).cast(),
            size,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || basic.PebBaseAddress.is_null() {
        return None;
    }
    let parameters = number((basic.PebBaseAddress as usize).checked_add(PARAMETERS)?)?;
    let (at, size) = match what {
        StartedWith::CommandLine => {
            let size = read(parameters.checked_add(COMMAND_LINE_SIZE)?, 2)?;
            let size = u16::from_ne_bytes(size.try_into().ok()?);
            (
                number(parameters.checked_add(COMMAND_LINE)?)?,
                usize::from(size),
            )
        }
        StartedWith::Environment => (
            number(parameters.checked_add(ENVIRONMENT)?)?,
            number(parameters.checked_add(ENVIRONMENT_SIZE)?)?,
        ),
    };
    let wide = read(at, Some(size).filter(|size| *size <= MOST)?)?;
    let units = wide
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_ne_bytes(*b));
    Some(String::from_utf16_lossy(&units.collect::<Vec<_>>()))
}

#[cfg(all(windows, target_pointer_width = "64"))]
fn environment_of(pid: u32) -> Option<Vec<u8>> {
    started_with(pid, StartedWith::Environment).map(String::into_bytes)
}

/// Not known there, so no program passes for a person's.
#[cfg(all(windows, not(target_pointer_width = "64")))]
fn environment_of(_pid: u32) -> Option<Vec<u8>> {
    None
}

/// The command line of `pid`, which [`processes`] leaves out on Windows. It may hold anything a
/// person typed, so it is only compared and never kept.
#[cfg(all(windows, target_pointer_width = "64"))]
pub(crate) fn command_line(pid: u32) -> Option<String> {
    started_with(pid, StartedWith::CommandLine)
}

/// Not known there; elsewhere the list of processes has it.
#[cfg(not(all(windows, target_pointer_width = "64")))]
pub(crate) fn command_line(_pid: u32) -> Option<String> {
    None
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
    environment_of(pid)
        .filter(|e| !e.is_empty())
        .map(|e| carries_mark(&e))
}

/// As above. Here the environment lies where the process itself moves it about, most of all
/// while it starts, so one reading may fail or be of something else: the mark counts as soon as
/// it is seen, its absence only when two readings in a row are the same.
#[cfg(windows)]
fn marked(pid: u32) -> Option<bool> {
    const READINGS: u32 = 40;
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(2);

    let mut before = None;
    for _ in 0..READINGS {
        let now = environment_of(pid).filter(|e| !e.is_empty());
        if now.as_deref().is_some_and(carries_mark) {
            return Some(true);
        }
        if now.is_some() && now == before {
            return Some(false);
        }
        before = now;
        std::thread::sleep(PAUSE);
    }
    None
}

fn carries_mark(environment: &[u8]) -> bool {
    let mark = format!("{}=1", weavr_session::SESSION_MARKER_ENV);
    environment
        .split(|b| *b == 0 || b.is_ascii_whitespace())
        .any(|entry| entry == mark.as_bytes())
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

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::process::{Command, Stdio};

    use super::{ClientProcess, marked};

    fn waiting(mark: Option<&str>) -> std::process::Child {
        let mut command = Command::new("cmd.exe");
        command.args(["/d", "/c", "pause"]).stdin(Stdio::piped());
        command.env_remove(weavr_session::SESSION_MARKER_ENV);
        if let Some(mark) = mark {
            command.env(weavr_session::SESSION_MARKER_ENV, mark);
        }
        command.stdout(Stdio::null()).spawn().unwrap()
    }

    #[test]
    fn a_process_shows_the_command_line_it_was_started_with() {
        let mut child = waiting(None);
        let line = super::command_line(child.id()).unwrap();
        assert!(line.ends_with("/d /c pause"), "{line}");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(super::command_line(0), None);
    }

    #[test]
    fn a_process_shows_the_mark_it_was_started_with() {
        for (mark, seen) in [(Some("1"), true), (Some("0"), false), (None, false)] {
            let mut child = waiting(mark);
            let client = ClientProcess::open(child.id()).unwrap();
            assert_eq!(marked(child.id()), Some(seen), "{mark:?}");
            assert_eq!(client.in_session(), Some(seen), "{mark:?}");
            child.kill().unwrap();
            child.wait().unwrap();
            assert_eq!(client.in_session(), None, "ended: {mark:?}");
        }
    }

    /// The environment changes while it is read. It may then not be told, but a program from a
    /// session never passes for another one.
    #[test]
    fn a_changing_environment_never_hides_the_mark() {
        let changing = |mark: Option<&str>| {
            let mut command = Command::new("cmd.exe");
            // `A` comes before the mark, which therefore moves each time.
            let long = "x".repeat(2000);
            let step = format!("for /L %i in (0,0,1) do @(set A={long}) & (set A=)");
            command.args(["/d", "/c", &step]);
            command.env_remove(weavr_session::SESSION_MARKER_ENV);
            if let Some(mark) = mark {
                command.env(weavr_session::SESSION_MARKER_ENV, mark);
            }
            command.stdout(Stdio::null()).spawn().unwrap()
        };
        for (mark, readings) in [(Some("1"), 20_000), (None, 100)] {
            let mut child = changing(mark);
            let begun = std::time::Instant::now();
            while marked(child.id()).is_none() && begun.elapsed().as_secs() < 10 {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let told: Vec<_> = (0..readings).map(|_| marked(child.id())).collect();
            child.kill().unwrap();
            child.wait().unwrap();
            let wrong = told.iter().filter(|t| **t == Some(mark.is_none())).count();
            assert_eq!(wrong, 0, "{mark:?}");
            assert!(told.contains(&Some(mark.is_some())), "{mark:?}");
        }
    }
}
