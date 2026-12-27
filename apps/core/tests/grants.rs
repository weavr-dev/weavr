//! Grants from the command line (`policy-1` §8): preview, saving, taking back, and the rule that
//! a grant comes from a person, never from inside a Weavr session (OQ-19). Against the
//! relay of `support/relay.rs`; without one the tests are skipped, and say so.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;
use weavr_client::{Request, Response, StatePaths};
use weavr_types::{Direction, Layout, PaneId, Panes, SessionId, SplitDir};

/// Deniz owns a team with Elif in it and runs a session named `frontend`.
fn setup(server: &str) -> (TestHome, TestHome) {
    let (deniz, elif) = (TestHome::new(), TestHome::new());
    login(&deniz, server, "deniz");
    login(&elif, server, "elif");
    ok(&deniz, &["team", "create", "Ödeme"]);
    let invite = json(&deniz, &["team", "invite", "@elif", "--json"]);
    ok(&elif, &["team", "join", invite["code"].as_str().unwrap()]);
    deniz.start_shell("frontend", None);
    (deniz, elif)
}

fn received(elif: &TestHome) -> Vec<serde_json::Value> {
    json(elif, &["grants", "--json"])["received"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grant_is_previewed_saved_and_taken_back() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);

    // Without --yes and without a terminal: the preview is shown and nothing is saved (AC-10).
    let out = weavr(
        &deniz,
        &["grant", "@elif", "frontend", "--ask", "--duration", "2h"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    let preview = text(&out.stdout);
    for line in [
        "Ask its agent questions",
        "will not be able to",
        "Watch the terminal",
        "Type into the terminal",
        "2h",
    ] {
        assert!(preview.contains(line), "{line}: {preview}");
    }
    assert!(received(&elif).is_empty());

    ok(
        &deniz,
        &[
            "grant",
            "@elif",
            "frontend",
            "--ask",
            "--duration",
            "2h",
            "--yes",
        ],
    );
    let got = received(&elif);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["owner"], "deniz");
    assert_eq!(got[0]["session_alias"], "frontend");
    assert_eq!(
        got[0]["capabilities"],
        serde_json::json!(["discover", "status", "ask"])
    );
    assert!(ok(&elif, &["grants"]).contains("@deniz/frontend"));

    // Closed capabilities and unknown names never reach the relay.
    let out = weavr(
        &deniz,
        &[
            "grant",
            "@elif",
            "frontend",
            "--capability",
            "control",
            "--yes",
        ],
    );
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    let out = weavr(
        &deniz,
        &[
            "grant",
            "@elif",
            "frontend",
            "--capability",
            "teleport",
            "--yes",
        ],
    );
    assert_eq!(out.status.code(), Some(2));

    ok(
        &deniz,
        &["revoke", "@elif", "frontend", "--capability", "ask"],
    );
    assert_eq!(
        received(&elif)[0]["capabilities"],
        serde_json::json!(["discover", "status"])
    );
    ok(&deniz, &["revoke", "--all", "frontend"]);
    assert!(received(&elif).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grant_from_inside_a_session_is_refused() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    // What an agent in a pane would do: run weavr grant itself.
    let exe = cli();
    let out = ok(
        &deniz,
        &[
            "session", "start", "--json", "--name", "agent", "--", exe, "grant", "@elif",
            "frontend", "--ask", "--yes",
        ],
    );
    let id = serde_json::from_str::<serde_json::Value>(&out).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let ended = wait_until(Duration::from_secs(60), || {
        deniz
            .sessions_json()
            .iter()
            .any(|s| s["id"] == id.as_str() && s["state"] != "running")
    });
    assert!(ended, "the inner weavr never finished");
    let session = deniz
        .sessions_json()
        .into_iter()
        .find(|s| s["id"] == id.as_str())
        .unwrap();
    assert_eq!(session["exit_code"], 3, "{session}");
    assert!(received(&elif).is_empty(), "no grant was made");
    // The same command from outside every session works.
    ok(&deniz, &["grant", "@elif", "frontend", "--ask", "--yes"]);
    assert_eq!(received(&elif).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn granting_needs_a_teammate() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, _elif) = setup(&server);
    let mert = TestHome::new();
    login(&mert, &server, "mert");
    let out = weavr(&deniz, &["grant", "@mert", "frontend", "--ask", "--yes"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("not in a team with you"),
        "{}",
        text(&out.stderr)
    );
    let out = weavr(
        &deniz,
        &["grant", "@elif", "nosuchsession", "--ask", "--yes"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_orphaned_grant_from_inside_a_session_is_refused_too() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    // The shell in the pane starts weavr and exits at once, so weavr's parent is gone by the
    // time the service looks. In a console of its own it outlives the pane.
    let exe = cli();
    let folder = tempfile::tempdir().unwrap();
    let said = folder.path().join("said.txt");
    let script = format!(
        "Start-Process -WindowStyle Hidden -FilePath '{exe}' -ArgumentList 'grant','@elif','frontend','--ask','--yes' -RedirectStandardError '{}'",
        said.display()
    );
    ok(
        &deniz,
        &[
            "session",
            "start",
            "--name",
            "orphan",
            "--",
            "powershell.exe",
            "-NoProfile",
            "-Command",
            &script,
        ],
    );
    // It did ask, and this is what it was told.
    let told = || std::fs::read_to_string(&said).unwrap_or_default();
    assert!(wait_until(Duration::from_secs(20), || !told().is_empty()));
    assert!(told().contains("come from a person"), "{}", told());
    assert!(received(&elif).is_empty(), "an orphan made a grant");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wide_grant_says_what_it_means_and_the_narrower_one_said_last_holds() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    // The preview says what is easy to miss; nothing is saved without a yes.
    let out = weavr(
        &deniz,
        &[
            "grant",
            "@elif",
            "--everything",
            "--ask",
            "--duration",
            "unlimited",
            "--approve",
            "nothing",
        ],
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    let preview = text(&out.stdout);
    for line in [
        "everything on this computer",
        "also ones you open later",
        "until you take it back",
        "without asking you",
    ] {
        assert!(preview.contains(line), "{line}: {preview}");
    }
    assert!(received(&elif).is_empty());

    let grant = |more: &[&str]| {
        let mut args = vec!["grant", "@elif", "--everything", "--ask", "--yes"];
        args.extend(more);
        ok(&deniz, &args);
    };
    grant(&["--duration", "unlimited", "--approve", "nothing"]);
    let got = received(&elif);
    assert_eq!(got[0]["scope"]["kind"], "device");
    assert_eq!(got[0]["approval_mode"], "auto");
    assert!(got[0]["expires_at"].is_null());
    // The same people and place with less: the earlier grant does not stay beside it.
    grant(&["--duration", "2h"]);
    let got = received(&elif);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["approval_mode"], "manual");
    assert!(got[0]["expires_at"].is_string());

    let out = ok(&deniz, &["revoke", "--all", "frontend"]);
    assert!(out.contains("weavr revoke @elif --everything"), "{out}");
    ok(&deniz, &["revoke", "@elif", "--everything"]);
    assert!(received(&elif).is_empty());

    // A lost local copy does not make an endless grant impossible to end.
    grant(&["--duration", "unlimited"]);
    let work = deniz.sessions_json()[0]["workspace"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &deniz,
        &["grant", "everyone", "--workspace", &work, "--ask", "--yes"],
    );
    assert_eq!(received(&elif).len(), 2);
    std::fs::remove_file(deniz.path().join("grants.json")).unwrap();
    ok(&deniz, &["revoke", "@elif", "--everything"]);
    ok(&deniz, &["revoke", "--all", "--workspace", &work]);
    assert!(received(&elif).is_empty());

    // What is named must be one thing, and known here.
    let out = weavr(&deniz, &["grant", "@elif", "--ask", "--yes"]);
    assert_eq!(out.status.code(), Some(2));
    let out = weavr(
        &deniz,
        &[
            "grant",
            "@elif",
            "--workspace",
            "C:/no/such/folder",
            "--ask",
            "--yes",
        ],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    // Longer than a year is not a length; no end has to be said.
    let out = weavr(
        &deniz,
        &[
            "grant",
            "@elif",
            "frontend",
            "--ask",
            "--duration",
            "366d",
            "--yes",
        ],
    );
    assert!(
        text(&out.stderr).contains("365 days"),
        "{}",
        text(&out.stderr)
    );
}

/// Two terminals have the name: neither is taken for the other, and what still reaches one is
/// said once it is clear which one is meant.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_several_terminals_have_takes_nothing_back() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    let (one, two) = (
        deniz.start_shell("api", None),
        deniz.start_shell("api", None),
    );
    let share = |who: &str, what: &[&str]| {
        ok(
            &deniz,
            &[&["grant", who, "--ask", "--yes"][..], what].concat(),
        );
    };
    let sessions = deniz.sessions_json();
    let work = sessions[0]["workspace"].as_str().unwrap();
    share("@elif", &[&one]);
    share("@elif", &[&two]);
    share("everyone", &["--workspace", work]);

    for command in [
        &["revoke", "@elif", "api"][..],
        &["revoke", "@elif", "api", "--capability", "ask"],
    ] {
        let out = weavr(&deniz, command);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{said}{}", text(&out.stdout));
        assert!(said.contains(&one) && said.contains(&two), "{said}");
        assert!(said.contains("Nothing was taken back"), "{said}");
    }
    let out = weavr(&deniz, &["revoke", "--all", "api"]);
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains(&one) && said.contains(&two), "{said}");
    let got = received(&elif);
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got.iter().all(|g| g["capabilities"][2] == "ask"));

    let left = || {
        let got = received(&elif);
        let ids = got.iter().filter_map(|g| g["session_id"].as_str());
        ids.map(str::to_owned).collect::<Vec<_>>()
    };
    ok(&deniz, &["revoke", "@elif", &one]);
    assert_eq!(left(), std::slice::from_ref(&two));
    // Only one of them is shared now, so the name says which.
    let said = ok(&deniz, &["revoke", "@elif", "api"]);
    assert!(left().is_empty());
    assert!(said.contains("weavr revoke everyone --workspace"), "{said}");

    // What everyone on the team was given on the same terminal reaches her as well.
    share("everyone", &[&two]);
    share("@elif", &[&two]);
    let said = ok(&deniz, &["revoke", "@elif", &two]);
    assert!(
        said.contains(&format!("weavr revoke everyone {two}")),
        "{said}"
    );
    assert_eq!(left(), [two]);
}

/// Which team a grant is made in is said before it is saved, and never chosen between two.
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_names_its_team_where_there_are_several() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    let grant = ["grant", "@elif", "frontend", "--ask"];
    ok(&deniz, &["team", "create", "Atlas"]);

    // The active team is not the one with Elif in it.
    let out = weavr(&deniz, &grant);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("Team: Ödeme"),
        "{}",
        text(&out.stdout)
    );
    let said = ok(&deniz, &[&grant[..], &["--yes"]].concat());
    assert!(said.contains("Team: Ödeme"), "{said}");
    assert_eq!(received(&elif)[0]["team"], "Ödeme");
    ok(&deniz, &["revoke", "@elif", "frontend"]);

    let invite = json(&deniz, &["team", "invite", "@elif", "--json"]);
    ok(&elif, &["team", "join", invite["code"].as_str().unwrap()]);
    for more in [&[][..], &["--yes"]] {
        let out = weavr(&deniz, &[&grant[..], more].concat());
        assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
        let said = text(&out.stderr);
        assert!(said.contains("--team"), "{said}");
        assert!(out.stdout.is_empty(), "refused before the preview");
    }
    assert!(received(&elif).is_empty());
    let said = ok(
        &deniz,
        &[&grant[..], &["--team", "Atlas", "--yes"]].concat(),
    );
    assert!(said.contains("Team: Atlas"), "{said}");
    assert_eq!(received(&elif)[0]["team"], "Atlas");
}

