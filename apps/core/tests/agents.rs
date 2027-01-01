//! `weavr agents` and `weavr ask` with a fake provider program (adapter-1). No model runs:
//! the real providers are tested on request in weavr-adapter's `real_providers` tests.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use support::*;
use weavr_client::{Request, Response};
use weavr_types::Stage;

/// A copy of the fake provider under a provider's program name.
fn provider_named(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fake_provider(), &path).unwrap();
    path
}

/// A home whose local service, which asks the providers, was started with `envs`.
fn home_with(envs: &[(&str, &Path)]) -> TestHome {
    let home = TestHome::new();
    let mut command = home.command(&["sessions"]);
    command.envs(envs.iter().copied());
    assert!(command.output().unwrap().status.success());
    home
}

fn agents_json(home: &TestHome) -> Vec<serde_json::Value> {
    let out = home.weavr(&["agents", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn start_agent(home: &TestHome, alias: &str, program: &Path, args: &[&str]) {
    let program = program.display().to_string();
    let mut command = vec!["session", "start", "--name", alias, "--", program.as_str()];
    command.extend_from_slice(args);
    let out = home.weavr(&command);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        wait_until(Duration::from_secs(15), || agents_json(home)
            .iter()
            .any(|a| a["alias"] == alias)),
        "agent {alias} never showed up: {:?}",
        agents_json(home)
    );
}

#[test]
fn agents_lists_the_provider_running_in_a_session() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    start_agent(
        &home,
        "ajan",
        &provider_named(bin.path(), "claude.exe"),
        &["--resume", "conv-42"],
    );
    let agents = agents_json(&home);
    let agent = agents.iter().find(|a| a["alias"] == "ajan").unwrap();
    assert_eq!(agent["provider"], "claude-code");
    assert_eq!(agent["conversation"], "conv-42");
    let human = home.weavr(&["agents"]);
    assert!(
        text(&human.stdout).contains("ajan"),
        "{}",
        text(&human.stdout)
    );
}

#[test]
fn an_agent_asking_its_owner_shows_as_waiting() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    start_agent(
        &home,
        "soran",
        &claude,
        &[
            "--resume",
            "conv-7",
            "--fake-screen",
            "Bash command|  cargo test|Do you want to proceed?|> 1. Yes|  2. No",
        ],
    );
    start_agent(
        &home,
        "calisan",
        &claude,
        &[
            "--resume",
            "conv-8",
            "--fake-screen",
            "* Pondering... (12s - esc to interrupt)",
        ],
    );
    // Until the screen is drawn the file-time guess answers; then the screen does.
    let reaches = |alias: &str, wanted: &str| {
        let mut found = String::new();
        let ok = wait_until(Duration::from_secs(15), || {
            found = agents_json(&home)
                .iter()
                .find(|a| a["alias"] == alias)
                .map(|a| a["state"].as_str().unwrap().to_owned())
                .unwrap_or_default();
            found == wanted
        });
        assert!(ok, "{alias}: {found}, wanted {wanted}");
    };
    reaches("soran", "blocked");
    reaches("calisan", "busy");
    assert!(text(&home.weavr(&["agents"]).stdout).contains("waiting for you"));
}

