//! Antigravity as a chat, through its own `agy acp` (`adapter-17`). Its terms allow another
//! interface around the unmodified program (`session-16`, 5).

use std::path::Path;
use std::time::SystemTime;

use serde_json::Value;
use weavr_types::{ChatMode, Provider};

use super::tasks::{is_plain, record_in};
use crate::acp::{self, Modes};
use crate::chat::{Asking, ChatLine, END_BYTES, Heard, Latest, Open, Speaks};
use crate::command_line::{Direct, Options, directly, value_of};
use crate::record::{Event, read_from, since_1970};

const MODES: Modes = &[
    (ChatMode::Ask, "default"),
    (ChatMode::Edits, "accept-edits"),
    (ChatMode::Plan, "plan"),
    (ChatMode::Auto, "auto"),
];

const OPTIONS: Options = Options {
    tool: Provider::Antigravity,
    kept: &[
        ("--dangerously-skip-permissions", false),
        ("--mode", true),
        ("--model", true),
        ("--remote-control", false),
    ],
    once: &[
        ("--conversation", true),
        ("--resume", true),
        ("-r", true),
        ("--continue", false),
        ("-c", false),
        ("--prompt-interactive", true),
        ("-i", true),
    ],
    model: &["--model"],
    names: &["--conversation", "--resume", "-r"],
    takes_up: None,
};

/// The conversations looked through, the newest first.
const LOOKED_THROUGH: usize = 16;

impl Speaks for super::Antigravity {
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine> {
        let line = OPTIONS.read(Some(program), args)?;
        let Direct {
            program,
            mut args,
            sets,
        } = directly(OPTIONS.tool, program, args, line.before)?;
        args.push("acp".to_owned());
        is_plain(conversation).then_some(ChatLine {
            program,
            args,
            sets,
            model: line.model,
        })
    }

    fn back(&self, program: Option<&str>, args: &[String], id: &str) -> Option<Vec<String>> {
        let (mut out, line) = OPTIONS.split(program, args)?;
        out.extend(line.kept);
        out.extend(["--conversation".to_owned(), id.to_owned()]);
        is_plain(id).then_some(out)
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
        let kept = OPTIONS.read(program, args)?.kept;
        if kept.iter().any(|w| w == "--dangerously-skip-permissions") {
            return Some(ChatMode::All);
        }
        let named = value_of(&kept, &["--mode"])?;
        let known = MODES.iter().find(|(_, name)| *name == named);
        known.map(|(mode, _)| *mode)
    }

    fn hears(&self, open: &Open, line: &Value) -> Vec<Heard> {
        acp::hears(open, MODES, line)
    }

    fn named(&self, program: Option<&str>, args: &[String]) -> Option<String> {
        OPTIONS.read(program, args)?.named
    }

    fn latest(&self, home: &Path, _folder: &Path) -> Vec<Latest> {
        let mut all: Vec<_> = super::conversations(home)
            .filter_map(|folder| {
                let id = folder.file_name()?.to_str()?.to_owned();
                let record = record_in(&folder);
                let at = std::fs::metadata(&record).ok()?.modified().ok()?;
                (is_plain(&id) && may_be_open(home, &id)).then_some((at, id, record))
            })
            .collect();
        all.sort_by_key(|(at, ..): &(SystemTime, _, _)| std::cmp::Reverse(*at));
        all.truncate(LOOKED_THROUGH);
        all.into_iter()
            .map(|(at, id, record)| Latest {
                written_ms: since_1970(at),
                ..end_of(id, &record)
            })
            .collect()
    }

    fn has(&self, home: &Path, conversation: &str) -> bool {
        let mut all = super::conversations(home);
        is_plain(conversation) && all.any(|f| f.ends_with(conversation) && record_in(&f).is_file())
    }

    fn afresh(&self, program: Option<&str>, args: &[String]) -> Option<Vec<String>> {
        OPTIONS.afresh(program, args)
    }
}

/// On Windows it holds a lock on the file of a conversation that is open in a terminal, and such a
/// file cannot be read. Elsewhere that does not show.
fn may_be_open(home: &Path, id: &str) -> bool {
    let locks = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("presence");
    let lock = locks.join(format!("{id}.lock"));
    !cfg!(windows) || (lock.is_file() && std::fs::read(lock).is_err())
}

fn end_of(conversation: String, record: &Path) -> Latest {
    let long = std::fs::metadata(record).map_or(0, |m| m.len());
    let bytes = read_from(record, long.saturating_sub(END_BYTES)).unwrap_or_default();
    let lines = bytes.split(|b| *b == b'\n');
    let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    let mut latest = Latest {
        conversation,
        ..Latest::default()
    };
    for event in lines.filter_map(|l| super::event(&l)) {
        match event {
            Event::Said(text) => {
                // What the person wrote, without what the tool puts around it.
                let own = text.split("<USER_REQUEST>").nth(1);
                let own = own.and_then(|rest| rest.split("</USER_REQUEST>").next());
                latest.said = own.unwrap_or(&text).trim().to_owned();
                latest.answer.clear();
            }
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
    use crate::tools::antigravity::Antigravity;

    const ID: &str = "11111111-2222-4333-8444-555555555555";

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// AC-3, M-6, M-7.
    #[test]
    fn the_lines_there_and_back() {
        let given = words("--dangerously-skip-permissions --model m --conversation old");
        let line = Antigravity.line("/bin/agy", &given, ID).unwrap();
        assert_eq!(
            (line.args, line.model.as_deref()),
            (words("acp"), Some("m"))
        );
        let back = Antigravity
            .back(Some("/bin/agy"), &given, ID)
            .unwrap()
            .join(" ");
        assert_eq!(
            back,
            format!("--dangerously-skip-permissions --model m --conversation {ID}")
        );
        let named = Antigravity.named(Some("/bin/agy"), &given);
        assert_eq!(named.as_deref(), Some("old"));
        let shell = words(r"/d /k call C:\bin\agy.exe --prompt-interactive=fix");
        let back = Antigravity
            .back(Some("cmd.exe"), &shell, ID)
            .unwrap()
            .join(" ");
        assert_eq!(
            back,
            format!(r"/d /k call C:\bin\agy.exe --conversation {ID}")
        );
        for strange in ["--sandbox", "models", "--add-dir x", "--model", "-p hi"] {
            assert!(
                Antigravity.line("/bin/agy", &words(strange), ID).is_none(),
                "{strange}"
            );
        }
        assert!(Antigravity.line("/bin/agy", &[], "no id; rm").is_none());
        assert!(Antigravity.line("/bin/claude", &[], ID).is_none());
    }

    #[test]
    fn the_end_of_a_conversation_is_read() {
        let home = tempfile::tempdir().unwrap();
        let record = home.path().join("t.jsonl");
        let lines = [
            r#"{"type":"USER_INPUT","content":"<USER_REQUEST>\nmerhaba ş\n</USER_REQUEST>\n<X>1</X>"}"#,
            r#"{"type":"PLANNER_RESPONSE","step_index":1,"status":"DONE","content":"Selam!"}"#,
            r#"{"type":"PLANNER_RESPONSE","step_index":2,"status":"DONE"}"#,
        ];
        std::fs::write(&record, lines.join("\n")).unwrap();
        let end = end_of("a".into(), &record);
        assert_eq!(
            (end.said.as_str(), end.answer.as_str()),
            ("merhaba ş", "Selam!")
        );
    }
}
