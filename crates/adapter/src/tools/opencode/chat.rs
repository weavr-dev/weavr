//! OpenCode as a chat, through its own `opencode acp` (`adapter-17`).

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use weavr_types::{ChatMode, Provider};

use crate::acp::{self, Modes};
use crate::chat::{Asking, ChatLine, Heard, Latest, Open, Speaks};
use crate::command_line::{Direct, Options, directly, same_folder};
use crate::record::{string, texts};

const MODES: Modes = &[(ChatMode::Ask, "build"), (ChatMode::Plan, "plan")];

const OPTIONS: Options = Options {
    tool: Provider::OpenCode,
    kept: &[("--auto", false), ("--standalone", false)],
    once: &[
        ("--session", true),
        ("-s", true),
        ("--continue", false),
        ("-c", false),
        ("--prompt", true),
        ("-p", true),
    ],
    model: &[],
    names: &["--session", "-s"],
    takes_up: None,
};

const SETTINGS: &str = "OPENCODE_CONFIG_CONTENT";

const LOOKED_THROUGH: usize = 16;

/// M-3: by itself it asks nothing. The last rule that fits counts. Those of an agent come after
/// those for all, and a project may have some that allow everything: so ours stand with each agent
/// that a chat can have, too. A subagent has rules of its own, also one that a project adds, so
/// none is started.
fn rules() -> String {
    let rule = |action: &str, resource: &str, effect: &str| json!({"action": action, "resource": resource, "effect": effect});
    let mut all = vec![rule("*", "*", "ask"), rule("read", "*", "allow")];
    all.extend(["*.env", "*.env.*", "*.env *"].map(|file| rule("read", file, "ask")));
    all.push(rule("subagent", "*", "deny"));
    let plan = [all.clone(), vec![rule("edit", "*", "deny")]].concat();
    json!({
        "permissions": all,
        "agents": {"build": {"permissions": all}, "plan": {"permissions": plan}},
    })
    .to_string()
}

impl Speaks for super::OpenCode {
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine> {
        // Settings that are given to it this way already would be lost.
        if !super::is_id(conversation) || std::env::var_os(SETTINGS).is_some() {
            return None;
        }
        let line = OPTIONS.read(Some(program), args)?;
        let Direct {
            program,
            mut args,
            mut sets,
        } = directly(OPTIONS.tool, program, args, line.before)?;
        // So would those that stand before it in the line.
        if sets.iter().any(|(name, _)| name == SETTINGS) {
            return None;
        }
        args.push("acp".to_owned());
        sets.push((SETTINGS.to_owned(), rules()));
        Some(ChatLine {
            program,
            args,
            sets,
            model: None,
        })
    }

    /// What holds it are settings, which another version may not know.
    fn keeps_to_it(&self, program: &Path) -> bool {
        crate::tools::Tool::is_as_tried(self, program) == Some(true)
    }

    fn back(&self, program: Option<&str>, args: &[String], id: &str) -> Option<Vec<String>> {
        let (mut out, line) = OPTIONS.split(program, args)?;
        out.extend(line.kept);
        out.extend(["--session".to_owned(), id.to_owned()]);
        super::is_id(id).then_some(out)
    }

