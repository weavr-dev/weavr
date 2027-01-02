//! Claude Code through pipes. Tried with 2.1.358 on 2026-12-31 (`session-16`, 4).

use std::path::Path;

use serde_json::{Value, json};
use weavr_types::{ChatMode, Continues, UsageLimit, shown_text, tool_in};

use super::resume::for_a_chat;
use super::status_line::with_status_line;
use crate::Provider;
use crate::chat::{self, Asking, ChatLine, Heard, Open, Seen, Speaks};
use crate::command_line::{Direct, directly};
use crate::record::{TAIL_BYTES, read_from};
use crate::usage::percent;

/// C-6, AC-7: what lets it do things unasked does not come along.
const LEFT_OUT: [&str; 2] = [
    "--allow-dangerously-skip-permissions",
    "--dangerously-skip-permissions",
];

const MOST_ABOUT: usize = 200;

/// The ids of what it is asked; its answers name them.
const HELLO: &str = "weavr-hello";
const MODE: &str = "weavr-mode";
const MODEL: &str = "weavr-model";
const STOP: &str = "weavr-stop";

impl Speaks for super::Claude {
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine> {
        let (Provider::ClaudeCode, before) = tool_in(Some(program), args)? else {
            return None;
        };
        if !super::resume::is_id(conversation) {
            return None;
        }
        let Direct {
            program: start,
            args: mut own,
            sets,
        } = directly(Provider::ClaudeCode, program, args, before)?;
        let args = with_status_line(Some(program), args, None);
        let kept = for_a_chat(Some(program), &args)?;
        let mut kept = kept.into_iter();
        while let Some(word) = kept.next() {
            if word == "--permission-mode" {
                kept.next();
            } else if !word.starts_with("--permission-mode=") && !LEFT_OUT.contains(&word.as_str())
            {
                own.push(word);
            }
        }
        own.extend(super::owned(&[
            "--print",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-prompt-tool=stdio",
            "--permission-mode",
            "default",
            "--resume",
            conversation,
        ]));
        Some(ChatLine {
            program: start,
            args: own,
            sets,
            ..ChatLine::default()
        })
    }

    fn back(&self, program: Option<&str>, args: &[String], id: &str) -> Option<Vec<String>> {
        super::resume::continuing(program, args, Some(id), Continues::Yes)
    }

