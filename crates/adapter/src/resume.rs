//! Taking up the conversation of a Claude Code that ended.
//!
//! What is known for certain, and how:
//!
//! - Weavr gives the conversation its id when it starts the tool (`--session-id`), so the first
//!   conversation of a terminal is known. A program started with `--resume <id>` names it too.
//! - The tool writes each conversation to a record of its own, named by the id, once something
//!   was said in it. Without a record there is nothing to take up.
//! - `/clear` and `/resume` inside the tool change the conversation, and nothing on the command
//!   line tells. But then another record of the same folder was written to after the terminal
//!   started. When there is none, the conversation is the named one: [`Continues::Yes`].
//! - When there is one, it may as well come from another terminal; which it was cannot be told.
//!   A wrong conversation is worse than none, so the tool shows its own list:
//!   [`Continues::Choose`]. Conversations that other terminals of Weavr began are not counted.
//!
//! The other tools have no such records that Weavr knows, or no way to name a conversation
//! beforehand: they start again from the beginning.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use weavr_types::{Continues, tool_in};

use crate::Provider;

/// Options of Claude Code that may be given again as they are, without and with a value. With
/// any other word on its command line nothing is changed there: it may be a task to begin with,
/// and that must not be given twice.
const PLAIN: [&str; 9] = [
    "--allow-dangerously-skip-permissions",
    "--chrome",
    "--dangerously-skip-permissions",
    "--disable-slash-commands",
    "--ide",
    "--no-chrome",
    "--safe-mode",
    "--strict-mcp-config",
    "--verbose",
];
const WITH_VALUE: [&str; 11] = [
    "--agent",
    "--agents",
    "--append-system-prompt",
    "--effort",
    "--fallback-model",
    "--model",
    "--name",
    "--permission-mode",
    "--setting-sources",
    "--settings",
    "--system-prompt",
];

/// The command line of a Claude Code, taken apart.
struct Line {
    /// Everything before the tool's own arguments.
    before: usize,
    /// The options that have nothing to do with the conversation.
    kept: Vec<String>,
    /// Whether an option is about the conversation, and the id it names.
    named: bool,
    id: Option<String>,
    /// Whether the id is for a new conversation.
    new: bool,
}

/// `8-4-4-4-12` hexadecimal digits: safe in a path and on a command line.
fn is_id(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|p| p.len()).collect();
    lengths == [8, 4, 4, 4, 12] && parts.concat().bytes().all(|b| b.is_ascii_hexdigit())
}

fn read(program: Option<&str>, args: &[String]) -> Option<Line> {
    let (Provider::ClaudeCode, before) = tool_in(program, args)? else {
        return None;
    };
    let mut line = Line {
        before,
        kept: Vec::new(),
        named: false,
        id: None,
        new: false,
    };
    let mut words = args.get(before..)?.iter().peekable();
    while let Some(word) = words.next() {
        let (option, inline) = match word.split_once('=') {
            Some((option, value)) if option.starts_with("--") => (option, Some(value.to_owned())),
            _ => (word.as_str(), None),
        };
        let mut value = || inline.clone().or_else(|| words.next().cloned());
        match option {
            "--session-id" => {
                (line.named, line.new) = (true, true);
                line.id = Some(value()?);
            }
            "--resume" | "-r" => {
                line.named = true;
                line.id = match inline {
                    Some(id) => Some(id),
                    None => words.next_if(|next| !next.starts_with('-')).cloned(),
                };
            }
            "--continue" | "-c" => line.named = true,
            "-n" => line.kept.extend([word.clone(), value()?]),
            _ if PLAIN.contains(&word.as_str()) => line.kept.push(word.clone()),
            _ if WITH_VALUE.contains(&option) => {
                line.kept.push(word.clone());
                if inline.is_none() {
                    line.kept.push(words.next()?.clone());
                }
            }
            _ => return None,
        }
    }
    line.id = line.id.filter(|id| is_id(id));
    Some(line)
}

/// `random`, 32 hexadecimal digits, as an id the tool takes.
fn new_id(random: &str) -> Option<String> {
    let mut hex: Vec<char> = random.chars().collect();
    if hex.len() != 32 {
        return None;
    }
    // Version 4, of the usual kind.
    (hex[12], hex[16]) = ('4', '8');
    let part = |from: usize, to: usize| hex[from..to].iter().collect::<String>();
    let parts = [(0, 8), (8, 12), (12, 16), (16, 20), (20, 32)];
    Some(parts.map(|(from, to)| part(from, to)).join("-"))
}

fn with(args: &[String], line: Line, more: &[&str]) -> Vec<String> {
    let mut out = args[..line.before].to_vec();
    out.extend(line.kept);
    out.extend(more.iter().map(|word| (*word).to_owned()));
    out
}