#[test]
fn ask_answers_through_the_provider_read_only() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CLAUDE_CODE", &claude),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    start_agent(&home, "ajan", &claude, &["--resume", "conv-42"]);
    let out = home.weavr(&["ask", "ajan", "Hangi alanlar zorunlu?"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("FAKE ANSWER: Hangi alanlar zorunlu?"),
        "{}",
        text(&out.stdout)
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let asked = calls.split('\u{1e}').find(|l| l.starts_with("-p")).unwrap();
    for expected in [
        "--resume\u{1f}conv-42\u{1f}--fork-session",
        "--permission-mode\u{1f}plan",
        "--tools\u{1f}Read,Grep,Glob",
    ] {
        assert!(
            asked.contains(expected),
            "missing {expected:?} in {asked:?}"
        );
    }
    let json = home.weavr(&["ask", "ajan", "Ikinci soru", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json["source"], "live_session");
    assert_eq!(json["provider"], "claude-code");
    assert_eq!(json["answer"], "FAKE ANSWER: Ikinci soru");
}

#[test]
fn an_unverified_provider_is_refused_with_its_reason() {
    let bin = tempfile::tempdir().unwrap();
    let codex = provider_named(bin.path(), "codex.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CODEX", &codex),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    start_agent(&home, "cx", &codex, &[]);
    let out = home.weavr(&["ask", "cx", "Soru?"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("not been verified"),
        "{}",
        text(&out.stderr)
    );
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !asked.split('\u{1e}').any(|l| l.starts_with("exec")),
        "nothing was sent to the provider"
    );
    let features = home.weavr(&["agents", "features", "cx", "--json"]);
    let features: serde_json::Value = serde_json::from_slice(&features.stdout).unwrap();
    assert_eq!(features["read_only"], "no");
    assert_eq!(features["provider"], "codex");
    let agents = home.weavr(&["agents", "--json"]);
    let agents: serde_json::Value = serde_json::from_slice(&agents.stdout).unwrap();
    assert_eq!(agents[0]["provider"], "codex");
}

/// The whole way of a question to OpenCode: a copy of the conversation, or a new one when that has
/// rules of its own, and neither is left in its owner's list.
#[test]
fn opencode_answers_in_a_conversation_that_is_removed() {
    let bin = tempfile::tempdir().unwrap();
    let opencode = provider_named(bin.path(), "opencode.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_OPENCODE", &opencode),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    start_agent(&home, "acik", &opencode, &["-s", "ses_own"]);
    start_agent(&home, "kurallı", &opencode, &["-s", "ses_rules"]);
    start_agent(&home, "adsız", &opencode, &[]);
    // Its owner began a new conversation in the window since.
    start_agent(&home, "yeni", &opencode, &["-s", "ses_left"]);
    let agents = home.weavr(&["agents", "--json"]);
    let agents: serde_json::Value = serde_json::from_slice(&agents.stdout).unwrap();
    // The name commands take, so that a script can hand it on (issue 44).
    assert_eq!(agents[0]["provider"], "opencode");
    for (alias, source) in [
        ("acik", "live_session"),
        ("kurallı", "separate_call"),
        ("adsız", "separate_call"),
        ("yeni", "separate_call"),
    ] {
        std::fs::write(&log, "").unwrap();
        let out = home.weavr(&["ask", alias, "Soru?", "--json"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let answer: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(answer["answer"], "FAKE ANSWER: Soru?");
        assert_eq!(answer["source"], source, "{alias}");
        let calls = std::fs::read_to_string(&log).unwrap();
        let ran = ran_and_removed(&calls);
        let copied = source == "live_session";
        // One that OpenCode made itself: to others its free models are refused.
        let wanted = if copied { "ses_copy" } else { "ses_made" };
        assert_eq!(ran, wanted, "{alias}");
    }
}

/// The conversation a question ran in, which has to be named before it runs and removed after.
fn ran_and_removed(calls: &str) -> &str {
    let calls: Vec<Vec<&str>> = calls
        .split('\u{1e}')
        .map(|call| call.split('\u{1f}').collect())
        .collect();
    let run = calls.iter().position(|c| c[0] == "run").unwrap();
    let ["run", "--standalone", "--session", id, ..] = calls[run][..] else {
        panic!("{calls:?}");
    };
    assert!(["ses_copy", "ses_made"].contains(&id), "{id}");
    let mut after = calls[run..].iter();
    let removed = after.any(|c| c[..] == ["session", "delete", "--standalone", id]);
    assert!(removed, "{calls:?}");
    id
}

/// A run stopped before it said anything has made its conversation already.
#[test]
fn a_question_that_ran_out_of_time_leaves_no_conversation() {
    let bin = tempfile::tempdir().unwrap();
    let opencode = provider_named(bin.path(), "opencode.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_OPENCODE", &opencode),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    start_agent(&home, "adsız", &opencode, &[]);
    start_agent(&home, "acik", &opencode, &["-s", "ses_own"]);
    for alias in ["adsız", "acik"] {
        std::fs::write(&log, "").unwrap();
        let out = home.weavr(&["ask", alias, "[slow] Soru?", "--timeout", "2"]);
        assert_ne!(out.status.code(), Some(0));
        ran_and_removed(&std::fs::read_to_string(&log).unwrap());
    }
}

#[test]
fn an_opencode_that_was_not_tried_is_not_asked() {
    let bin = tempfile::tempdir().unwrap();
    let opencode = provider_named(bin.path(), "opencode.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_OPENCODE", &opencode),
        ("FAKE_PROVIDER_LOG", &log),
        ("FAKE_PROVIDER_VERSION", Path::new("1.4.3")),
    ]);
    start_agent(&home, "eski", &opencode, &[]);
    let out = home.weavr(&["ask", "eski", "Soru?"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("not been verified"));
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(!calls.split('\u{1e}').any(|c| c.starts_with("run")));
    assert_eq!(read_only(&home, "eski"), "unverified");
}

/// What `weavr agents features` says of answering read-only.
fn read_only(home: &TestHome, alias: &str) -> String {
    let out = home.weavr(&["agents", "features", alias, "--json"]);
    let told: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    told["read_only"].as_str().unwrap().to_owned()
}

/// A later version 2 is looked at first; this one does not show that it keeps to the rules.
#[test]
fn a_later_opencode_that_does_not_show_its_rules_is_not_asked() {
    let bin = tempfile::tempdir().unwrap();
    let opencode = provider_named(bin.path(), "opencode.exe");
    let log = bin.path().join("calls.log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_OPENCODE", &opencode),
        ("FAKE_PROVIDER_LOG", &log),
        ("FAKE_PROVIDER_VERSION", Path::new("2.7.1")),
    ]);
    start_agent(&home, "yeni", &opencode, &[]);
    let out = home.weavr(&["ask", "yeni", "Gizli soru?"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("not been verified"));
    let calls = std::fs::read_to_string(&log).unwrap();
    let mut runs = calls.split('\u{1e}').filter(|c| c.starts_with("run"));
    assert!(runs.all(|c| c.ends_with("A trial.")), "{calls}");
    assert_eq!(read_only(&home, "yeni"), "unverified");
}

#[test]
fn a_session_without_an_agent_is_said_so() {
    let home = TestHome::new();
    assert!(
        home.weavr(&["session", "start", "--name", "kabuk"])
            .status
            .success()
    );
    let out = home.weavr(&["ask", "kabuk", "Soru?"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("No supported agent"),
        "{}",
        text(&out.stderr)
    );
}

/// An agent reads the list from inside its session: one row is its own (`adapter-3` K-7), and
/// it may ask the others.
#[test]
fn agents_tells_which_session_the_caller_is_in() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let home = home_with(&[("WEAVR_PROVIDER_CLAUDE_CODE", &claude)]);
    start_agent(&home, "diger", &claude, &["--resume", "conv-1"]);
    let weavr = cli();
    let script = bin.path().join("ajan.cmd");
    std::fs::write(
        &script,
        format!(
            "@start /b \"\" \"{c}\" --fake-idle\r\n\
             @ping -n 3 127.0.0.1 >nul\r\n@\"{weavr}\" agents --json > \"{d}\\list.tmp\"\r\n\
             @\"{weavr}\" ask diger Soru > \"{d}\\answer.txt\" 2>&1\r\n\
             @ren \"{d}\\list.tmp\" list.json\r\n@ping -n 60 127.0.0.1 >nul\r\n",
            c = claude.display(),
            d = bin.path().display(),
        ),
    )
    .unwrap();
    let out = home.weavr(&[
        "session",
        "start",
        "--name",
        "ben",
        "--",
        "cmd.exe",
        "/d",
        "/c",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let list = bin.path().join("list.json");
    assert!(wait_until(Duration::from_secs(30), || list.exists()));
    let list: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    let current =
        |alias: &str| list.iter().find(|a| a["alias"] == alias).unwrap()["current"].clone();
    assert_eq!(
        (current("ben"), current("diger")),
        (true.into(), false.into())
    );
    let answer = std::fs::read_to_string(bin.path().join("answer.txt")).unwrap();
    assert!(answer.contains("FAKE ANSWER: Soru"), "{answer}");
    // From outside every session, no row is the caller's.
    assert!(agents_json(&home).iter().all(|a| a["current"] == false));
}

/// The separate run Weavr starts for a question cannot pass it on (`adapter-3` K-8).
#[test]
fn an_answering_run_asks_nobody() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CLAUDE_CODE", &claude),
        ("FAKE_PROVIDER_WEAVR", Path::new(cli())),
    ]);
    start_agent(&home, "ajan", &claude, &["--resume", "conv-42"]);
    // Also not when it hides what it was started for.
    for question in ["[asks] ajan", "[asks] unmarked ajan"] {
        let out = home.weavr(&["ask", "ajan", question]);
        let answer = text(&out.stdout);
        assert!(answer.contains("exit 3 "), "{answer}{}", text(&out.stderr));
        assert!(answer.contains("answering a question"), "{answer}");
    }
    // Nor is it a person, whoever put the question (OQ-19).
    let out = home.weavr(&["ask", "ajan", "[does] session describe ajan baska"]);
    let answer = text(&out.stdout);
    assert!(answer.contains("exit 3 "), "{answer}{}", text(&out.stderr));
    assert!(agents_json(&home)[0]["description"].is_null());
    // Nor does it start, open or end another session with its owner's rights (WR-SEC-03).
    let new = home.path().join("yeni");
    std::fs::create_dir_all(&new).unwrap();
    let opens = format!("workspace open {}", new.display());
    for reach in [
        &opens,
        "session start --name yeni -- cmd.exe",
        "agents start claude-code gorev",
        "session terminate ajan --yes",
        "session rename ajan baska",
        "inbox",
        "daemon stop --yes",
    ] {
        let out = home.weavr(&["ask", "ajan", &format!("[does] {reach}")]);
        let answer = text(&out.stdout);
        assert!(
            answer.contains("exit 3 "),
            "{reach}: {answer}{}",
            text(&out.stderr)
        );
        assert!(answer.contains("answering a question"), "{reach}: {answer}");
    }
    let sessions = home.sessions_json();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert_eq!(sessions[0]["state"], "running", "{sessions:?}");
    let mut mcp = Mcp::start(&home, &[("WEAVR_ANSWERING", Path::new("1"))]);
    for target in ["ajan", "@elif/ci"] {
        let refused = mcp.tool(
            "ask_agent",
            serde_json::json!({"target": target, "question": "Soru?"}),
        );
        assert_eq!(refused["isError"], true, "{refused}");
        assert_eq!(refused["structuredContent"]["error"], "answering_question");
    }
    let start = serde_json::json!({"tool": "claude-code", "task": "gorev"});
    let refused = mcp.tool("start_agent", start);
    assert_eq!(refused["structuredContent"]["error"], "answering_question");
}

/// `adapter-8` AC-1, AC-2, AC-5: what it is given arrives as it was written, and waiting ends
/// with its work.
#[test]
fn an_agent_is_started_with_a_model_and_a_task_and_waited_for() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let log = bin.path().join("log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CLAUDE_CODE", &claude),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    let task = "--fix \"it\" & [stages] %PATH%";
    let start = [
        "agents", "start", "claude", "--model", "opus", "--json", "--",
    ];
    let out = home.weavr(&[&start[..], &[task]].concat());
    assert!(out.status.success(), "{}", text(&out.stderr));
    let session: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(session["alias"], "claude", "{session}");

    let began = std::time::Instant::now();
    let out = home.weavr(&["agents", "wait", "claude", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let waited: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(waited["state"], "idle", "{waited}");
    // Its three steps take nine seconds.
    assert!(
        began.elapsed() > Duration::from_secs(6),
        "{:?}",
        began.elapsed()
    );
    let given = std::fs::read_to_string(&log).unwrap();
    let given: Vec<&str> = given.trim_end_matches('\u{1e}').split('\u{1f}').collect();
    assert_eq!(given[..3], ["--model", "opus", "--session-id"], "{given:?}");
    // `adapter-16`: its status line stands before the task.
    assert_eq!(given[4], "--settings");
    // Between the marks, as all that Weavr carries to an agent.
    assert_eq!(given[6..], ["--", &format!("<wr>{task}</wr>")]);

    // One that asks its owner something is not done, and one that goes on is not either.
    let out = home.weavr(&[
        "agents",
        "start",
        "claude-code",
        "[menu]",
        "--name",
        "soran",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = home.weavr(&["agents", "wait", "soran"]);
    assert!(
        text(&out.stdout).contains("waits for a person"),
        "{}",
        text(&out.stdout)
    );
    let mut mcp = Mcp::start(&home, &[]);
    let slow = serde_json::json!({"tool": "claude-code", "task": "[slow]", "name": "uzun"});
    let started = mcp.tool("start_agent", slow);
    assert_eq!(started["structuredContent"]["alias"], "uzun", "{started}");
    let wait = serde_json::json!({"target": "uzun", "timeout_seconds": 6});
    let waited = mcp.tool("wait_for_agent", wait);
    assert_eq!(waited["structuredContent"]["state"], "busy", "{waited}");
    let out = home.weavr(&["agents", "wait", "uzun", "--timeout", "3"]);
    assert_eq!(out.status.code(), Some(5), "{}", text(&out.stderr));

    for (args, code) in [
        (["agents", "start", "vim", "x"], "It can start: claude-code"),
        (["agents", "start", "claude", " "], "task is empty"),
    ] {
        let out = home.weavr(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(text(&out.stderr).contains(code), "{}", text(&out.stderr));
    }
    let out = home.weavr(&["agents", "start", "claude", "--model=--yolo"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
}

/// Claude Code at its prompt, with `footer` and what stands below it, as `--fake-stages` takes it.
fn at_its_prompt(footer: &str) -> String {
    let rule = "─".repeat(20);
    format!("{rule}|❯~|{rule}|~~⏵⏵~auto~mode~on{footer}")
}

const WORKS: &str = "✻~Pondering…~(2s)|esc~to~interrupt";
const SUBAGENT: &str = "|~~●~main|~~◯~general-purpose~~Check~the~stock~~~~~3s";

fn start_drawn(home: &TestHome, alias: &str, program: &Path, screens: &[&str]) {
    let program = program.display().to_string();
    let start = ["session", "start", "--name", alias, "--", &program];
    ok(home, &[&start[..], &["--fake-stages"], screens].concat());
}

/// `adapter-8` AC-8: subagents end by themselves, and only then their agent is done.
#[test]
fn waiting_goes_on_while_subagents_work() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let home = TestHome::new();
    let (with_one, alone) = (at_its_prompt(SUBAGENT), at_its_prompt(""));
    // Three seconds each.
    let screens = [&[WORKS][..], &[with_one.as_str(); 8], &[&alone]].concat();
    start_drawn(&home, "docs", &claude, &screens);
    let work = serde_json::json!([{"kind": "subagent", "name": "Check the stock"}]);

    let out = home.weavr(&["agents", "wait", "docs", "--json", "--timeout", "9"]);
    let waited: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(waited["state"], "busy", "{waited}");
    assert_eq!(waited["background"], work, "{waited}");
    assert_eq!(out.status.code(), Some(5));
    let mut mcp = Mcp::start(&home, &[]);
    let wait = serde_json::json!({"target": "docs", "timeout_seconds": 2});
    let waited = mcp.tool("wait_for_agent", wait)["structuredContent"].clone();
    assert_eq!(waited["state"], "busy", "{waited}");
    assert_eq!(waited["background"], work, "{waited}");

    let waited = json(&home, &["agents", "wait", "docs", "--json"]);
    assert_eq!(waited["state"], "idle", "{waited}");
    assert_eq!(waited["background"], serde_json::json!([]), "{waited}");
}

/// `adapter-11` K-6: whoever answers a question learns that something runs, and not what.
#[test]
fn an_answering_run_does_not_learn_what_runs_in_the_background() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CLAUDE_CODE", &claude),
        ("FAKE_PROVIDER_WEAVR", Path::new(cli())),
    ]);
    start_drawn(&home, "docs", &claude, &[&at_its_prompt(SUBAGENT)]);
    let told = || agents_json(&home).remove(0)["background"].to_string();
    assert!(
        wait_until(Duration::from_secs(15), || told()
            .contains("Check the stock")),
        "{}",
        told()
    );
    for asked in ["agents --json", "agents wait docs --json --timeout 1"] {
        let answer = ok(&home, &["ask", "docs", &format!("[does] {asked}")]);
        assert!(answer.contains("subagent"), "{asked}: {answer}");
        assert!(!answer.contains("stock"), "{asked}: {answer}");
    }
}

/// `adapter-8` AC-8: a command may be a server that never ends. It is named, and that is all.
#[test]
fn a_command_in_the_background_does_not_hold_waiting_up() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let home = TestHome::new();
    let serves = at_its_prompt("~·~1~shell~·~↓~to~manage");
    start_drawn(&home, "docs", &claude, &[WORKS, &serves]);
    let work = serde_json::json!([{"kind": "shell", "name": null}]);

    let waited = json(&home, &["agents", "wait", "docs", "--json"]);
    assert_eq!(waited["state"], "idle", "{waited}");
    assert_eq!(waited["background"], work, "{waited}");
    let told = ok(&home, &["agents", "wait", "docs"]);
    assert!(told.contains("in the background: shell"), "{told}");

    let listed = agents_json(&home).remove(0);
    let mut mcp = Mcp::start(&home, &[]);
    let offered = mcp.tool("list_agents", serde_json::json!({}));
    for agent in [&listed, &offered["structuredContent"]["agents"][0]] {
        assert_eq!(agent["state"], "idle", "{agent}");
        assert_eq!(agent["background"], work, "{agent}");
    }
    let table = ok(&home, &["agents"]);
    assert!(table.contains("working in the background"), "{table}");
}

/// The id of an own template may be the name of a built-in tool's program: the id counts.
#[test]
fn an_own_tool_is_started_by_its_id_and_not_the_one_whose_program_has_that_name() {
    let bin = tempfile::tempdir().unwrap();
    let program = provider_named(bin.path(), "benim.exe");
    let home = home_with(&[("WEAVR_PROVIDER_AGY", &program)]);
    let folder = home.path().join("agents");
    std::fs::create_dir_all(&folder).unwrap();
    let template = r#"{"id": "agy", "name": "Mine", "programs": ["benim"],
        "start": {"task": "{task}"}, "rules": [{"stage": null, "row_starts": ["Settings"]}]}"#;
    std::fs::write(folder.join("agy.json"), template).unwrap();
    let started = json(&home, &["agents", "start", "agy", "--json"]);
    assert_eq!(started["alias"], "benim", "{started}");
    // Where the screen does not tell what it does, nobody says that it still works.
    let program = program.display().to_string();
    let shows = [&program, "--fake-screen", "Settings"];
    ok(
        &home,
        &[&["session", "start", "--name", "ayar", "--"], &shows[..]].concat(),
    );
    let out = home.weavr(&["agents", "wait", "ayar", "--timeout", "3"]);
    let told = text(&out.stderr);
    assert!(
        told.contains("cannot be told"),
        "{told}{}",
        text(&out.stdout)
    );
}

/// `adapter-8` D-1: a tool behind a file that `cmd.exe` runs starts, but gets no task: the shell
/// would read it.
#[test]
fn a_task_never_goes_through_a_shell() {
    let bin = tempfile::tempdir().unwrap();
    std::fs::write(bin.path().join("codex.cmd"), "@echo off\r\n").unwrap();
    let system = std::env::var("PATH").unwrap();
    let path = format!("{};{system}", bin.path().display());
    let home = home_with(&[("PATH", Path::new(&path))]);
    let leaked = bin.path().join("leaked");
    let task = format!("x\" & echo x> {} & \"", leaked.display());
    let out = home.weavr(&["agents", "start", "codex", &task]);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!leaked.exists(), "the shell ran a part of the task");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stderr).contains("without a task"),
        "{}",
        text(&out.stderr)
    );
    ok(&home, &["agents", "start", "codex"]);
}

