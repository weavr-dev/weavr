//! Codex as a chat, through its own `codex app-server` (`adapter-17`). Tried with 0.180.0 on
//! 2027-01-01.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};
use weavr_types::{ChatMode, Provider, shown_text};

use crate::chat::{self, Asking, ChatLine, END_BYTES, Heard, Latest, Open, Seen, Speaks};
use crate::command_line::{Direct, Options, directly, same_folder, value_of};
use crate::record::{Event, TAIL_BYTES, read_from, since_1970};

const OPTIONS: Options = Options {
    tool: Provider::Codex,
    kept: &[
        ("--model", true),
        ("-m", true),
        ("--sandbox", true),
        ("-s", true),
        ("--ask-for-approval", true),
        ("-a", true),
        ("--search", false),
        ("--no-alt-screen", false),
        ("--dangerously-bypass-approvals-and-sandbox", false),
    ],
    once: &[],
    model: &["--model", "-m"],
    names: &[],
    takes_up: Some("resume"),
};

const HELLO: &str = "weavr-hello";
const LOAD: &str = "weavr-load";
const TURN: &str = "weavr-turn";
const STOP: &str = "weavr-stop";
const MODELS: &str = "weavr-models";

const LOOKED_THROUGH: usize = 16;
const MOST_ABOUT: usize = 200;

/// M-3: it asks before all that it does not know to be harmless, also before it changes a file. What
/// its person allowed may write in the folder: where that could only be read, a yes did nothing. For
/// a plan it cannot even ask, and the sandbox lets it only read.
fn approval(mode: ChatMode) -> &'static str {
    match mode {
        ChatMode::Plan | ChatMode::All => "never",
        ChatMode::Auto => "on-request",
        ChatMode::Ask | ChatMode::Edits => "untrusted",
    }
}

fn sandbox(mode: ChatMode) -> Value {
    match mode {
        ChatMode::Plan => json!({"type": "readOnly", "networkAccess": false}),
        ChatMode::All => json!({"type": "dangerFullAccess"}),
        _ => json!({"type": "workspaceWrite", "networkAccess": false}),
    }
}

fn asks(id: &str, method: &str, params: Value) -> String {
    json!({"id": id, "method": method, "params": params}).to_string()
}

impl Speaks for super::Codex {
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine> {
        let line = OPTIONS.read(Some(program), args)?;
        let Direct {
            program,
            mut args,
            sets,
        } = directly(OPTIONS.tool, program, args, line.before)?;
        args.push("app-server".to_owned());
        is_id(conversation).then_some(ChatLine {
            program,
            args,
            sets,
            model: line.model,
        })
    }

    fn back(&self, program: Option<&str>, args: &[String], id: &str) -> Option<Vec<String>> {
        let (mut out, line) = OPTIONS.split(program, args)?;
        out.extend(["resume".to_owned(), id.to_owned()]);
        out.extend(line.kept);
        is_id(id).then_some(out)
    }