    fn modes(&self) -> &'static [ChatMode] {
        &[
            ChatMode::Ask,
            ChatMode::Edits,
            ChatMode::Plan,
            ChatMode::Auto,
        ]
    }

    fn greets(&self) -> String {
        asks(HELLO, json!({"subtype": "initialize", "hooks": null}))
    }

    fn says(&self, _open: &Open, text: &str, _mode: ChatMode) -> String {
        let content = json!([{"type": "text", "text": text}]);
        let message = json!({"role": "user", "content": content});
        json!({"type": "user", "message": message, "parent_tool_use_id": null}).to_string()
    }

    fn answers(&self, asked: &Asking, yes: bool) -> String {
        let answer = match yes {
            true => json!({"behavior": "allow", "updatedInput": asked.input}),
            // For the agent, not for the person, so not in the catalog.
            false => json!({"behavior": "deny", "message": "The person said no."}),
        };
        let response = json!({"subtype": "success", "request_id": asked.id, "response": answer});
        json!({"type": "control_response", "response": response}).to_string()
    }

    fn cannot(&self, id: &str) -> String {
        let response = json!({"subtype": "error", "request_id": id, "error": "not supported"});
        json!({"type": "control_response", "response": response}).to_string()
    }

    fn mode(&self, _open: &Open, mode: ChatMode) -> Option<String> {
        let name = MODES
            .iter()
            .find(|(m, _)| *m == mode)
            .map(|(_, name)| *name);
        let set = json!({"subtype": "set_permission_mode", "mode": name});
        Some(asks(MODE, set))
    }

    fn model(&self, _open: &Open, model: &str) -> Option<String> {
        Some(asks(MODEL, json!({"subtype": "set_model", "model": model})))
    }

    fn stops(&self, _open: &Open, _turn: Option<&str>) -> Option<String> {
        Some(asks(STOP, json!({"subtype": "interrupt"})))
    }

    fn may_there(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        folder: &Path,
        conversation: &str,
    ) -> Option<ChatMode> {
        let claude = crate::claude_dir_of(home, program, args);
        let lines = lines_in(&claude, folder, conversation);
        // The newest one: it is changed with a key, and written down with each message.
        lines.iter().rev().find_map(|line| {
            let name = line["permissionMode"].as_str()?;
            Some(match name {
                "bypassPermissions" => ChatMode::All,
                _ => mode_named(Some(name)).unwrap_or_default(),
            })
        })
    }

    fn hears(&self, _open: &Open, line: &Value) -> Vec<Heard> {
        // A subagent speaks to the agent, not to the person.
        if line
            .get("parent_tool_use_id")
            .is_some_and(|of| !of.is_null())
        {
            return Vec::new();
        }
        let text = |at: &str| line.pointer(at).and_then(Value::as_str);
        let id = || text("/request_id").unwrap_or_default().to_owned();
        match text("/type") {
            Some("stream_event") => text("/event/delta/text")
                .filter(|_| text("/event/delta/type") == Some("text_delta"))
                .map(|more| Heard::More(shown_text(more)))
                .into_iter()
                .collect(),
            Some("assistant" | "user") => pieces(line).into_iter().filter(not_said).collect(),
            Some("control_response") if text("/response/request_id") == Some(HELLO) => {
                if text("/response/subtype") != Some("success") {
                    return Vec::new();
                }
                let listed = |name: &str| line["response"]["response"][name].as_array();
                let all = listed("commands").into_iter().flatten();
                let all = all.map(|one| (&one["name"], &one["description"], &one["argumentHint"]));
                let models = listed("models").into_iter().flatten();
                let models = models.map(|one| (&one["value"], &one["displayName"]));
                vec![
                    Heard::Commands(chat::commands(all)),
                    Heard::Models(chat::models(models)),
                    Heard::Ready,
                ]
            }
            Some("control_response") if text("/response/request_id") == Some(MODE) => {
                let mode = mode_named(text("/response/response/mode"));
                mode.map(Heard::Mode).into_iter().collect()
            }
            Some("system") if text("/subtype") == Some("init") => {
                vec![Heard::Begins {
                    conversation: text("/session_id").unwrap_or_default().to_owned(),
                    mode: mode_named(text("/permissionMode")),
                }]
            }
            Some("control_request") if text("/request/subtype") == Some("can_use_tool") => {
                vec![Heard::Asks(asking(line, id()))]
            }
            Some("control_request") => vec![Heard::Unknown(id())],
            Some("control_cancel_request") => vec![Heard::Withdrawn(id())],
            Some("rate_limit_event") => limits(line).map(Heard::Limits).into_iter().collect(),
            Some("result") => {
                let failed = line.get("is_error").and_then(Value::as_bool) == Some(true);
                let why = text("/result").or(text("/subtype")).unwrap_or_default();
                vec![Heard::Over(failed.then(|| shown_text(why)))]
            }
            _ => Vec::new(),
        }
    }

    fn earlier(&self, home: &Path, folder: &Path, conversation: &str) -> Vec<Heard> {
        earlier_in(&crate::claude_dir(home), folder, conversation)
    }

    fn earlier_with(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        folder: &Path,
        conversation: &str,
    ) -> Vec<Heard> {
        let claude = crate::claude_dir_of(home, program, args);
        earlier_in(&claude, folder, conversation)
    }
}

fn earlier_in(claude: &Path, folder: &Path, conversation: &str) -> Vec<Heard> {
    let lines = lines_in(claude, folder, conversation);
    lines.iter().flat_map(pieces).collect()
}

/// The end of the record, without what was said to or by somebody else.
fn lines_in(claude: &Path, folder: &Path, conversation: &str) -> Vec<Value> {
    if !super::resume::is_id(conversation) {
        return Vec::new();
    }
    let name = format!("{conversation}.jsonl");
    let file = super::folders::claude_project_dir_in(claude, folder).join(name);
    let long = std::fs::metadata(&file).map_or(0, |m| m.len());
    let bytes = read_from(&file, long.saturating_sub(TAIL_BYTES)).unwrap_or_default();
    // The first line of a long record and the last one of any may be cut.
    let lines = bytes.split(|b| *b == b'\n');
    let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    let own = |l: &Value| l["isSidechain"] != true && l["isMeta"] != true && !is_a_note(l);
    lines.filter(own).collect()
}

