//! A process without a terminal, which is spoken to in lines (`session-16`). What it says is handed
//! on line by line and not kept here.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::pty::{Told, environment, lock};
use crate::{ProcessStatus, PtyError};

/// Hears each whole line, and `None` once there will be no more.
pub type Hear = Box<dyn FnMut(Option<&[u8]>) + Send>;

/// How long a process whose input was closed may take to end by itself.
const LEAVES_WITHIN: Duration = Duration::from_secs(2);
/// How often its end is looked for while something it started holds its output open.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// A line that is longer is no line of a tool that Weavr knows.
const MOST_IN_A_LINE: usize = 32 * 1024 * 1024;

pub struct PipedProcess {
    child: Mutex<Child>,
    input: Mutex<Option<ChildStdin>>,
    pid: u32,
    status: Mutex<ProcessStatus>,
    exited: Condvar,
}

impl PipedProcess {
    /// `mark` as for [`PtyProcess::spawn_marked`](crate::PtyProcess::spawn_marked).
    pub fn spawn_marked(
        mut command: Command,
        told: &Told,
        mark: impl FnOnce(u32) -> bool,
        mut hear: Hear,
    ) -> Result<Arc<PipedProcess>, PtyError> {
        if command.get_current_dir().is_none_or(|cwd| !cwd.is_dir()) {
            return Err(PtyError::NoFolder);
        }
        let cwd = command.get_current_dir().map(std::path::Path::to_owned);
        environment(&mut command, cwd.as_deref(), told);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => PtyError::NoProgram,
            _ => PtyError::Spawn(e.to_string()),
        })?;
        let pid = child.id();
        if !mark(pid) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PtyError::NotMarked);
        }
        let (input, output) = (child.stdin.take(), child.stdout.take());
        let process = Arc::new(PipedProcess {
            child: Mutex::new(child),
            input: Mutex::new(input),
            pid,
            status: Mutex::new(ProcessStatus::Running),
            exited: Condvar::new(),
        });
        let (over, ended) = mpsc::channel::<()>();
        let failed = |e: std::io::Error| PtyError::Spawn(e.to_string());
        let reads = thread::Builder::new().name("weavr-pipe-reader".into());
        let reading = reads.spawn(move || {
            let mut line = Vec::new();
            let mut output = output.map(BufReader::new);
            while let Some(output) = &mut output {
                line.clear();
                let read = output.read_until(b'\n', &mut line);
                if !read.is_ok_and(|n| n > 0) {
                    break;
                }
                // The last one may be cut in the middle: nobody says whether it is.
                if line.pop_if(|end| *end == b'\n').is_some() && line.len() < MOST_IN_A_LINE {
                    hear(Some(&line));
                }
            }
            hear(None);
            drop(over);
        });
        let waiting = Arc::clone(&process);
        let waits = thread::Builder::new().name("weavr-pipe-waiter".into());
        let waited = reading.and_then(|_| {
            waits.spawn(move || {
                loop {
                    let _ = ended.recv_timeout(LOOK_EVERY);
                    if let Some(code) = waiting.ended() {
                        *lock(&waiting.status) = ProcessStatus::Exited { code };
                        waiting.exited.notify_all();
                        return;
                    }
                    // Its output is closed, but it is still there.
                    if ended.try_recv() == Err(mpsc::TryRecvError::Disconnected) {
                        thread::sleep(Duration::from_millis(20));
                    }
                }
            })
        });
        if let Err(e) = waited {
            let _ = process.kill();
            return Err(failed(e));
        }
        Ok(process)
    }

    fn ended(&self) -> Option<Option<i32>> {
        match lock(&self.child).try_wait() {
            Ok(Some(status)) => Some(status.code()),
            Ok(None) => None,
            Err(_) => Some(None),
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Tells it one line.
    pub fn say(&self, line: &str) -> std::io::Result<()> {
        let mut input = lock(&self.input);
        let input = input.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
        input.write_all(line.as_bytes())?;
        input.write_all(b"\n")?;
        input.flush()
    }

    pub fn status(&self) -> ProcessStatus {
        *lock(&self.status)
    }

    /// Nobody speaks to it any more: it may end by itself. One that does not is ended.
    pub fn leave(&self) -> std::io::Result<()> {
        // Somebody may be in the middle of telling it something it does not read.
        if let Ok(mut input) = self.input.try_lock() {
            input.take();
        }
        match self.wait_exit(LEAVES_WITHIN) {
            Some(ProcessStatus::Exited { .. }) => Ok(()),
            _ => self.kill(),
        }
    }

    pub fn kill(&self) -> std::io::Result<()> {
        lock(&self.child).kill()
    }

    /// `None` when it still runs after `timeout`.
    pub fn wait_exit(&self, timeout: Duration) -> Option<ProcessStatus> {
        let until = Instant::now() + timeout;
        let mut status = lock(&self.status);
        while *status == ProcessStatus::Running {
            let left = until.checked_duration_since(Instant::now())?;
            let waited = self.exited.wait_timeout(status, left);
            status = waited.unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
        Some(*status)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// Says back what it is told, and ends when nobody speaks any more.
    fn echo() -> Command {
        let mut command = match cfg!(windows) {
            true => {
                let mut c = Command::new("findstr");
                c.arg("x*");
                c
            }
            false => Command::new("cat"),
        };
        command.current_dir(std::env::temp_dir());
        command
    }

    fn slow() -> Command {
        let mut command = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        command.args(if cfg!(windows) {
            &["-n", "60", "127.0.0.1"][..]
        } else {
            &["60"][..]
        });
        command.current_dir(std::env::temp_dir());
        command
    }

    fn start(command: Command) -> (Arc<PipedProcess>, mpsc::Receiver<Option<String>>) {
        let (tell, heard) = mpsc::channel();
        let hear = move |line: Option<&[u8]>| {
            let line = line.map(|l| String::from_utf8_lossy(l).trim().to_owned());
            let _ = tell.send(line);
        };
        let process = PipedProcess::spawn_marked(command, &[], |_| true, Box::new(hear)).unwrap();
        (process, heard)
    }

    #[test]
    fn it_is_told_lines_and_ends_when_left() {
        let (process, heard) = start(echo());
        process.say("one").unwrap();
        process.say("two").unwrap();
        process.leave().unwrap();
        let all: Vec<_> = heard.iter().collect();
        assert_eq!(all, [Some("one".to_owned()), Some("two".to_owned()), None]);
        assert!(matches!(
            process.wait_exit(Duration::from_secs(5)),
            Some(ProcessStatus::Exited { .. })
        ));
        assert!(process.say("three").is_err());
    }

    #[test]
    fn one_that_does_not_leave_is_ended() {
        let (process, _heard) = start(slow());
        assert_eq!(process.wait_exit(Duration::from_millis(50)), None);
        let began = Instant::now();
        process.leave().unwrap();
        assert!(process.wait_exit(Duration::from_secs(5)).is_some());
        assert!(began.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn one_that_cannot_be_marked_does_not_run() {
        let refused = PipedProcess::spawn_marked(slow(), &[], |_| false, Box::new(|_| ()));
        assert!(matches!(refused, Err(PtyError::NotMarked)));
        let mut nowhere = slow();
        nowhere.current_dir("/no/such/folder");
        let refused = PipedProcess::spawn_marked(nowhere, &[], |_| true, Box::new(|_| ()));
        assert!(matches!(refused, Err(PtyError::NoFolder)));
    }
}
