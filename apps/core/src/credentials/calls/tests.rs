#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::future::pending;

use super::*;

const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_millis(100);

fn kind<T: std::fmt::Debug>(answer: io::Result<T>) -> io::ErrorKind {
    answer.unwrap_err().kind()
}

#[test]
fn a_call_without_an_answer_ends_with_its_time_and_leaves_nothing() {
    static CALLS: Calls = Calls::new(Duration::ZERO);
    /// Says that the call was let go, with all that it held.
    struct Held(mpsc::Sender<()>);
    impl Drop for Held {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }
    // Far more than may run at a time.
    for _ in 0..3 * MOST {
        let (tell, told) = mpsc::channel();
        let hangs = CALLS.make(Within::Answer(SHORT), move || async move {
            let _held = Held(tell);
            pending::<()>().await;
        });
        assert_eq!(kind(hangs), io::ErrorKind::TimedOut);
        told.recv_timeout(LONG).unwrap();
        while CALLS.running.load(Ordering::Acquire) > 0 {
            std::thread::yield_now();
        }
    }
    assert_eq!(CALLS.make(Within::Answer(LONG), || async { 2 }).unwrap(), 2);
}

#[test]
fn after_silence_only_a_person_is_not_put_off() {
    static CALLS: Calls = Calls::new(LONG);
    let hangs = || CALLS.make(Within::Answer(SHORT), pending::<()>);
    assert_eq!(kind(hangs()), io::ErrorKind::TimedOut);
    let not_begun = CALLS.make(Within::Answer(LONG), || async { panic!("not now") });
    assert_eq!(kind::<()>(not_begun), io::ErrorKind::ResourceBusy);
    assert_eq!(CALLS.make(Within::Person(LONG), || async { 2 }).unwrap(), 2);

    // Nor does a person who takes long put off anybody.
    static OTHERS: Calls = Calls::new(LONG);
    let hangs = OTHERS.make(Within::Person(SHORT), pending::<()>);
    assert_eq!(kind(hangs), io::ErrorKind::TimedOut);
    assert_eq!(
        OTHERS.make(Within::Answer(LONG), || async { 2 }).unwrap(),
        2
    );
}

/// What does not even end with its time is left behind, but not without a limit.
#[test]
fn calls_that_block_their_thread_are_few() {
    static CALLS: Calls = Calls::new(Duration::ZERO);
    let (go, waits) = mpsc::channel::<()>();
    let waits = std::sync::Arc::new(Mutex::new(waits));
    for _ in 0..MOST {
        let waits = std::sync::Arc::clone(&waits);
        let blocks = CALLS.make(Within::Answer(SHORT), move || async move {
            let _ = waits.lock().unwrap().recv();
        });
        assert_eq!(kind(blocks), io::ErrorKind::TimedOut);
    }
    let one_more = || CALLS.make(Within::Person(LONG), || async { 2 });
    assert_eq!(kind(one_more()), io::ErrorKind::ResourceBusy);
    drop(go);
    let until = Instant::now() + LONG;
    while CALLS.running.load(Ordering::Acquire) > 0 && Instant::now() < until {
        std::thread::yield_now();
    }
    assert_eq!(one_more().unwrap(), 2);
}

#[test]
fn a_call_that_breaks_off_is_over() {
    static CALLS: Calls = Calls::new(LONG);
    let broken = CALLS.make(Within::Answer(LONG), || async { panic!("on purpose") });
    assert_eq!(kind::<()>(broken), io::ErrorKind::Other);
    assert_eq!(CALLS.make(Within::Answer(LONG), || async { 2 }).unwrap(), 2);
}
