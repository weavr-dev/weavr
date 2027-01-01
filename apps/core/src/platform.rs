//! ADR-0010: one of the modules allowed to contain unsafe code (WR-RS-08): which process is at
//! the other end of the local endpoint, and whether it was started from a session; and what the
//! service was handed by accident when it was started (ADR-0008).

/// ADR-0008: closes the handles that this process was given without being told of them. Windows
/// hands on whatever may be handed on, through every program in between: when a script runs
/// `weavr`, also the script's own output, and whoever reads that would wait for its end as long
/// as the service runs. To be called before the service opens anything: until then a handle
/// that may be handed on is one that came from outside.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn close_foreign_handles() {
    use windows_sys::Win32::Foundation::{CloseHandle, GetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    /// Far more than a program has when it starts.
    const MOST: usize = 1 << 16;

    // SAFETY: these calls only read what this process was started with.
    let own = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .map(|which| unsafe { GetStdHandle(which) });
    let mut left: u32 = 0;
    // SAFETY: the handle always means this process, and the call only writes the number.
    if unsafe { GetProcessHandleCount(GetCurrentProcess(), &raw mut left) } == 0 {
        return;
    }
    // A handle is a multiple of four, and the first ones are given out first.
    for handle in (1..=MOST).map(|n| std::ptr::without_provenance_mut(n * 4)) {
        if left == 0 {
            return;
        }
        let mut flags: u32 = 0;
        // SAFETY: the call reads the flags of a handle, and fails for a number that is none.
        if unsafe { GetHandleInformation(handle, &raw mut flags) } == 0 {
            continue;
        }
        left -= 1;
        if flags & HANDLE_FLAG_INHERIT != 0 && !own.contains(&handle) {
            // SAFETY: nothing in this process knows this handle: it opened none itself yet, and
            // the three it was told of are left out above.
            let _ = unsafe { CloseHandle(handle) };
        }
    }
}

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

    /// Whether it has not ended; `false` also when that cannot be told.
    pub(crate) fn runs(&self) -> bool {
        #[cfg(windows)]
        return session_job::runs(&self.handle);
        #[cfg(not(windows))]
        environment_of(self.pid).is_some_and(|e| !e.is_empty())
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
    /// on purpose is known by the job on Windows and by the tree on Linux ([`adopt_orphans`]);
    /// on macOS it is missed once it left the tree.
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

/// The command line of a process of [`processes`], which leaves it out on Windows.
pub(crate) fn line_of(process: &weavr_adapter::ProcInfo) -> Option<String> {
    let listed = Some(process.command_line.clone()).filter(|line| !line.is_empty());
    listed.or_else(|| command_line(process.pid))
}

/// The command line of `pid`. It may hold anything a person typed, so it is only compared and
/// never kept.
#[cfg(all(windows, target_pointer_width = "64"))]
pub(crate) fn command_line(pid: u32) -> Option<String> {
    started_with(pid, StartedWith::CommandLine)
}

/// Not known there; elsewhere the list of processes has it.
#[cfg(not(all(windows, target_pointer_width = "64")))]
pub(crate) fn command_line(_pid: u32) -> Option<String> {
    None
}

/// A process as Windows lists it.
#[cfg(any(windows, test))]
struct Listed {
    process: weavr_adapter::ProcInfo,
    /// When it started; `None` where the system does not say.
    started: Option<i64>,
}

/// Windows keeps the number of a parent in its child after that parent has ended, and gives the
/// number to a new process later: the service itself may have it, and would take a person's
/// programs for its own. Such a parent is left out.
///
/// It is one only if it started after its child and also stands after it in the list, which is
/// in the order of start. Either sign alone may be wrong, as when the clock was set back, and a
/// program must not pass for a person by that (WR-SEC-08).
#[cfg(any(windows, test))]
fn with_true_parents(listed: Vec<Listed>) -> Vec<weavr_adapter::ProcInfo> {
    let at: std::collections::HashMap<u32, (usize, Option<i64>)> = listed
        .iter()
        .enumerate()
        .map(|(place, l)| (l.process.pid, (place, l.started)))
        .collect();
    let with_its_own = |(
        place,
        Listed {
            mut process,
            started,
        },
    ): (usize, Listed)| {
        if let Some((parent_place, parent_started)) = at.get(&process.parent)
            && *parent_place > place
            && let (Some(parent_started), Some(started)) = (parent_started, started)
            && *parent_started > started
        {
            process.parent = 0;
        }
        process
    };
    listed.into_iter().enumerate().map(with_its_own).collect()
}

/// This computer's processes: ids, parents and names, without command lines. Cheap enough to
/// ask for every second. One call lists them all with their starts, also those of other users,
/// whose processes this one may not open.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn processes() -> std::io::Result<Vec<weavr_adapter::ProcInfo>> {
    use windows_sys::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation,
    };
    use windows_sys::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
    use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

    /// Where `Reserved1` holds the start. The published structure does not name it; it has been
    /// there in every Windows. A zero counts as not known.
    const STARTED: std::ops::Range<usize> = 24..32;
    /// Processes may start between two calls, so the size asked for may be too small again.
    const TRIES: u32 = 8;
    const ROOM: usize = 256 * 1024;

    // In units of eight bytes, for the alignment of the structure.
    let mut list = vec![0_u64; 1024 * 1024 / 8];
    let mut status = STATUS_INFO_LENGTH_MISMATCH;
    for _ in 0..TRIES {
        let mut needed = 0;
        let size = u32::try_from(std::mem::size_of_val(&list[..])).unwrap_or(u32::MAX);
        // SAFETY: it writes at most `size` bytes, into a buffer of at least that size.
        status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                list.as_mut_ptr().cast(),
                size,
                &raw mut needed,
            )
        };
        if status != STATUS_INFO_LENGTH_MISMATCH {
            break;
        }
        list = vec![0; (needed as usize + ROOM) / 8];
    }
    if status < 0 {
        return Err(std::io::Error::other("the process list could not be read"));
    }
    let mut found = Vec::new();
    let mut at = 0;
    loop {
        // SAFETY: the call above filled the buffer with such structures; each says where the
        // next one begins, at an aligned place inside the buffer, and the last one says zero.
        let entry = unsafe {
            &*list
                .as_ptr()
                .cast::<u8>()
                .add(at)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
        };
        let name = &entry.ImageName;
        let name = if name.Buffer.is_null() {
            String::new()
        } else {
            // SAFETY: the name lies in the same buffer; its length is given in bytes.
            let name =
                unsafe { std::slice::from_raw_parts(name.Buffer, usize::from(name.Length) / 2) };
            String::from_utf16_lossy(name)
        };
        let started = entry.Reserved1[STARTED].try_into().map(i64::from_ne_bytes);
        // Both are numbers in the shape of a handle or an address.
        #[allow(clippy::cast_possible_truncation)]
        let [pid, parent] =
            [entry.UniqueProcessId, entry.Reserved2].map(|number| number as usize as u32);
        found.push(Listed {
            process: weavr_adapter::ProcInfo {
                pid,
                parent,
                name,
                command_line: String::new(),
            },
            started: started.ok().filter(|started| *started != 0),
        });
        match entry.NextEntryOffset {
            0 => break,
            next => at += next as usize,
        }
    }
    Ok(with_true_parents(found))
}

