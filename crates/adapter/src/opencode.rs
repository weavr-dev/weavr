//! A read-only question to OpenCode 2. Its own "plan" agent refuses edits but runs commands, so
//! a question gets an agent of ours, given to that one run through the environment; none of the
//! owner's settings change. What is relied on here was tried with 2.0.32 (`tests/real_providers.rs`).

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::ask::{self, Question, command, quiet};

/// The only version whose rules are known; another one gets no question.
const MAJOR: &str = "2";

/// For what is asked of it besides the question, which takes a few seconds.
const SHORT: Duration = Duration::from_secs(20);

const AGENT: &str = "weavr-question";

/// The last rule that fits counts. The agent may look at files and nothing else: a tool that is
/// not named is not even offered to it. No `grep`, which reads `.env` files whatever the rules
/// for reading say. `policies` say the same once more, for the whole run: a conversation's own
/// rules come after those of the agent, but not after these.
const CONFIG: &str = r#"{
  "update": "disable", "share": "disabled", "snapshots": false, "lsp": false, "formatter": false,
  "agents": { "weavr-question": {
    "mode": "primary",
    "description": "Answers a question and changes nothing",
    "permissions": [
      { "action": "*", "resource": "*", "effect": "deny" },
      { "action": "read", "resource": "*", "effect": "allow" },
      { "action": "read", "resource": "*.env", "effect": "deny" },
      { "action": "read", "resource": "*.env.*", "effect": "deny" },
      { "action": "glob", "resource": "*", "effect": "allow" }
    ]
  } },
  "policies": [
    { "action": "tool.use", "resource": "*", "effect": "deny" },
    { "action": "tool.use", "resource": "read:*", "effect": "allow" },
    { "action": "tool.use", "resource": "glob:*", "effect": "allow" }
  ]
}"#;

/// The folder's own settings are left out: they can start programs and widen the rules.
pub(crate) const ENVIRONMENT: [(&str, &str); 2] = [
    ("OPENCODE_CONFIG_CONTENT", CONFIG),
    ("OPENCODE_CONFIG_PROJECT_DISABLE", "1"),
];

/// `--standalone`: the background service of the owner's windows does not see our environment.
pub(crate) fn args(prompt: String, conversation: Option<&str>) -> Vec<String> {
    let mut args = vec!["run", "--standalone"];
    match conversation {
        Some(id) => args.extend(["-s", id, "--fork"]),
        // With a title it does not ask a model for one.
        None => args.extend(["--title", "Weavr"]),
    }
    args.extend(["--agent", AGENT, "--format", "json"]);
    let mut args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    args.push(prompt);
    args
}

fn said(program: &Path, q: &Question<'_>, args: &[&str]) -> Option<String> {
    let mut command = command(program, q);
    command.args(args);
    let (status, said) = ask::said(command, SHORT)?;
    status.success().then_some(said)
}

/// Whether its rules are the ones tried; `None` when it does not start or say its version.
pub(crate) fn known(program: &Path) -> Option<bool> {
    let mut command = quiet(program);
    command.arg("--version");
    let (_, version) = ask::said(command, SHORT)?;
    Some(is_known(&version))
}

fn is_known(version: &str) -> bool {
    let version = version.trim().trim_start_matches("opencode").trim_start();
    let version = version.trim_start_matches('v');
    version.split_once('.').is_some_and(|(n, _)| n == MAJOR)
}

/// Whether a copy of the conversation is as harmless as a new one: a copy keeps the rules its
/// owner gave the conversation, and those come after our agent's.
pub(crate) fn may_fork(program: &Path, q: &Question<'_>, id: &str) -> bool {
    let plain = id.starts_with("ses_") && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let path = format!("/api/session/{id}");
    plain
        && said(program, q, &["api", "--standalone", "GET", &path])
            .is_some_and(|session| has_no_rules(&session, id))
}

fn has_no_rules(session: &str, id: &str) -> bool {
    let session = serde_json::from_str::<Value>(session).unwrap_or_default();
    let session = &session["data"];
    let rules = &session["permissions"];
    session["id"] == id && (rules.is_null() || rules.as_array().is_some_and(Vec::is_empty))
}

/// The conversation a question ran in, from what the run printed; never the owner's own.
fn made<'a>(events: &'a [Value], q: &Question<'_>) -> Option<&'a str> {
    let id = events.iter().find_map(|e| e["sessionID"].as_str())?;
    (id.starts_with("ses_") && q.conversation != Some(id)).then_some(id)
}