const MODES: [(ChatMode, &str); 4] = [
    (ChatMode::Ask, "default"),
    (ChatMode::Edits, "acceptEdits"),
    (ChatMode::Plan, "plan"),
    (ChatMode::Auto, "auto"),
];

/// With these it does not ask for permission but for what its person thinks.
const PERSONAL: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

fn mode_named(name: Option<&str>) -> Option<ChatMode> {
    let known = MODES.iter().find(|(_, known)| Some(*known) == name);
    known.map(|(mode, _)| *mode)
}

fn asks(id: &str, request: Value) -> String {
    json!({"type": "control_request", "request_id": id, "request": request}).to_string()
}

/// While it runs it repeats nothing of the person but what a program put in: that is no news.
fn not_said(heard: &Heard) -> bool {
    !matches!(heard, Heard::Said(_))
}

/// Whether Claude Code wrote this to its agent by itself: that work in the background is done, or
/// what a long conversation was about, or that the person stopped it. In the record it stands as if
/// the person had said it.
fn is_a_note(line: &Value) -> bool {
    let content = &line["message"]["content"];
    let text = content.as_str().or(content[0]["text"].as_str());
    let text = text.unwrap_or_default().trim();
    let stopped = [
        "[Request interrupted by user]",
        "[Request interrupted by user for tool use]",
    ];
    line["isCompactSummary"] == true
        || line["promptSource"] == "system"
        || line["origin"]["kind"] == "task-notification"
        || text.starts_with("<task-notification>") && text.ends_with("</task-notification>")
        || stopped.contains(&text)
}

/// What is in one message, whether it was said now or stands in the record.
fn pieces(line: &Value) -> Vec<Heard> {
    let person = line["type"] == "user";
    if !person && line["type"] != "assistant" {
        return Vec::new();
    }
    let said = |text: &str| {
        let text = shown_text(text);
        match person {
            _ if text.trim().is_empty() => None,
            true => Some(Heard::Said(text)),
            false => Some(Heard::Answer(text)),
        }
    };
    let content = &line["message"]["content"];
    if let Some(text) = content.as_str() {
        return said(text).into_iter().collect();
    }
    let string = |block: &Value, name: &str| {
        let text = block.get(name).and_then(Value::as_str);
        text.unwrap_or_default().to_owned()
    };
    let of = |block: &Value| match block["type"].as_str()? {
        "text" => said(block["text"].as_str()?),
        "tool_use" => Some(Heard::Step {
            id: string(block, "id"),
            name: shown_text(&string(block, "name")),
            about: about(&block["input"]),
        }),
        "tool_result" => Some(Heard::StepDone {
            id: string(block, "tool_use_id"),
            failed: block["is_error"] == true,
        }),
        _ => None,
    };
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(of)
        .collect()
}

/// The value that says best what a step is about, on one row.
fn about(input: &Value) -> String {
    let named = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "description",
    ];
    let mut named = named.iter().filter_map(|name| input.get(name)?.as_str());
    let text = shown_text(named.next().unwrap_or_default());
    let row = text.lines().next().unwrap_or_default();
    row.chars().take(MOST_ABOUT).collect()
}

fn asking(line: &Value, id: String) -> Asking {
    let request = &line["request"];
    let input = request.get("input").cloned().unwrap_or(Value::Null);
    let values = input.as_object().into_iter().flatten();
    let seen = Seen::of(values.map(|(name, value)| (name.as_str(), value)));
    let name = request["tool_name"].as_str().unwrap_or_default();
    let step = shown_text(name);
    Asking {
        id,
        whole: seen.whole && input.is_object() && step == name,
        personal: PERSONAL.contains(&name),
        step,
        fields: seen.fields,
        of: None,
        input,
    }
}

