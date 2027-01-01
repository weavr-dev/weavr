//! Taking up the conversation of a Claude Code that ended.
//!
//! What is known for certain, and how:
//!
//! - Weavr gives the conversation its id when it starts the tool (`--session-id`), so the first
//!   conversation of a terminal is known. A program started with `--resume <id>` names it too.
//! - The tool writes each conversation to a record of its own, named by the id, once something
//!   was said in it. Without a record there is nothing to take up.
//! - `/clear` and `/resume` inside the tool change the conversation, and nothing on the command
//!   line tells. While the tool runs, it says itself which one it has open
//!   ([`super::claude_open_since`]); the last one it was seen with is the one to take up.
//! - It may have changed again after that, or was never seen. Then another record of the same
//!   folder was written to later than that one, or at all since the terminal started. When there
//!   is none, the conversation is known: [`Continues::Yes`].
//! - When there is one, it may as well come from another terminal; which it was cannot be told.
//!   A wrong conversation is worse than none, so the tool shows its own list:
//!   [`Continues::Choose`]. Conversations of Weavr's other terminals are not counted, but only of
//!   those that ran at some time since: what an older one began may have been taken up here.
//!   Nor is one counted that a program which runs now has had open since before this terminal's
//!   tool last wrote: that program says so itself ([`super::claude_open_from`]).
//!
//! What stands on the command line does not make a known conversation less known. It only says
//! what to start the tool with again, and there a wrong guess is worse than none: a task would be
//! done twice, and a limit that is left out gives the agent more than it had (`adapter-13`, 2.1).
//!
//! The other tools have no such records that Weavr knows, or no way to name a conversation
//! beforehand: they start again from the beginning.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use weavr_types::{Continues, tool_in};

use crate::Provider;

/// Options of Claude Code that may be given again as they are, without and with a value. With
/// any other word on its command line nothing is changed there at the first start: it may be a
/// command of the tool.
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

/// The others, and what belongs to them. The options that begin something else than a
/// conversation in this terminal are missing on purpose, see [`APART`].
const MORE: [(&str, Takes); 31] = [
    ("--add-dir", Takes::Several),
    ("--allow-account-switch", Takes::Nothing),
    ("--allowed-tools", Takes::Several),
    ("--allowedTools", Takes::Several),
    ("--autocompact", Takes::One),
    ("--ax-screen-reader", Takes::Nothing),
    ("--bare", Takes::Nothing),
    ("--betas", Takes::Several),
    ("--brief", Takes::Nothing),
    ("--debug", Takes::Perhaps),
    ("-d", Takes::Perhaps),
    ("--debug-file", Takes::One),
    ("--disallowed-tools", Takes::Several),
    ("--disallowedTools", Takes::Several),
    ("--exclude-dynamic-system-prompt-sections", Takes::Nothing),
    ("--file", Takes::Several),
    ("--forward-subagent-text", Takes::Nothing),
    ("--include-hook-events", Takes::Nothing),
    ("--mcp-config", Takes::Several),
    ("--no-session-persistence", Takes::Nothing),
    ("--permission-prompts", Takes::One),
    ("--plugin-dir", Takes::One),
    ("--plugin-url", Takes::One),
    ("--prompt-suggestions", Takes::Perhaps),
    ("--remote-control", Takes::Perhaps),
    ("--remote-control-session-name-prefix", Takes::One),
    ("--restricted", Takes::Nothing),
    ("--system-prompt-snapshot", Takes::One),
    ("--tools", Takes::Several),
    // About the conversation at the start, so not given again: see `read`.
    ("--fork-session", Takes::Nothing),
    ("--from-pr", Takes::Perhaps),
];

/// With these the tool answers a program, or works somewhere else than in this terminal: such a
/// line is nothing to go on with.
const APART: [&str; 14] = [
    "--background",
    "--bg",
    "--cloud",
    "--desktop",
    "--environment",
    "--help",
    "--print",
    "--teleport",
    "--tmux",
    "--version",
    "--worktree",
    "-h",
    "-p",
    "-v",
];

/// Those of [`MORE`] that hold for a chat as well: what the agent has and may not do.
const ALSO_IN_A_CHAT: [&str; 15] = [
    "--add-dir",
    "--allow-account-switch",
    "--autocompact",
    "--bare",
    "--betas",
    "--disallowed-tools",
    "--disallowedTools",
    "--exclude-dynamic-system-prompt-sections",
    "--file",
    "--mcp-config",
    "--plugin-dir",
    "--plugin-url",
    "--restricted",
    "--system-prompt-snapshot",
    "--tools",
];