#[cfg(not(windows))]
pub(crate) fn processes() -> std::io::Result<Vec<weavr_adapter::ProcInfo>> {
    weavr_adapter::process_table()
}

/// ADR-0032: asks Windows not to go to sleep for want of input, or takes that back. It holds for the
/// calling thread, until that ends. `false`: Windows did not take it.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn keep_awake(on: bool) -> bool {
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };
    let state = match on {
        true => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        false => ES_CONTINUOUS,
    };
    // SAFETY: the call takes a number and no pointer, and changes nothing but what this thread asks.
    unsafe { SetThreadExecutionState(state) != 0 }
}

/// ADR-0032: whether the computer runs on its battery. What Windows does not know is not.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn on_battery() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the pointer is to a structure of this function, which the call only fills.
    let read = unsafe { GetSystemPowerStatus(&raw mut status) } != 0;
    read && status.ACLineStatus == 0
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

/// ADR-0010: a program whose parent ends comes below this service again if one of its sessions
/// started it, so it cannot leave the tree in which [`crate::grants::person_check`] looks for it.
/// That holds for this process alone and until it ends; what a session left behind then goes on
/// without it. macOS has nothing like it.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub(crate) fn adopt_orphans() -> std::io::Result<()> {
    use std::ffi::{c_int, c_ulong};

    const PR_SET_CHILD_SUBREAPER: c_int = 36;
    // From the C library, which the standard library uses here as well.
    unsafe extern "C" {
        fn prctl(option: c_int, ...) -> c_int;
    }
    const ON: c_ulong = 1;
    const UNUSED: c_ulong = 0;
    // SAFETY: with this option the call takes numbers only and sets a flag of this process.
    match unsafe { prctl(PR_SET_CHILD_SUBREAPER, ON, UNUSED, UNUSED, UNUSED) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Lets the system forget `child`, a child of this process that ended. Whoever asks for its exit
/// status afterwards gets none.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub(crate) fn collect(child: u32) {
    use std::ffi::c_int;

    const WNOHANG: c_int = 1;
    unsafe extern "C" {
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    }
    // Zero and less would mean any child.
    if let Ok(child @ 1..) = c_int::try_from(child) {
        // SAFETY: no status is written where the pointer is null, and the call does not wait.
        unsafe { waitpid(child, std::ptr::null_mut(), WNOHANG) };
    }
}

