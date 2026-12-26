//! The interface of `weavr` on a real pseudo terminal, where it needs a relay or an AI tool that
//! answers (Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::time::Duration;

use screen::*;
use support::*;
use weavr_session::PtyProcess;

/// The whole team flow of the interface against the real relay, for two people.
#[tokio::test(flavor = "multi_thread")]
async fn two_people_meet_in_a_team_through_the_interface() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let open = |account: &str| {
            let home = TestHome::new();
            login(&home, &server, account);
            let work = home.path().join("is");
            std::fs::create_dir_all(&work).unwrap();
            let credential = home.path().join("credential.test").display().to_string();
            let env = [("WEAVR_CREDENTIAL_FILE", credential.as_str())];
            let view = run_in_terminal(&home, &work, &[], &env);
            assert!(wait_until(Duration::from_secs(20), || {
                view.screen_text().contains("› cmd")
            }));
            view.write_input(b"\x02t").unwrap();
            (home, view)
        };
        let shows = |view: &PtyProcess, text: &str| {
            assert!(
                wait_until(Duration::from_secs(20), || view
                    .screen_text()
                    .contains(text)),
                "no {text:?} in:\n{}",
                view.screen_text()
            );
        };
        let (_elif_home, elif) = open("elif");
        shows(&elif, "not in a team yet");
        click_text(&elif, "Create a team");
        shows(&elif, "Team name");
        elif.write_input("Ödeme ekibi\r".as_bytes()).unwrap();
        shows(&elif, "Ödeme ekibi · members: 1");
        click_text(&elif, "Make a link anyone can use once");
        shows(&elif, "/join/wvi_");
        let screen = elif.screen_text();
        let row = rows(&screen)
            .into_iter()
            .find(|r| r.contains("/join/wvi_"))
            .unwrap();
        let link = row[row.find("http").unwrap()..]
            .split([' ', '│'])
            .next()
            .unwrap()
            .to_owned();

        let (_deniz_home, deniz) = open("deniz");
        shows(&deniz, "not in a team yet");
        click_text(&deniz, "Join with an invite");
        shows(&deniz, "Join a team");
        deniz.write_input(format!("{link}\r").as_bytes()).unwrap();
        shows(&deniz, "You joined Ödeme ekibi");
        shows(&deniz, "members: 2");
        shows(&deniz, "@elif · owner");
        assert!(
            !deniz.screen_text().contains("Invite a teammate"),
            "a member cannot invite"
        );
        // A second team becomes the active one; switching goes back.
        click_text(&deniz, "Create a team");
        shows(&deniz, "Team name");
        deniz.write_input(b"Deneme\r").unwrap();
        shows(&deniz, "Deneme · members: 1");
        click_text(&deniz, "Switch to Ödeme ekibi");
        shows(&deniz, "Ödeme ekibi · members: 2");

        // A named invite, and a relay's refusal said in words.
        click_text_when(&elif, "Refresh");
        shows(&elif, "@deniz · member");
        click_text(&elif, "Join with an invite");
        shows(&elif, "Join a team");
        elif.write_input(b"wvi_yok\r").unwrap();
        shows(&elif, "invite");
        for view in [&elif, &deniz] {
            view.write_input(b"\x1b").unwrap();
            std::thread::sleep(Duration::from_millis(300));
            view.write_input(b"\x02d").unwrap();
            assert!(view.wait_exit(Duration::from_secs(10)).is_some());
        }
    });
    steps.await.unwrap();
}