fn limits(line: &Value) -> Option<Vec<UsageLimit>> {
    let windows = line.pointer("/rate_limit_info/unifiedWindows")?;
    let of = |(name, mins): (&str, u32)| {
        let window = windows.get(name)?;
        let renews = window.get("resetsAt").and_then(Value::as_i64);
        Some(UsageLimit {
            window_mins: Some(mins),
            about: None,
            used_percent: percent(window.get("utilization")?.as_f64()? * 100.),
            renews_at_ms: renews.and_then(|secs| secs.checked_mul(1000)),
        })
    };
    let all: Vec<_> = [("five_hour", 300), ("seven_day", 10_080)]
        .into_iter()
        .filter_map(of)
        .collect();
    (!all.is_empty()).then_some(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_types::{ChatCommand, ChatField, ChatModel};

    use super::*;
    use crate::tools::claude::Claude;

    const ID: &str = "11111111-2222-4333-8444-555555555555";

    fn open() -> Open {
        Open {
            conversation: ID.into(),
            folder: "/shop".into(),
            model: None,
        }
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn hears(line: &str) -> Vec<Heard> {
        Claude.hears(&open(), &serde_json::from_str(line).unwrap())
    }

    fn told(line: String) -> Value {
        assert!(!line.contains('\n'), "one line");
        serde_json::from_str(&line).unwrap()
    }

    /// What Claude Code writes to its agent by itself stands in the record as a person's words do,
    /// and nobody typed it.
    #[test]
    fn its_own_notes_are_no_words_of_the_person() {
        let home = tempfile::tempdir().unwrap();
        let folder = Path::new("/home/elif/mağaza");
        let place =
            super::super::folders::claude_project_dir_in(&crate::claude_dir(home.path()), folder);
        std::fs::create_dir_all(&place).unwrap();
        let note = "<task-notification>\n<status>completed</status>\n</task-notification>";
        let said =
            |text: &str| json!({"type": "user", "message": {"role": "user", "content": text}});
        let with = |mut line: Value, name: &str, value: Value| {
            line[name] = value;
            line
        };
        let lines = [
            with(said("İlk işi başlat"), "origin", json!({"kind": "human"})),
            with(said(note), "origin", json!({"kind": "task-notification"})),
            with(said(note), "promptSource", json!("system")),
            // An earlier version marked nothing.
            said(note),
            json!({"type": "user", "message": {"role": "user",
                "content": [{"type": "text", "text": "[Request interrupted by user]"}]}}),
            with(
                said("Özet: şunlar yapıldı"),
                "isCompactSummary",
                json!(true),
            ),
            with(
                said("<task-notification> ne demek?"),
                "promptSource",
                json!("sdk"),
            ),
        ];
        let lines: Vec<_> = lines.iter().map(Value::to_string).collect();
        std::fs::write(place.join(format!("{ID}.jsonl")), lines.join("\n")).unwrap();
        let words = ["İlk işi başlat", "<task-notification> ne demek?"];
        let words = words.map(|text| Heard::Said(text.to_owned()));
        assert_eq!(Claude.earlier(home.path(), folder, ID), words);
    }

    /// AC-7.
    #[test]
    fn the_line_never_lets_it_do_things_unasked() {
        let line = |args: &str| Claude.line("/bin/claude", &words(args), ID).map(|l| l.args);
        for given in [
            "",
            "--dangerously-skip-permissions",
            "--allow-dangerously-skip-permissions --permission-mode bypassPermissions",
            "--permission-mode=bypassPermissions --model opus",
            "--session-id 11111111-2222-4333-8444-666666666666 --settings /x/claude-status-line.json",
        ] {
            let args = line(given).unwrap();
            assert!(
                !args
                    .iter()
                    .any(|a| a.contains("skip-permissions") || a.contains("bypass")),
                "{args:?}"
            );
            let modes: Vec<_> = args
                .windows(2)
                .filter(|w| w[0] == "--permission-mode")
                .collect();
            assert_eq!(modes.len(), 1);
            assert_eq!(modes[0][1], "default");
            assert!(args.windows(2).any(|w| w == ["--resume", ID]), "{args:?}");
            assert!(args.contains(&"--permission-prompt-tool=stdio".to_owned()));
            assert!(
                !args
                    .iter()
                    .any(|a| a == "--session-id" || a.contains("status-line")),
                "{args:?}"
            );
        }
        let args = line("--model opus --settings mine.json -- fix it").unwrap();
        assert!(
            args.windows(2).any(|w| w == ["--model", "opus"])
                && args.contains(&"mine.json".to_owned())
        );
        assert!(
            !args.contains(&"fix".to_owned()),
            "a task is not done twice"
        );
        // Not everything on it is known, or it is no conversation in a terminal.
        for strange in [
            "mcp list",
            "-p hello",
            "--new-option",
            "--new-option=x",
            "--permission-prompts none",
            "--no-session-persistence",
        ] {
            assert_eq!(line(strange), None, "{strange}");
        }
        assert_eq!(Claude.line("/bin/codex", &[], ID), None);
        assert_eq!(Claude.line("/bin/claude", &[], "no id; rm"), None);
        let env = Claude
            .line("env", &words("CLAUDE_CONFIG_DIR=/x /bin/claude"), ID)
            .unwrap();
        assert_eq!(env.program, Path::new("/bin/claude"));
        assert_eq!(
            env.sets,
            [("CLAUDE_CONFIG_DIR".to_owned(), "/x".to_owned())]
        );
        assert!(
            Claude.line("env", &words("=x /bin/claude"), ID).is_none(),
            "a variable needs a name"
        );
    }

    /// What the person set for the agent comes along; what only a terminal has does not, and what
    /// was allowed beforehand is asked for again (C-6).
    #[test]
    fn a_line_with_more_on_it_is_taken_apart() {
        let line = |args: &str| Claude.line("/bin/claude", &words(args), ID).unwrap().args;
        let given = "--name api --model opus --effort high --remote-control api";
        let args = line(given).join(" ");
        assert!(
            args.starts_with("--name api --model opus --effort high --print"),
            "{args}"
        );
        let given = "--add-dir ../a ../b --allowedTools Bash Edit --disallowedTools WebFetch --debug api --tools Read";
        let args = line(given).join(" ");
        let kept = "--add-dir ../a ../b --disallowedTools WebFetch --tools Read --print";
        assert!(args.starts_with(kept), "{args}");
        // `--print` comes after an option that takes several values.
        let args = line("--remote-control --mcp-config=x.json --allowed-tools=Bash");
        assert!(
            args.join(" ").starts_with("--mcp-config=x.json --print"),
            "{args:?}"
        );
    }

    #[test]
    fn what_it_is_told_is_one_line() {
        assert_eq!(told(Claude.greets())["request"]["subtype"], "initialize");
        let said = told(Claude.says(&open(), "iki\nsatır \"ş\"", ChatMode::Ask));
        assert_eq!(said["message"]["content"][0]["text"], "iki\nsatır \"ş\"");
        for (mode, name) in [
            (ChatMode::Ask, "default"),
            (ChatMode::Edits, "acceptEdits"),
            (ChatMode::Plan, "plan"),
            (ChatMode::Auto, "auto"),
        ] {
            assert_eq!(
                told(Claude.mode(&open(), mode).unwrap())["request"]["mode"],
                name
            );
        }
        let model = told(Claude.model(&open(), "opus").unwrap());
        assert_eq!(
            model["request"],
            json!({"subtype": "set_model", "model": "opus"})
        );
        let stop = told(Claude.stops(&open(), None).unwrap());
        assert_eq!(stop["request"]["subtype"], "interrupt");
        let asked = Asking {
            id: "q1".into(),
            step: "Bash".into(),
            fields: Vec::new(),
            whole: true,
            of: None,
            input: json!({"command": "ls"}),
            personal: false,
        };
        let yes = told(Claude.answers(&asked, true));
        assert_eq!(yes["response"]["request_id"], "q1");
        assert_eq!(
            yes["response"]["response"],
            json!({"behavior": "allow", "updatedInput": {"command": "ls"}})
        );
        assert_eq!(
            told(Claude.answers(&asked, false))["response"]["response"]["behavior"],
            "deny"
        );
        assert_eq!(told(Claude.cannot("q2"))["response"]["subtype"], "error");
    }

    /// `session-22`, S-2: what held in the terminal last is in the record.
    #[test]
    fn what_it_may_in_its_terminal_is_read_from_the_record() {
        let home = tempfile::tempdir().unwrap();
        let folder = Path::new("/iş/mağaza");
        let place = super::super::claude_project_dir(home.path(), folder);
        std::fs::create_dir_all(&place).unwrap();
        let may = || Claude.may_there(home.path(), (Some("claude"), &[]), folder, ID);
        assert_eq!(may(), None, "no record");
        let mut lines = String::new();
        for (name, mode) in [
            ("default", ChatMode::Ask),
            ("auto", ChatMode::Auto),
            ("bypassPermissions", ChatMode::All),
            ("acceptEdits", ChatMode::Edits),
            // One that Weavr does not know asks.
            ("later", ChatMode::Ask),
        ] {
            let line = json!({"type": "user", "permissionMode": name, "message": {"content": "ş"}});
            lines += &format!("{line}\n{}\n", json!({"type": "assistant"}));
            std::fs::write(place.join(format!("{ID}.jsonl")), &lines).unwrap();
            assert_eq!(may(), Some(mode), "{name}");
        }
    }

    /// AC-5. Lines as 2.1.358 said them on 2026-12-31, shortened.
    #[test]
    fn a_turn_becomes_the_right_events() {
        let lines = [
            r#"{"type":"system","subtype":"hook_started","hook_id":"x"}"#,
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"weavr-hello","response":{"commands":[{"name":"compact","description":"Kısaltır","argumentHint":"<ne kalsın>"},{"name":"iki söz"}],"models":[{"value":"opus","displayName":"Opus 5.6"}]}}}"#,
            r#"{"type":"system","subtype":"init","session_id":"11111111-2222-4333-8444-555555555555","permissionMode":"default"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hm"}},"parent_tool_use_id":null}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":""}]},"parent_tool_use_id":null}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Bakı"}},"parent_tool_use_id":null}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Bakıyorum."}]},"parent_tool_use_id":null}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"mkdir a","description":"Create a"}}]},"parent_tool_use_id":null}"#,
            r#"{"type":"control_request","request_id":"q1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"mkdir a","description":"Create a"},"tool_use_id":"toolu_1"}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"no","is_error":true,"tool_use_id":"toolu_1"}]},"parent_tool_use_id":null}"#,
            r#"{"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.01,"resetsAt":1798750800},"seven_day":{"utilization":0.91,"resetsAt":1798916400}}}}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"result":"refused"}"#,
        ];
        let heard: Vec<Heard> = lines.iter().flat_map(|l| hears(l)).collect();
        let input = json!({"command": "mkdir a", "description": "Create a"});
        let field = |name: &str, text: &str| ChatField {
            name: name.into(),
            text: text.into(),
        };
        let limit = |mins, used_percent, at| UsageLimit {
            window_mins: Some(mins),
            about: None,
            used_percent,
            renews_at_ms: Some(at),
        };
        let wanted = vec![
            Heard::Commands(vec![ChatCommand {
                name: "compact".into(),
                about: "Kısaltır".into(),
                hint: "<ne kalsın>".into(),
            }]),
            Heard::Models(vec![ChatModel {
                id: "opus".into(),
                name: "Opus 5.6".into(),
            }]),
            Heard::Ready,
            Heard::Begins {
                conversation: ID.into(),
                mode: Some(ChatMode::Ask),
            },
            Heard::More("Bakı".into()),
            Heard::Answer("Bakıyorum.".into()),
            Heard::Step {
                id: "toolu_1".into(),
                name: "Bash".into(),
                about: "mkdir a".into(),
            },
            Heard::Asks(Asking {
                id: "q1".into(),
                step: "Bash".into(),
                fields: vec![
                    field("command", "mkdir a"),
                    field("description", "Create a"),
                ],
                whole: true,
                of: None,
                input,
                personal: false,
            }),
            Heard::StepDone {
                id: "toolu_1".into(),
                failed: true,
            },
            Heard::Limits(vec![
                limit(300, 1, 1_798_750_800_000),
                limit(10_080, 91, 1_798_916_400_000),
            ]),
            Heard::Over(None),
        ];
        assert_eq!(heard, wanted);
    }

    /// AC-5: what is unknown is passed over, and nothing of a subagent is taken for its words.
    #[test]
    fn what_is_unknown_is_passed_over() {
        for line in [
            r#"{"type":"moon","text":"x"}"#,
            r#"{"type":"assistant"}"#,
            r#"[1,2]"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"x"}]},"parent_tool_use_id":"toolu_1"}"#,
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"weavr-mode"}}"#,
        ] {
            assert_eq!(hears(line), [], "{line}");
        }
        let begins = |mode: &str| {
            hears(&format!(
                r#"{{"type":"system","subtype":"init","session_id":"{ID}","permissionMode":"{mode}"}}"#
            ))
        };
        for (name, mode) in [
            ("plan", Some(ChatMode::Plan)),
            ("bypassPermissions", None),
            ("auto", Some(ChatMode::Auto)),
            ("dontAsk", None),
        ] {
            assert_eq!(
                begins(name),
                [Heard::Begins {
                    conversation: ID.into(),
                    mode
                }]
            );
        }
        let mode = r#"{"type":"control_response","response":{"subtype":"success","request_id":"weavr-mode","response":{"mode":"plan"}}}"#;
        assert_eq!(hears(mode), [Heard::Mode(ChatMode::Plan)]);
        let hook =
            r#"{"type":"control_request","request_id":"h1","request":{"subtype":"hook_callback"}}"#;
        assert_eq!(hears(hook), [Heard::Unknown("h1".into())]);
        assert_eq!(
            hears(r#"{"type":"control_cancel_request","request_id":"q1"}"#),
            [Heard::Withdrawn("q1".into())]
        );
        let failed = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"Limit reached"}"#;
        assert_eq!(hears(failed), [Heard::Over(Some("Limit reached".into()))]);
    }

    /// C-7: what cannot be seen whole is said to be so.
    #[test]
    fn a_question_that_hides_something_is_not_whole() {
        let asks = |input: Value| {
            let line = json!({"type": "control_request", "request_id": "q", "request": {"subtype": "can_use_tool", "tool_name": "Edit", "input": input}});
            match Claude.hears(&open(), &line).remove(0) {
                Heard::Asks(asked) => asked,
                other => panic!("{other:?}"),
            }
        };
        let change =
            asks(json!({"file_path": "a.txt", "edits": [{"old": "x", "new": "ş"}], "all": true}));
        assert!(change.whole);
        assert!(
            change
                .fields
                .iter()
                .any(|f| f.name == "edits" && f.text.contains("\"new\": \"ş\"")),
            "{change:?}"
        );
        assert!(!asks(json!({"command": "a".repeat(300_000)})).whole);
        let hidden = asks(json!({"command": "ls \u{202e}fr- mr"}));
        assert!(
            !hidden.whole && hidden.fields[0].text == "ls fr- mr",
            "{hidden:?}"
        );
        assert!(!asks(json!({"com\u{200b}mand": "ls"})).whole);
        assert!(
            asks(json!({"command": "a\r\nb\tc"})).whole,
            "row ends are seen"
        );
    }

    /// C-5.
    #[test]
    fn what_was_said_before_is_read_from_its_record() {
        let home = tempfile::tempdir().unwrap();
        let folder = Path::new("/iş/proje");
        let place = super::super::claude_project_dir(home.path(), folder);
        std::fs::create_dir_all(&place).unwrap();
        let lines = [
            r#"{"type":"user","message":{"content":"çilek"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"hidden"}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"of a helper"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"tamam"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"a.rs"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"x"}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"text","text":"mavi"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"te"#,
        ];
        std::fs::write(place.join(format!("{ID}.jsonl")), lines.join("\n")).unwrap();
        let earlier = Claude.earlier(home.path(), folder, ID);
        let wanted = [
            Heard::Said("çilek".into()),
            Heard::Answer("tamam".into()),
            Heard::Step {
                id: "t1".into(),
                name: "Read".into(),
                about: "a.rs".into(),
            },
            Heard::StepDone {
                id: "t1".into(),
                failed: false,
            },
            Heard::Said("mavi".into()),
        ];
        assert_eq!(earlier, wanted);
        assert_eq!(Claude.earlier(home.path(), folder, "../x"), []);

        // A terminal behind `env` with its own folder of records reads it there.
        let own = home.path().join("claude-teams");
        let place = super::super::folders::claude_project_dir_in(&own, folder);
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join(format!("{ID}.jsonl")), lines.join("\n")).unwrap();
        let line = format!("CLAUDE_CONFIG_DIR={} /bin/claude", own.display());
        let line = words(&line);
        let earlier = Claude.earlier_with(home.path(), (Some("env"), &line), folder, ID);
        assert_eq!(earlier, wanted);
        assert_eq!(Claude.earlier(home.path(), folder, ID), wanted);
    }
}