/// `adapter-10` AC-3: a file in the person's folder is enough to start a tool, give it work and
/// wait for it.
#[test]
fn a_tool_from_an_own_template_is_started_and_waited_for() {
    let bin = tempfile::tempdir().unwrap();
    let program = provider_named(bin.path(), "planci.exe");
    let log = bin.path().join("log");
    let home = home_with(&[
        ("WEAVR_PROVIDER_PLANNER", &program),
        ("FAKE_PROVIDER_LOG", &log),
    ]);
    let folder = home.path().join("agents");
    std::fs::create_dir_all(&folder).unwrap();
    let template = |start: &str| {
        let text = format!(
            r#"{{"id": "planner", "name": "Planner", "programs": ["planci"], {start}
                "rules": [{{"stage": "waiting", "row_starts": [">"]}}]}}"#
        );
        std::fs::write(folder.join("planner.json"), text).unwrap();
    };
    template("");
    let task = "--fix \"it\" & %PATH%";
    let start = [
        "agents", "start", "planner", "--model", "m-1", "--json", "--", task,
    ];
    let out = home.weavr(&start);
    assert_eq!(out.status.code(), Some(2), "it does not say how");
    template(r#""start": {"model": "--model={model}", "task": "--task={task}"},"#);
    let out = home.weavr(&start);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let session: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(session["alias"], "planci", "{session}");
    let waited = json(&home, &["agents", "wait", "planci", "--json"]);
    assert_eq!(waited["state"], "blocked", "{waited}");
    let given = std::fs::read_to_string(&log).unwrap();
    let given: Vec<&str> = given.trim_end_matches('\u{1e}').split('\u{1f}').collect();
    assert_eq!(given, ["--model=m-1", &format!("--task=<wr>{task}</wr>")]);

    // The interface offers it as well, and none that is not on this computer.
    let offered = || {
        let paths = weavr_client::StatePaths::at(home.path());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let reply = runtime.block_on(async {
            let mut conn = weavr_client::connect(&paths).await.unwrap();
            conn.call(Request::AgentTools).await.unwrap()
        });
        let Response::AgentTools { others, .. } = reply else {
            panic!("{reply:?}");
        };
        let names: Vec<_> = others.into_iter().map(|t| (t.id, t.name)).collect();
        assert!(!names.iter().any(|(id, _)| id == "absent"), "{names:?}");
        names.contains(&("planner".to_owned(), "Planner".to_owned()))
    };
    let absent = r#"{"id": "absent", "name": "Absent", "programs": ["weavr-absent"],
        "start": {"task": "{task}"}, "rules": [{"stage": "waiting", "row_starts": [">"]}]}"#;
    std::fs::write(folder.join("absent.json"), absent).unwrap();
    assert!(offered());
    // Whoever asks learns that it can be started.
    let out = home.weavr(&["agents", "start", "vim", "x"]);
    assert!(
        text(&out.stderr).contains("planner"),
        "{}",
        text(&out.stderr)
    );
    let mut mcp = Mcp::start(&home, &[]);
    let tools = mcp.call("tools/list", serde_json::json!({}));
    assert!(tools.to_string().contains("\"planner\""), "{tools}");
    let new = serde_json::json!({"tool": "planner", "task": "x", "name": "iki"});
    let started = mcp.tool("start_agent", new);
    assert_eq!(started["structuredContent"]["alias"], "iki", "{started}");
    let wait = serde_json::json!({"target": "iki", "timeout_seconds": 30});
    let waited = mcp.tool("wait_for_agent", wait);
    assert_eq!(waited["structuredContent"]["state"], "blocked", "{waited}");
}

