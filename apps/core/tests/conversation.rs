//! A question between teammates, end to end on one machine (`conversation-1`; the local form of
//! T02, T04 and T09): Elif asks Deniz's agent, Deniz accepts, the agent open in Deniz's terminal
//! gets the question and its answer goes back (ADR-0013); what nobody accepted by hand waits as
//! a draft. Against the relay of `support/relay.rs`; without one the tests are skipped, and say
//! so.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::path::Path;
use std::time::Duration;

use screen::*;
use serde_json::Value;
use support::*;

/// Runs `weavr` with what its local service needs, in case this command starts the service.
fn with_service_env(home: &TestHome, claude: &Path, args: &[&str]) -> std::process::Output {
    home.command(args)
        .env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"))
        .env("WEAVR_PROVIDER_CLAUDE_CODE", claude)
        .env(
            "WEAVR_PROVIDER_OPENCODE",
            claude.with_file_name("opencode.exe"),
        )
        .env("FAKE_PROVIDER_VERSION", "1.4.3")
        .env("WEAVR_LINK_TICK_SECS", "1")
        .env("WEAVR_INPUT_UNSEEN_SECS", "4")
        .env("FAKE_PROVIDER_LOG", home.path().join("provider.log"))
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude"))
        .env("FAKE_PROVIDER_WEAVR", cli())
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
    setup_with(server, &["{claude}", "--resume", "conv-42"], &[])
}

/// Questions start by themselves in a separate run, and their answers wait as drafts.
fn setup_drafts(server: &str) -> Pair {
    let command = ["{claude}", "--resume", "conv-42"];
    setup_with(server, &command, &["--auto-accept"])
}

/// `{claude}`, `{agy}` and `{codex}` in `command` stand for the test agents.
fn setup_with(server: &str, command: &[&str], grant: &[&str]) -> Pair {
    let bin = tempfile::tempdir().unwrap();
    let agy = bin.path().join("agy.exe");
    std::fs::copy(fake_provider(), &agy).unwrap();
    let codex = bin.path().join("codex.exe");
    std::fs::copy(fake_provider(), &codex).unwrap();
    let opencode = bin.path().join("opencode.exe");
    std::fs::copy(fake_provider(), &opencode).unwrap();
    let claude = bin.path().join("claude.exe");
    std::fs::copy(fake_provider(), &claude).unwrap();
    let (deniz, elif) = (TestHome::new(), TestHome::new());
    login_with(&deniz, server, "deniz", &claude);
    login_with(&elif, server, "elif", &claude);
    ok(&deniz, &["team", "create", "Ödeme"]);
    let invite = json(&deniz, &["team", "invite", "@elif", "--json"]);
    ok(&elif, &["team", "join", invite["code"].as_str().unwrap()]);
    let known = |part: &&str| {
        part.replace("{claude}", &claude.display().to_string())
            .replace("{agy}", &agy.display().to_string())
            .replace("{codex}", &codex.display().to_string())
            .replace("{opencode}", &opencode.display().to_string())
    };
    let command: Vec<String> = command.iter().map(known).collect();
    let mut start = vec!["session", "start", "--name", "frontend", "--"];
    start.extend(command.iter().map(String::as_str));
    ok(&deniz, &start);
    let mut give = vec!["grant", "@elif", "frontend", "--ask", "--yes"];
    give.extend(grant);
    ok(&deniz, &give);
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

/// What the agent in `home`'s terminal was asked, from its own record.
fn agent_record(home: &TestHome) -> String {
    let list = |dir| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let folders = list(home.path().join("claude").join("projects"));
    let files = folders.flat_map(|folder| list(folder.path()));
    files
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .collect()
}

/// How often an agent was started beside the open one.
fn separate_runs(home: &TestHome) -> usize {
    let log = std::fs::read_to_string(home.path().join("provider.log")).unwrap_or_default();
    log.split('\u{1e}')
        .filter(|c| c.contains("-p\u{1f}") || c.starts_with("run\u{1f}"))
        .count()
}

/// Deniz's own view of the terminal the agent is open in.
fn open_view(home: &TestHome) -> weavr_session::PtyProcess {
    let attach = ["session", "attach", "frontend"];
    let view = run_in_terminal(home, home.path(), &attach, &[]);
    assert!(
        wait_until(Duration::from_secs(30), || view
            .screen_text()
            .contains("Try")),
        "{}",
        view.screen_text()
    );
    view
}

/// ADR-0013: an accepted question goes to the agent that is open in the terminal, not to a new
/// one, and its answer goes back without a second approval.
#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_question_is_answered_by_the_open_agent() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Giriş yanıtında\nhangi alan zorunlu?");
    // It waits in Deniz's inbox; nothing reached the agent yet (D-1).
    let item = wait_status(&p.deniz, &id, "delivered", true);
    assert_eq!(item["from"], "elif");
    assert_eq!(item["alias"], "frontend");
    wait_status(&p.elif, &id, "pending_approval", false);
    assert!(ok(&p.deniz, &["inbox"]).contains(&id));
    assert!(!agent_record(&p.deniz).contains(&id));

    ok(&p.deniz, &["inbox", "accept", &id]);
    let answered = wait_status(&p.elif, &id, "answered", false);
    assert_eq!(
        answered["answer"],
        "LIVE ANSWER: Giriş yanıtında\nhangi alan zorunlu?"
    );
    assert_eq!(answered["source"], "live_session");
    wait_status(&p.deniz, &id, "answered", true);
    let shown = ok(&p.deniz, &["inbox", "show", &id]);
    assert!(shown.contains("LIVE ANSWER"), "what left: {shown}");
    assert_eq!(separate_runs(&p.deniz), 0, "no other agent was started");
    let record = agent_record(&p.deniz);
    assert!(record.contains("Question from @elif"), "{record}");
}

