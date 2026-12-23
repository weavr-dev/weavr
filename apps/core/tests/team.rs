//! Teams from the command line (`team-1` §4) against a relay on a real PostgreSQL with
//! development login (`support/relay.rs`: without one the tests are skipped, and say so); and
//! the same commands against a relay that predates teams.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;

#[test]
fn team_commands_need_an_account_and_no_local_service() {
    let home = TestHome::new();
    for args in [
        &["teams"][..],
        &["team", "members"],
        &["team", "create", "X"],
    ] {
        let out = weavr(&home, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            text(&out.stderr).contains("weavr login"),
            "{}",
            text(&out.stderr)
        );
    }
    assert!(
        !home.path().join("daemon.json").exists(),
        "no local service was started"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_is_created_joined_and_managed_from_the_command_line() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (elif, deniz) = (TestHome::new(), TestHome::new());
    login(&elif, &server, "elif");
    login(&deniz, &server, "deniz");

    assert!(ok(&elif, &["teams"]).contains("not in a team"));
    assert!(ok(&elif, &["team", "create", "Ödeme ekibi"]).contains("Ödeme ekibi"));
    // A named invite is the default; neither a name nor --open is a usage error.
    let out = weavr(&elif, &["team", "invite"]);
    assert_eq!(out.status.code(), Some(2));
    let invite = json(
        &elif,
        &["team", "invite", "@deniz", "--expires", "1d", "--json"],
    );
    let link = invite["link"].as_str().unwrap();
    assert!(link.starts_with(&format!("{server}/join/wvi_")), "{link}");
    assert!(ok(&deniz, &["team", "join", link]).contains("Ödeme ekibi"));
    // The same code cannot be used twice.
    let again = weavr(&deniz, &["team", "join", invite["code"].as_str().unwrap()]);
    assert_eq!(again.status.code(), Some(3), "{}", text(&again.stderr));

    let members = json(&deniz, &["team", "members", "--json"]);
    let roles: Vec<(String, String)> = members
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["login"].as_str().unwrap().into(),
                p["role"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        roles,
        [
            ("elif".into(), "owner".into()),
            ("deniz".into(), "member".into())
        ]
    );

    // A member cannot invite: refused, with the role named.
    let refused = weavr(&deniz, &["team", "invite", "--open"]);
    assert_eq!(refused.status.code(), Some(3));
    assert!(
        text(&refused.stderr).contains("role"),
        "{}",
        text(&refused.stderr)
    );

    let role = ok(&elif, &["team", "role", "@deniz", "admin"]);
    assert!(role.contains("Ödeme ekibi"), "{role}");
    assert!(ok(&elif, &["team", "members"]).contains("admin"));
    // The only owner cannot leave; after handing over they can.
    let leave = weavr(&elif, &["team", "leave", "--yes"]);
    assert_eq!(leave.status.code(), Some(3));
    assert!(
        text(&leave.stderr).contains("transfer"),
        "{}",
        text(&leave.stderr)
    );
    let transferred = ok(&elif, &["team", "transfer", "@deniz", "--yes"]);
    assert!(transferred.contains("Ödeme ekibi"), "{transferred}");
    ok(&elif, &["team", "leave", "--yes"]);
    assert!(ok(&elif, &["teams"]).contains("not in a team"));

    // Deleting needs the exact name.
    let wrong = weavr(&deniz, &["team", "delete", "--confirm", "Odeme"]);
    assert_eq!(wrong.status.code(), Some(2), "{}", text(&wrong.stderr));
    ok(&deniz, &["team", "delete", "--confirm", "Ödeme ekibi"]);
    assert_eq!(json(&deniz, &["teams", "--json"]), serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_two_teams_commands_ask_which_one() {
    let Some(server) = test_relay().await else {
        return;
    };
    let elif = TestHome::new();
    login(&elif, &server, "elif");
    ok(&elif, &["team", "create", "A"]);
    ok(&elif, &["team", "create", "B"]);
    // Creating made B active; forgetting the choice makes the command ask.
    let account_file = elif.path().join("account.json");
    let mut account: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&account_file).unwrap()).unwrap();
    account.as_object_mut().unwrap().remove("team");
    std::fs::write(&account_file, account.to_string()).unwrap();
    let out = weavr(&elif, &["team", "members"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("weavr team use"),
        "{}",
        text(&out.stderr)
    );
    ok(&elif, &["team", "use", "a"]);
    assert!(ok(&elif, &["teams"]).contains("* A"));
    assert!(ok(&elif, &["team", "members", "--team", "B"]).contains("@elif"));
}

/// Another window may have changed the active team: every change says which team it was made in.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_names_the_team_it_was_made_in() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (elif, deniz) = (TestHome::new(), TestHome::new());
    login(&elif, &server, "elif");
    login(&deniz, &server, "deniz");
    ok(&elif, &["team", "create", "Atlas"]);
    ok(&elif, &["team", "create", "Ödeme"]);

    let invite = json(&elif, &["team", "invite", "--open", "--json"]);
    let id = invite["id"].as_str().unwrap();
    let said = ok(&elif, &["team", "uninvite", id]);
    assert!(said.contains("Ödeme"), "{said}");

    let atlas = ["--team", "Atlas"];
    let invite = json(
        &elif,
        &[&["team", "invite", "@deniz", "--json"][..], &atlas].concat(),
    );
    ok(&deniz, &["team", "join", invite["code"].as_str().unwrap()]);
    for change in [
        &["team", "role", "@deniz", "admin"][..],
        &["team", "remove", "@deniz", "--yes"],
    ] {
        let said = ok(&elif, &[change, &atlas].concat());
        assert!(said.contains("Atlas"), "{said}");
    }
    let said = ok(&elif, &["team", "rename", "Ödeme ekibi"]);
    assert!(said.contains("Ödeme is now called Ödeme ekibi"), "{said}");
}

/// A relay from before teams: its unknown `/api/…` routes answer 404 `not_found`.
async fn old_relay() -> String {
    use axum::routing::{any, get};
    let app = axum::Router::new()
        .route(
            "/api/me",
            get(|| async {
                axum::Json(serde_json::json!({"account_id": "acc_1", "login": "elif", "device_id": "dev_1"}))
            }),
        )
        .route(
            "/api/{*rest}",
            any(|| async {
                (
                    axum::http::StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({"error": "not_found"})),
                )
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_server_is_named_not_a_raw_error() {
    let server = old_relay().await;
    let home = TestHome::new();
    let account = serde_json::json!({"server": server, "account_id": "acc_1", "login": "elif",
        "device_id": "dev_1", "device_name": "pc"});
    std::fs::write(home.path().join("account.json"), account.to_string()).unwrap();
    std::fs::write(home.path().join("credential.test"), "wvd_test").unwrap();
    for args in [
        &["teams"][..],
        &["team", "create", "X"],
        &["team", "join", "wvi_x"],
    ] {
        let out = weavr(&home, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(
            text(&out.stderr).contains("does not support teams yet"),
            "{}",
            text(&out.stderr)
        );
    }
    assert!(ok(&home, &["whoami"]).contains("elif"));
    // Granting and listing grants say the same, not "no such grant".
    home.start_shell("frontend", None);
    for args in [
        &["grant", "@deniz", "frontend", "--ask", "--yes"][..],
        &["grants"],
        &["team", "sessions"],
        &["ask", "@deniz/frontend", "merhaba"],
    ] {
        let out = weavr(&home, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(
            text(&out.stderr).contains("does not support teams yet"),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn team_changes_from_inside_a_session_are_refused() {
    let Some(server) = test_relay().await else {
        return;
    };
    let elif = TestHome::new();
    login(&elif, &server, "elif");
    let exe = cli();
    // What an agent in a pane could try: create a team, or open it to anyone (review I-2).
    let out = ok(
        &elif,
        &[
            "session", "start", "--json", "--name", "agent", "--", exe, "team", "create", "Sızma",
        ],
    );
    let id = serde_json::from_str::<serde_json::Value>(&out).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(wait_until(Duration::from_secs(60), || {
        elif.sessions_json()
            .iter()
            .any(|s| s["id"] == id.as_str() && s["state"] != "running")
    }));
    let session = elif
        .sessions_json()
        .into_iter()
        .find(|s| s["id"] == id.as_str())
        .unwrap();
    assert_eq!(session["exit_code"], 3, "{session}");
    assert_eq!(json(&elif, &["teams", "--json"]), serde_json::json!([]));
    // Reading stays open: listing members needs no person check.
    ok(&elif, &["team", "create", "Gerçek"]);
    assert!(ok(&elif, &["team", "members"]).contains("@elif"));
}
