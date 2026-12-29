//! Changing the files that belong to an account (`identity-3`). Each step goes through [`may`], so
//! that a test can let every single one fail, or stop there.

use std::io;
use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;

/// Replaces `file` in one step.
pub(crate) fn write(file: &Path, contents: &[u8]) -> io::Result<()> {
    may()?;
    crate::ipc::transport::write_private_file(file, contents)
}

/// Moves `from` to `to`, in the place of what is there; nothing happens if there is no `from`.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    may()?;
    absent(std::fs::rename(from, to))
}

pub(crate) fn remove(file: &Path) -> io::Result<()> {
    may()?;
    absent(std::fs::remove_file(file))
}

/// What `file` holds, for whoever writes it anew afterwards. One that is there and cannot be read is
/// put aside: `Ok(None)` as without one. An error if not even that was possible; then it must not be
/// written over.
pub(crate) fn read_or_put_aside<T: DeserializeOwned>(file: &Path) -> io::Result<Option<T>> {
    let mut read = std::fs::read(file);
    // Another program may have it open for a moment.
    for _ in 0..3 {
        match &read {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(100));
                read = std::fs::read(file);
            }
            _ => break,
        }
    }
    match read {
        Ok(text) => {
            if let Ok(held) = serde_json::from_slice(&text) {
                return Ok(Some(held));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {}
    }
    put_aside(file).map(|()| None)
}

/// Moves a file that cannot be read out of the way, under a name of its own.
pub(crate) fn put_aside(file: &Path) -> io::Result<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let aside = format!("{name}.unreadable-{}", weavr_client::now_ms());
    let moved = rename(file, &file.with_file_name(&aside));
    match &moved {
        Ok(()) => tracing::warn!(%name, %aside, "a file could not be read and was put aside"),
        Err(e) => tracing::warn!(%name, kind = ?e.kind(), "a file can be neither read nor moved"),
    }
    moved
}

fn absent(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

#[cfg(not(test))]
pub(crate) fn may() -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
pub(crate) use trouble::may;

/// For the tests that run alone in their process.
#[cfg(test)]
pub(crate) mod trouble {
    use std::io;
    use std::sync::{Mutex, PoisonError};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Trouble {
        /// The step with this number fails, and the service runs on.
        At(usize),
        /// As if the service had stopped there: nothing is written from this step on.
        From(usize),
    }

    /// What is to go wrong, and how many steps were taken since that was said.
    static NOW: Mutex<(Option<Trouble>, usize)> = Mutex::new((None, 0));

    /// Lets `trouble` happen from now on; gives how many steps were taken before.
    pub(crate) fn expect(trouble: Option<Trouble>) -> usize {
        let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *now, (trouble, 0)).1
    }

    pub(crate) fn may() -> io::Result<()> {
        let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        let step = now.1;
        now.1 += 1;
        let fails = match now.0 {
            Some(Trouble::At(n)) => step == n,
            Some(Trouble::From(n)) => step >= n,
            None => false,
        };
        match fails {
            true => Err(io::Error::other("no room on the disk")),
            false => Ok(()),
        }
    }
}
