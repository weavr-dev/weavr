//! The Agent Client Protocol, as far as a chat needs it (`adapter-17`, M-1). Tried with Antigravity
//! 1.6.7 and OpenCode 2.7.0 on 2027-01-01.

use serde_json::{Value, json};
use weavr_types::{ChatField, ChatMode, shown_text};

use crate::chat::{self, Asking, Heard, Open, Seen};

/// What a tool calls the modes that Weavr knows; the first one asks.
pub(crate) type Modes = &'static [(ChatMode, &'static str)];

/// The ids of what it is asked; its answers name them.
const HELLO: &str = "weavr-hello";
const LOAD: &str = "weavr-load";
const MODEL: &str = "weavr-model";
const BEGIN: &str = "weavr-begin";
const TURN: &str = "weavr-turn";
const MODE: &str = "weavr-mode-";

const MOST_ABOUT: usize = 200;

fn asks(id: &str, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

pub(crate) fn greets() -> String {
    // It reads and runs by itself, as in its terminal.
    let can = json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false});
    let who = json!({"name": "weavr", "title": "Weavr", "version": env!("CARGO_PKG_VERSION")});
    let hello = json!({"protocolVersion": 1, "clientCapabilities": can, "clientInfo": who});
    asks(HELLO, "initialize", hello)
}

pub(crate) fn says(open: &Open, text: &str) -> String {
    let prompt = json!([{"type": "text", "text": text}]);
    let params = json!({"sessionId": open.conversation, "prompt": prompt});
    asks(TURN, "session/prompt", params)
}

fn set_mode(id: &str, open: &Open, mode: &str) -> String {
    let params = json!({"sessionId": open.conversation, "modeId": mode});
    asks(id, "session/set_mode", params)
}

pub(crate) fn mode(open: &Open, modes: Modes, mode: ChatMode) -> Option<String> {
    let (_, name) = modes.iter().find(|(m, _)| *m == mode)?;
    Some(set_mode(&format!("{MODE}{name}"), open, name))
}

pub(crate) fn model(open: &Open, model: &str) -> String {
    let params = json!({"sessionId": open.conversation, "modelId": model});
    asks(MODEL, "session/set_model", params)
}

/// The turn ends with the answer to what was said last.
pub(crate) fn stops(open: &Open) -> String {
    let params = json!({"sessionId": open.conversation});
    json!({"jsonrpc": "2.0", "method": "session/cancel", "params": params}).to_string()
}

/// A yes holds once; there is no other.
pub(crate) fn answers(asked: &Asking, yes: bool) -> String {
    let wanted = if yes { "allow_once" } else { "reject_once" };
    let outcome = match option(&asked.input, wanted) {
        Some(id) => json!({"outcome": "selected", "optionId": id}),
        None => json!({"outcome": "cancelled"}),
    };
    let id = &asked.input["id"];
    json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": outcome}}).to_string()
}

fn option<'a>(request: &'a Value, kind: &str) -> Option<&'a Value> {
    let options = request.pointer("/params/options")?.as_array()?;
    options.iter().find(|o| o["kind"] == kind)?.get("optionId")
}

/// `id` is JSON: a number or a text, and the answer has to have the same.
pub(crate) fn cannot(id: &str) -> String {
    let id: Value = serde_json::from_str(id).unwrap_or(Value::Null);
    let error = json!({"code": -32601, "message": "not supported"});
    json!({"jsonrpc": "2.0", "id": id, "error": error}).to_string()
}

pub(crate) fn hears(open: &Open, modes: Modes, line: &Value) -> Vec<Heard> {
    match (line["method"].as_str(), line.get("id")) {
        (Some("session/update"), None) => {
            // A subagent speaks to the agent, not to the person.
            let own = line["params"]["sessionId"] == open.conversation.as_str();
            let update = &line["params"]["update"];
            match own {
                true => updated(modes, update),
                false => Vec::new(),
            }
        }
        (Some("session/request_permission"), Some(id)) => vec![Heard::Asks(asking(line, id))],
        (Some(_), Some(id)) => vec![Heard::Unknown(id.to_string())],
        (None, Some(id)) => answered(open, modes, id.as_str().unwrap_or_default(), line),
        _ => Vec::new(),
    }
}

/// It may do things that nobody knows of: the chat ends.
fn unclear(open: &Open) -> Vec<Heard> {
    let conversation = open.conversation.clone();
    let mode = None;
    vec![Heard::Begins { conversation, mode }]
}