/// Who asks Deniz's agent does not reach further with Deniz's rights: while it answers, the
/// session can ask nobody, here or in the team (`adapter-3` K-8).
#[tokio::test(flavor = "multi_thread")]
async fn a_session_answering_a_question_asks_nobody() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    for target in ["frontend", "@elif/ci"] {
        let id = ask(&p, &format!("[asks] {target}"));
        wait_status(&p.deniz, &id, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &id]);
        let answered = wait_status(&p.elif, &id, "answered", false);
        let answer = answered["answer"].as_str().unwrap();
        assert!(answer.contains("exit 3 "), "{target}: {answer}");
        assert!(answer.contains("answering a question"), "{answer}");
    }
    assert_eq!(separate_runs(&p.deniz), 0, "nothing was asked");
}

/// Nor does the separate run that drafts an answer, even one that hides what it is: the service
/// knows what it started itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_drafting_an_answer_asks_nobody() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_drafts(&server);
    for target in ["@elif/ci", "unmarked @elif/ci"] {
        let id = ask(&p, &format!("[asks] {target}"));
        let item = wait_status(&p.deniz, &id, "draft", true);
        let draft = item["draft"].as_str().unwrap_or_default();
        assert!(draft.contains("exit 3 "), "{target}: {item}");
        assert!(draft.contains("answering a question"), "{item}");
    }
}

/// Scripts and agents that read `--json` learn from the exit code, too, that no answer came.
#[tokio::test(flavor = "multi_thread")]
async fn a_declined_question_fails_with_json_as_without() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let asking = std::thread::scope(|s| {
        let asker = s.spawn(|| {
            let ask = [
                "ask",
                "@deniz/frontend",
                "Soru?",
                "--json",
                "--timeout",
                "60",
            ];
            weavr(&p.elif, &ask)
        });
        let mut id = String::new();
        assert!(wait_until(Duration::from_secs(20), || {
            let list = shown(&p.deniz, &["inbox", "--json"]);
            id = list[0]["request_id"].as_str().unwrap_or_default().into();
            !id.is_empty()
        }));
        ok(&p.deniz, &["inbox", "decline", &id]);
        asker.join().unwrap()
    });
    let said: Value = serde_json::from_slice(&asking.stdout).unwrap();
    assert_eq!(said["status"], "declined");
    assert_eq!(asking.status.code(), Some(3), "{}", text(&asking.stderr));
}