/// The arguments to start with, so that the conversation is known from its beginning. Unchanged
/// when they name one, or when Weavr does not know all of them. A new conversation cannot have
/// one of the names in `used`: the tool would refuse, so it gets another.
pub fn naming(
    program: Option<&str>,
    args: &[String],
    random: &str,
    used: &[String],
) -> Vec<String> {
    let again = |line: &Line| line.new && line.id.as_ref().is_some_and(|id| used.contains(id));
    match (read(program, args), new_id(random)) {
        (Some(line), Some(id)) if !line.named || again(&line) => {
            with(args, line, &["--session-id", &id])
        }
        _ => args.to_vec(),
    }
}

/// The arguments to start again with, in a new conversation: the tool refuses an id that has
/// been used.
pub fn afresh(program: Option<&str>, args: &[String], random: &str) -> Vec<String> {
    match (read(program, args), new_id(random)) {
        (Some(line), Some(id)) => with(args, line, &["--session-id", &id]),
        _ => args.to_vec(),
    }
}

/// The arguments that take up the conversation, or have the tool ask which one; `None` when
/// there is nothing to take up.
pub fn continuing(program: Option<&str>, args: &[String], how: Continues) -> Option<Vec<String>> {
    let line = read(program, args)?;
    match (how, line.id.clone()) {
        (Continues::Yes, Some(id)) => Some(with(args, line, &["--resume", &id])),
        (Continues::Choose, _) => Some(with(args, line, &["--resume"])),
        _ => None,
    }
}

/// The conversation that a command line names.
pub fn named_conversation(program: Option<&str>, args: &[String]) -> Option<String> {
    read(program, args)?.id
}

/// The records of a folder's conversations: the id, and when it was last written to.
fn records(folder: &Path) -> Vec<(String, SystemTime)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let record = |path: PathBuf| {
        let id = path
            .file_stem()?
            .to_str()
            .filter(|id| is_id(id))?
            .to_owned();
        let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
        (path.extension()? == "jsonl").then_some((id, modified))
    };
    entries.filter_map(|entry| record(entry.path())).collect()
}