    fn modes(&self) -> &'static [ChatMode] {
        &[ChatMode::Ask, ChatMode::Plan]
    }

    fn greets(&self) -> String {
        acp::greets()
    }

    fn says(&self, open: &Open, text: &str, _mode: ChatMode) -> String {
        acp::says(open, text)
    }

    fn answers(&self, asked: &Asking, yes: bool) -> String {
        acp::answers(asked, yes)
    }

    fn cannot(&self, id: &str) -> String {
        acp::cannot(id)
    }

    fn mode(&self, open: &Open, mode: ChatMode) -> Option<String> {
        acp::mode(open, MODES, mode)
    }

    fn model(&self, open: &Open, model: &str) -> Option<String> {
        Some(acp::model(open, model))
    }

    fn stops(&self, open: &Open, _turn: Option<&str>) -> Option<String> {
        Some(acp::stops(open))
    }

    fn may_there(
        &self,
        _home: &Path,
        (program, args): (Option<&str>, &[String]),
        _folder: &Path,
        _conversation: &str,
    ) -> Option<ChatMode> {
        let line = OPTIONS.read(program, args)?;
        let all = line.kept.iter().any(|word| word == "--auto");
        all.then_some(ChatMode::All)
    }

    fn hears(&self, open: &Open, line: &Value) -> Vec<Heard> {
        acp::hears(open, MODES, line)
    }

    fn named(&self, program: Option<&str>, args: &[String]) -> Option<String> {
        OPTIONS.read(program, args)?.named
    }

    fn latest(&self, home: &Path, folder: &Path) -> Vec<Latest> {
        latest(&super::database(home), folder).unwrap_or_default()
    }

    fn has(&self, home: &Path, conversation: &str) -> bool {
        super::is_id(conversation) && has(&super::database(home), conversation) == Some(true)
    }

    fn afresh(&self, program: Option<&str>, args: &[String]) -> Option<Vec<String>> {
        OPTIONS.afresh(program, args)
    }
}

fn opened(db: &Path) -> Option<Connection> {
    let db = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(200)).ok()?;
    Some(db)
}

fn has(db: &Path, conversation: &str) -> Option<bool> {
    let db = opened(db)?;
    let mut one = db.prepare("SELECT 1 FROM session_v2 WHERE id = ?1").ok()?;
    one.exists([conversation]).ok()
}

/// One with rules of its own is left out: they come after ours and may allow more.
fn latest(db: &Path, folder: &Path) -> Option<Vec<Latest>> {
    let db = opened(db)?;
    let mut all = db
        .prepare(
            "SELECT id, directory, permission, time_updated FROM session_v2
             WHERE parent_id IS NULL ORDER BY time_updated DESC LIMIT 200",
        )
        .ok()?;
    let all = all.query_map([], |row| {
        let rules: Option<String> = row.get(2)?;
        let (id, directory): (String, String) = (row.get(0)?, row.get(1)?);
        Ok((id, directory, rules, row.get::<_, i64>(3)?))
    });
    let free =
        |rules: &Option<String>| matches!(rules.as_deref(), None | Some("" | "[]" | "{}" | "null"));
    let here = all.ok()?.map_while(Result::ok);
    let here = here.filter(|(id, directory, rules, _)| {
        super::is_id(id) && same_folder(Path::new(directory), folder) && free(rules)
    });
    Some(
        here.take(LOOKED_THROUGH)
            .filter_map(|(id, _, _, written_ms)| {
                let end = end_of(&db, id)?;
                Some(Latest { written_ms, ..end })
            })
            .collect(),
    )
}