/// An agent whose turn is over takes a question while its shell still runs, and
/// teammates see it as idle, without the shell.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_with_a_shell_in_the_background_still_answers() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_with(&server, &["{claude}", "--with-shell"], &[]);
    let _view = open_view(&p.deniz);
    let idle = wait_until(Duration::from_secs(30), || {
        let shared = json(&p.elif, &["team", "sessions", "--json"]);
        assert!(!shared.to_string().contains("shell"), "{shared}");
        shared.as_array().is_some_and(|l| {
            l.iter()
                .any(|s| s["alias"] == "frontend" && s["state"] == "idle")
        })
    });
    assert!(idle, "{}", json(&p.elif, &["team", "sessions", "--json"]));
    let id = ask(&p, "Hangi alan zorunlu?");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", &id]);
    let answered = wait_status(&p.elif, &id, "answered", false);
    assert_eq!(answered["answer"], "LIVE ANSWER: Hangi alan zorunlu?");
    assert_eq!(answered["source"], "live_session");
}

/// A tool whose record Weavr does not find is read from its screen, and its owner reads that
/// before it is sent.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_is_read_from_the_screen_of_an_agent_without_a_record() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_with(&server, &["{agy}"], &[]);
    for question in ["Port kaç?", "Peki adres?"] {
        let id = ask(&p, question);
        wait_status(&p.deniz, &id, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &id]);
        let draft = wait_status(&p.deniz, &id, "draft", true);
        assert_eq!(draft["draft"], format!("LIVE ANSWER: {question}"));
        assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
        assert!(ok(&p.deniz, &["inbox", "show", &id]).contains("Check it before"));
        ok(&p.deniz, &["inbox", "release", &id, "--yes"]);
        wait_status(&p.elif, &id, "answered", false);
    }
}

/// L-2: nothing is mixed into what the owner is writing; the question waits its turn, and a
/// grant that ends meanwhile ends the question.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_waits_while_its_owner_is_typing() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let view = open_view(&p.deniz);
        view.write_input("yarım".as_bytes()).unwrap();
        assert!(wait_until(Duration::from_secs(10), || view
            .screen_text()
            .contains("yarım")));
        let id = ask(&p, "Hangi alan?");
        wait_status(&p.deniz, &id, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &id]);
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(inbox_item(&p.deniz, &id)["status"], "running");
        assert_eq!(agent_record(&p.deniz), "");
        assert!(view.screen_text().contains("yarım"), "left as it was");

        view.write_input(&[0x7f; 5]).unwrap();
        let answered = wait_status(&p.elif, &id, "answered", false);
        assert_eq!(answered["answer"], "LIVE ANSWER: Hangi alan?");

        view.write_input(b"x").unwrap();
        let second = ask(&p, "Bir daha?");
        wait_status(&p.deniz, &second, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &second]);
        ok(&p.deniz, &["revoke", "@elif", "frontend"]);
        wait_status(&p.elif, &second, "revoked", false);
        view.write_input(&[0x7f]).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        assert!(!agent_record(&p.deniz).contains(&second));
        view.write_input(b"\x02d").unwrap();
    });
    steps.await.unwrap();
}

/// Lets the question reach the agent, and waits until it says that it waits for `what`.
fn accept_and_wait_for(p: &Pair, id: &str, what: &str) {
    wait_status(&p.deniz, id, "delivered", true);
    ok(&p.deniz, &["inbox", "accept", id]);
    let mut item = Value::Null;
    let told = wait_until(Duration::from_secs(20), || {
        item = inbox_item(&p.deniz, id);
        item["waits_for"] == what
    });
    assert!(told, "wanted {what}, got {item}");
    assert_eq!(item["status"], "running");
}

/// `adapter-4` AC-1: Claude Code in a terminal that says little about itself, as when the
/// service was not started from Windows Terminal.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_code_with_plain_signs_answers_two_questions() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_with(&server, &["{claude}", "--with-shell", "--sign", ">"], &[]);
    let both = [ask(&p, "Merhaba?"), ask(&p, "Hangi port?")];
    for id in &both {
        wait_status(&p.deniz, id, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", id]);
    }
    for (id, question) in both.iter().zip(["Merhaba?", "Hangi port?"]) {
        let answered = wait_status(&p.elif, id, "answered", false);
        assert_eq!(answered["answer"], format!("LIVE ANSWER: {question}"));
    }
}