/// Whether the conversation of a tool that ran in `folder` since `started_at_ms` can go on.
/// `others` are the conversations that other terminals name, `open` those of them that run now.
/// `None` when it is no tool.
pub fn continues(
    home: &Path,
    folder: &Path,
    (program, args): (Option<&str>, &[String]),
    started_at_ms: i64,
    others: &[String],
    open: &[String],
) -> Option<Continues> {
    tool_in(program, args)?;
    let Some(line) = read(program, args) else {
        return Some(Continues::No);
    };
    let projects = crate::claude_dir(home).join("projects");
    // The tool shortens long names in a way of its own, so the record is looked for everywhere.
    let holds = |id: &String| {
        let name = format!("{id}.jsonl");
        let folders = std::fs::read_dir(&projects).ok()?.flatten();
        let mut folders = folders.map(|f| f.path());
        folders.find(|f| f.join(&name).is_file())
    };
    let found = line.id.as_ref().and_then(holds);
    let usual = crate::conversation::folder_name(folder);
    let records = records(&found.clone().unwrap_or_else(|| projects.join(usual)));
    let started = SystemTime::UNIX_EPOCH
        + Duration::from_millis(u64::try_from(started_at_ms).unwrap_or_default());
    let another = records.iter().any(|(id, modified)| {
        *modified >= started && line.id.as_ref() != Some(id) && !others.contains(id)
    });
    let open = line.id.as_ref().is_some_and(|id| open.contains(id));
    Some(match (found.is_some(), another || open) {
        (true, false) => Continues::Yes,
        (true, true) | (false, true) => Continues::Choose,
        // It was asked to go on with one that is not known here.
        (false, false) if line.named && line.id.is_none() && !records.is_empty() => {
            Continues::Choose
        }
        (false, false) => Continues::No,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const RANDOM: &str = "0123456789abcdef0123456789abcdef";
    const NEW: &str = "01234567-89ab-4def-8123-456789abcdef";
    const ONE: &str = "11111111-2222-4333-8444-555555555555";
    const TWO: &str = "11111111-2222-4333-8444-666666666666";

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn named(line: &str) -> String {
        naming(Some("claude"), &words(line), RANDOM, &[]).join(" ")
    }

    fn again(line: &str) -> String {
        afresh(Some("claude"), &words(line), RANDOM).join(" ")
    }

    fn goes_on(line: &str, how: Continues) -> Option<String> {
        continuing(Some("claude"), &words(line), how).map(|args| args.join(" "))
    }

    #[test]
    fn a_conversation_gets_its_id_at_the_start() {
        assert_eq!(named(""), format!("--session-id {NEW}"));
        assert_eq!(
            named("--model opus --verbose"),
            format!("--model opus --verbose --session-id {NEW}")
        );
        // Whoever names one, or says something Weavr does not know, is left alone.
        for own in [
            "--resume",
            "-c",
            "mcp list",
            "--model opus fix-it",
            "--name",
        ] {
            assert_eq!(named(own), own);
        }
        let own = format!("--session-id {ONE}");
        assert_eq!(named(&own), own);
        let shell = words("/d /k call C:\\bin\\claude.cmd");
        let args = naming(Some("cmd.exe"), &shell, RANDOM, &[]);
        assert_eq!(args[4..], ["--session-id", NEW]);
        // No other tool takes one.
        assert!(naming(Some("codex"), &[], RANDOM, &[]).is_empty());
        assert!(naming(None, &[], RANDOM, &[]).is_empty());
    }

    #[test]
    fn starting_again_is_a_new_conversation_with_the_same_options() {
        for before in ["--session-id", "--resume", "-r"] {
            assert_eq!(
                again(&format!("--model opus {before} {ONE} --verbose")),
                format!("--model opus --verbose --session-id {NEW}")
            );
        }
        assert_eq!(again("--worktree x"), "--worktree x");
    }

    #[test]
    fn going_on_names_the_conversation_or_has_the_tool_ask() {
        let line = format!("--model=opus --session-id {ONE}");
        let expected = format!("--model=opus --resume {ONE}");
        assert_eq!(goes_on(&line, Continues::Yes), Some(expected));
        let asks = Some("--model=opus --resume".to_owned());
        assert_eq!(goes_on(&line, Continues::Choose), asks);
        assert_eq!(goes_on(&line, Continues::No), None);
        let same = format!("--resume {ONE}");
        assert_eq!(goes_on(&same, Continues::Yes), Some(same));
        // A name is no id: it could find another one.
        assert_eq!(goes_on("--resume deploy", Continues::Yes), None);
        // A task on the command line would be given twice.
        let task = format!("--session-id {ONE} deploy-it");
        assert_eq!(goes_on(&task, Continues::Yes), None);
    }

    struct Records {
        home: tempfile::TempDir,
    }

    const FOLDER: &str = "/code/shop-api";
    /// The terminal started now, as far as the records are concerned.
    const NOW: i64 = 1_797_951_600_000;

    impl Records {
        fn new() -> Records {
            Records {
                home: tempfile::tempdir().unwrap(),
            }
        }

        /// A record last written to `after` seconds after the terminal started.
        fn has(&self, id: &str, after: i64) {
            let folder = crate::claude_dir(self.home.path()).join("projects");
            let folder = folder.join("-code-shop-api");
            std::fs::create_dir_all(&folder).unwrap();
            let file = std::fs::File::create(folder.join(format!("{id}.jsonl"))).unwrap();
            let at = u64::try_from(NOW + after * 1000).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(at))
                .unwrap();
        }

        fn say(&self, line: &str, others: &[&str], open: &[&str]) -> Option<Continues> {
            let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
            let args = words(line);
            let started = (Some("claude"), args.as_slice());
            let folder = Path::new(FOLDER);
            let (others, open) = (owned(others), owned(open));
            continues(self.home.path(), folder, started, NOW, &others, &open)
        }
    }

    #[test]
    fn only_a_conversation_known_for_certain_goes_on() {
        let records = Records::new();
        let line = format!("--session-id {ONE}");
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::No));
        // Nothing was said in it, and what is older is none of its business.
        records.has(TWO, -60);
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::No));
        records.has(ONE, 60);
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::Yes));
        // It runs in another terminal by now.
        assert_eq!(records.say(&line, &[], &[ONE]), Some(Continues::Choose));
        // Another one was written to since: perhaps after `/clear` in this terminal.
        records.has(TWO, 90);
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::Choose));
        // Unless it is known to be another terminal's.
        assert_eq!(records.say(&line, &[TWO], &[]), Some(Continues::Yes));
    }

    #[test]
    fn without_a_known_conversation_the_tool_asks_or_begins_anew() {
        let records = Records::new();
        assert_eq!(records.say("", &[], &[]), Some(Continues::No));
        assert_eq!(records.say("--resume", &[], &[]), Some(Continues::No));
        records.has(TWO, -60);
        assert_eq!(records.say("--resume", &[], &[]), Some(Continues::Choose));
        assert_eq!(records.say("--model opus", &[], &[]), Some(Continues::No));
        records.has(TWO, 60);
        let since = records.say("--model opus", &[], &[]);
        assert_eq!(since, Some(Continues::Choose));
        assert_eq!(records.say("fix-it", &[], &[]), Some(Continues::No));
        // What the tool keeps beside the conversations is none of them.
        let records = Records::new();
        records.has("agent-a1b2", 60);
        assert_eq!(records.say("", &[], &[]), Some(Continues::No));
    }

    #[test]
    fn a_record_in_a_folder_of_another_name_is_found() {
        let records = Records::new();
        records.has(ONE, 60);
        let args = words(&format!("--session-id {ONE}"));
        let long = Path::new("/another/spelling");
        let started = (Some("claude"), args.as_slice());
        let said = continues(records.home.path(), long, started, NOW, &[], &[]);
        assert_eq!(said, Some(Continues::Yes));
        let shell = (Some("cmd.exe"), args.as_slice());
        let said = continues(records.home.path(), long, shell, NOW, &[], &[]);
        assert_eq!(said, None);
        let codex = continues(
            records.home.path(),
            long,
            (Some("codex"), &[]),
            NOW,
            &[],
            &[],
        );
        assert_eq!(codex, Some(Continues::No));
    }
}
