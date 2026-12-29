//! Calls to something that may never answer, such as the bus of a desktop. Each one has a thread, a
//! runtime and a connection of its own, and all of that ends with its time. So one that hangs takes
//! nothing with it, and whoever asks need not be in a runtime.

use std::future::Future;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Calls on their way at a time, those included that would not even end with their time.
const MOST: usize = 4;
/// Beyond the time of a call: its thread ends by itself, unless something blocks it.
const GRACE: Duration = Duration::from_secs(1);

pub(crate) struct Calls {
    running: AtomicUsize,
    /// When a call got no answer.
    silent: Mutex<Option<Instant>>,
    /// For how long nobody asks after that, so that several things to do do not wait one by one.
    rests: Duration,
}

/// How long a call may take.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Within {
    Answer(Duration),
    /// A person is asked. That they take long says nothing about whom is called, and they are not
    /// put off because of an earlier call.
    Person(Duration),
}

impl Calls {
    pub(crate) const fn new(rests: Duration) -> Calls {
        Calls {
            running: AtomicUsize::new(0),
            silent: Mutex::new(None),
            rests,
        }
    }

    /// What `work` gives. With `TimedOut` it was broken off, wherever it was; with `ResourceBusy`
    /// it was not begun.
    pub(crate) fn make<T, F>(
        &'static self,
        within: Within,
        work: impl FnOnce() -> F + Send + 'static,
    ) -> io::Result<T>
    where
        T: Send + 'static,
        F: Future<Output = T>,
    {
        let (time, person) = match within {
            Within::Answer(time) => (time, false),
            Within::Person(time) => (time, true),
        };
        if !person && self.silent().is_some_and(|at| at.elapsed() < self.rests) {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let ends = Ends(self);
        if self.running.fetch_add(1, Ordering::AcqRel) >= MOST {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let (tell, told) = mpsc::channel();
        std::thread::Builder::new()
            .name("weavr-keyring".into())
            .spawn(move || {
                let _ends = ends;
                let _ = tell.send(alone(time, work));
            })?;
        let answer = told.recv_timeout(time + GRACE).unwrap_or_else(|e| match e {
            mpsc::RecvTimeoutError::Timeout => Err(io::ErrorKind::TimedOut.into()),
            mpsc::RecvTimeoutError::Disconnected => Err(io::Error::other("the call broke off")),
        });
        if !person {
            let timed_out = |e: &io::Error| e.kind() == io::ErrorKind::TimedOut;
            let silent = answer.as_ref().is_err_and(timed_out);
            *self.silent() = silent.then(Instant::now);
        }
        answer
    }

    fn silent(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.silent.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn alone<T, F: Future<Output = T>>(time: Duration, work: impl FnOnce() -> F) -> io::Result<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let done = runtime.block_on(async { tokio::time::timeout(time, work()).await });
    // Without waiting for what else it began.
    runtime.shutdown_background();
    done.map_err(|_| io::ErrorKind::TimedOut.into())
}

/// The call is over, in whatever way.
struct Ends(&'static Calls);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests;