/// Those that stay behind: they are about a terminal or a log, or allow something beforehand, and
/// a chat asks (`session-16`, C-6). The way back to the terminal has them again.
const NOT_IN_A_CHAT: [&str; 11] = [
    "--allowed-tools",
    "--allowedTools",
    "--ax-screen-reader",
    "--brief",
    "--debug",
    "-d",
    "--debug-file",
    "--include-hook-events",
    "--prompt-suggestions",
    "--remote-control",
    "--remote-control-session-name-prefix",
];

/// The words after an option that belong to it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Nothing,
    One,
    /// One, unless another option follows.
    Perhaps,
    /// All up to the next option.
    Several,
}

/// The command line of a Claude Code, taken apart.
pub(super) struct Line {
    /// Everything before the tool's own arguments.
    before: usize,
    /// The options that have nothing to do with the conversation.
    kept: Vec<String>,
    /// Which of [`Line::kept`] are no common ones, each with its values.
    more: Vec<(String, Range<usize>)>,
    /// Whether an option is about the conversation, and the id it names.
    named: bool,
    id: Option<String>,
    /// Whether the id is for a new conversation.
    new: bool,
    /// What it is given to begin with, and the `--` before it. Never given a second time.
    task: Vec<String>,
    /// There is more than the common options, so a first start leaves the line alone.
    uncommon: bool,
    /// The one word that belongs to no option: a task, or a command of the tool.
    word: bool,
    /// An option was left out, because the word after it may be its value or the task.
    unclear: bool,
}

/// `8-4-4-4-12` hexadecimal digits: safe in a path and on a command line.
pub(crate) fn is_id(text: &str) -> bool {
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
        more: Vec::new(),
        named: false,
        id: None,
        new: false,
        task: Vec::new(),
        uncommon: false,
        word: false,
        unclear: false,
    };
    let mut forked = false;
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
            "--" => {
                line.task = [vec![word.clone()], words.by_ref().cloned().collect()].concat();
            }
            _ if APART.contains(&option) => return None,
            _ => {
                line.uncommon = true;
                let known = MORE.iter().find(|(name, _)| *name == option);
                let mut own = vec![word.clone()];
                let is_value = |next: &&String| !next.starts_with('-');
                match known.map(|(_, takes)| *takes) {
                    _ if inline.is_some() => {}
                    Some(Takes::Nothing) => {}
                    Some(Takes::One) => own.push(words.next()?.clone()),
                    Some(Takes::Perhaps) => own.extend(words.next_if(is_value).cloned()),
                    Some(Takes::Several) => {
                        while let Some(value) = words.next_if(is_value) {
                            own.push(value.clone());
                        }
                    }
                    None if !word.starts_with('-') => {
                        // The tool takes one task, and that is not given again.
                        if std::mem::replace(&mut line.word, true) {
                            return None;
                        }
                        continue;
                    }
                    // Several short ones in one word: nobody knows which.
                    None if !word.starts_with("--") => return None,
                    None if words.peek().is_some_and(|next| !next.starts_with('-')) => {
                        while words.next_if(is_value).is_some() {}
                        line.unclear = true;
                        continue;
                    }
                    None => {}
                }
                match option {
                    "--fork-session" => (line.named, forked) = (true, true),
                    "--from-pr" => line.named = true,
                    _ => {
                        let from = line.kept.len();
                        line.kept.extend(own);
                        line.more.push((option.to_owned(), from..line.kept.len()));
                    }
                }
            }
        }
    }
    // The one it was forked from is not its own.
    line.id = line.id.filter(|id| is_id(id) && !forked);
    Some(line)
}

/// The line, when nothing but common options is on it.
pub(super) fn common(program: Option<&str>, args: &[String]) -> Option<Line> {
    read(program, args).filter(|line| !line.uncommon)
}

/// Whether an option may be added at the end: every word on the line belongs to an option, and none
/// is a command of the tool or may be the value of an option that Weavr does not know.
pub(super) fn takes_more(program: Option<&str>, args: &[String]) -> bool {
    read(program, args).is_some_and(|line| !line.unclear && !line.word)
}

/// The options that a chat begins with; `None` when one is on the line that Weavr cannot say this
/// of. Left out without a word it could be a limit.
pub(super) fn for_a_chat(program: Option<&str>, args: &[String]) -> Option<Vec<String>> {
    let line = read(program, args).filter(|line| !line.unclear)?;
    let mut kept = line.kept;
    for (option, words) in line.more.into_iter().rev() {
        if NOT_IN_A_CHAT.contains(&option.as_str()) {
            kept.drain(words);
        } else if !ALSO_IN_A_CHAT.contains(&option.as_str()) {
            return None;
        }
    }
    Some(kept)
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
    match (common(program, args), new_id(random)) {
        (Some(mut line), Some(id)) if !line.named || again(&line) => {
            let task = std::mem::take(&mut line.task);
            [with(args, line, &["--session-id", &id]), task].concat()
        }
        _ => args.to_vec(),
    }
}