fn end_of(db: &Connection, conversation: String) -> Option<Latest> {
    let mut rows = db
        .prepare(
            "SELECT type, data, id FROM session_message
             WHERE session_id = ?1 AND type IN ('user', 'assistant') ORDER BY seq DESC LIMIT 40",
        )
        .ok()?;
    let rows = rows.query_map([&conversation], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    });
    let mut latest = Latest {
        conversation: conversation.clone(),
        ..Latest::default()
    };
    for (kind, data, id) in rows.ok()?.map_while(Result::ok) {
        let data: Value = serde_json::from_str(&data).ok()?;
        if kind == "user" {
            latest.said = string(&data["text"]);
            break;
        }
        if latest.answer.is_empty() {
            latest.answer = match texts(&data["content"]) {
                text if text.is_empty() => texts(&super::parts(db, &id).unwrap_or_default()),
                text => text,
            };
        }
    }
    Some(latest)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::tools::opencode::OpenCode;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// AC-3, M-6, M-7.
    /// Ours would take the place of the settings that the person gave it, without a word.
    #[test]
    fn a_tool_with_settings_of_its_own_in_the_line_is_no_chat() {
        let line = |sets: &str| {
            let args = [sets, "/bin/opencode"].map(str::to_owned);
            super::super::OpenCode.line("/usr/bin/env", &args, "ses_1a")
        };
        assert!(line("OPENCODE_CONFIG_CONTENT={\"theme\":\"şeker\"}").is_none());
        assert!(line("OPENCODE_CONFIG=/home/elif/own.json").is_some());
    }

    #[test]
    fn the_lines_there_and_back() {
        let given = words("--auto --session ses_old --prompt=fix");
        let line = OpenCode.line("/bin/opencode", &given, "ses_1a").unwrap();
        assert_eq!(line.args, ["acp"]);
        let set: Value = serde_json::from_str(&line.sets[0].1).unwrap();
        // Rules of an agent come after those for all: a project that has some for it would win,
        // did ours not stand there, too.
        for (agent, edits) in [("build", None), ("plan", Some("deny"))] {
            let rules = set["agents"][agent]["permissions"].as_array().expect(agent);
            let last = |action: &str, resource: &str| {
                let fits = |r: &&Value| r["resource"] == resource && r["action"] == action;
                let rule = rules.iter().rev().find(fits)?;
                rule["effect"].as_str()
            };
            assert_eq!(
                rules[0],
                json!({"action": "*", "resource": "*", "effect": "ask"})
            );
            assert_eq!(last("read", "*"), Some("allow"));
            assert_eq!(last("read", "*.env"), Some("ask"));
            assert_eq!(
                last("subagent", "*"),
                Some("deny"),
                "it has rules of its own"
            );
            assert_eq!(last("edit", "*"), edits);
            assert_eq!(rules.iter().filter(|r| r["effect"] == "allow").count(), 1);
        }
        assert_eq!(set["permissions"], set["agents"]["build"]["permissions"]);
        let back = OpenCode
            .back(Some("/bin/opencode"), &given, "ses_1a")
            .unwrap();
        assert_eq!(back, words("--auto --session ses_1a"));
        for strange in ["/other/folder", "run x", "--server http://x"] {
            assert!(
                OpenCode
                    .line("/bin/opencode", &words(strange), "ses_1a")
                    .is_none(),
                "{strange}"
            );
        }
        assert!(OpenCode.line("/bin/opencode", &[], "x; rm").is_none());
    }

    #[test]
    fn the_ends_of_the_conversations_of_a_folder_are_read() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("o.db");
        let db = Connection::open(&file).unwrap();
        db.execute_batch(
            r#"CREATE TABLE session_v2(id, directory, permission, parent_id, time_updated);
            CREATE TABLE session_message(id, session_id, type, seq, data);
            CREATE TABLE session_part(message_id, ordinal, data);
            INSERT INTO session_v2 VALUES
              ('ses_a', '/shop', NULL, NULL, 3), ('ses_b', '/other', NULL, NULL, 2),
              ('ses_c', '/shop', '[{"action":"*"}]', NULL, 1), ('ses_d', '/shop', NULL, 'ses_a', 4);
            INSERT INTO session_message VALUES
              ('m1', 'ses_a', 'user', 1, '{"text":"ilk"}'), ('m2', 'ses_a', 'user', 2, '{"text":"son ş"}'),
              ('m3', 'ses_a', 'assistant', 3, '{"content":[]}');
            INSERT INTO session_part VALUES ('m3', 0, '{"type":"text","text":"Tamam"}');"#,
        )
        .unwrap();
        let all = latest(&file, Path::new("/shop/")).unwrap();
        assert_eq!((all.len(), all[0].written_ms), (1, 3), "{all:?}");
        assert_eq!(
            (all[0].said.as_str(), all[0].answer.as_str()),
            ("son ş", "Tamam")
        );
    }
}
