//! `weavr update` (`update-1`). The programs under test are never replaced: they were built by
//! hand, or, built by the release machine, their releases cannot be reached. A whole update is
//! tested in `weavr-update`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use support::*;

fn asked(home: &TestHome, words: &[&str]) -> (i32, serde_json::Value, String) {
    let out = home.weavr(&[&["update", "--json"], words].concat());
    let said = serde_json::from_slice(&out.stdout).unwrap_or_default();
    (out.status.code().unwrap(), said, text(&out.stderr))
}

#[test]
fn updates_come_by_themselves_until_turned_off() {
    let home = TestHome::new();
    let (code, off, said) = asked(&home, &["--off"]);
    assert_eq!((code, &off["automatic"]), (0, &false.into()), "{said}");
    // Kept over a restart of the service.
    assert!(home.weavr(&["daemon", "stop", "--yes"]).status.success());
    let (_, look, _) = asked(&home, &["--check"]);
    assert_eq!(look["automatic"], false);
    let (code, on, said) = asked(&home, &["--on"]);
    assert_eq!((code, &on["automatic"]), (0, &true.into()), "{said}");
    assert!(on["checked_at"].is_null(), "neither of them looked");
}

#[test]
fn an_update_that_cannot_be_made_says_why_and_changes_nothing() {
    let home = TestHome::new();
    for words in [&[][..], &["--check"]] {
        let (code, said, why) = asked(&home, words);
        let released = said["running"].as_str().unwrap().contains('+');
        let (problem, exit) = match released {
            true => ("update_unreachable", 4),
            false => ("update_not_a_release", 3),
        };
        assert_eq!((said["problem"].as_str(), code), (Some(problem), exit));
        assert!(said["installed"].is_null() && said["available"].is_null());
        assert!(!why.contains(problem), "the code has words: {why}");
    }
    assert!(home.weavr(&["sessions"]).status.success());
}

#[test]
fn only_one_thing_is_asked_at_a_time() {
    let home = TestHome::new();
    let out = home.weavr(&["update", "--on", "--off"]);
    assert_eq!(out.status.code(), Some(2));
}
