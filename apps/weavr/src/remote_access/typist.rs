//! Types what a browser sends into a terminal. A program that does not read its input blocks
//! whoever writes to it, so this has a thread of its own; the stream goes on meanwhile.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// Most input that may wait: the largest paste (`remote-1` §3.6).
const MOST: usize = 1024 * 1024;
/// What one waiting record costs beside its bytes, and the room there is for that.
const COST: usize = 64;
const ROOM: usize = MOST + 64 * 1024;
/// Written at once. The permission is asked for before each, when the terminal is ready to
/// take it, so that after a cut no more than one of these per terminal is still on its way.
const PIECE: usize = 1024;

pub struct Typist {
    queue: mpsc::Sender<Vec<u8>>,
    waiting: Arc<AtomicUsize>,
    /// Too much came: what still waits is not typed.
    spilled: Arc<AtomicBool>,
}

impl Typist {
    /// `write` types one [`PIECE`] and gives whether it was still allowed; once it was not, or
    /// failed, all is over. `alive` has another owner for as long as the thread runs, which can
    /// be longer than the typist is there.
    pub fn start(
        write: impl Fn(&[u8]) -> io::Result<bool> + Send + 'static,
        alive: Vec<Arc<()>>,
    ) -> io::Result<Typist> {
        let (queue, waits) = mpsc::channel::<Vec<u8>>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let left = Arc::clone(&waiting);
        let spilled = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&spilled);
        std::thread::Builder::new()
            .name("weavr-remote-input".into())
            .spawn(move || {
                let _alive = alive;
                for bytes in waits {
                    for piece in bytes.chunks(PIECE) {
                        // A failed write means that the process is gone; the view says so.
                        if stop.load(Ordering::SeqCst) || !matches!(write(piece), Ok(true)) {
                            return;
                        }
                    }
                    left.fetch_sub(bytes.len() + COST, Ordering::SeqCst);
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
        if bytes.is_empty() {
            return true;
        }
        let cost = bytes.len() + COST;
        if self.waiting.fetch_add(cost, Ordering::SeqCst) + cost > ROOM {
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

    use weavr_protocol::remote::INPUT_CHUNK;

    use super::*;

    /// Records that are tiny or empty take memory all the same.
    #[test]
    fn small_records_are_limited_too() {
        let (_hold, waits) = mpsc::channel::<()>();
        let write = move |_: &[u8]| {
            let _ = waits.recv();
            Ok(true)
        };
        let typist = Typist::start(write, Vec::new()).unwrap();
        for _ in 0..100_000 {
            assert!(typist.put(Vec::new()), "nothing to type is nothing to keep");
        }
        assert_eq!(typist.waiting.load(Ordering::SeqCst), 0);
        // The largest paste, in the pieces a browser sends, fits.
        for _ in 0..MOST / INPUT_CHUNK {
            assert!(typist.put(vec![b'x'; INPUT_CHUNK]));
        }
        let single = (0..MOST).take_while(|_| typist.put(vec![b'x'])).count();
        assert!(single < 2_000, "{single}");
    }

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
            Ok(true)
        };
        let gate = Arc::clone(&allowed);
        let write = move |bytes: &[u8]| match gate.load(Ordering::SeqCst) {
            true => write(bytes),
            false => Ok(false),
        };
        let typist = Typist::start(write, Vec::new()).unwrap();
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
