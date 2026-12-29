//! With the real stores. They are those of whoever runs this, so nothing here runs unless
//! `WEAVR_TEST_KEYRING` says what state the keyring of the desktop is in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::time::Instant;

use super::*;

const LOGIN: &str = "https://weavr.example.org|dev_test";
const KEY: &str = "https://weavr.example.org|dev_test|remote";
const TEAM_KEY: &str = "https://weavr.example.org|dev_test|team";

/// Whether the keyring is in the state that a test is about.
fn is(state: &str, test: &str) -> bool {
    let now = std::env::var("WEAVR_TEST_KEYRING").unwrap_or_default();
    if now != state {
        let why = "WEAVR_TEST_KEYRING does not say";
        let _ = writeln!(std::io::stderr(), "SKIPPED: {test}: {why} \"{state}\"");
    }
    now == state
}

fn with_notes<T>(notes: &std::path::Path, work: impl FnOnce(&Stores<'_>) -> T) -> T {
    work(&Stores {
        kernel: &InKernel,
        desktop: &OnDesktop,
        notes: notes.join(NOTES),
    })
}

/// As a restart does it.
fn empty_the_kernels() {
    for entry in [LOGIN, KEY, TEAM_KEY] {
        system::delete(entry).unwrap();
        assert_eq!(system::read(entry, Wait::No).unwrap(), None);
    }
}

#[test]
fn what_is_stored_outlasts_the_keyring_of_the_kernel() {
    if !is("open", "what_is_stored_outlasts_the_keyring_of_the_kernel") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    with_notes(dir.path(), |stores| {
        for entry in [LOGIN, KEY, TEAM_KEY] {
            stores.write(entry, entry).unwrap();
        }
        empty_the_kernels();
        assert!(stores.lasts(TEAM_KEY));
        for entry in [LOGIN, KEY, TEAM_KEY] {
            let read = stores.read(entry, Wait::Briefly).unwrap();
            assert_eq!(read.unwrap(), entry);
        }
        assert_eq!(system::read(TEAM_KEY, Wait::No).unwrap(), None);
        // Another one under the same name takes its place.
        OnDesktop.write(LOGIN, "second", Wait::Briefly).unwrap();
        assert!(OnDesktop.read(LOGIN, Wait::Briefly) == Said::Here("second".into()));
        for entry in [TEAM_KEY, KEY, LOGIN] {
            stores.delete(entry).unwrap();
            assert!(OnDesktop.read(entry, Wait::Briefly) == Said::NotHere);
            assert_eq!(system::read(entry, Wait::No).unwrap(), None);
        }
    });
}

#[test]
fn one_that_is_locked_or_gone_is_out_of_reach_and_asks_nobody() {
    let name = "one_that_is_locked_or_gone_is_out_of_reach_and_asks_nobody";
    if !is("closed", name) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let notes = HashMap::from([LOGIN, KEY, TEAM_KEY].map(|entry| (entry, "kept")));
    let notes = serde_json::to_vec(&notes).unwrap();
    std::fs::write(dir.path().join(NOTES), notes).unwrap();
    empty_the_kernels();
    with_notes(dir.path(), |stores| {
        for entry in [LOGIN, KEY, TEAM_KEY] {
            let begun = Instant::now();
            assert!(stores.read(entry, Wait::Briefly).is_err());
            // Neither of these is there. That is not believed.
            assert!(stores.delete(entry).is_err());
            assert!(begun.elapsed() < ANSWERS * 2);
        }
    });
}

#[test]
fn a_login_without_a_keyring_works_and_nothing_says_it_lasts() {
    let name = "a_login_without_a_keyring_works_and_nothing_says_it_lasts";
    if !is("none", name) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    with_notes(dir.path(), |stores| {
        stores.write(LOGIN, "credential").unwrap();
        let read = stores.read(LOGIN, Wait::ForPerson).unwrap();
        assert_eq!(read.unwrap(), "credential");
        assert!(!stores.lasts(TEAM_KEY));
        stores.delete(LOGIN).unwrap();
        assert_eq!(stores.read(LOGIN, Wait::Briefly).unwrap(), None);
    });
}