/// `adapter-4` AC-3: its owner learns what an accepted question waits for, and may answer it
/// before the agent has it.
#[tokio::test(flavor = "multi_thread")]
async fn its_owner_answers_a_question_that_waits_for_the_agent() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let view = open_view(&p.deniz);
        view.write_input("yarım".as_bytes()).unwrap();
        let id = ask(&p, "Hangi alan?");
        accept_and_wait_for(&p, &id, "typing");
        let card = ok(&p.deniz, &["inbox", "show", &id]);
        assert!(card.contains("text in your agent's input row"), "{card}");
        assert!(card.contains(&format!("release {id} --text")), "{card}");
        let list = ok(&p.deniz, &["inbox"]);
        assert!(list.contains("waits for your agent"), "{list}");

        let send = ["inbox", "release", &id, "--text", "expiresAt", "--yes"];
        ok(&p.deniz, &send);
        let answered = wait_status(&p.elif, &id, "answered", false);
        assert_eq!(answered["answer"], "expiresAt");
        assert_eq!(answered["source"], "owner");
        // Nor is it told as an answer of the agent.
        assert_eq!(inbox_item(&p.deniz, &id)["live"], false);
        view.write_input(&[0x7f; 5]).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        assert!(!agent_record(&p.deniz).contains(&id), "nor does it get it");

        // Once the agent has it, only its answer or the owner's no ends it; the next one waits.
        let slow = ask(&p, "[slow] Hangi port?");
        wait_status(&p.deniz, &slow, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &slow]);
        assert!(wait_until(Duration::from_secs(20), || {
            agent_record(&p.deniz).contains(&slow)
        }));
        let item = inbox_item(&p.deniz, &slow);
        assert!(item["waits_for"].is_null(), "{item}");
        let late = ["inbox", "release", &slow, "--text", "8080", "--yes"];
        assert_eq!(weavr(&p.deniz, &late).status.code(), Some(2));
        let next = ask(&p, "Peki adres?");
        accept_and_wait_for(&p, &next, "other_question");
        view.write_input(b"\x1b").unwrap();
        wait_status(&p.elif, &slow, "failed", false);
        let answered = wait_status(&p.elif, &next, "answered", false);
        assert_eq!(answered["answer"], "LIVE ANSWER: Peki adres?");
        view.write_input(b"\x02d").unwrap();
    });
    steps.await.unwrap();
}

/// `adapter-4` AC-4: a screen Weavr does not understand is no endless wait. The question goes
/// back to its owner; its asker keeps waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_goes_back_to_its_owner_when_the_input_row_is_not_seen() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_with(&server, &["{claude}", "--sign", "»"], &[]);
    let id = ask(&p, "Hangi alan?");
    accept_and_wait_for(&p, &id, "unseen");
    let item = wait_status(&p.deniz, &id, "delivered", true);
    assert_eq!(item["detail"], "input_unseen");
    assert_eq!(item["live"], false);
    assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
    assert_eq!(agent_record(&p.deniz), "", "nothing was typed");
    let card = ok(&p.deniz, &["inbox", "show", &id]);
    assert!(card.contains("input row was out of sight"), "{card}");
    // The agent can be let try again, and its owner can still answer.
    accept_and_wait_for(&p, &id, "unseen");
    let send = ["inbox", "release", &id, "--text", "expiresAt", "--yes"];
    ok(&p.deniz, &send);
    wait_status(&p.elif, &id, "answered", false);
}

/// `adapter-4` AC-5: the agent was closed before it got the question.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_goes_back_to_its_owner_when_the_agent_is_closed_first() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup_with(&server, &["cmd.exe", "/d", "/k", "{claude}"], &[]);
        let view = open_view(&p.deniz);
        view.write_input(b"/exit").unwrap();
        let id = ask(&p, "Hangi alan?");
        accept_and_wait_for(&p, &id, "typing");
        view.write_input(b"\r").unwrap();
        let item = wait_status(&p.deniz, &id, "delivered", true);
        assert_eq!(item["detail"], "no_agent");
        assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
        view.write_input(b"\x02d").unwrap();
    });
    steps.await.unwrap();
}

