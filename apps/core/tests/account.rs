//! Accounts and links from the command line (identity-1, relay-1), against a relay on a real
//! PostgreSQL with development login (`support/relay.rs`: without one the relay tests are
//! skipped, and say so); the local-use test always runs.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;

/// Runs `weavr` with this home's own credential file (instead of the user's real store).
fn weavr(home: &TestHome, args: &[&str]) -> std::process::Output {
    home.command(args)
        .env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"))
        .output()
        .unwrap()
}

fn json(home: &TestHome, args: &[&str]) -> serde_json::Value {
    let out = weavr(home, args);
    assert!(out.status.success(), "{:?}: {}", args, text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn login(home: &TestHome, server: &str, account: &str, device: &str) {
    let out = weavr(
        home,
        &[
            "login", "--server", server, "--dev", account, "--name", device,
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains(account), "{}", text(&out.stdout));
}

#[test]
fn local_use_needs_no_account_and_says_how_to_log_in() {
    let home = TestHome::new();
    let status = weavr(&home, &["status"]);
    assert!(status.status.success());
    assert!(
        text(&status.stdout).contains("Local use"),
        "{}",
        text(&status.stdout)
    );
    let whoami = weavr(&home, &["whoami"]);
    assert!(text(&whoami.stdout).contains("Local use"));
    let devices = weavr(&home, &["devices"]);
    assert_eq!(devices.status.code(), Some(2));
    assert!(
        text(&devices.stderr).contains("weavr login"),
        "{}",
        text(&devices.stderr)
    );
    assert!(!home.path().join("account.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_of_one_account_see_each_other_connected() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (a, b) = (TestHome::new(), TestHome::new());
    login(&a, &server, "elif", "Masaustu");
    login(&b, &server, "elif", "Dizustu");
    let both = wait_until(Duration::from_secs(20), || {
        let devices = json(&a, &["devices", "--json"]);
        devices
            .as_array()
            .is_some_and(|d| d.len() == 2 && d.iter().all(|x| x["connected"] == true))
    });
    assert!(both, "{}", json(&a, &["devices", "--json"]));
    let status = weavr(&a, &["status"]);
    assert!(
        text(&status.stdout).contains("Connected"),
        "{}",
        text(&status.stdout)
    );
    let whoami = weavr(&b, &["whoami"]);
    assert!(
        text(&whoami.stdout).contains("elif") && text(&whoami.stdout).contains("Dizustu"),
        "{}",
        text(&whoami.stdout)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_loses_its_link_but_keeps_its_sessions() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (a, b) = (TestHome::new(), TestHome::new());
    login(&a, &server, "deniz", "Kalan");
    login(&b, &server, "deniz", "Giden");
    assert!(
        weavr(&b, &["session", "start", "--name", "yerel"])
            .status
            .success()
    );
    assert!(wait_until(Duration::from_secs(20), || {
        json(&a, &["devices", "--json"])
            .as_array()
            .is_some_and(|d| d.iter().filter(|x| x["connected"] == true).count() == 2)
    }));
    let removed = weavr(&a, &["devices", "remove", "Giden", "--yes"]);
    assert!(removed.status.success(), "{}", text(&removed.stderr));
    assert!(
        wait_until(Duration::from_secs(10), || text(
            &weavr(&b, &["status"]).stdout
        )
        .contains("removed")),
        "{}",
        text(&weavr(&b, &["status"]).stdout)
    );
    let sessions = weavr(&b, &["sessions"]);
    assert!(
        text(&sessions.stdout).contains("yerel"),
        "local use goes on (T12)"
    );
    assert_eq!(
        json(&a, &["devices", "--json"]).as_array().unwrap().len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn logging_out_ends_the_link_and_keeps_local_sessions() {
    let Some(server) = test_relay().await else {
        return;
    };
    let home = TestHome::new();
    login(&home, &server, "elif", "Tek");
    assert!(
        weavr(&home, &["session", "start", "--name", "kalici"])
            .status
            .success()
    );
    assert!(wait_until(Duration::from_secs(20), || text(
        &weavr(&home, &["status"]).stdout
    )
    .contains("Connected")));
    // What remote access keeps for this account (remote-1 AC-22).
    let remote = ["remote.json", "credential.test.remote"].map(|name| home.path().join(name));
    for file in &remote {
        std::fs::write(file, r#"{"on":true,"browsers":[]}"#).unwrap();
    }
    let out = weavr(&home, &["logout"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(wait_until(Duration::from_secs(10), || text(
        &weavr(&home, &["status"]).stdout
    )
    .contains("Local use")));
    assert!(text(&weavr(&home, &["sessions"]).stdout).contains("kalici"));
    assert!(!home.path().join("account.json").exists());
    assert!(!home.path().join("credential.test").exists());
    for file in &remote {
        assert!(!file.exists(), "{}", file.display());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_credential_is_not_called_removed_and_login_works_again() {
    let Some(server) = test_relay().await else {
        return;
    };
    let home = TestHome::new();
    login(&home, &server, "elif", "Unutkan");
    std::fs::remove_file(home.path().join("credential.test")).unwrap();
    assert!(weavr(&home, &["daemon", "stop", "--yes"]).status.success());
    let status = text(&weavr(&home, &["status"]).stdout);
    assert!(status.contains("secure store"), "{status}");
    assert!(!status.contains("removed"), "{status}");
    login(&home, &server, "elif", "Unutkan");
}

/// A relay that welcomes the device and then goes silent without closing.
async fn silent_relay() -> String {
    use futures_util::{SinkExt, StreamExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else {
                    return;
                };
                let Some(Ok(hello)) = ws.next().await else {
                    return;
                };
                let hello: serde_json::Value =
                    serde_json::from_str(hello.to_text().unwrap_or("{}")).unwrap_or_default();
                let welcome = serde_json::json!({"version": 1, "type": "welcome", "message_id": "w", "in_reply_to": hello["message_id"],
                    "sender_account_id": "acc_relay", "sender_device_id": "relay", "sent_at": "x",
                    "body": {"version": 1, "server_time": "x", "account_id": "acc_1", "device_id": "dev_1"}});
                let _ = ws
                    .send(tokio_tungstenite::tungstenite::Message::text(
                        welcome.to_string(),
                    ))
                    .await;
                // Never read again: pings go unanswered, nothing is sent.
                tokio::time::sleep(Duration::from_secs(600)).await;
                drop(ws);
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_goes_silent_is_noticed_and_retried() {
    let server = silent_relay().await;
    let home = TestHome::new();
    let account = serde_json::json!({"server": server, "account_id": "acc_1", "login": "elif", "device_id": "dev_1", "device_name": "pc"});
    std::fs::write(home.path().join("account.json"), account.to_string()).unwrap();
    std::fs::write(home.path().join("credential.test"), "wvd_test").unwrap();
    let status = |home: &TestHome| {
        let out = home
            .command(&["status"])
            .env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"))
            .env("WEAVR_LINK_IDLE_SECS", "1")
            .output()
            .unwrap();
        text(&out.stdout)
    };
    assert!(
        wait_until(Duration::from_secs(10), || status(&home)
            .contains("Connected")),
        "{}",
        status(&home)
    );
    assert!(
        wait_until(Duration::from_secs(10), || status(&home)
            .contains("Not connected")),
        "a silent link still counts as connected: {}",
        status(&home)
    );
}

/// The credential would go with every request, readable for anybody on the way.
#[test]
fn login_needs_an_address_nobody_can_listen_in_on() {
    let home = TestHome::new();
    for server in [
        "http://192.0.2.1",
        "http://relay.example:8080",
        "ftp://relay.example",
    ] {
        let out = home.weavr(&["login", "--server", server]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{server}: {}",
            text(&out.stderr)
        );
        assert!(text(&out.stderr).contains("https://"), "{server}");
    }
}