/// The names of what is shared with Elif, as her interface lists them.
fn seen(elif: &TestHome) -> Vec<String> {
    let list = json(elif, &["team", "sessions", "--json"]);
    let names = list.as_array().unwrap().iter();
    names
        .map(|s| s["alias"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_name_and_an_end_reach_teammates_at_once() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    let soon = Duration::from_secs(3);
    ok(&deniz, &["grant", "@elif", "frontend", "--ask", "--yes"]);
    assert!(wait_until(soon, || seen(&elif) == ["frontend"]));

    ok(&deniz, &["session", "rename", "frontend", "vitrin"]);
    assert!(
        wait_until(soon, || seen(&elif) == ["vitrin"]),
        "{:?}",
        seen(&elif)
    );
    let named = received(&elif)[0]["session_alias"].clone();
    assert_eq!(named, "vitrin", "the grant says the new name too");

    ok(&deniz, &["session", "terminate", "vitrin", "--yes"]);
    assert!(wait_until(soon, || seen(&elif).is_empty()));

    // One that ends by itself, without anybody's command, too.
    ok(
        &deniz,
        &[
            "session",
            "start",
            "--name",
            "kisa",
            "--",
            "cmd.exe",
            "/c",
            "ping -n 9 127.0.0.1 >nul",
        ],
    );
    ok(&deniz, &["grant", "@elif", "kisa", "--ask", "--yes"]);
    assert!(wait_until(soon, || seen(&elif) == ["kisa"]));
    assert!(wait_until(Duration::from_secs(12), || deniz
        .sessions_json()
        .iter()
        .all(|s| s["state"] != "running")));
    assert!(wait_until(soon, || seen(&elif).is_empty()));
}

/// `session-11` AC-11: where a pane stands decides nothing about who sees it (WR-SEC-03).
#[tokio::test(flavor = "multi_thread")]
async fn ac_11_moving_panes_and_pinning_change_no_share_and_nothing_a_teammate_finds() {
    let Some(server) = test_relay().await else {
        return;
    };
    let (deniz, elif) = setup(&server);
    let work = deniz.path().join("shop");
    std::fs::create_dir_all(&work).unwrap();
    let [shared, own, third] = ["api", "notes", "log"].map(|name| {
        let id = deniz.start_shell(name, Some(&work));
        SessionId::parse(&id).unwrap()
    });
    ok(&deniz, &["grant", "@elif", "api", "--ask", "--yes"]);
    let soon = Duration::from_secs(3);
    assert!(wait_until(soon, || seen(&elif) == ["api"]));

    let paths = StatePaths::at(deniz.path());
    let mut service = weavr_client::connect(&paths).await.unwrap();
    // `api` beside `log`, and `notes` in a tab of its own.
    let mut layout = Layout::new(Some(shared));
    let log = layout.split(PaneId(0), SplitDir::SideBySide).unwrap();
    layout.assign(log, third);
    let notes = layout.new_tab("2");
    layout.assign(notes, own);
    let mut save = async |layout: &Layout| {
        let request = Request::SaveLayout {
            path: work.clone(),
            layout: layout.clone(),
            revision: None,
            knows_pins: true,
        };
        assert_eq!(service.call(request).await.unwrap(), Response::Saved);
        service.call(Request::SharesHere).await.unwrap()
    };
    let here = save(&layout).await;
    let shares = || {
        let given = json(&deniz, &["grants", "--json"]);
        (given, received(&elif), seen(&elif))
    };
    let before = shares();
    assert_eq!(before.1.len(), 1);

    // The tab of the shared one is pinned. The unshared one goes beside the shared one, and that one gets a tab of its own.
    let moves: [fn(&mut Layout, PaneId) -> bool; 4] = [
        |l, _| l.pin_tab(PaneId(0), true),
        |l, notes| l.move_beside(Panes::Tab(notes), Direction::Right, Panes::One(PaneId(0))),
        |l, _| l.move_to_row(Panes::One(PaneId(0)), 0),
        |l, notes| l.move_beside(Panes::One(PaneId(0)), Direction::Up, Panes::Tab(notes)),
    ];
    for step in moves {
        assert!(step(&mut layout, notes));
        assert_eq!(save(&layout).await, here);
        assert_eq!(shares(), before);
    }
    // What is sent later has come, so nothing that a move sent is still on its way.
    ok(&deniz, &["session", "rename", "api", "vitrin"]);
    assert!(wait_until(soon, || seen(&elif) == ["vitrin"]));
    assert_eq!(received(&elif).len(), 1);
}

#[test]
fn the_help_names_the_person_before_the_session() {
    let out = TestHome::new().weavr(&["grant", "--help"]);
    let help = String::from_utf8_lossy(&out.stdout).into_owned();
    let usage = help.lines().find(|l| l.starts_with("Usage:")).unwrap();
    assert!(
        usage.contains("<WHO> <TERMINAL|--workspace [<FOLDER>]|--everything>"),
        "{usage}"
    );
}