/// L-5: an answer its owner stopped is not sent, not even in part.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_its_owner_stops_is_not_sent() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let view = open_view(&p.deniz);
        let id = ask(&p, "[slow] Hangi alan?");
        wait_status(&p.deniz, &id, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &id]);
        assert!(wait_until(Duration::from_secs(20), || agent_record(
            &p.deniz
        )
        .contains(&id)));
        view.write_input(b"\x1b").unwrap();
        let told = wait_status(&p.elif, &id, "failed", false);
        assert!(told["answer"].is_null());
        assert_eq!(inbox_item(&p.deniz, &id)["detail"], "interrupted");
        view.write_input(b"\x02d").unwrap();
    });
    steps.await.unwrap();
}

/// L-4: with no agent in the terminal none is started; the question keeps waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_for_a_terminal_whose_agent_was_closed_keeps_waiting() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_with(
        &server,
        &["cmd.exe", "/d", "/k", "{claude}", "--fake-exit"],
        &[],
    );
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    let agents = || ok(&p.deniz, &["agents", "--json"]);
    std::fs::write(p.deniz.path().join("exit"), "").unwrap();
    assert!(
        wait_until(Duration::from_secs(20), || !agents().contains("claude")),
        "{}",
        agents()
    );
    let out = weavr(&p.deniz, &["inbox", "accept", &id]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("No agent is open"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(inbox_item(&p.deniz, &id)["status"], "delivered");
    assert_eq!(separate_runs(&p.deniz), 0);
}

/// An agent Weavr cannot have answer yet is no dead end, accepted by itself or not: the
/// question waits, and its owner writes the answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_no_agent_can_answer_is_answered_by_its_owner() {
    let Some(server) = test_relay().await else {
        return;
    };
    answered_by_its_owner(&setup_with(&server, &["{codex}"], &["--auto-accept"]));
}

/// The same when the agent answers questions, but not in the version installed here.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_to_a_version_that_was_not_tried_waits_for_its_owner() {
    let Some(server) = test_relay().await else {
        return;
    };
    answered_by_its_owner(&setup_with(&server, &["{opencode}"], &["--auto-accept"]));
}

/// The tool cannot answer at all, for example because its account is at its limit: the question
/// goes back to its owner with the reason, and the asker keeps waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_tool_failed_on_waits_for_its_owner() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_drafts(&server);
    let id = ask(&p, "[broken] Hangi alan?");
    let tried = || separate_runs(&p.deniz) == 1;
    assert!(wait_until(Duration::from_secs(20), tried));
    let item = wait_status(&p.deniz, &id, "delivered", true);
    let why = item["detail"].as_str().unwrap();
    assert!(why.contains("Key limit exceeded"), "{why}");
    assert!(!why.contains("example.com"), "{why}");
    assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
    let card = ok(&p.deniz, &["inbox", "show", &id]);
    assert!(card.contains("Key limit exceeded"), "{card}");
    assert!(card.contains(&format!("release {id} --text")), "{card}");

    // It is not tried again by itself, and the next question is not held up by it.
    let next = ask(&p, "Hangi port?");
    wait_status(&p.deniz, &next, "draft", true);
    assert_eq!(separate_runs(&p.deniz), 2);
    let send = ["inbox", "release", &id, "--text", "expiresAt", "--yes"];
    ok(&p.deniz, &send);
    let answered = wait_status(&p.elif, &id, "answered", false);
    assert_eq!(answered["answer"], "expiresAt");
    assert_eq!(answered["source"], "owner");
}