/// `adapter-8` AC-4b: each starts the next one, until the service says no.
#[test]
fn no_more_than_four_stand_below_each_other() {
    let bin = tempfile::tempdir().unwrap();
    let home = TestHome::new();
    let (weavr, dir) = (cli(), bin.path().display().to_string());
    let script = bin.path().join("next.cmd");
    let text_of = format!(
        "@set /a n=%1+1\r\n@\"{weavr}\" session start --name s%n% -- cmd.exe /d /c \"{dir}\\next.cmd\" %n% > \"{dir}\\new%n%.txt\" 2>&1\r\n@echo %errorlevel% >> \"{dir}\\new%n%.txt\"\r\n@ren \"{dir}\\new%n%.txt\" s%n%.txt\r\n@pause\r\n"
    );
    std::fs::write(&script, text_of).unwrap();
    let script = script.display().to_string();
    let first = [
        "session", "start", "--name", "s0", "--", "cmd.exe", "/d", "/c", &script, "0",
    ];
    assert!(home.weavr(&first).status.success());
    let last = bin.path().join("s5.txt");
    assert!(wait_until(Duration::from_secs(40), || last.exists()));
    let said = |n: u8| std::fs::read_to_string(bin.path().join(format!("s{n}.txt"))).unwrap();
    for n in 1..=4 {
        assert!(said(n).contains(&format!("Started s{n}")), "{}", said(n));
    }
    assert!(
        said(5).contains("four stand below each other"),
        "{}",
        said(5)
    );
    assert!(said(5).trim_end().ends_with('3'), "{}", said(5));
    let names: Vec<_> = home.sessions_json();
    assert_eq!(names.len(), 5, "{names:?}");
}