    fn modes(&self) -> &'static [ChatMode] {
        &[ChatMode::Ask, ChatMode::Plan, ChatMode::Auto]
    }

    fn greets(&self) -> String {
        let who = json!({"name": "weavr", "title": "Weavr", "version": env!("CARGO_PKG_VERSION")});
        asks(HELLO, "initialize", json!({"clientInfo": who}))
    }

    fn says(&self, open: &Open, text: &str, mode: ChatMode) -> String {
        let mut params = json!({
            "threadId": open.conversation,
            "input": [{"type": "text", "text": text}],
            "approvalPolicy": approval(mode),
            "approvalsReviewer": "user",
            "sandboxPolicy": sandbox(mode),
        });
        if let Some(model) = &open.model {
            params["model"] = json!(model);
        }
        asks(TURN, "turn/start", params)
    }

    fn answers(&self, asked: &Asking, yes: bool) -> String {
        let decision = if yes { "accept" } else { "decline" };
        json!({"id": asked.input["id"], "result": {"decision": decision}}).to_string()
    }

    fn cannot(&self, id: &str) -> String {
        let id: Value = serde_json::from_str(id).unwrap_or(Value::Null);
        json!({"id": id, "error": {"code": -32601, "message": "not supported"}}).to_string()
    }

    fn mode(&self, _open: &Open, _mode: ChatMode) -> Option<String> {
        None
    }

    fn stops(&self, open: &Open, turn: Option<&str>) -> Option<String> {
        let params = json!({"threadId": open.conversation, "turnId": turn?});
        Some(asks(STOP, "turn/interrupt", params))
    }

    fn may_there(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        _folder: &Path,
        conversation: &str,
    ) -> Option<ChatMode> {
        // The newest turn says what held then; before the first one the line does.
        let file = record_of(home, conversation);
        let lines = file.map(|f| lines_in(&f, TAIL_BYTES)).unwrap_or_default();
        let turn = lines.iter().rev().find(|l| l["type"] == "turn_context");
        if let Some(turn) = turn {
            let (asks, may) = (
                turn.pointer("/payload/approval_policy")?.as_str()?,
                turn.pointer("/payload/sandbox_policy/type")?.as_str()?,
            );
            return Some(held(asks, may));
        }
        let kept = OPTIONS.read(program, args)?.kept;
        let all = "--dangerously-bypass-approvals-and-sandbox";
        if kept.iter().any(|word| word == all) {
            return Some(ChatMode::All);
        }
        let asks = value_of(&kept, &["--ask-for-approval", "-a"]);
        let may = value_of(&kept, &["--sandbox", "-s"]);
        Some(held(asks?, may.unwrap_or("workspace-write")))
    }

    fn hears(&self, open: &Open, line: &Value) -> Vec<Heard> {
        let params = &line["params"];
        match (line["method"].as_str(), line.get("id")) {
            (Some(method), Some(id)) => vec![asked(method, id, line)],
            (Some(method), None) => {
                let own = params["threadId"] == open.conversation.as_str();
                let mut out = Vec::new();
                if method == "item/started" {
                    out.extend(will(&params["item"]));
                }
                if own {
                    out.extend(told(method, params));
                }
                out
            }
            (None, Some(id)) => answered(open, id.as_str().unwrap_or_default(), line),
            _ => Vec::new(),
        }
    }

    fn earlier(&self, home: &Path, _folder: &Path, conversation: &str) -> Vec<Heard> {
        let file = record_of(home, conversation);
        let events = file.map(|f| events_in(&f, TAIL_BYTES)).unwrap_or_default();
        let said = |event| match event {
            Event::Said(text) => Some(Heard::Said(shown_text(&text))),
            Event::Reply { text, .. } => Some(Heard::Answer(shown_text(&text))),
            _ => None,
        };
        events.into_iter().filter_map(said).collect()
    }

    fn named(&self, program: Option<&str>, args: &[String]) -> Option<String> {
        OPTIONS.read(program, args)?.named
    }

    fn latest(&self, home: &Path, folder: &Path) -> Vec<Latest> {
        let written = |file: PathBuf| Some((std::fs::metadata(&file).ok()?.modified().ok()?, file));
        let mut all: Vec<(SystemTime, PathBuf)> =
            super::files(home).into_iter().filter_map(written).collect();
        all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let here = all.into_iter().take(200).filter_map(|(at, file)| {
            let id = conversation_in(&file, folder)?;
            let written_ms = since_1970(at);
            Some(Latest {
                written_ms,
                ..end_of(id, &file)
            })
        });
        here.take(LOOKED_THROUGH).collect()
    }

    fn has(&self, home: &Path, conversation: &str) -> bool {
        is_id(conversation) && record_of(home, conversation).is_some()
    }

    fn afresh(&self, program: Option<&str>, args: &[String]) -> Option<Vec<String>> {
        OPTIONS.afresh(program, args)
    }
}

/// What its two settings come to. One that only reads and asks nothing is no plan that its person
/// chose, so it asks.
fn held(asks: &str, may: &str) -> ChatMode {
    match (asks, may) {
        ("never", "danger-full-access") => ChatMode::All,
        ("never" | "on-request" | "on-failure", "workspace-write" | "danger-full-access") => {
            ChatMode::Auto
        }
        _ => ChatMode::Ask,
    }
}

fn record_of(home: &Path, conversation: &str) -> Option<PathBuf> {
    let end = format!("-{conversation}.jsonl");
    let mut files = super::files(home).into_iter();
    files.find(|f| f.to_string_lossy().ends_with(&end))
}

fn is_id(text: &str) -> bool {
    crate::tools::claude::resume::is_id(text)
}