fn answered_by_its_owner(p: &Pair) {
    let id = ask(p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    let out = weavr(&p.deniz, &["inbox", "accept", &id]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("Write the answer yourself"));
    assert_eq!(inbox_item(&p.deniz, &id)["status"], "delivered");
    let send = ["inbox", "release", &id, "--text", "expiresAt", "--yes"];
    ok(&p.deniz, &send);
    let answered = wait_status(&p.elif, &id, "answered", false);
    assert_eq!(answered["answer"], "expiresAt");
    assert_eq!(answered["source"], "owner");
    assert_eq!(separate_runs(&p.deniz), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_nobody_accepted_by_hand_is_drafted_released_and_answered() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_drafts(&server);
    let id = ask(&p, "Giriş yanıtında hangi alan zorunlu?");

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
    let p = setup_drafts(&server);
    let id = ask(&p, "Hangi alan?");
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

/// Nobody has to press accept to learn that they no longer may.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_ends_with_the_grant_it_came_by() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup(&server);
    let id = ask(&p, "Hangi alan?");
    wait_status(&p.deniz, &id, "delivered", true);
    ok(&p.deniz, &["revoke", "@elif", "frontend"]);
    let item = inbox_item(&p.deniz, &id);
    assert_eq!(item["status"], "revoked", "at once: {item}");
    assert_eq!(item["detail"], "grant_gone");
    wait_status(&p.elif, &id, "revoked", false);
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
    let exe = cli();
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
            .contains("LIVE ANSWER: MCP sorusu")
    );
    let _ = child.kill();
    let _ = child.wait();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_cannot_steer_the_askers_terminal() {
    let Some(server) = test_relay().await else {
        return;
    };
    let p = setup_drafts(&server);
    let id = ask(&p, "Hangi alan?");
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
    let p = setup_drafts(&server);
    let id = ask(&p, "Hangi alan? [slow]");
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
        until("│frontend", true);
        let id = ask(&p, "[stages] Form hazır mı?");
        until("Question from @elif", true);
        until("Form hazır mı?", true);
        // What is typed goes to the session; the card stays as it is.
        view.write_input(b"y\r").unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(inbox_item(&p.deniz, &id)["status"], "delivered");
        click_text(&view, "[Yes]");
        until("Your agent is answering @elif", true);
        until("Question from @elif", false);
        // The card gave the terminal back; the window follows the agent for whoever opens it.
        view.write_input(b"\x02q").unwrap();
        for stage in ["reading files", "writing the answer"] {
            until(&format!("Your agent is {stage}"), true);
        }
        assert_eq!(sent(&p.elif, &id)["status"], "pending_approval");
        assert!(sent(&p.elif, &id).get("stage").is_none(), "C-7");
        let answered = wait_status(&p.elif, &id, "answered", false);
        let answer = answered["answer"].as_str().unwrap();
        assert_eq!(answer, "LIVE ANSWER: [stages] Form hazır mı?");
        std::thread::sleep(Duration::from_millis(700));
        until("This answer was sent:", true);
        view.write_input(b"\x1b").unwrap();
        until("This answer was sent:", false);

        click_text(&view, "│frontend");
        until("frontend ●", true);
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
        until("@elif will be able to", true);
        until("see that frontend exists", true);
        click_text(&view, "[Share]");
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

/// Whoever asks does it on the screen too, and hears there that the answer came.
#[tokio::test(flavor = "multi_thread")]
async fn a_teammate_is_asked_from_the_screen_and_the_answer_is_read_there() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let credential = p.elif.path().join("credential.test").display().to_string();
        let view = run_in_terminal(
            &p.elif,
            p.elif.path(),
            &["workspace", "open", &p.elif.path().display().to_string()],
            &[("WEAVR_CREDENTIAL_FILE", &credential)],
        );
        let until = |what: &str| {
            let there = || view.screen_text().contains(what);
            let there = wait_until(Duration::from_secs(40), there);
            assert!(there, "{what:?} is not in:\n{}", view.screen_text());
        };
        until("@deniz/front");
        click_text(&view, "@deniz/front");
        until("Ask @deniz/frontend");
        view.write_input("Hangi alan zorunlu?\r".as_bytes())
            .unwrap();
        until("You will be told");
        until("? @deniz/front");

        let mut id = String::new();
        let arrived = wait_until(Duration::from_secs(30), || {
            let inbox = json(&p.deniz, &["inbox", "--json"]);
            id = inbox[0]["request_id"].as_str().unwrap_or_default().into();
            !id.is_empty()
        });
        assert!(arrived, "nothing in the owner's inbox");
        ok(&p.deniz, &["inbox", "accept", &id]);
        until("@deniz/frontend answered");
        assert!(!view.screen_text().contains("You will be told"));
        std::thread::sleep(Duration::from_millis(700));
        click_text(&view, "@deniz/frontend answered");
        until("LIVE ANSWER: Hangi alan zorunlu?");
        until("Copy the answer");
        click_text(&view, "My questions");
        until("answered · Hangi alan zorunlu?");
        view.write_input(b"\x1b").unwrap();
        view.write_input(b"\x02d").unwrap();

        let list = ok(&p.elif, &["conversation", "list"]);
        assert!(list.contains(&id) && list.contains("answered"), "{list}");
        let list = json(&p.elif, &["conversation", "list", "--json"]);
        assert_eq!(list[0]["request_id"], id.as_str());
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

/// Two terminals of one shared workspace, an agent open in both: each question reaches the one
/// it names, and a teammate can tell them apart.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_reaches_the_named_one_of_two_agents_in_a_shared_workspace() {
    let Some(server) = test_relay().await else {
        return;
    };
    tokio::task::spawn_blocking(move || {
        let p = setup(&server);
        let folder = p.deniz.path().join("proje");
        std::fs::create_dir(&folder).unwrap();
        let cwd = folder.display().to_string();
        let agent = p._bin.path().join("claude.exe").display().to_string();
        let start = || {
            json(
                &p.deniz,
                &["session", "start", "--cwd", &cwd, "--json", "--", &agent],
            )
        };
        let (first, second) = (start(), start());
        assert_eq!(
            (&first["alias"], &second["alias"]),
            (&"claude".into(), &"claude-2".into())
        );
        ok(
            &p.deniz,
            &["grant", "@elif", "--workspace", &cwd, "--ask", "--yes"],
        );
        let state = |alias: &str| {
            let list = json(&p.elif, &["team", "sessions", "--json"]);
            let list = list.as_array().cloned().unwrap_or_default();
            list.into_iter()
                .find(|s| s["alias"] == alias)
                .unwrap_or_default()
        };
        let ready = || {
            ["claude", "claude-2"]
                .iter()
                .all(|a| state(a)["state"] == "idle")
        };
        assert!(
            wait_until(Duration::from_secs(30), ready),
            "{}",
            state("claude")
        );
        assert_eq!(state("claude-2")["provider"], "claude-code");

        let id = second["id"].as_str().unwrap();
        ok(&p.deniz, &["session", "rename", id, "arka"]);
        assert!(wait_until(
            Duration::from_secs(15),
            || state("arka")["state"] == "idle"
        ));
        // So does what Deniz says it is for (`session-5` K-6).
        assert!(state("arka")["description"].is_null());
        ok(
            &p.deniz,
            &["session", "describe", id, "Ödeme servisine bakar"],
        );
        assert!(wait_until(Duration::from_secs(5), || {
            state("arka")["description"] == "Ödeme servisine bakar"
        }));
        assert!(state("claude")["description"].is_null());
        assert!(ok(&p.elif, &["team", "sessions"]).contains("Ödeme servisine bakar"));
        let out = weavr(
            &p.elif,
            &["ask", "@deniz/arka", "Port kaç?", "--timeout", "1"],
        );
        let err = text(&out.stderr);
        let at = err.find("req_").unwrap_or_else(|| panic!("{err}"));
        let asked: String = err[at..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        wait_status(&p.deniz, &asked, "delivered", true);
        ok(&p.deniz, &["inbox", "accept", &asked]);
        wait_status(&p.elif, &asked, "answered", false);
        assert_eq!(separate_runs(&p.deniz), 0);
        let screen = |s: &Value| {
            let id = s["id"].as_str().unwrap().to_owned();
            let view = run_in_terminal(&p.deniz, p.deniz.path(), &["session", "attach", &id], &[]);
            wait_until(Duration::from_secs(20), || {
                view.screen_text().contains("Try")
            });
            view.screen_text()
        };
        assert!(screen(&second).contains(&asked), "{}", screen(&second));
        assert!(
            !screen(&first).contains(&asked),
            "the other terminal was left alone"
        );
    })
    .await
    .unwrap();
}