/// The arguments to start again with, in a new conversation: the tool refuses an id that has
/// been used.
pub fn afresh(program: Option<&str>, args: &[String], random: &str) -> Vec<String> {
    match (common(program, args), new_id(random)) {
        (Some(line), Some(id)) => with(args, line, &["--session-id", &id]),
        _ => crate::without_task(program, args),
    }
}

/// The arguments that take up the conversation, or have the tool ask which one; `None` when
/// there is nothing to take up. `last` is the one the tool was last seen with.
pub fn continuing(
    program: Option<&str>,
    args: &[String],
    last: Option<&str>,
    how: Continues,
) -> Option<Vec<String>> {
    let line = read(program, args)?;
    match (how, conversation(&line, last)) {
        (Continues::Yes, Some(id)) => Some(with(args, line, &["--resume", &id])),
        (Continues::Choose, _) => Some(with(args, line, &["--resume"])),
        _ => None,
    }
}

/// The one the tool was last seen with, or else the one on its command line.
fn conversation(line: &Line, last: Option<&str>) -> Option<String> {
    let last = last.filter(|id| is_id(id)).map(str::to_owned);
    last.or_else(|| line.id.clone())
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

/// What is known about the conversations of a terminal, and of those beside it.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    pub started_at_ms: i64,
    /// The one the tool was last seen with.
    pub last: Option<&'a str>,
    /// Those of other terminals that ran at some time since this one started.
    pub others: &'a [String],
    /// Those that are open in another terminal now.
    pub open: &'a [String],
    /// Those that programs which run now have open, in Weavr or not, and since when: in
    /// milliseconds since 1970.
    pub elsewhere: &'a [(String, i64)],
}