/// The active team was changed elsewhere while the window was open: a link is still for the
/// team it shows, and for no other once that one is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_is_for_the_team_the_window_showed() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let elif = TestHome::new();
        login(&elif, &server, "elif");
        ok(&elif, &["team", "create", "Atlas"]);
        ok(&elif, &["team", "create", "Deneme"]);
        let work = elif.path().join("is");
        std::fs::create_dir_all(&work).unwrap();
        let view = run_in_terminal(&elif, &work, &[], &[]);
        let shows = |text: &str| {
            let there = || view.screen_text().contains(text);
            let seen = wait_until(Duration::from_secs(20), there);
            assert!(seen, "no {text:?} in:\n{}", view.screen_text());
        };
        let invites = |team: &str| {
            let list = json(&elif, &["team", "invites", "--team", team, "--json"]);
            list.as_array().unwrap().len()
        };
        shows("› cmd");
        view.write_input(b"\x02t").unwrap();
        shows("Deneme · members: 1");
        ok(&elif, &["team", "use", "Atlas"]);
        click_text(&view, "Make a link anyone can use once");
        shows("/join/wvi_");
        assert_eq!((invites("Deneme"), invites("Atlas")), (1, 0));
        // By now the window shows the other team; the link still says whose it is.
        shows("Atlas · members: 1");
        shows("The link below is for Deneme");

        ok(
            &elif,
            &["team", "delete", "--team", "Atlas", "--confirm", "Atlas"],
        );
        click_text(&view, "Make a link anyone can use once");
        shows("That team or member was not found");
        assert_eq!(invites("Deneme"), 1);
        view.write_input(b"\x1b").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        view.write_input(b"\x02d").unwrap();
        assert!(view.wait_exit(Duration::from_secs(10)).is_some());
    });
    steps.await.unwrap();
}

/// Asked in the interface, left, answered meanwhile, opened again: the answer is still there to
/// be found, and once it was read it is no news anywhere.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_came_while_the_interface_was_closed_waits_to_be_read() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let (deniz, elif) = (TestHome::new(), TestHome::new());
        login(&deniz, &server, "deniz");
        login(&elif, &server, "elif");
        ok(&deniz, &["team", "create", "Atlas"]);
        let invite = json(&deniz, &["team", "invite", "@elif", "--json"]);
        ok(&elif, &["team", "join", invite["code"].as_str().unwrap()]);
        deniz.start_shell("api", None);
        ok(&deniz, &["grant", "@elif", "api", "--ask", "--yes"]);

        let work = elif.path().join("is");
        std::fs::create_dir_all(&work).unwrap();
        let open = || run_in_terminal(&elif, &work, &[], &[]);
        let leave = |view: PtyProcess| {
            view.write_input(b"\x02d").unwrap();
            assert!(view.wait_exit(Duration::from_secs(10)).is_some());
        };
        let shows = |view: &PtyProcess, text: &str| {
            let there = || view.screen_text().contains(text);
            let seen = wait_until(Duration::from_secs(30), there);
            assert!(seen, "no {text:?} in:\n{}", view.screen_text());
        };

        let view = open();
        click_text_when(&view, "@deniz/api");
        shows(&view, "Ask @deniz/api");
        shows(&view, "No agent is open there now");
        view.write_input(b"Which port?\r").unwrap();
        shows(&view, "? @deniz/api");
        leave(view);

        let id = || {
            let inbox = json(&deniz, &["inbox", "--json"]);
            Some(inbox[0]["request_id"].as_str()?.to_owned())
        };
        assert!(wait_until(Duration::from_secs(30), || id().is_some()));
        ok(
            &deniz,
            &[
                "inbox",
                "release",
                &id().unwrap(),
                "--text",
                "Port 8080",
                "--yes",
            ],
        );
        let list = || json(&elif, &["conversation", "list", "--json"]);
        let came = || list()[0]["unread"] == true;
        assert!(wait_until(Duration::from_secs(30), came), "{}", list());

        // An agent that looks at it, from inside a session, does not read it for its owner.
        let asked = list()[0]["request_id"].as_str().unwrap().to_owned();
        let mut show = elif.command(&["conversation", "show", &asked]);
        let shown = show.env("WEAVR_IN_SESSION", "1").output().unwrap();
        assert!(text(&shown.stdout).contains("Port 8080"));
        assert!(came(), "{}", list());

        // Typed in a pane, where every program is one from inside a session: whoever waited
        // for the answer and got it has read it.
        let pane = [("WEAVR_IN_SESSION", "1")];
        let ask = ["ask", "@deniz/api", "Which branch?"];
        let asking = run_in_terminal(&elif, &work, &ask, &pane);
        let next = || id().is_some_and(|id| id != asked);
        assert!(wait_until(Duration::from_secs(30), next));
        let release = id().unwrap();
        let answer = ["--text", "It is main", "--yes"];
        let release = [&["inbox", "release", &release][..], &answer].concat();
        ok(&deniz, &release);
        shows(&asking, "It is main");
        std::thread::sleep(Duration::from_secs(2));
        let unread = |n: usize| list()[n]["unread"] == true;
        assert_eq!((unread(0), unread(1)), (false, true), "{}", list());

        // A window that knows nothing of the question.
        let view = open();
        shows(&view, "✓ @deniz/api");
        shows(&view, "1 answer to read");
        view.write_input(b"\x02q").unwrap();
        shows(&view, "Port 8080");
        assert!(wait_until(Duration::from_secs(10), || !came()));
        view.write_input(b"\x1b").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        leave(view);

        let view = open();
        shows(&view, "– @deniz/api");
        assert!(!view.screen_text().contains("to read"));
        leave(view);
    });
    steps.await.unwrap();
}