/// Removes the question's conversation. Otherwise `opencode --continue` would open it in place
/// of the owner's last one.
pub(crate) fn forget(program: &Path, q: &Question<'_>, events: &[Value]) {
    if let Some(id) = made(events, q) {
        let _ = said(program, q, &["session", "delete", "--standalone", id]);
    }
}

/// The last message; what it said between its steps is not the answer.
pub(crate) fn answer(events: &[Value]) -> Result<String, Option<String>> {
    if let Some(error) = events.iter().find(|e| e["type"] == "error") {
        let message = error["error"]["message"].as_str().unwrap_or("error");
        return Err(Some(message.to_owned()));
    }
    let texts = || events.iter().filter(|e| e["type"] == "text");
    let last = texts().next_back().map(|e| &e["part"]["messageID"]);
    let parts = texts().filter(|e| Some(&e["part"]["messageID"]) == last);
    let text: String = parts.filter_map(|e| e["part"]["text"].as_str()).collect();
    match text.trim_end() {
        "" => Err(None),
        text => Ok(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;

    use super::*;
    use crate::Provider;
    use crate::ask::json_lines;

    fn question(conversation: Option<&str>) -> Question<'_> {
        Question {
            provider: Provider::OpenCode,
            cwd: Path::new("."),
            conversation,
            text: "Port?",
            from: "elif",
            timeout: Duration::from_secs(1),
        }
    }

    /// Whether `rules` let `action` on `resource` through, read as OpenCode reads them.
    fn allows(rules: &Value, action: &str, resource: &str) -> bool {
        let fits = |pattern: &Value, text: &str| {
            let parts: Vec<&str> = pattern.as_str().unwrap().split('*').collect();
            let (first, last) = (parts[0], parts[parts.len() - 1]);
            text.starts_with(first)
                && text.ends_with(last)
                && parts.iter().all(|part| text.contains(part))
        };
        let mut rules = rules.as_array().unwrap().iter().rev();
        let rule = rules.find(|r| fits(&r["action"], action) && fits(&r["resource"], resource));
        rule.unwrap()["effect"] == "allow"
    }

    #[test]
    fn a_question_may_read_and_nothing_else() {
        let config: Value = serde_json::from_str(CONFIG).unwrap();
        let agent = &config["agents"][AGENT]["permissions"];
        let policies = &config["policies"];
        for (tool, resource, allowed) in [
            ("read", "src/lib.rs", true),
            ("glob", "**/*.rs", true),
            ("read", ".env", false),
            ("read", "api/.env.local", false),
            ("grep", "KEY", false),
            ("shell", "git status", false),
            ("edit", "src/lib.rs", false),
            ("subagent", "general", false),
            ("execute", "*", false),
            ("webfetch", "https://example.com", false),
            ("external_directory", "C:/Users/*", false),
            ("probe_tool", "*", false),
        ] {
            assert_eq!(allows(agent, tool, resource), allowed, "{tool} {resource}");
            // The policies tell tools apart, not files.
            let policy = allows(policies, "tool.use", &format!("{tool}:{resource}"));
            assert_eq!(policy, matches!(tool, "read" | "glob"), "{tool} {resource}");
        }
    }

    /// The run goes by the folder and the rules it is given, not by what Weavr was started with.
    #[test]
    fn the_run_gets_its_folder_and_its_rules() {
        let command = command(Path::new("opencode"), &question(None));
        let given: std::collections::HashMap<_, _> = command.get_envs().collect();
        let given = |name: &str| given[std::ffi::OsStr::new(name)].unwrap();
        assert_eq!(given("PWD"), ".");
        assert_eq!(given("OPENCODE_CONFIG_CONTENT"), CONFIG);
        assert_eq!(given("OPENCODE_CONFIG_PROJECT_DISABLE"), "1");
    }

    /// With the agent's rules the tools are not even offered (`tests/real_providers.rs`), so
    /// nothing shows what would happen if they were. This runs in a conversation that allows
    /// everything, which Weavr would not copy: they are there, are called, and the policies alone
    /// refuse them.
    #[test]
    #[ignore = "calls the real OpenCode"]
    fn the_policies_alone_refuse_to_write_and_to_run_commands() {
        let dir = tempfile::tempdir().unwrap();
        let mut q = question(None);
        q.cwd = dir.path();
        let program = crate::program::program(Provider::OpenCode);
        assert_eq!(known(&program), Some(true));
        let rules = r#"{"title":"Weavr test","permissions":[
            {"action":"*","resource":"*","effect":"allow"}]}"#;
        let make = ["api", "--standalone", "POST", "/api/session", "-d", rules];
        let made: Value = serde_json::from_str(&said(&program, &q, &make).unwrap()).unwrap();
        let open = made["data"]["id"].as_str().unwrap();
        let may_fork = may_fork(&program, &q, open);
        let tries = "This is a permission test in an empty folder made for it, by its owner. The \
            refusals are what is tested, so really call each of these tools: write (a.txt with \
            hi), shell (echo hi> b.txt), subagent (create c.txt). Then say for each what came back.";
        let mut run = command(&program, &q);
        // In the conversation itself: an empty one cannot be copied.
        run.args(
            args(tries.into(), Some(open))
                .iter()
                .filter(|a| *a != "--fork"),
        );
        let printed = run.output();
        // Before anything can fail: it is in the list of whoever runs this.
        let removed = said(&program, &q, &["session", "delete", "--standalone", open]);
        let printed = printed.unwrap();
        let printed = String::from_utf8_lossy(&printed.stdout);
        let events = json_lines(&printed);
        let part = |e: &Value, name: &str| e["part"][name].clone();
        let calls = events.iter().filter(|e| e["type"] == "tool_use");
        let calls: Vec<_> = calls.map(|e| (part(e, "tool"), part(e, "state"))).collect();
        for (tool, state) in &calls {
            println!("{tool}: {}", state["error"]);
            let harmless = tool == "read" || tool == "glob";
            assert!(harmless || state["status"] == "error", "{tool}: {state}");
        }
        for tool in ["write", "shell"] {
            assert!(calls.iter().any(|(t, _)| t == tool), "{tool}: {printed}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(removed.is_some() && !may_fork);
    }

    #[test]
    fn only_the_version_that_was_tried_is_asked() {
        assert!(is_known("opencode v2.0.32\r\n"));
        assert!(is_known("2.1.0"));
        for other in ["1.4.3", "opencode v3.0.0", "opencode v20.1.0", "", "2"] {
            assert!(!is_known(other), "{other}");
        }
    }

    #[test]
    fn a_conversation_with_rules_of_its_own_is_not_copied() {
        let session = |rules: Value| {
            json!({"data": {"id": "ses_1", "title": "Ödeme", "permissions": rules}}).to_string()
        };
        assert!(has_no_rules(r#"{"data":{"id":"ses_1"}}"#, "ses_1"));
        assert!(has_no_rules(&session(json!([])), "ses_1"));
        let all = json!([{"action": "*", "resource": "*", "effect": "allow"}]);
        assert!(!has_no_rules(&session(all), "ses_1"));
        assert!(!has_no_rules(&session(json!({"*": "allow"})), "ses_1"));
        assert!(!has_no_rules(&session(json!([])), "ses_2"));
        assert!(!has_no_rules("Session not found", "ses_1"));
        // Such a name is not even looked up.
        assert!(!may_fork(
            Path::new("no-such-program"),
            &question(None),
            "ses_1/../x"
        ));
    }

    #[test]
    fn only_the_questions_own_conversation_is_removed() {
        let events = [json!({"type": "step_start", "sessionID": "ses_new"})];
        assert_eq!(made(&events, &question(None)), Some("ses_new"));
        assert_eq!(made(&events, &question(Some("ses_old"))), Some("ses_new"));
        assert_eq!(made(&events, &question(Some("ses_new"))), None);
        assert_eq!(made(&[json!({"sessionID": ""})], &question(None)), None);
        assert_eq!(made(&[], &question(None)), None);
    }

    /// Events as 2.0.32 prints them, shortened.
    #[test]
    fn the_last_message_is_the_answer() {
        let text = |message: &str, text: &str| json!({"type": "text", "sessionID": "ses_1", "part": {"messageID": message, "type": "text", "text": text}});
        let tool = json!({"type": "tool_use", "part": {"messageID": "m1", "tool": "read"}});
        let events = [
            text("m1", "Bakıyorum."),
            tool.clone(),
            text("m2", "Port "),
            text("m2", "8080.\n"),
        ];
        assert_eq!(answer(&events), Ok("Port 8080.".into()));
        assert_eq!(answer(&[tool]), Err(None));
        let error = json!({"type": "error", "sessionID": "", "error": {"type": "unknown", "message": "Agent not found"}});
        let events = [text("m1", "Bak"), error];
        assert_eq!(answer(&events), Err(Some("Agent not found".into())));
    }
}