/// Whether the conversation of a tool that ran in `folder` can go on. `None` when it is no tool.
pub fn continues(
    home: &Path,
    folder: &Path,
    (program, args): (Option<&str>, &[String]),
    known: Known<'_>,
) -> Option<Continues> {
    tool_in(program, args)?;
    let Some(line) = read(program, args) else {
        return Some(Continues::No);
    };
    let projects = crate::claude_dir_of(home, program, args).join("projects");
    // The tool shortens long names in a way of its own, so the record is looked for everywhere.
    let holds = |id: &String| {
        let name = format!("{id}.jsonl");
        let folders = std::fs::read_dir(&projects).ok()?.flatten();
        let mut folders = folders.map(|f| f.path());
        folders.find(|f| f.join(&name).is_file())
    };
    let id = conversation(&line, known.last);
    if line.word && id.is_none() {
        // It may have been a command of the tool, and no conversation at all.
        return Some(Continues::No);
    }
    let found = id.as_ref().and_then(holds);
    let usual = super::folders::folder_name(folder);
    let records = records(&found.clone().unwrap_or_else(|| projects.join(usual)));
    let at =
        |ms: i64| SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(ms).unwrap_or(0));
    let started = at(known.started_at_ms);
    let own = records
        .iter()
        .find(|(record, _)| Some(record) == id.as_ref());
    // What was written before the conversation that it was seen with is no news.
    let seen = known.last.and(own).map(|(_, modified)| *modified);
    // This terminal's tool has ended. What another program had while it still ran was never its.
    let not_ours = |record: &String| {
        let mut had = known.elsewhere.iter().filter(|(id, _)| id == record);
        had.any(|(_, since)| at(*since) <= seen.unwrap_or(started))
    };
    let another = records.iter().any(|(record, modified)| {
        *modified >= started
            && seen.is_none_or(|seen| *modified > seen)
            && Some(record) != id.as_ref()
            && !known.others.contains(record)
            && !not_ours(record)
    });
    let open = id.as_ref().is_some_and(|id| known.open.contains(id));
    // What was left out is for its person to say again.
    let unclear = line.unclear && found.is_some();
    Some(match (found.is_some(), another || open || unclear) {
        (true, false) => Continues::Yes,
        (true, true) | (false, true) => Continues::Choose,
        // It was asked to go on with one that is not known here.
        (false, false) if line.named && id.is_none() && !records.is_empty() => Continues::Choose,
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
        continuing(Some("claude"), &words(line), None, how).map(|args| args.join(" "))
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
            "fix-it -- more",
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

    /// `adapter-8` D-2.
    #[test]
    fn a_task_is_given_with_the_first_start_only() {
        let line = "--model opus -- --fix it";
        let first = named(line);
        assert_eq!(
            first,
            format!("--model opus --session-id {NEW} -- --fix it")
        );
        assert_eq!(again(&first), format!("--model opus --session-id {NEW}"));
        assert_eq!(
            goes_on(&first, Continues::Yes).unwrap(),
            format!("--model opus --resume {NEW}")
        );
        // Nor by a tool whose conversations Weavr cannot name.
        let args = words("--model gpt -- fix it");
        assert_eq!(afresh(Some("codex"), &args, RANDOM), ["--model", "gpt"]);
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
    }

    /// `adapter-13` L-1 to L-3: once the conversation is known, the command line only says what
    /// to start the tool with again.
    #[test]
    fn what_it_was_started_with_does_not_lose_a_known_conversation() {
        let records = Records::new();
        records.has(ONE, 60);
        let seen = |line: &str| records.say_seen(line, Some(ONE), &[], &[]);
        let again = |line: &str, how| {
            let args = continuing(Some("claude"), &words(line), Some(ONE), how);
            args.map(|args| args.join(" "))
        };
        for (line, kept) in [
            (
                "--model opus --effort high --remote-control review fix-it",
                "--model opus --effort high --remote-control review ",
            ),
            (
                "--remote-control --model opus",
                "--remote-control --model opus ",
            ),
            ("fix-it", ""),
            ("--model opus fix-it --verbose", "--model opus --verbose "),
            ("--add-dir a b --chrome fix-it", "--add-dir a b --chrome "),
            (
                "--allowedTools Bash Read -- fix it",
                "--allowedTools Bash Read ",
            ),
            ("--disallowed-tools=Bash fix-it", "--disallowed-tools=Bash "),
            // Nobody has heard of these, and it is clear what belongs to them.
            ("--of-tomorrow --model opus", "--of-tomorrow --model opus "),
            ("--of-tomorrow=x fix-it", "--of-tomorrow=x "),
            ("--model opus --of-tomorrow", "--model opus --of-tomorrow "),
            // About the conversation it had at the start.
            (
                &format!("--resume {TWO} --fork-session --verbose"),
                "--verbose ",
            ),
            ("--from-pr 12 --verbose", "--verbose "),
        ] {
            assert_eq!(seen(line), Some(Continues::Yes), "{line}");
            let expected = Some(format!("{kept}--resume {ONE}"));
            assert_eq!(again(line, Continues::Yes), expected, "{line}");
        }
        // The word may be a value or the task: nobody guesses, and the person is asked.
        for (line, kept) in [
            ("--model opus --of-tomorrow word", "--model opus "),
            ("--of-tomorrow a b --verbose", "--verbose "),
        ] {
            assert_eq!(seen(line), Some(Continues::Choose), "{line}");
            let expected = Some(format!("{kept}--resume"));
            assert_eq!(again(line, Continues::Choose), expected, "{line}");
        }
        // These begin something else, or hold no conversation of this terminal.
        for line in [
            "-p fix-it",
            "--print",
            "--worktree x",
            "-w",
            "--bg fix-it",
            "--cloud",
            "--teleport",
            "-xyz",
            "mcp list",
        ] {
            assert_eq!(seen(line), Some(Continues::No), "{line}");
            assert_eq!(again(line, Continues::Yes), None, "{line}");
        }
        // Named on the command line it is known, too; the task is not given a second time.
        let line = format!("--session-id {ONE} deploy-it");
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::Yes));
        assert_eq!(
            goes_on(&line, Continues::Yes),
            Some(format!("--resume {ONE}"))
        );
        // What was forked is not the one it was forked from, and that was all that is known.
        let line = format!("--resume {ONE} --fork-session");
        assert_eq!(records.say(&line, &[], &[]), Some(Continues::Choose));
        assert_eq!(named_conversation(Some("claude"), &words(&line)), None);
        // Never seen: one word may be a command of the tool instead of a task.
        records.has(TWO, 90);
        assert_eq!(records.say("doctor", &[], &[]), Some(Continues::No));
    }

    /// What is not in the list goes to the tool as its person wrote it.
    #[test]
    fn a_first_start_is_changed_only_when_every_word_is_common() {
        for line in ["--remote-control review", "--of-tomorrow", "--add-dir a"] {
            assert_eq!(named(line), line);
            assert_eq!(again(line), line);
        }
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
            self.say_seen(line, None, others, open)
        }

        fn say_seen(
            &self,
            line: &str,
            last: Option<&str>,
            others: &[&str],
            open: &[&str],
        ) -> Option<Continues> {
            let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
            let args = words(line);
            let started = (Some("claude"), args.as_slice());
            let folder = Path::new(FOLDER);
            let (others, open) = (owned(others), owned(open));
            let known = Known {
                started_at_ms: NOW,
                last,
                others: &others,
                open: &open,
                elsewhere: &[],
            };
            continues(self.home.path(), folder, started, known)
        }

        /// With one conversation open in another program, `since` seconds after the terminal
        /// started.
        fn say_beside(&self, last: Option<&str>, id: &str, since: i64) -> Option<Continues> {
            let known = Known {
                started_at_ms: NOW,
                last,
                others: &[],
                open: &[],
                elsewhere: &[(id.to_owned(), NOW + since * 1000)],
            };
            let args = words(&format!("--session-id {ONE}"));
            let started = (Some("claude"), args.as_slice());
            continues(self.home.path(), Path::new(FOLDER), started, known)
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

    /// What the tool said it has open counts more than its command line, until something else
    /// was written later.
    #[test]
    fn the_conversation_it_was_seen_with_goes_on() {
        let records = Records::new();
        let line = format!("--model opus --session-id {ONE}");
        let seen =
            |others: &[&str], open: &[&str]| records.say_seen(&line, Some(TWO), others, open);
        assert_eq!(seen(&[], &[]), Some(Continues::No));
        // Nothing was said in the first one, and the other is older than the terminal.
        records.has(TWO, -60);
        assert_eq!(seen(&[], &[]), Some(Continues::Yes));
        records.has(ONE, 60);
        records.has(TWO, 90);
        assert_eq!(seen(&[], &[]), Some(Continues::Yes));
        assert_eq!(seen(&[], &[TWO]), Some(Continues::Choose));
        assert_eq!(seen(&[], &[ONE]), Some(Continues::Yes));
        // It went back after it was seen.
        records.has(ONE, 120);
        assert_eq!(seen(&[], &[]), Some(Continues::Choose));
        assert_eq!(seen(&[ONE], &[]), Some(Continues::Yes));
        // Cleared, and nothing said since: what was there before is the person's to choose.
        let empty = "11111111-2222-4333-8444-777777777777";
        let cleared = records.say_seen(&line, Some(empty), &[], &[]);
        assert_eq!(cleared, Some(Continues::Choose));

        let args = |last, how| {
            let args = continuing(Some("claude"), &words(&line), last, how);
            args.map(|args| args.join(" "))
        };
        let there = Some(format!("--model opus --resume {TWO}"));
        assert_eq!(args(Some(TWO), Continues::Yes), there);
        let first = Some(format!("--model opus --resume {ONE}"));
        assert_eq!(args(Some("no id"), Continues::Yes), first);
        let list = Some("--model opus --resume".to_owned());
        assert_eq!(args(Some(TWO), Continues::Choose), list);
    }

    /// `adapter-13`, L-5.
    #[test]
    fn a_conversation_that_another_program_had_all_along_is_not_this_terminals() {
        let records = Records::new();
        records.has(ONE, 60);
        records.has(TWO, 90);
        for last in [Some(ONE), None] {
            assert_eq!(records.say_beside(last, TWO, -30), Some(Continues::Yes));
        }
        assert_eq!(records.say_beside(Some(ONE), TWO, 30), Some(Continues::Yes));
        // Taken up there only after this one was last written to: it may have begun here.
        assert_eq!(
            records.say_beside(Some(ONE), TWO, 75),
            Some(Continues::Choose)
        );
        // Nobody knows when this terminal was last in its own, so only the start counts.
        assert_eq!(records.say_beside(None, TWO, 30), Some(Continues::Choose));
        // One more that nobody has open.
        records.has("11111111-2222-4333-8444-777777777777", 80);
        assert_eq!(
            records.say_beside(Some(ONE), TWO, -30),
            Some(Continues::Choose)
        );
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
        let known = Known {
            started_at_ms: NOW,
            last: None,
            others: &[],
            open: &[],
            elsewhere: &[],
        };
        let records = Records::new();
        records.has(ONE, 60);
        let args = words(&format!("--session-id {ONE}"));
        let long = Path::new("/another/spelling");
        let started = (Some("claude"), args.as_slice());
        let said = continues(records.home.path(), long, started, known);
        assert_eq!(said, Some(Continues::Yes));
        let shell = (Some("cmd.exe"), args.as_slice());
        let said = continues(records.home.path(), long, shell, known);
        assert_eq!(said, None);
        let codex = continues(records.home.path(), long, (Some("codex"), &[]), known);
        assert_eq!(codex, Some(Continues::No));
    }
}