/// The tools of a workspace were open when the service ended, as with a restart of the computer:
/// each has its own conversation again, by itself. Where its owner turned that off nothing
/// starts before one click.
#[test]
fn agents_that_ended_with_the_service_go_on() {
    let home = TestHome::new();
    let (work, bin) = (home.path().join("shop-api"), home.path().join("bin"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(fake_provider(), bin.join("claude.exe")).unwrap();
    // Nothing else is on it: the tool of whoever runs this test must not start.
    let system = "%SystemRoot%\\System32";
    let path = format!(
        "{};{system};{system}\\WindowsPowerShell\\v1.0",
        bin.display()
    );
    let log = home.path().join("calls").display().to_string();
    let records = home.path().join("claude").display().to_string();
    let env = [
        ("PATH", path.as_str()),
        ("FAKE_PROVIDER_LOG", &log),
        ("CLAUDE_CONFIG_DIR", &records),
    ];
    // What the tool was started with each time, the last word of it.
    let started = |option: &str| -> Vec<String> {
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        let calls = calls.split('\u{1e}').map(str::to_owned);
        let ids =
            calls.filter_map(|c| Some(c.strip_prefix(option)?.trim_matches('\u{1f}').to_owned()));
        let mut ids: Vec<String> = ids.collect();
        ids.sort();
        ids
    };
    let see = |view: &PtyProcess, wanted: &str| {
        let shown = || view.screen_text().contains(wanted);
        let seen = wait_until(Duration::from_secs(20), shown);
        assert!(seen, "never {wanted}:\n{}", view.screen_text());
    };
    let view = run_in_terminal(&home, &work, &[], &env);
    see(&view, "› cmd");
    // In the shell that opened with the workspace; with its folder, or the tool of whoever runs
    // this test would start.
    let typed = format!("\"{}\"\r", bin.join("claude.exe").display());
    view.write_input(typed.as_bytes()).unwrap();
    see(&view, "fix lint errors");
    view.write_input(b"typed\r").unwrap();
    see(&view, "LIVE ANSWER: typed");
    for (count, said) in [(2, "first"), (3, "second")] {
        click_text(&view, "[+ New]");
        see(&view, "New terminal");
        see(&view, "    Claude Code  ");
        view.write_input(b"2").unwrap();
        let there = || home.sessions_json().len() == count;
        assert!(wait_until(Duration::from_secs(20), there));
        see(&view, "fix lint errors");
        view.write_input(format!("{said}\r").as_bytes()).unwrap();
        see(&view, &format!("LIVE ANSWER: {said}"));
    }
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
    ok(&home, &["daemon", "stop", "--yes"]);
    let ids = started("--session-id");
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);

    // Each one so many times: the two that Weavr started, and the one that was typed.
    let resumed = |times: usize| {
        let all = started("--resume");
        let of = |id: &String| all.iter().filter(|one| *one == id).count();
        all.len() == 3 * times && all.iter().all(|id| of(id) == times) && of(&ids[0]) == times
    };
    let view = run_in_terminal(&home, &work, &[], &env);
    see(&view, "Resumed ");
    let all = || resumed(1);
    assert!(
        wait_until(Duration::from_secs(20), all),
        "{}",
        view.screen_text()
    );
    assert!(!view.screen_text().contains("were open here"));
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
    ok(&home, &["daemon", "stop", "--yes"]);

    let settings = home.path().join("settings.json");
    let chosen = std::fs::read_to_string(&settings).unwrap();
    let mut chosen: serde_json::Value = serde_json::from_str(&chosen).unwrap();
    chosen["stay_stopped"] = true.into();
    std::fs::write(&settings, chosen.to_string()).unwrap();
    let view = run_in_terminal(&home, &work, &[], &env);
    see(&view, "3 agents were open here.");
    see(&view, "[Continue]");
    assert!(resumed(1), "nothing starts by itself");
    assert!(home.sessions_json().is_empty());
    click_text(&view, "[Continue all]");
    let all = || resumed(2);
    assert!(
        wait_until(Duration::from_secs(20), all),
        "{}",
        view.screen_text()
    );
    see(&view, "Resumed ");
    assert!(!view.screen_text().contains("were open here"));
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

/// What an interface says that shows who is connected, once, on a connection of its own.
fn shows_sign() -> serde_json::Value {
    serde_json::json!({"type": "ShowsSign"})
}

/// The reply to it: so many windows count now, this one among them.
fn counted(windows: usize) -> serde_json::Value {
    serde_json::json!({"type": "Counted", "windows": windows})
}

/// `remote-2` AC-6: the service knows how many windows can show the sign.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_counts_while_it_is_open_and_not_after() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let (mut first, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut first, &shows_sign()).await, counted(1));
    let (mut second, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut second, &shows_sign()).await, counted(2));

    drop(first);
    // Only a new window hears the number, and it counts itself. The program of the second goes on
    // asking who is there: one that does not would stop counting (`remote-2` R-15).
    let start = std::time::Instant::now();
    let (mut asks, _) = plain_connection(home.path()).await;
    loop {
        let told = said(&mut asks, &serde_json::json!({"type": "RemoteStatus"})).await;
        assert_eq!(told["type"], "Remote", "{told}");
        let (mut next, _) = plain_connection(home.path()).await;
        let reply = said(&mut next, &shows_sign()).await;
        if reply == counted(2) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{reply}");
        drop(next);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // A service that starts again knows of none, also while a program still holds the old end.
    ok(&home, &["daemon", "stop", "--yes"]);
    ok(&home, &["sessions"]);
    let (mut again, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut again, &shows_sign()).await, counted(1));
    drop(second);
}