fn answered(open: &Open, modes: Modes, id: &str, line: &Value) -> Vec<Heard> {
    let error = line.get("error");
    let named = |name: &str| {
        modes
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(m, _)| *m)
    };
    match id {
        HELLO | LOAD | BEGIN if error.is_some() => unclear(open),
        HELLO => {
            let params =
                json!({"sessionId": open.conversation, "cwd": open.folder, "mcpServers": []});
            vec![Heard::Tell(asks(LOAD, "session/load", params))]
        }
        LOAD => {
            // All that was said before has come.
            let mut out = vec![Heard::Over(None)];
            let all = line.pointer("/result/models/availableModels");
            let all = all.and_then(Value::as_array).into_iter().flatten();
            let all = all.map(|one| (&one["modelId"], &one["name"]));
            out.push(Heard::Models(chat::models(all)));
            if let Some(wanted) = &open.model {
                out.push(Heard::Tell(model(open, wanted)));
            }
            // Whatever the conversation had.
            let first = modes.first().map(|(_, name)| set_mode(BEGIN, open, name));
            out.extend(first.map(Heard::Tell));
            out
        }
        BEGIN => {
            let conversation = open.conversation.clone();
            let mode = modes.first().map(|(mode, _)| *mode);
            vec![Heard::Begins { conversation, mode }, Heard::Ready]
        }
        TURN => {
            let why = error.map(|e| shown_text(e["message"].as_str().unwrap_or("error")));
            vec![Heard::Over(why)]
        }
        _ => {
            let mode = id.strip_prefix(MODE).filter(|_| error.is_none());
            mode.and_then(named).map(Heard::Mode).into_iter().collect()
        }
    }
}

fn updated(modes: Modes, update: &Value) -> Vec<Heard> {
    let text = || {
        let text = update.pointer("/content/text").and_then(Value::as_str);
        shown_text(text.unwrap_or_default())
    };
    match update["sessionUpdate"].as_str().unwrap_or_default() {
        "user_message_chunk" => vec![Heard::Said(text())],
        "agent_message_chunk" => vec![Heard::More(text())],
        "tool_call" | "tool_call_update" => step(update),
        "available_commands_update" => {
            let all = update["availableCommands"].as_array().into_iter().flatten();
            let all = all.map(|one| (&one["name"], &one["description"], &one["input"]["hint"]));
            vec![Heard::Commands(chat::commands(all))]
        }
        "current_mode_update" => {
            let id = update["currentModeId"].as_str().unwrap_or_default();
            let known = modes.iter().find(|(_, name)| *name == id);
            vec![match known {
                Some((mode, _)) => Heard::Mode(*mode),
                None => Heard::Begins {
                    conversation: String::new(),
                    mode: None,
                },
            }]
        }
        _ => Vec::new(),
    }
}

fn name_of(call: &Value) -> String {
    let name = ["name", "kind"].iter().find_map(|k| call[*k].as_str());
    shown_text(name.unwrap_or_default())
}

fn step(call: &Value) -> Vec<Heard> {
    let id = call["toolCallId"].as_str().unwrap_or_default().to_owned();
    let new = call["sessionUpdate"] == "tool_call";
    let over = match call["status"].as_str() {
        Some("completed") => Some(false),
        Some("failed") => Some(true),
        _ => None,
    };
    let mut out = Vec::new();
    if let Some(title) = call["title"].as_str()
        && (new || over.is_none())
    {
        let title = shown_text(title);
        let about = title.lines().next().unwrap_or_default();
        out.push(Heard::Step {
            id: id.clone(),
            name: name_of(call),
            about: about.chars().take(MOST_ABOUT).collect(),
        });
    }
    out.extend(over.map(|failed| Heard::StepDone { id, failed }));
    out
}

fn asking(line: &Value, id: &Value) -> Asking {
    let call = &line["params"]["toolCall"];
    let input = call["rawInput"].as_object();
    let values = input.into_iter().flatten().map(|(k, v)| (k.as_str(), v));
    let of_content = call["content"].as_array().into_iter().flatten();
    let of_content = of_content.flat_map(|piece| {
        let parts = piece.as_object().into_iter().flatten();
        parts
            .filter(|(name, _)| *name != "type")
            .map(|(k, v)| (k.as_str(), v))
    });
    let content: Vec<_> = of_content.collect();
    let says = match call["kind"].as_str() {
        // The folder alone is not what it runs.
        Some("execute") => input.is_some_and(|input| {
            let mut all = input.iter();
            all.any(|(k, v)| k.to_lowercase().starts_with("command") && !v.is_null())
        }),
        // The name of a file is not what changes in it.
        Some("edit") => !content.is_empty(),
        _ => input.is_some_and(|input| !input.is_empty()) || !content.is_empty(),
    };
    let title = [("", &call["title"])];
    let title = title.into_iter().filter(|(_, t)| !says && t.is_string());
    let seen = Seen::of(title.chain(values).chain(content));
    Asking {
        id: id.to_string(),
        step: name_of(call),
        fields: seen.fields.into_iter().filter(has_text).collect(),
        whole: seen.whole && says && option(line, "allow_once").is_some(),
        of: None,
        input: line.clone(),
        personal: false,
    }
}