/// `adapter-8` AC-4: agents that start agents come to an end. A person outside is not counted.
#[test]
fn only_so_many_are_started_from_inside_sessions() {
    let bin = tempfile::tempdir().unwrap();
    let home = home_with(&[("WEAVR_MAX_STARTED", Path::new("1"))]);
    let (weavr, dir) = (cli(), bin.path().display().to_string());
    let script = bin.path().join("start.cmd");
    let start = |name: &str| {
        format!(
            "@\"{weavr}\" session start --name {name} -- cmd.exe > \"{dir}\\{name}.txt\" 2>&1\r\n@echo %errorlevel% >> \"{dir}\\{name}.txt\"\r\n"
        )
    };
    let end = |name: &str| format!("@\"{weavr}\" session terminate {name} --yes >nul 2>&1\r\n");
    // A workspace that is opened for the first time begins with a shell, which counts as well.
    let open = format!("@\"{weavr}\" workspace open \"{dir}\" >nul 2>&1\r\n");
    let script_text = [
        start("bir"),
        start("iki"),
        end("bir"),
        start("son"),
        end("son"),
        open,
        start("dort"),
        format!("@ren \"{dir}\\dort.txt\" bitti.txt\r\n@pause\r\n"),
    ]
    .concat();
    std::fs::write(&script, script_text).unwrap();
    let script = script.display().to_string();
    for name in ["dis-a", "dis-b"] {
        let out = home.weavr(&["session", "start", "--name", name, "--", "cmd.exe"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    let out = home.weavr(&[
        "session", "start", "--name", "ic", "--", "cmd.exe", "/d", "/c", &script,
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let done = bin.path().join("bitti.txt");
    assert!(wait_until(Duration::from_secs(40), || done.exists()));
    let said = |name: &str| std::fs::read_to_string(bin.path().join(name)).unwrap();
    assert!(
        said("bir.txt").contains("Started bir"),
        "{}",
        said("bir.txt")
    );
    assert!(
        said("iki.txt").contains("Too many terminals"),
        "{}",
        said("iki.txt")
    );
    assert!(
        said("iki.txt").trim_end().ends_with('3'),
        "{}",
        said("iki.txt")
    );
    assert!(
        said("son.txt").contains("Started son"),
        "{}",
        said("son.txt")
    );
    assert!(
        said("bitti.txt").contains("Too many terminals"),
        "{}",
        said("bitti.txt")
    );
}

/// Talks to `weavr mcp` over stdio, one JSON-RPC message per line.
struct Mcp {
    child: std::process::Child,
    out: std::io::BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Mcp {
    fn start(home: &TestHome, envs: &[(&str, &Path)]) -> Mcp {
        let mut command = home.command(&["mcp"]);
        for (k, v) in envs {
            command.env(k, v);
        }
        let mut child = command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        Mcp {
            child,
            out,
            next: 1,
        }
    }

    fn send(&mut self, value: serde_json::Value) {
        use std::io::Write;
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    }

    fn call(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        use std::io::BufRead;
        let id = self.next;
        self.next += 1;
        self.send(
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        let reply: serde_json::Value =
            serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"));
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    fn tool(&mut self, name: &str, arguments: serde_json::Value) -> serde_json::Value {
        self.call(
            "tools/call",
            serde_json::json!({"name": name, "arguments": arguments}),
        )["result"]
            .clone()
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_and_cli_give_the_same_answer_and_the_same_refusal() {
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    let codex = provider_named(bin.path(), "codex.exe");
    let home = home_with(&[
        ("WEAVR_PROVIDER_CLAUDE_CODE", &claude),
        ("WEAVR_PROVIDER_CODEX", &codex),
    ]);
    start_agent(&home, "ajan", &claude, &["--resume", "conv-42"]);
    start_agent(&home, "cx", &codex, &[]);
    let describe = ["session", "describe", "ajan", "Ödeme servisi"];
    assert!(home.weavr(&describe).status.success());
    let mut mcp = Mcp::start(&home, &[]);

    let init = mcp.call("initialize", serde_json::json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
    assert_eq!(init["result"]["serverInfo"]["name"], "weavr", "{init}");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    mcp.send(serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let tools = mcp.call("tools/list", serde_json::json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_agents",
            "get_agent_status",
            "ask_agent",
            "start_agent",
            "wait_for_agent",
            "get_conversation"
        ]
    );

    let listed = mcp.tool("list_agents", serde_json::json!({}));
    assert_eq!(listed["isError"], false, "{listed}");
    let agents = listed["structuredContent"]["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 2);
    // What a session is for is the same everywhere (`session-5` K-4).
    let about = |list: &[serde_json::Value], alias: &str| {
        list.iter().find(|a| a["alias"] == alias).unwrap()["description"].clone()
    };
    for list in [agents.clone(), agents_json(&home)] {
        assert_eq!(about(&list, "ajan"), "Ödeme servisi");
        assert!(about(&list, "cx").is_null());
    }

    let status = mcp.tool("get_agent_status", serde_json::json!({"target": "ajan"}));
    assert_eq!(status["structuredContent"]["description"], "Ödeme servisi");
    assert_eq!(
        status["structuredContent"]["provider"], "claude-code",
        "{status}"
    );

    let answered = mcp.tool(
        "ask_agent",
        serde_json::json!({"target": "ajan", "question": "Ayni soru"}),
    );
    assert_eq!(answered["isError"], false, "{answered}");
    let cli = home.weavr(&["ask", "ajan", "Ayni soru", "--json"]);
    let cli: serde_json::Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(answered["structuredContent"]["answer"], cli["answer"]);
    assert_eq!(answered["structuredContent"]["source"], cli["source"]);

    let refused = mcp.tool(
        "ask_agent",
        serde_json::json!({"target": "cx", "question": "Soru?"}),
    );
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(
        refused["structuredContent"]["error"],
        "read_only_unverified"
    );
    let cli = home.weavr(&["ask", "cx", "Soru?"]);
    assert_eq!(cli.status.code(), Some(3));
    assert_eq!(
        refused["structuredContent"]["message"],
        text(&cli.stderr).trim()
    );

    let missing = mcp.tool(
        "ask_agent",
        serde_json::json!({"target": "yok", "question": "?"}),
    );
    assert_eq!(
        missing["structuredContent"]["error"], "not_found",
        "{missing}"
    );
    let unknown = mcp.call(
        "tools/call",
        serde_json::json!({"name": "rm_rf", "arguments": {}}),
    );
    assert!(unknown["error"].is_object(), "{unknown}");
}

/// `adapter-7` AC-3, AC-4: which rule decides is said for a built-in template and for a person's
/// own file, which is used as soon as it is there.
#[test]
fn explain_names_the_rule_that_decided_and_ones_own_file_takes_over() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    let program = provider_named(bin.path(), "claude.exe");
    let screen = "Gizli: 1234|Working (esc to interrupt)";
    start_agent(&home, "ajan", &program, &["--fake-screen", screen]);
    let explain = || json(&home, &["agents", "explain", "ajan", "--json"]);
    assert!(wait_until(Duration::from_secs(10), || {
        explain()["stage"] == "working"
    }));
    let built_in = explain();
    assert_eq!(built_in["tool"], "claude-code");
    assert!(built_in["template"].is_null(), "{built_in}");
    let words = built_in["rule"]["words"].as_str().unwrap();
    assert!(words.contains("esc to interrupt"), "{built_in}");
    assert!(
        !built_in.to_string().contains("1234"),
        "nothing of the screen"
    );

    let printed = home.weavr(&["agents", "template", "claude"]);
    let saved = text(&printed.stdout).replace("\"working\"", "\"waiting\"");
    let folder = home.path().join("agents");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("claude-code.json"), saved).unwrap();
    std::fs::write(folder.join("bozuk.json"), "{").unwrap();
    let own = explain();
    assert_eq!(own["stage"], "waiting", "{own}");
    let file = own["template"].as_str().unwrap();
    assert!(file.ends_with("claude-code.json"), "{own}");
    assert_eq!(own["broken"][0]["file"], "bozuk.json");
    assert!(own["broken"][0]["reason"].as_str().unwrap().contains("EOF"));
    let human = ok(&home, &["agents", "explain", "ajan"]);
    assert!(human.contains("waits for you"), "{human}");
    assert!(human.contains("bozuk.json"), "{human}");

    home.start_shell("kabuk", None);
    let shell = json(&home, &["agents", "explain", "kabuk", "--json"]);
    assert!(shell["tool"].is_null(), "{shell}");
    assert!(shell["programs"].to_string().contains(".exe"), "{shell}");
    let unknown = home.weavr(&["agents", "template", "nobody"]);
    assert_eq!(unknown.status.code(), Some(4));
}

/// `adapter-9` AC-4: a tool nobody made a template for is seen by what it says itself, until it
/// ends.
#[tokio::test]
async fn a_program_that_reports_its_state_is_seen_without_a_template() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    let program = provider_named(bin.path(), "planci.exe");
    let screen = "Uygulansın mı?\u{1b}]7501;state=blocked:app=Planner:msg=Z2l6bGk=\u{7}";
    let program = program.display().to_string();
    let start = [
        "session",
        "start",
        "--name",
        "plan",
        "--",
        &program,
        "--fake-screen",
        screen,
    ];
    ok(&home, &start);
    let paths = weavr_client::StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    let mut seen = None;
    for _ in 0..50 {
        let Response::Stages { stages } = conn.call(Request::Stages).await.unwrap() else {
            panic!("no stages");
        };
        seen = stages.into_iter().next();
        if seen.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let seen = seen.unwrap();
    assert_eq!(
        (seen.agent.as_str(), seen.name.as_str()),
        ("planner", "Planner")
    );
    assert_eq!(seen.stage, Some(Stage::Waiting));
    let human = ok(&home, &["agents", "explain", "plan"]);
    assert!(
        human.contains("The program itself says: waits for you"),
        "{human}"
    );
    ok(&home, &["session", "terminate", "plan", "--yes"]);
    let gone = conn.call(Request::Stages).await.unwrap();
    assert_eq!(gone, Response::Stages { stages: Vec::new() });
}

/// `adapter-9` P-5: what one program said is not taken for the word of the next one.
#[tokio::test]
async fn the_word_of_a_program_that_ended_does_not_stick_to_the_next() {
    let bin = tempfile::tempdir().unwrap();
    let log = bin.path().join("log");
    let home = home_with(&[("FAKE_PROVIDER_LOG", &log)]);
    let first = provider_named(bin.path(), "planci.exe");
    let claude = provider_named(bin.path(), "claude.exe");
    let script = bin.path().join("work.cmd");
    let text = format!(
        "@\"{}\" --fake-exit --fake-screen \"\u{1b}]7501;state=blocked\u{7}\"\r\n@\"{}\"\r\n",
        first.display(),
        claude.display()
    );
    std::fs::write(&script, text).unwrap();
    let script = script.display().to_string();
    let start = [
        "session", "start", "--name", "is", "--", "cmd.exe", "/d", "/c", &script,
    ];
    ok(&home, &start);
    let paths = weavr_client::StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    let mut seen = async |agent: &str| {
        for _ in 0..75 {
            let Response::Stages { stages } = conn.call(Request::Stages).await.unwrap() else {
                panic!("no stages");
            };
            if let Some(found) = stages.into_iter().find(|s| s.agent == agent) {
                return found.stage;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{agent} was not seen");
    };
    assert_eq!(seen("planci").await, Some(Stage::Waiting));
    std::fs::write(bin.path().join("exit"), "").unwrap();
    assert_ne!(seen("claude-code").await, Some(Stage::Waiting));
}

/// `adapter-9` P-5: a program that works starts others, and is still the one that spoke.
#[tokio::test]
async fn a_program_that_starts_another_keeps_its_word() {
    let bin = tempfile::tempdir().unwrap();
    let planner = provider_named(bin.path(), "planci.exe")
        .display()
        .to_string();
    // One that no template knows, and one that is a tool itself.
    for child in ["derleyici.exe", "claude.exe"] {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("log");
        let home = home_with(&[("FAKE_PROVIDER_LOG", &log)]);
        let child = provider_named(folder.path(), child).display().to_string();
        let start = [
            "session",
            "start",
            "--name",
            "is",
            "--",
            &planner,
            "--fake-screen",
            "\u{1b}]7501;state=blocked\u{7}",
            "--fake-child",
            &child,
            "\u{1b}]7501;state=working\u{7}",
        ];
        ok(&home, &start);
        let paths = weavr_client::StatePaths::at(home.path());
        let mut conn = weavr_client::connect(&paths).await.unwrap();
        let mut seen = async || {
            let Response::Stages { stages } = conn.call(Request::Stages).await.unwrap() else {
                panic!("no stages");
            };
            stages.into_iter().next().map(|s| (s.agent, s.stage))
        };
        let itself = Some(("planci".to_owned(), Some(Stage::Waiting)));
        let works = Some(("planci".to_owned(), Some(Stage::Working)));
        for _ in 0..50 {
            if seen().await == itself {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(seen().await, itself, "before {child}");
        std::fs::write(folder.path().join("child"), "").unwrap();
        let runs = folder.path().join("runs");
        assert!(wait_until(Duration::from_secs(10), || runs.exists()));
        if child.contains("claude") {
            // A tool that is known is shown itself, by its screen, and not with that word.
            for _ in 0..10 {
                let (agent, stage) = seen().await.unwrap();
                assert_eq!(agent, "claude-code");
                assert!(
                    !matches!(stage, Some(Stage::Waiting | Stage::Working)),
                    "{stage:?}"
                );
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            continue;
        }
        // What it says from now on is its own word too.
        for _ in 0..10 {
            let now = seen().await;
            assert!(now == itself || now == works, "with {child}: {now:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(seen().await, works, "with {child}");
    }
}

/// `adapter-9` P-5, G-1: a file that is printed can hold such a message too. Nothing runs below
/// the shell, so nobody is listed, and the word is forgotten.
#[tokio::test]
async fn a_state_in_a_printed_file_belongs_to_nobody() {
    let home = TestHome::new();
    let file = home.path().join("notlar.txt");
    std::fs::write(&file, "\u{1b}]7501;state=blocked:app=Planner\u{7}").unwrap();
    let file = file.display().to_string();
    let start = [
        "session", "start", "--name", "kabuk", "--", "cmd.exe", "/k", "type", &file,
    ];
    ok(&home, &start);
    let says = || json(&home, &["agents", "explain", "kabuk", "--json"])["says"].clone();
    assert!(wait_until(Duration::from_secs(15), || says() == "blocked"));
    let paths = weavr_client::StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    let nobody = Response::Stages { stages: Vec::new() };
    assert_eq!(conn.call(Request::Stages).await.unwrap(), nobody);
    assert!(says().is_null(), "{}", says());
}