/// What Linux says of a process.
#[cfg(target_os = "linux")]
pub(crate) struct Stat {
    /// It ended, and its parent has not asked how.
    pub ended: bool,
    pub parent: u32,
    /// The system's own kind of session: each terminal is one, and what it starts stays in it or
    /// opens another.
    session: u32,
    /// Together with the process id it means one process only.
    pub started: u64,
}

#[cfg(target_os = "linux")]
fn stat_of(pid: u32) -> Option<Stat> {
    let said = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let said = String::from_utf8_lossy(&said);
    // The name comes first, in brackets, and may hold anything.
    let fields: Vec<&str> = said.rsplit_once(") ")?.1.split(' ').collect();
    Some(Stat {
        ended: *fields.first()? == "Z",
        parent: fields.get(1)?.parse().ok()?,
        session: fields.get(3)?.parse().ok()?,
        started: fields.get(19)?.parse().ok()?,
    })
}

/// The children of this process, also those that ended.
#[cfg(target_os = "linux")]
pub(crate) fn children() -> Vec<(u32, Stat)> {
    let me = std::process::id();
    let listed = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let child = |entry: std::fs::DirEntry| {
        let pid = entry.file_name().to_str()?.parse().ok()?;
        Some((pid, stat_of(pid).filter(|stat| stat.parent == me)?))
    };
    listed.filter_map(child).collect()
}

/// Whether `child`, a child of this process, comes from one of its sessions. What the service
/// starts itself stays where the service is.
#[cfg(target_os = "linux")]
pub(crate) fn from_a_session(child: u32) -> bool {
    let sessions = stat_of(child).zip(stat_of(std::process::id()));
    sessions.is_some_and(|(child, me)| child.session != me.session)
}