/// `remote-2` R-15, AC-6; for the other systems it is in `person_unix.rs`: a window counts for as
/// long as its program goes on asking who is there, and no longer when it does not, though its
/// connection stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_counts_while_its_program_asks_who_is_there() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let (mut window, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut window, &shows_sign()).await, counted(1));
    let (mut asks, _) = plain_connection(home.path()).await;
    // Longer than a window counts by itself.
    for _ in 0..8 {
        let told = said(&mut asks, &serde_json::json!({"type": "RemoteStatus"})).await;
        assert_eq!(told["type"], "Remote", "{told}");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // Only a new window hears the number, and it counts itself.
    let (mut next, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut next, &shows_sign()).await, counted(2));
    drop(next);
    tokio::time::sleep(Duration::from_secs(14)).await;
    let (mut next, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut next, &shows_sign()).await, counted(1));
    drop(window);
}

/// Not a test of its own: the test below runs it inside a session. It says that it shows the
/// sign, writes down the answer and stays, as a window would.
#[tokio::test]
#[ignore = "run inside a session by the test below"]
async fn says_that_it_shows_the_sign() {
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let home = std::path::Path::new(&home);
    let (mut pipe, _) = plain_connection(home).await;
    let reply = said(&mut pipe, &shows_sign()).await;
    std::fs::write(home.join("said.part"), reply.to_string()).unwrap();
    std::fs::rename(home.join("said.part"), home.join("said.txt")).unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
}

/// OQ-19: an agent cannot stand in for a sign that nobody sees.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_in_a_terminal_is_no_window() {
    let home = TestHome::new();
    let this = std::env::current_exe().unwrap();
    let inside = [
        "session",
        "start",
        "--",
        this.to_str().unwrap(),
        "says_that_it_shows_the_sign",
        "--exact",
        "--ignored",
    ];
    ok(&home, &inside);
    let file = home.path().join("said.txt");
    assert!(wait_until(Duration::from_secs(60), || file.exists()));
    let reply = std::fs::read_to_string(&file).unwrap();
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["code"], "refused_from_session", "{reply}");
    // It is still there, and a person's window is the only one.
    let (mut window, _) = plain_connection(home.path()).await;
    assert_eq!(said(&mut window, &shows_sign()).await, counted(1));
}
