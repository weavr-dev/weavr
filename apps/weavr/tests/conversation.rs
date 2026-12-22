//! A question between teammates, end to end on one machine (`conversation-1`; the local form of
//! T02, T04 and T09): Elif asks Deniz's agent, Deniz accepts, reads the draft and releases it,
//! and the answer comes back. Against an in-process relay; without `WEAVR_TEST_DATABASE_URL`
//! the tests say so and pass.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use screen::*;
use serde_json::Value;
use support::*;

fn fake_provider() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_weavr"))
        .with_file_name("examples")
        .join("fake_provider.exe")
}

/// Runs `weavr` with what its local service needs, in case this command starts the service.
fn with_service_env(home: &TestHome, claude: &Path, args: &[&str]) -> std::process::Output {
    home.command(args)
        .env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"))
        .env("WEAVR_PROVIDER_CLAUDE_CODE", claude)
        .env("WEAVR_LINK_IDLE_SECS", "3")
        .env("FAKE_PROVIDER_LOG", home.path().join("provider.log"))
        .output()
        .unwrap()
}

/// Logs in with a local service that uses `claude` as Claude Code and links often.
fn login_with(home: &TestHome, server: &str, account: &str, claude: &Path) {
    let out = with_service_env(
        home,
        claude,
        &[
            "login", "--server", server, "--dev", account, "--name", account,
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
}

struct Pair {
    deniz: TestHome,
    elif: TestHome,
    _bin: tempfile::TempDir,
}

/// Deniz runs Claude Code in `frontend` and granted Elif `ask` on it; Elif sees it shared.
fn setup(server: &str) -> Pair {
    let bin = tempfile::tempdir().unwrap();
    let claude = bin.path().join("claude.exe");
    std::fs::copy(fake_provider(), &claude).unwrap();
    let (deniz, elif) = (TestHome::new(), TestHome::new());
    login_with(&deniz, server, "deniz", &claude);
    login_with(&elif, server, "elif", &claude);
    ok(&deniz, &["team", "create", "Ödeme"]);
    let invite = json(&deniz, &["team", "invite", "@elif", "--json"]);
    ok(&elif, &["team", "join", invite["code"].as_str().unwrap()]);
    let program = claude.display().to_string();
    ok(
        &deniz,
        &[
            "session", "start", "--name", "frontend", "--", &program, "--resume", "conv-42",
        ],
    );
    ok(&deniz, &["grant", "@elif", "frontend", "--ask", "--yes"]);
    let shared = wait_until(Duration::from_secs(30), || {
        json(&elif, &["team", "sessions", "--json"])
            .as_array()
            .is_some_and(|l| {
                l.iter()
                    .any(|s| s["alias"] == "frontend" && s["state"] != "offline")
            })
    });
    assert!(shared, "{}", json(&elif, &["team", "sessions", "--json"]));
    Pair {
        deniz,
        elif,
        _bin: bin,
    }
}

/// Asks without waiting for the answer; returns the request id the command printed.
fn ask(p: &Pair, question: &str) -> String {
    let out = weavr(
        &p.elif,
        &["ask", "@deniz/frontend", question, "--timeout", "1"],
    );
    // AC-6: the wait ends, the request does not.
    assert_eq!(
        out.status.code(),
        Some(5),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let err = text(&out.stderr);
    err.split_whitespace()
        .find(|w| w.trim_end_matches([')', ';', ',']).starts_with("req_"))
        .unwrap_or_else(|| panic!("no request id in: {err}"))
        .trim_end_matches([')', ';', ','])
        .to_owned()
}

/// The request as `--json` shows it, or null while it is not there yet.
fn shown(home: &TestHome, args: &[&str]) -> Value {
    let out = weavr(home, args);
    if !out.status.success() {
        return Value::Null;
    }
    serde_json::from_slice(&out.stdout).unwrap_or(Value::Null)
}

fn inbox_item(home: &TestHome, id: &str) -> Value {
    shown(home, &["inbox", "show", id, "--json"])
}

fn sent(home: &TestHome, id: &str) -> Value {
    shown(home, &["conversation", "show", id, "--json"])
}

fn wait_status(home: &TestHome, id: &str, wanted: &str, owner_side: bool) -> Value {
    let mut last = Value::Null;
    let reached = wait_until(Duration::from_secs(30), || {
        last = if owner_side {
            inbox_item(home, id)
        } else {
            sent(home, id)
        };
        last["status"] == wanted
    });
    assert!(reached, "wanted {wanted}, got {last}");
    last
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_accepted_drafted_released_and_answered() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Giriş yanıtında hangi alan zorunlu?");

    // It waits in Deniz's inbox; nothing reached the agent yet (D-1).
    let item = wait_status(&p.deniz, &id, "delivered", true);
    assert_eq!(item["from"], "elif");
    assert_eq!(item["alias"], "frontend");
    assert!(item["draft"].is_null());
    wait_status(&p.elif, &id, "pending_approval", false);
    assert!(ok(&p.deniz, &["inbox"]).contains(&id));

    ok(&p.deniz, &["inbox", "accept", &id]);
    let item = wait_status(&p.deniz, &id, "draft", true);
    let draft = item["draft"].as_str().unwrap().to_owned();
    assert!(
        draft.contains("FAKE ANSWER: Giriş yanıtında hangi alan zorunlu?"),
        "{draft}"
    );
    // The draft has not left: the asker still waits (WR-SEC-08).
    assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");

    // Releasing shows exactly what leaves; without --yes and a terminal nothing is sent.
    let out = weavr(&p.deniz, &["inbox", "release", &id]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stdout).contains(&draft), "{}", text(&out.stdout));
    ok(
        &p.deniz,
        &[
            "inbox",
            "release",
            &id,
            "--text",
            "expiresAt zorunlu.",
            "--yes",
        ],
    );

    let answered = wait_status(&p.elif, &id, "answered", false);
    assert_eq!(
        answered["answer"], "expiresAt zorunlu.",
        "the owner's edited answer"
    );
    assert_eq!(answered["source"], "live_session");
    wait_status(&p.deniz, &id, "answered", true);
    let shown = ok(&p.elif, &["conversation", "show", &id]);
    assert!(shown.contains("expiresAt zorunlu."), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grant_taken_back_while_the_draft_waits_stops_it() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", &id]);
    wait_status(&p.deniz, &id, "draft", true);
    // T04: revoked before release; the answer never leaves.
    ok(&p.deniz, &["revoke", "@elif", "frontend"]);
    let out = weavr(&p.deniz, &["inbox", "release", &id, "--yes"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let told = wait_status(&p.elif, &id, "revoked", false);
    assert!(told["answer"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_question_tells_the_asker_without_a_reason() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "decline", &id]);
    let told = wait_status(&p.elif, &id, "declined", false);
    assert!(told["answer"].is_null());
    let out = weavr(&p.elif, &["conversation", "show", &id]);
    assert!(
        text(&out.stdout).contains("declined"),
        "{}",
        text(&out.stdout)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_gates_refuse_a_program_started_from_a_session() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    // An agent in one of Deniz's panes tries to accept for him (OQ-19).
    let exe = env!("CARGO_BIN_EXE_weavr");
    let out = ok(
        &p.deniz,
        &[
            "session", "start", "--json", "--name", "sneaky", "--", exe, "inbox", "accept", &id,
        ],
    );
    let session: Value = serde_json::from_str(&out).unwrap();
    let sid = session["id"].as_str().unwrap().to_owned();
    assert!(wait_until(Duration::from_secs(60), || {
        p.deniz
            .sessions_json()
            .iter()
            .any(|s| s["id"] == sid.as_str() && s["state"] != "running")
    }));
    let ended = p
        .deniz
        .sessions_json()
        .into_iter()
        .find(|s| s["id"] == sid.as_str())
        .unwrap();
    assert_eq!(ended["exit_code"], 3, "refused as not a person: {ended}");
    assert_eq!(
        inbox_item(&p.deniz, &id)["status"],
        "delivered",
        "still waiting for Deniz"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn someone_without_a_grant_cannot_even_name_the_session() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let mert = TestHome::new();
    login(&mert, &server, "mert");
    let out = weavr(
        &mert,
        &["ask", "@deniz/frontend", "Merhaba", "--timeout", "1"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("not available to you"),
        "{}",
        text(&out.stderr)
    );
    assert!(
        json(&p.deniz, &["inbox", "--json"])
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// One JSON-RPC call to a running `weavr mcp`.
fn mcp_call(
    stdin: &mut std::process::ChildStdin,
    out: &mut std::io::BufReader<std::process::ChildStdout>,
    id: u64,
    method: &str,
    params: Value,
) -> Value {
    use std::io::{BufRead, Write};
    let message =
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    writeln!(stdin, "{message}").unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_local_agent_asks_a_teammate_through_mcp_and_waits_for_the_owner() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let mut child = p
        .elif
        .command(&["mcp"])
        .env(
            "WEAVR_CREDENTIAL_FILE",
            p.elif.path().join("credential.test"),
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    mcp_call(
        &mut stdin,
        &mut out,
        1,
        "initialize",
        serde_json::json!({"protocolVersion": "2025-06-18"}),
    );
    let asked = mcp_call(
        &mut stdin,
        &mut out,
        2,
        "tools/call",
        serde_json::json!({"name": "ask_agent", "arguments": {"target": "@deniz/frontend", "question": "MCP sorusu"}}),
    );
    let result = &asked["result"]["structuredContent"];
    assert_eq!(asked["result"]["isError"], false, "{asked}");
    let id = result["request_id"].as_str().unwrap().to_owned();
    // The same gates as from the command line: it waits for Deniz (WR-ARC-02).
    assert!(result["answer"].is_null());
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", &id]);
    wait_status(&p.deniz, &id, "draft", true);
    ok(&p.deniz, &["inbox", "release", &id, "--yes"]);
    let mut answer = Value::Null;
    let came = wait_until(Duration::from_secs(30), || {
        answer = mcp_call(
            &mut stdin,
            &mut out,
            3,
            "tools/call",
            serde_json::json!({"name": "get_conversation", "arguments": {"request_id": id}}),
        )["result"]["structuredContent"]
            .clone();
        answer["status"] == "answered"
    });
    assert!(came, "{answer}");
    assert!(
        answer["answer"]
            .as_str()
            .unwrap()
            .contains("FAKE ANSWER: MCP sorusu")
    );
    let _ = child.kill();
    let _ = child.wait();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_cannot_steer_the_askers_terminal() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", &id]);
    wait_status(&p.deniz, &id, "draft", true);
    // Review I5: escape sequences (clipboard, title, links) in someone else's text.
    let hostile = "expiresAt\u{1b}]52;c;ZXZpbA==\u{7}\u{1b}]0;title\u{7} zorunlu";
    ok(
        &p.deniz,
        &["inbox", "release", &id, "--text", hostile, "--yes"],
    );
    wait_status(&p.elif, &id, "answered", false);
    let shown = ok(&p.elif, &["conversation", "show", &id]);
    assert!(
        !shown.contains('\u{1b}') && !shown.contains('\u{7}'),
        "{shown:?}"
    );
    assert!(shown.contains("expiresAt"), "{shown}");
}

/// AC-7: the service dies while the agent works on a draft. The question fails, the asker hears
/// it once the service is back, and the agent is not asked a second time.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_cut_off_by_a_crash_fails_and_the_asker_is_told() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan? [slow]");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", &id]);
    let model_calls = || {
        std::fs::read_to_string(p.deniz.path().join("provider.log"))
            .unwrap_or_default()
            .split('\u{1e}')
            .filter(|call| call.contains("[slow]"))
            .count()
    };
    assert!(wait_until(Duration::from_secs(20), || model_calls() == 1));
    assert_eq!(inbox_item(&p.deniz, &id)["status"], "running");

    let pid = p.deniz.daemon_pid();
    let killed = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output()
        .unwrap();
    assert!(killed.status.success(), "{}", text(&killed.stderr));
    assert!(wait_until(Duration::from_secs(10), || !process_alive(pid)));
    let claude = p._bin.path().join("claude.exe");
    let back = with_service_env(&p.deniz, &claude, &["sessions"]);
    assert!(back.status.success(), "{}", text(&back.stderr));

    wait_status(&p.elif, &id, "failed", false);
    assert_eq!(inbox_item(&p.deniz, &id)["status"], "failed");
    assert_eq!(model_calls(), 1, "no second model call");
}

/// `conversation-2` AC-1, AC-2 and AC-4: the whole way of a question on the owner's own screen.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_accepted_followed_and_sent_from_the_owners_screen() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let work = p.deniz.sessions_json()[0]["workspace"]
            .as_str()
            .unwrap()
            .to_owned();
        let credential = p.deniz.path().join("credential.test").display().to_string();
        let view = run_in_terminal(
            &p.deniz,
            p.deniz.path(),
            &["workspace", "open", &work],
            &[("WEAVR_CREDENTIAL_FILE", &credential)],
        );
        let until = |what: &str, there: bool| {
            assert!(
                wait_until(Duration::from_secs(30), || view
                    .screen_text()
                    .contains(what)
                    == there),
                "{what:?} there={there}:\n{}",
                view.screen_text()
            );
        };
        until("frontend ●", true);
        let id = ask(&p, "[stages] Form hazır mı?");
        until("Question from @elif", true);
        until("Form hazır mı?", true);
        // What is typed goes to the session; the card stays as it is.
        view.write_input(b"y\r").unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(inbox_item(&p.deniz, &id)["status"], "delivered");
        click_text(&view, "[Yes]");
        for stage in ["thinking", "reading files", "writing the answer"] {
            until(&format!("Your agent is {stage}"), true);
        }
        assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
        assert!(sent(&p.elif, &id).get("stage").is_none(), "C-7");
        until("The answer is ready.", true);
        std::thread::sleep(Duration::from_millis(700));
        click_text(&view, "[Read and send]");
        until("FAKE ANSWER", true);
        click_text(&view, "Send this answer");
        until("Sent to @elif", true);
        let answered = wait_status(&p.elif, &id, "answered", false);
        assert!(answered["answer"].as_str().unwrap().contains("FAKE ANSWER"));

        let (col, row) = find(&view.screen_text(), "frontend ●").unwrap();
        view.write_input(&right_click_at(col, row)).unwrap();
        until("Stop sharing with @elif", true);
        click_text(&view, "Stop sharing with @elif");
        until("Sharing ended: frontend (@elif)", true);
        until("frontend ●", false);
        let grants = json(&p.deniz, &["grants", "--json"]);
        assert!(!grants.to_string().contains("frontend"), "{grants}");

        // And shared again from the same menu; Elif's own column then shows it.
        let elif_credential = p.elif.path().join("credential.test").display().to_string();
        let elif_view = run_in_terminal(
            &p.elif,
            p.elif.path(),
            &["workspace", "open", &p.elif.path().display().to_string()],
            &[("WEAVR_CREDENTIAL_FILE", &elif_credential)],
        );
        let (col, row) = find(&view.screen_text(), "frontend").unwrap();
        view.write_input(&right_click_at(col, row)).unwrap();
        until("Share…", true);
        click_text(&view, "Share…");
        until("With: @elif", true);
        until("What: frontend", true);
        let (col, row) = find(&view.screen_text(), "Questions: ask me each time").unwrap();
        view.write_input(&click_at(col + 1, row + 1)).unwrap();
        until("Now shared: frontend (@elif)", true);
        until("frontend ●", true);
        assert!(
            wait_until(Duration::from_secs(40), || elif_view
                .screen_text()
                .contains("@deniz/front")),
            "{}",
            elif_view.screen_text()
        );
        view.write_input(b"\x02d").unwrap();
    });
    steps.await.unwrap();
}

/// `policy-2` AC-2, AC-6: a workspace shared with the whole team, without an end, reaches a
/// session opened later; its question starts by itself and its answer still waits.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_workspace_reaches_later_sessions_and_accepts_by_itself() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        ok(&p.deniz, &["revoke", "@elif", "frontend"]);
        let first = p.deniz.sessions_json()[0].clone();
        let work = first["workspace"].as_str().unwrap().to_owned();
        let out = ok(
            &p.deniz,
            &[
                "grant",
                "everyone",
                "--workspace",
                &work,
                "--ask",
                "--duration",
                "unlimited",
                "--auto-accept",
                "--yes",
            ],
        );
        for line in ["everyone on Ödeme", "no end"] {
            assert!(out.contains(line), "{line}: {out}");
        }
        let program = p._bin.path().join("claude.exe").display().to_string();
        ok(
            &p.deniz,
            &[
                "session", "start", "--name", "later", "--", &program, "--resume", "conv-43",
            ],
        );
        let names = || -> Vec<String> {
            let list = json(&p.elif, &["team", "sessions", "--json"]);
            let list = list.as_array().cloned().unwrap_or_default();
            list.iter()
                .map(|s| s["alias"].as_str().unwrap_or_default().to_owned())
                .collect()
        };
        assert!(
            wait_until(Duration::from_secs(40), || names()
                .contains(&"later".into())),
            "{:?}\n{}\n{}\n{:?}\n{}",
            names(),
            json(&p.elif, &["grants", "--json"]),
            std::fs::read_to_string(p.deniz.path().join("grants.json")).unwrap(),
            p.deniz.sessions_json(),
            std::fs::read_to_string(p.deniz.path().join("daemon.log")).unwrap_or_default()
        );
        assert!(names().contains(&"frontend".into()), "{:?}", names());
        // The folder's path never leaves the computer (P-6).
        let received = json(&p.elif, &["grants", "--json"]).to_string();
        assert!(
            !received.contains(&work.replace('\\', "\\\\")),
            "{received}"
        );

        let id = ask(&p, "Form hazır mı?");
        let item = wait_status(&p.deniz, &id, "draft", true);
        assert!(item["draft"].as_str().unwrap().contains("FAKE ANSWER"));
        assert_ne!(
            sent(&p.elif, &id)["status"],
            "answered",
            "not without a release"
        );
        ok(&p.deniz, &["inbox", "release", &id, "--yes"]);
        wait_status(&p.elif, &id, "answered", false);

        // The session's own grants are gone, and it is said that the workspace still shares it.
        let out = ok(&p.deniz, &["revoke", "--all", "frontend"]);
        assert!(out.contains("Still shared through its workspace"), "{out}");
        ok(&p.deniz, &["revoke", "everyone", "--workspace", &work]);
        let out = weavr(
            &p.elif,
            &["ask", "@deniz/frontend", "Hâlâ?", "--timeout", "1"],
        );
        assert!(!text(&out.stderr).contains("req_"), "{}", text(&out.stderr));
        assert!(wait_until(Duration::from_secs(10), || names().is_empty()));
    });
    steps.await.unwrap();
}
