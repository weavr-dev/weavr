//! The relay that the tests of two sides start, and that nobody takes them for passed when it is
//! missing.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::process::{Command, Output};

use support::*;

/// The check of a run with `WEAVR_TEST_RELAY_REQUIRED=1`: it fails when the relay is missing.
#[tokio::test]
async fn the_relay_answers() {
    let Some(server) = test_relay().await else {
        return;
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let address = server.strip_prefix("http://").unwrap();
    let mut tcp = tokio::net::TcpStream::connect(address).await.unwrap();
    let ask = format!("GET /health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    tcp.write_all(ask.as_bytes()).await.unwrap();
    let mut answer = String::new();
    tcp.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

fn check_without(setting: &str, required: bool) -> Output {
    let mut check = Command::new(std::env::current_exe().unwrap());
    check.args(["the_relay_answers", "--exact"]);
    for name in ["WEAVR_TEST_RELAY", "WEAVR_TEST_DATABASE_URL"] {
        check.env(name, "x");
    }
    check.env("WEAVR_TEST_RELAY_REQUIRED", if required { "1" } else { "" });
    check.env_remove(setting).output().unwrap()
}

#[test]
fn a_missing_relay_is_said_or_fails_never_silent() {
    for setting in ["WEAVR_TEST_RELAY", "WEAVR_TEST_DATABASE_URL"] {
        let left_out = check_without(setting, false);
        assert!(left_out.status.success());
        let line = format!("SKIPPED: the_relay_answers: {setting} is not set");
        let said = text(&left_out.stderr);
        assert_eq!(said.lines().filter(|l| *l == line).count(), 1, "{said}");
        assert!(!check_without(setting, true).status.success(), "{setting}");
    }
    // Named, but not there.
    let gone = check_without("WEAVR_TEST_NOTHING", false);
    assert!(!gone.status.success());
}
