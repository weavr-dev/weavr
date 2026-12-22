//! Types what a browser sends into a terminal. A program that does not read its input blocks
//! whoever writes to it, so this has a thread of its own; the stream goes on meanwhile.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// Most input that may wait: the largest paste (`remote-1` §3.6).
const MOST: usize = 1024 * 1024;
/// Written at once. The permission is asked for before each, so that after a cut no more than
/// one of these is still on its way.
const PIECE: usize = 1024;

pub struct Typist {
    queue: mpsc::Sender<Vec<u8>>,
    waiting: Arc<AtomicUsize>,
    /// Too much came: what still waits is not typed.
    spilled: Arc<AtomicBool>,
}

impl Typist {
    /// `may` is asked right before each [`PIECE`] is given to `write`; once it says no, or
    /// `write` fails, all is over.
    pub fn start(
        write: impl Fn(&[u8]) -> io::Result<()> + Send + 'static,
        may: impl Fn() -> bool + Send + 'static,
    ) -> io::Result<Typist> {
        let (queue, waits) = mpsc::channel::<Vec<u8>>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let left = Arc::clone(&waiting);
        let spilled = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&spilled);
        std::thread::Builder::new()
            .name("weavr-remote-input".into())
            .spawn(move || {
                for bytes in waits {
                    for piece in bytes.chunks(PIECE) {
                        // A failed write means that the process is gone; the view says so.
                        if stop.load(Ordering::SeqCst) || !may() || write(piece).is_err() {
                            return;
                        }
                    }
                    left.fetch_sub(bytes.len(), Ordering::SeqCst);
                }
            })?;
        Ok(Typist {
            queue,
            waiting,
            spilled,
        })
    }

    /// `false` if too much waits already; then nothing that waits is typed any more either, as
    /// half a paste is worse than none.
    pub fn put(&self, bytes: Vec<u8>) -> bool {
        let length = bytes.len();
        if self.waiting.fetch_add(length, Ordering::SeqCst) + length > MOST {
            self.spilled.store(true, Ordering::SeqCst);
            return false;
        }
        // Without a reader the process is gone, or the stream is.
        let _ = self.queue.send(bytes);
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    /// WR-SEC-05: the cut comes while a paste is being typed. The piece that is being written
    /// is the last; neither the rest of the paste nor a key behind it follows.
    #[test]
    fn ac_9_a_cut_in_the_middle_of_a_paste_stops_at_the_next_piece() {
        let allowed = Arc::new(AtomicBool::new(true));
        let written = Arc::new(Mutex::new(Vec::new()));
        let (arrived, in_write) = mpsc::channel();
        let (go_on, waits) = mpsc::channel::<()>();
        let screen = Arc::clone(&written);
        let write = move |bytes: &[u8]| {
            arrived.send(()).unwrap();
            waits.recv().unwrap();
            screen.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        };
        let gate = Arc::clone(&allowed);
        let typist = Typist::start(write, move || gate.load(Ordering::SeqCst)).unwrap();
        assert!(typist.put(vec![b'a'; 3 * PIECE]));
        assert!(typist.put(b"b".to_vec()));
        in_write.recv().unwrap();
        allowed.store(false, Ordering::SeqCst);
        go_on.send(()).unwrap();
        // The thread is gone, and its writer with it.
        let next = in_write.recv_timeout(Duration::from_secs(20));
        assert_eq!(next, Err(mpsc::RecvTimeoutError::Disconnected));
        assert_eq!(*written.lock().unwrap(), vec![b'a'; PIECE]);
    }
}