fn answered(open: &Open, id: &str, line: &Value) -> Vec<Heard> {
    let failed = line.get("error");
    let begins = |mode| Heard::Begins {
        conversation: open.conversation.clone(),
        mode,
    };
    match id {
        HELLO | LOAD if failed.is_some() => vec![begins(None)],
        HELLO => {
            let mut params = json!({
                "threadId": open.conversation,
                "cwd": open.folder,
                "approvalPolicy": approval(ChatMode::Ask),
                "approvalsReviewer": "user",
                "sandbox": "workspace-write",
                "excludeTurns": true,
            });
            if let Some(model) = &open.model {
                params["model"] = json!(model);
            }
            let load = asks(LOAD, "thread/resume", params);
            vec![
                Heard::Tell(json!({"method": "initialized"}).to_string()),
                Heard::Tell(load),
            ]
        }
        LOAD => {
            let now = &line["result"];
            let asks = now["approvalPolicy"] == approval(ChatMode::Ask)
                && now["approvalsReviewer"] == "user"
                && now["sandbox"]["type"] == sandbox(ChatMode::Ask)["type"]
                && now["thread"]["id"] == open.conversation.as_str();
            match asks {
                true => vec![
                    begins(Some(ChatMode::Ask)),
                    Heard::Tell(asks_for_models()),
                    Heard::Ready,
                ],
                false => vec![begins(None)],
            }
        }
        MODELS => {
            let all = line.pointer("/result/data").and_then(Value::as_array);
            let all = all.into_iter().flatten();
            let all = all.map(|one| (&one["model"], &one["displayName"]));
            vec![Heard::Models(chat::models(all))]
        }
        // The turn did not even begin.
        TURN => failed
            .map(|e| Heard::Over(Some(words(&e["message"]))))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

fn asks_for_models() -> String {
    asks(MODELS, "model/list", json!({}))
}

fn words(text: &Value) -> String {
    shown_text(text.as_str().unwrap_or("error"))
}

fn told(method: &str, params: &Value) -> Vec<Heard> {
    let item = &params["item"];
    let id = || item["id"].as_str().unwrap_or_default().to_owned();
    let is_step = about(item).is_some();
    match method {
        "item/agentMessage/delta" => {
            let more = params["delta"].as_str().unwrap_or_default();
            vec![Heard::More(shown_text(more))]
        }
        "item/started" => {
            let step = about(item).map(|about| Heard::Step {
                id: id(),
                name: shown_text(item["type"].as_str().unwrap_or_default()),
                about,
            });
            step.into_iter().collect()
        }
        "item/completed" if item["type"] == "agentMessage" => {
            let text = shown_text(item["text"].as_str().unwrap_or_default());
            let some = !text.trim().is_empty();
            some.then_some(Heard::Answer(text)).into_iter().collect()
        }
        "item/completed" if is_step => {
            let failed = matches!(item["status"].as_str(), Some("failed" | "declined"));
            vec![Heard::StepDone { id: id(), failed }]
        }
        "turn/started" => {
            let turn = params["turn"]["id"].as_str().map(str::to_owned);
            turn.map(Heard::Turn).into_iter().collect()
        }
        "serverRequest/resolved" => vec![Heard::Withdrawn(params["requestId"].to_string())],
        "turn/completed" => {
            let error = &params["turn"]["error"];
            vec![Heard::Over(
                (!error.is_null()).then(|| words(&error["message"])),
            )]
        }
        _ => Vec::new(),
    }
}

/// On one row what a step is about; `None` for what is no step.
fn about(item: &Value) -> Option<String> {
    let text = match item["type"].as_str()? {
        "commandExecution" => item["command"].as_str()?.to_owned(),
        "fileChange" => {
            let paths = item["changes"].as_array()?.iter();
            paths
                .filter_map(|c| c["path"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
        "mcpToolCall" | "dynamicToolCall" => item["tool"].as_str().unwrap_or_default().to_owned(),
        "webSearch" => item["query"].as_str().unwrap_or_default().to_owned(),
        _ => return None,
    };
    let text = shown_text(&text);
    Some(
        text.lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(MOST_ABOUT)
            .collect(),
    )
}

/// The question about files only names the step; what it changes was said before.
fn will(item: &Value) -> Option<Heard> {
    let changes = item["changes"]
        .as_array()
        .filter(|_| item["type"] == "fileChange")?;
    let parts = changes.iter().flat_map(|change| {
        let parts = change.as_object().into_iter().flatten();
        parts.map(|(name, value)| (name.as_str(), value))
    });
    Some(Heard::Will {
        id: item["id"].as_str()?.to_owned(),
        seen: Seen::of(parts),
    })
}

fn asked(method: &str, id: &Value, line: &Value) -> Heard {
    /// Only for programs.
    const INNER: [&str; 9] = [
        "threadId",
        "turnId",
        "itemId",
        "approvalId",
        "startedAtMs",
        "environmentId",
        "availableDecisions",
        "commandActions",
        "proposedExecpolicyAmendment",
    ];
    let files = match method {
        "item/commandExecution/requestApproval" => false,
        "item/fileChange/requestApproval" => true,
        _ => return Heard::Unknown(id.to_string()),
    };
    let params = &line["params"];
    let values = params.as_object().into_iter().flatten();
    // Another kind than a command, such as text for one that runs, is said.
    let plain = |name: &str, v: &Value| v.is_null() || (name == "kind" && v == "command");
    let values = values.filter(|(name, v)| !INNER.contains(&name.as_str()) && !plain(name, v));
    let seen = Seen::of(values.map(|(name, value)| (name.as_str(), value)));
    let can = params["availableDecisions"].as_array();
    let once = can.is_none_or(|can| can.iter().any(|d| d == "accept"));
    // With a folder it asks for more than this one change.
    let says = match files {
        true => params["grantRoot"].is_null(),
        false => params["command"].is_string(),
    };
    Heard::Asks(Asking {
        id: id.to_string(),
        step: if files {
            "fileChange"
        } else {
            "commandExecution"
        }
        .to_owned(),
        fields: seen.fields,
        whole: seen.whole && once && says,
        of: files.then(|| params["itemId"].as_str().unwrap_or_default().to_owned()),
        input: line.clone(),
        personal: false,
    })
}

fn lines_in(file: &Path, most: u64) -> Vec<Value> {
    let long = std::fs::metadata(file).map_or(0, |m| m.len());
    let bytes = read_from(file, long.saturating_sub(most)).unwrap_or_default();
    let lines = bytes.split(|b| *b == b'\n');
    lines
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect()
}

fn events_in(file: &Path, most: u64) -> Vec<Event> {
    let lines = lines_in(file, most);
    lines.iter().filter_map(super::event).collect()
}

/// The conversation of a record, if a person has it in `folder`: that of a subagent has another
/// source.
fn conversation_in(file: &Path, folder: &Path) -> Option<String> {
    let mut first = Vec::new();
    let mut file = BufReader::new(std::fs::File::open(file).ok()?);
    file.read_until(b'\n', &mut first).ok()?;
    let first: Value = serde_json::from_slice(&first).ok()?;
    let about = first
        .get("payload")
        .filter(|_| first["type"] == "session_meta")?;
    let id = about["id"].as_str().filter(|id| is_id(id))?;
    let here = same_folder(Path::new(about["cwd"].as_str()?), folder);
    (here && about["source"].is_string()).then(|| id.to_owned())
}

fn end_of(conversation: String, file: &Path) -> Latest {
    let mut latest = Latest {
        conversation,
        ..Latest::default()
    };
    for event in events_in(file, END_BYTES) {
        match event {
            Event::Said(text) => (latest.said, latest.answer) = (text, String::new()),
            Event::Reply { text, .. } if !text.trim().is_empty() => latest.answer = text,
            _ => {}
        }
    }
    latest
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::tools::codex::Codex;

    const ID: &str = "01a2d0bc-f1b6-74f2-a9ff-e94f59176d35";

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn open() -> Open {
        Open {
            conversation: ID.into(),
            folder: "/shop".into(),
            model: None,
        }
    }

    fn hears(line: Value) -> Vec<Heard> {
        Codex.hears(&open(), &line)
    }

    fn note(method: &str, mut params: Value) -> Vec<Heard> {
        params["threadId"] = json!(ID);
        hears(json!({"method": method, "params": params}))
    }

    /// AC-3, M-6, M-7.
    #[test]
    fn the_lines_there_and_back() {
        let given = words("--no-alt-screen -m gpt --sandbox danger-full-access -- fix it");
        let line = Codex.line("/bin/codex", &given, ID).unwrap();
        assert_eq!(
            (line.args, line.model.as_deref()),
            (words("app-server"), Some("gpt"))
        );
        let back = Codex
            .back(Some("/bin/codex"), &given, ID)
            .unwrap()
            .join(" ");
        assert_eq!(
            back,
            format!("resume {ID} --no-alt-screen -m gpt --sandbox danger-full-access")
        );
        let again = Codex
            .back(Some("/bin/codex"), &words(&back), ID)
            .unwrap()
            .join(" ");
        assert_eq!(again, back);
        assert_eq!(
            Codex.named(Some("/bin/codex"), &words(&back)).as_deref(),
            Some(ID)
        );
        for strange in ["exec x", "-c a=b", "--profile x", "resume", "resume --last"] {
            assert!(
                Codex.line("/bin/codex", &words(strange), ID).is_none(),
                "{strange}"
            );
        }
        // It asks, or can only read, unless its person wants it otherwise.
        for (mode, asks, sandbox) in [
            (ChatMode::Ask, "untrusted", "workspaceWrite"),
            (ChatMode::Plan, "never", "readOnly"),
            (ChatMode::Auto, "on-request", "workspaceWrite"),
            (ChatMode::All, "never", "dangerFullAccess"),
        ] {
            let said: Value = serde_json::from_str(&Codex.says(&open(), "x", mode)).unwrap();
            let said = &said["params"];
            assert_eq!(said["approvalPolicy"], asks);
            assert_eq!(said["sandboxPolicy"]["type"], sandbox);
            assert_eq!(said["approvalsReviewer"], "user");
        }
    }

    /// AC-3: only when it says itself that it asks.
    #[test]
    fn it_begins_only_when_it_asks() {
        let begin = hears(json!({"id": HELLO, "result": {}}));
        assert!(
            matches!(&begin[1], Heard::Tell(line) if line.contains("thread/resume") && line.contains("untrusted"))
        );
        let now = json!({"thread": {"id": ID}, "approvalPolicy": "untrusted", "approvalsReviewer": "user", "sandbox": {"type": "workspaceWrite"}});
        let begun = hears(json!({"id": LOAD, "result": now}));
        assert!(matches!(&begun[1], Heard::Tell(line) if line.contains("model/list")));
        assert_eq!(begun[2], Heard::Ready);
        let all = json!({"data": [{"id": "x", "model": "gpt", "displayName": "GPT"}]});
        let (id, name) = ("gpt".to_owned(), "GPT".to_owned());
        assert_eq!(
            hears(json!({"id": MODELS, "result": all})),
            [Heard::Models(vec![weavr_types::ChatModel { id, name }])]
        );
        for (key, other) in [
            ("approvalPolicy", json!("never")),
            ("approvalsReviewer", json!("auto_review")),
            ("sandbox", json!({"type": "dangerFullAccess"})),
        ] {
            let mut now = now.clone();
            now[key] = other;
            let begun = hears(json!({"id": LOAD, "result": now}));
            assert!(
                matches!(&begun[..], [Heard::Begins { mode: None, .. }]),
                "{key}"
            );
        }
    }

    /// `session-22`, S-2, S-6.
    #[test]
    fn it_is_told_which_turn_to_stop_and_says_what_it_may() {
        let begun = note("turn/started", json!({"turn": {"id": "t1"}}));
        assert_eq!(begun, [Heard::Turn("t1".into())]);
        assert_eq!(Codex.stops(&open(), None), None);
        let stop: Value = serde_json::from_str(&Codex.stops(&open(), Some("t1")).unwrap()).unwrap();
        assert_eq!(stop["method"], "turn/interrupt");
        assert_eq!(stop["params"], json!({"threadId": ID, "turnId": "t1"}));

        let home = tempfile::tempdir().unwrap();
        let may = |args: &str| {
            let line = (Some("/bin/codex"), &words(args)[..]);
            Codex.may_there(home.path(), line, Path::new("/iş"), ID)
        };
        assert_eq!(may(""), None);
        for (args, mode) in [
            ("--dangerously-bypass-approvals-and-sandbox", ChatMode::All),
            ("-a never --sandbox=danger-full-access", ChatMode::All),
            ("-a on-request", ChatMode::Auto),
            ("-a never -s read-only", ChatMode::Ask),
            ("--ask-for-approval=untrusted", ChatMode::Ask),
        ] {
            assert_eq!(may(args), Some(mode), "{args}");
        }
    }

    /// AC-1, as Codex said it.
    #[test]
    fn a_turn_becomes_the_right_events() {
        assert_eq!(
            note("item/agentMessage/delta", json!({"delta": "ş"})),
            [Heard::More("ş".into())]
        );
        let item = |status: &str| json!({"item": {"type": "commandExecution", "id": "e", "command": "ls", "status": status}});
        assert_eq!(
            note("item/started", item("inProgress")),
            [Heard::Step {
                id: "e".into(),
                name: "commandExecution".into(),
                about: "ls".into()
            }]
        );
        assert_eq!(
            note("item/completed", item("declined")),
            [Heard::StepDone {
                id: "e".into(),
                failed: true
            }]
        );
        assert_eq!(
            note("item/completed", item("completed")),
            [Heard::StepDone {
                id: "e".into(),
                failed: false
            }]
        );
        assert_eq!(
            note(
                "item/completed",
                json!({"item": {"type": "agentMessage", "text": "tamam"}})
            ),
            [Heard::Answer("tamam".into())]
        );
        assert_eq!(
            note("turn/completed", json!({"turn": {"error": null}})),
            [Heard::Over(None)]
        );
        assert_eq!(
            note(
                "turn/completed",
                json!({"turn": {"error": {"message": "full"}}})
            ),
            [Heard::Over(Some("full".into()))]
        );
        assert_eq!(
            hears(json!({"method": "turn/completed", "params": {"threadId": "other", "turn": {}}})),
            []
        );
        assert_eq!(note("thread/tokenUsage/updated", json!({})), []);
        assert_eq!(
            hears(json!({"id": 4, "method": "item/tool/requestUserInput", "params": {}})),
            [Heard::Unknown("4".into())]
        );
    }

    /// AC-4.
    #[test]
    fn a_question_shows_what_it_is_about() {
        let asked = |method: &str, params: Value| match hears(
            json!({"id": 0, "method": method, "params": params}),
        )
        .remove(0)
        {
            Heard::Asks(asking) => asking,
            other => panic!("{other:?}"),
        };
        let command = "item/commandExecution/requestApproval";
        let params = json!({"command": "echo otter", "kind": "command", "cwd": "/shop", "itemId": "e", "threadId": ID, "availableDecisions": ["accept", "cancel"]});
        let asking = asked(command, params.clone());
        assert!(asking.whole && asking.of.is_none());
        assert_eq!(
            asking
                .fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["command", "cwd"]
        );
        assert_eq!(
            Codex.answers(&asking, true),
            r#"{"id":0,"result":{"decision":"accept"}}"#
        );
        assert_eq!(
            Codex.answers(&asking, false),
            r#"{"id":0,"result":{"decision":"decline"}}"#
        );
        assert!(!asked(command, json!({"cwd": "/shop"})).whole);
        let mut never = params;
        never["availableDecisions"] = json!(["cancel"]);
        assert!(!asked(command, never).whole);
        let files = "item/fileChange/requestApproval";
        assert_eq!(
            asked(files, json!({"itemId": "f"})).of.as_deref(),
            Some("f")
        );
        assert!(!asked(files, json!({"itemId": "f", "grantRoot": "/"})).whole);
        let change = json!({"item": {"type": "fileChange", "id": "f", "changes": [{"path": "a.rs", "kind": {"type": "add"}, "diff": "+x"}]}});
        let heard = note("item/started", change);
        assert!(
            matches!(&heard[0], Heard::Will { id, seen } if id == "f" && seen.whole && seen.fields.iter().any(|f| f.text == "+x"))
        );
    }

    #[test]
    fn the_end_of_a_conversation_of_the_folder_is_read() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("r.jsonl");
        let item = |kind: &str, text: &str| {
            json!({"type": "event_msg", "payload": {"type": "item_completed", "item": {"type": kind, "id": "1", "content": [{"type": "text", "text": text}]}}}).to_string()
        };
        let meta = |source: Value| {
            json!({"type": "session_meta", "payload": {"id": ID, "cwd": "/shop", "source": source}})
                .to_string()
        };
        let lines = |source| {
            [
                meta(source),
                item("UserMessage", "selam"),
                item("AgentMessage", "Merhaba ş"),
            ]
            .join("\n")
        };
        std::fs::write(&file, lines(json!("cli"))).unwrap();
        assert_eq!(
            conversation_in(&file, Path::new("/shop")).as_deref(),
            Some(ID)
        );
        assert_eq!(conversation_in(&file, Path::new("/other")), None);
        let end = end_of(ID.into(), &file);
        assert_eq!(
            (end.said.as_str(), end.answer.as_str()),
            ("selam", "Merhaba ş")
        );
        std::fs::write(&file, lines(json!({"subagent": {}}))).unwrap();
        assert_eq!(conversation_in(&file, Path::new("/shop")), None);
    }
}