fn has_text(field: &ChatField) -> bool {
    !field.text.is_empty()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_types::{ChatCommand, ChatModel};

    use super::*;

    const MODES: Modes = &[
        (ChatMode::Ask, "default"),
        (ChatMode::Edits, "accept-edits"),
        (ChatMode::Plan, "plan"),
    ];

    fn open() -> Open {
        Open {
            conversation: "s1".into(),
            folder: "/shop".into(),
            model: Some("m".into()),
        }
    }

    fn hears(line: Value) -> Vec<Heard> {
        super::hears(&open(), MODES, &line)
    }

    fn update(update: Value) -> Vec<Heard> {
        hears(
            json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": update}}),
        )
    }

    fn told(heard: &Heard) -> Value {
        match heard {
            Heard::Tell(line) => serde_json::from_str(line).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// AC-3: it is ready only once it was told to ask.
    #[test]
    fn it_takes_up_the_conversation_and_asks_from_the_beginning() {
        let load = hears(json!({"id": HELLO, "result": {}}));
        let load = told(&load[0]);
        assert_eq!(
            (&load["method"], &load["params"]["sessionId"]),
            (&json!("session/load"), &json!("s1"))
        );
        let models = json!({"availableModels": [{"modelId": "m", "name": "Küçük"}]});
        let rest = hears(
            json!({"id": LOAD, "result": {"modes": {"currentModeId": "auto"}, "models": models}}),
        );
        assert_eq!(rest[0], Heard::Over(None));
        let (id, name) = ("m".to_owned(), "Küçük".to_owned());
        assert_eq!(rest[1], Heard::Models(vec![ChatModel { id, name }]));
        assert_eq!(told(&rest[2])["params"]["modelId"], "m");
        assert_eq!(told(&rest[3])["params"]["modeId"], "default");
        let begun = hears(json!({"id": BEGIN, "result": {}}));
        assert!(matches!(
            &begun[0],
            Heard::Begins {
                mode: Some(ChatMode::Ask),
                ..
            }
        ));
        assert_eq!(begun[1], Heard::Ready);
        for id in [HELLO, LOAD, BEGIN] {
            let failed = hears(json!({"id": id, "error": {"message": "no"}}));
            assert!(
                matches!(&failed[..], [Heard::Begins { mode: None, .. }]),
                "{id}"
            );
        }
        let auto = update(json!({"sessionUpdate": "current_mode_update", "currentModeId": "auto"}));
        assert!(matches!(&auto[..], [Heard::Begins { mode: None, .. }]));
        let plan = mode(&open(), MODES, ChatMode::Plan).unwrap();
        let plan: Value = serde_json::from_str(&plan).unwrap();
        assert_eq!(
            hears(json!({"id": plan["id"], "result": {}})),
            [Heard::Mode(ChatMode::Plan)]
        );
        assert_eq!(hears(json!({"id": plan["id"], "error": {}})), []);
    }

    /// AC-1, as Antigravity and OpenCode said it.
    #[test]
    fn a_turn_becomes_the_right_events() {
        let text = json!({"type": "text", "text": "çilek"});
        assert_eq!(
            update(json!({"sessionUpdate": "user_message_chunk", "content": text})),
            [Heard::Said("çilek".into())]
        );
        assert_eq!(
            update(json!({"sessionUpdate": "agent_message_chunk", "content": text})),
            [Heard::More("çilek".into())]
        );
        for other in ["agent_thought_chunk", "usage_update"] {
            assert_eq!(update(json!({"sessionUpdate": other, "content": text})), []);
        }
        let all = json!([{"name": "özet", "description": "Özetler\nuzun", "input": {"hint": "konu"}}, {"name": "a b"}]);
        assert_eq!(
            update(json!({"sessionUpdate": "available_commands_update", "availableCommands": all})),
            [Heard::Commands(vec![ChatCommand {
                name: "özet".into(),
                about: "Özetler".into(),
                hint: "konu".into(),
            }])]
        );
        let stop: Value = serde_json::from_str(&stops(&open())).unwrap();
        assert_eq!(
            (
                &stop["method"],
                &stop["params"]["sessionId"],
                stop.get("id")
            ),
            (&json!("session/cancel"), &json!("s1"), None)
        );
        let begun = update(
            json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "name": "run_command",
            "status": "in_progress", "kind": "execute", "title": "ls\nmore"}),
        );
        let step = Heard::Step {
            id: "c1".into(),
            name: "run_command".into(),
            about: "ls".into(),
        };
        assert_eq!(begun, [step]);
        let done = |status: &str| {
            update(
                json!({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": status, "title": "ls"}),
            )
        };
        assert_eq!(
            done("completed"),
            [Heard::StepDone {
                id: "c1".into(),
                failed: false
            }]
        );
        assert_eq!(
            done("failed"),
            [Heard::StepDone {
                id: "c1".into(),
                failed: true
            }]
        );
        assert_eq!(
            hears(json!({"id": TURN, "result": {"stopReason": "end_turn"}})),
            [Heard::Over(None)]
        );
        assert_eq!(
            hears(json!({"id": TURN, "error": {"message": "full"}})),
            [Heard::Over(Some("full".into()))]
        );
        let other = json!({"method": "session/update", "params": {"sessionId": "child", "update": {"sessionUpdate": "agent_message_chunk", "content": text}}});
        assert_eq!(hears(other), []);
        assert_eq!(
            hears(json!({"id": 7, "method": "fs/read_text_file"})),
            [Heard::Unknown("7".into())]
        );
        let no: Value = serde_json::from_str(&cannot("7")).unwrap();
        assert_eq!(no["id"], 7);
    }

    fn asked(call: Value, kinds: &[&str]) -> Asking {
        let options: Vec<Value> = kinds
            .iter()
            .map(|k| json!({"optionId": format!("o-{k}"), "kind": k}))
            .collect();
        let params = json!({"sessionId": "s1", "toolCall": call, "options": options});
        match hears(json!({"id": "1", "method": "session/request_permission", "params": params}))
            .remove(0)
        {
            Heard::Asks(asking) => asking,
            other => panic!("{other:?}"),
        }
    }

    /// AC-4.
    #[test]
    fn only_what_is_seen_whole_can_be_allowed_and_only_once() {
        let all = ["allow_once", "allow_always", "reject_once"];
        let call = json!({"toolCallId": "c", "name": "run_command", "kind": "execute", "title": "rm -r build",
            "rawInput": {"CommandLine": "rm -r build", "Wait": 5}});
        let asking = asked(call.clone(), &all);
        assert!(asking.whole && asking.step == "run_command");
        assert_eq!(asking.fields[0].text, "rm -r build");
        let yes: Value = serde_json::from_str(&answers(&asking, true)).unwrap();
        assert_eq!(
            (&yes["id"], &yes["result"]["outcome"]["optionId"]),
            (&json!("1"), &json!("o-allow_once"))
        );
        let no: Value = serde_json::from_str(&answers(&asking, false)).unwrap();
        assert_eq!(no["result"]["outcome"]["optionId"], "o-reject_once");
        assert!(
            !asked(call, &["allow_always", "reject_once"]).whole,
            "only for always"
        );
        let folder = json!({"kind": "execute", "title": "shell", "rawInput": {"cwd": "/shop"}});
        let asking = asked(folder, &all);
        assert!(!asking.whole && asking.fields[0].text == "shell");
        assert!(!asked(json!({"kind": "edit", "title": "edit a.rs"}), &all).whole);
        let only_a_name = json!({"kind": "edit", "title": "a.rs", "rawInput": {"path": "a.rs"}});
        assert!(!asked(only_a_name, &all).whole, "the change is not in it");
        let diff = json!({"kind": "edit", "title": "a", "content": [{"type": "diff", "path": "a.rs", "oldText": "x", "newText": "y"}]});
        let asking = asked(diff, &all);
        assert!(
            asking.whole
                && asking
                    .fields
                    .iter()
                    .any(|f| f.name == "newText" && f.text == "y")
        );
        let hidden = json!({"kind": "execute", "rawInput": {"command": "ls \u{202e}x"}});
        assert!(!asked(hidden, &all).whole, "signs that nobody sees");
        let none = asked(json!({}), &[]);
        let no: Value = serde_json::from_str(&answers(&none, false)).unwrap();
        assert_eq!(no["result"]["outcome"]["outcome"], "cancelled");
    }
}