/// Elsewhere a child of the service is always one that it started.
#[cfg(not(target_os = "linux"))]
pub(crate) fn from_a_session(_child: u32) -> bool {
    false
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

    /// `session-17` AC-4: Windows says what the thread had asked for before.
    #[cfg(windows)]
    #[test]
    #[allow(unsafe_code)]
    fn windows_has_the_wish_of_a_thread_until_it_is_taken_back() {
        use windows_sys::Win32::System::Power::{
            ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        };
        // SAFETY: as in `keep_awake`.
        let had = || unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert!(super::keep_awake(true));
        assert_eq!(had(), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        assert!(super::keep_awake(true) && super::keep_awake(false));
        assert_eq!(had(), ES_CONTINUOUS);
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
    fn the_list_has_a_program_by_name_below_the_one_that_started_it() {
        let mut child = waiting(None);
        let table = super::processes().unwrap();
        let listed = table.iter().find(|p| p.pid == child.id()).unwrap();
        assert_eq!(listed.name.to_lowercase(), "cmd.exe");
        assert_eq!(listed.parent, std::process::id());
        // Processes of the system, which this one may not open, are there as well.
        assert!(table.iter().any(|p| p.name == "services.exe"));
        child.kill().unwrap();
        child.wait().unwrap();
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

#[cfg(test)]
mod parents {
    use super::{Listed, with_true_parents};
    use crate::grants::descends_from;

    const SERVICE: u32 = 712;

    /// Processes in the order of the list: number, number of the parent, start.
    fn table(listed: &[(u32, u32, Option<i64>)]) -> Vec<weavr_adapter::ProcInfo> {
        let process = |(pid, parent, started): &(u32, u32, Option<i64>)| Listed {
            process: weavr_adapter::ProcInfo {
                pid: *pid,
                parent: *parent,
                name: String::new(),
                command_line: String::new(),
            },
            started: *started,
        };
        with_true_parents(listed.iter().map(process).collect())
    }

    fn below_the_service(listed: &[(u32, u32, Option<i64>)]) -> bool {
        descends_from(&table(listed), 30, &[SERVICE])
    }

    /// The desktop (10) was started by a program that ended, and the service got its number.
    #[test]
    fn the_number_of_an_ended_parent_makes_nobody_a_child_of_the_service() {
        let person = [
            (10, SERVICE, Some(100)),
            (20, 10, Some(200)),
            (SERVICE, 20, Some(300)),
            (30, 20, Some(400)),
        ];
        assert!(!below_the_service(&person));
    }

    /// The tool of a terminal that was closed still ends, and a new shell got the number of the
    /// one that had started it: a question to the shell must not go to that tool.
    #[test]
    fn a_shell_with_the_number_of_an_ended_one_does_not_get_its_agent() {
        const SHELL: u32 = 40;
        let agent_in = |shell_started| {
            let mut listed = table(&[(50, SHELL, Some(100)), (SHELL, SERVICE, shell_started)]);
            listed[0].name = "opencode.exe".into();
            weavr_adapter::find_agent(&listed, SHELL).map(|(_, tool)| tool.pid)
        };
        assert_eq!(agent_in(Some(300)), None);
        assert_eq!(agent_in(Some(90)), Some(50), "its own");
    }

    #[test]
    fn what_the_service_started_stays_below_it() {
        let run = [
            (10, 4, Some(100)),
            (SERVICE, 10, Some(300)),
            (20, SERVICE, Some(400)),
            (30, 20, Some(500)),
        ];
        assert!(below_the_service(&run));
        // Started within one tick of the clock.
        assert!(below_the_service(&[
            (SERVICE, 10, Some(300)),
            (30, SERVICE, Some(300)),
        ]));
    }

    /// The clock was set back after the service started. A program must not pass for a person by
    /// that: the list still has it after its parent.
    #[test]
    fn a_clock_that_was_set_back_hides_no_child() {
        assert!(below_the_service(&[
            (SERVICE, 10, Some(300)),
            (30, SERVICE, Some(100)),
        ]));
    }

    /// Only what is known to be impossible is left out.
    #[test]
    fn a_parent_counts_while_a_start_is_unknown() {
        for (child, service) in [(None, Some(300)), (Some(100), None), (None, None)] {
            assert!(below_the_service(&[
                (30, SERVICE, child),
                (SERVICE, 10, service),
            ]));
        }
        assert!(below_the_service(&[
            (30, SERVICE, Some(300)),
            (SERVICE, 10, Some(300)),
        ]));
    }
}
