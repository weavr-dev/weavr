//! What a person set for the agents of this computer (`adapter-20`): the list of it in a file. Who
//! starts them is told from outside.

use std::collections::BTreeMap;
use std::path::PathBuf;

use weavr_client::AgentEntry;
use weavr_types::{ChatMode, shown_text};

use crate::paths::StatePaths;

const MOST: usize = 50;
const LONGEST_NAME: usize = 40;
const MOST_WORDS: usize = 40;
const LONGEST_WORD: usize = 2_000;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kept {
    may: Option<ChatMode>,
    first: Option<String>,
    entries: Vec<AgentEntry>,
}

pub(crate) struct Entries {
    file: PathBuf,
    kept: Kept,
}

/// The name of a variable, as every system takes it.
fn is_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !name.is_empty() && name.chars().all(plain) && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// What a command line and a variable can carry.
fn is_word(word: &str) -> bool {
    word.len() <= LONGEST_WORD && !word.contains(|c: char| c.is_control())
}

/// The code of why it cannot be taken.
fn check(entry: &AgentEntry) -> Result<(), &'static str> {
    let words = entry.args.iter().chain(&entry.program);
    let values = entry.variables.values();
    if entry.args.len() > MOST_WORDS
        || entry.variables.len() > MOST_WORDS
        || !words.chain(values).all(|word| is_word(word))
        || entry.args.iter().any(String::is_empty)
    {
        return Err("entry_invalid");
    }
    if !entry.variables.keys().all(|name| is_name(name)) {
        return Err("variable_invalid");
    }
    let mut variables = entry.variables.iter();
    // Of an option with its value, too; a word alone has no name.
    let key_in = |word: &String| {
        let (name, value) = word.split_once('=').unwrap_or(("", word));
        weavr_adapter::looks_like_a_key(name, value)
    };
    if variables.any(|(name, value)| weavr_adapter::looks_like_a_key(name, value))
        || entry.args.iter().any(key_in)
    {
        return Err("looks_like_a_key");
    }
    Ok(())
}

fn without_empty(field: &mut Option<String>) {
    *field = field
        .take()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
}

impl Entries {
    pub fn load(paths: &StatePaths) -> Entries {
        let file = paths.root.join("agents.json");
        let kept = crate::files::read_or_put_aside(&file);
        Entries {
            file,
            kept: kept.ok().flatten().unwrap_or_default(),
        }
    }

    fn save(&self) -> Result<(), &'static str> {
        let text = serde_json::to_vec_pretty(&self.kept).map_err(|_| "entries_not_saved")?;
        crate::files::write(&self.file, &text).map_err(|_| "entries_not_saved")
    }

    pub fn may(&self) -> Option<ChatMode> {
        self.kept.may
    }

    pub fn first(&self) -> Option<&str> {
        self.kept.first.as_deref()
    }

    /// What holds for the tool itself; as the tool has it, where nothing was set.
    pub fn of_tool(&self, tool: &str) -> AgentEntry {
        let kept = self.kept.entries.iter().find(|one| one.id == tool);
        kept.cloned().unwrap_or_else(|| AgentEntry {
            id: tool.to_owned(),
            tool: tool.to_owned(),
            ..AgentEntry::default()
        })
    }

    /// Those that a person added, in their order.
    pub fn own(&self) -> impl Iterator<Item = &AgentEntry> {
        self.kept.entries.iter().filter(|one| one.id != one.tool)
    }

    /// One that a person added, by its id or the name they gave it.
    pub fn named(&self, name: &str) -> Option<&AgentEntry> {
        let by_id = self.own().find(|one| one.id == name);
        by_id.or_else(|| self.own().find(|one| one.name.eq_ignore_ascii_case(name)))
    }

    /// Takes over one that is changed or, without an id, new: `new_id` is its id then.
    pub fn set(
        &mut self,
        mut entry: AgentEntry,
        new_id: String,
        tools: &[String],
    ) -> Result<(), &'static str> {
        for field in [&mut entry.program, &mut entry.model, &mut entry.effort] {
            without_empty(field);
        }
        if !tools.contains(&entry.tool) {
            return Err("unknown_tool");
        }
        check(&entry)?;
        let is_new = entry.id.is_empty();
        if entry.id == entry.tool {
            entry.name = String::new();
        } else {
            entry.name = shown_text(entry.name.trim()).replace('\n', " ");
            let taken = self
                .own()
                .any(|one| one.id != entry.id && one.name.eq_ignore_ascii_case(&entry.name));
            let of_tool = tools
                .iter()
                .any(|tool| tool.eq_ignore_ascii_case(&entry.name));
            if entry.name.is_empty() || entry.name.chars().count() > LONGEST_NAME {
                return Err("entry_name_invalid");
            }
            if taken || of_tool {
                return Err("entry_name_taken");
            }
        }
        let at = self.kept.entries.iter().position(|one| one.id == entry.id);
        match at {
            Some(at) if !is_new => self.kept.entries[at] = entry,
            _ if is_new => {
                if self.kept.entries.len() >= MOST {
                    return Err("too_many_entries");
                }
                entry.id = new_id;
                self.kept.entries.push(entry);
            }
            _ if entry.id == entry.tool => self.kept.entries.push(entry),
            _ => return Err("entry_gone"),
        }
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<(), &'static str> {
        let many = self.kept.entries.len();
        self.kept.entries.retain(|one| one.id != id);
        if self.kept.entries.len() == many {
            return Err("entry_gone");
        }
        if self.kept.first.as_deref() == Some(id) {
            self.kept.first = None;
        }
        self.save()
    }

    pub fn set_all(
        &mut self,
        may: Option<ChatMode>,
        first: Option<String>,
    ) -> Result<(), &'static str> {
        (self.kept.may, self.kept.first) = (may, first);
        self.save()
    }
}

/// `program` with its variables, as a line that every part of Weavr understands: what has to know
/// where the tool keeps its files reads it there, also after a restart (E-17).
pub(crate) fn with_variables(
    variables: &BTreeMap<String, String>,
    program: String,
    args: Vec<String>,
) -> (String, Vec<String>) {
    if variables.is_empty() {
        return (program, args);
    }
    let set = variables
        .iter()
        .map(|(name, value)| format!("{name}={value}"));
    let line = set.chain(std::iter::once(program)).chain(args);
    ("env".to_owned(), line.collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn entry(name: &str) -> AgentEntry {
        AgentEntry {
            tool: "claude-code".into(),
            name: name.into(),
            ..AgentEntry::default()
        }
    }

    #[test]
    fn entries_are_kept_named_once_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let tools = ["claude-code".to_owned(), "codex".to_owned()];
        let mut all = Entries::load(&paths);
        assert_eq!(all.of_tool("codex").id, "codex");
        let mut demo = entry(" Işık demo ");
        demo.variables
            .insert("CLAUDE_CONFIG_DIR".into(), r"C:\ışık".into());
        all.set(demo, "one".into(), &tools).unwrap();
        assert_eq!(all.set(entry("IŞIK demo"), "two".into(), &tools), Ok(()));
        assert_eq!(
            all.set(entry("Işık DEMO"), "three".into(), &tools),
            Err("entry_name_taken")
        );
        assert_eq!(
            all.set(entry("codex"), "x".into(), &tools),
            Err("entry_name_taken")
        );
        assert_eq!(
            all.set(entry(" "), "x".into(), &tools),
            Err("entry_name_invalid")
        );
        let gone = AgentEntry {
            id: "none".into(),
            ..entry("x")
        };
        assert_eq!(all.set(gone, "x".into(), &tools), Err("entry_gone"));
        // The tool's own.
        let own = AgentEntry {
            id: "codex".into(),
            tool: "codex".into(),
            model: Some(" m ".into()),
            ..entry("")
        };
        all.set(own, "x".into(), &tools).unwrap();
        all.set_all(Some(ChatMode::Plan), Some("one".into()))
            .unwrap();

        let mut again = Entries::load(&paths);
        assert_eq!(again.named("one").unwrap().name, "Işık demo");
        assert_eq!(again.of_tool("codex").model.as_deref(), Some("m"));
        assert_eq!(
            (again.may(), again.first()),
            (Some(ChatMode::Plan), Some("one"))
        );
        again.remove("one").unwrap();
        assert!(again.named("one").is_none() && again.first().is_none());
        assert_eq!(again.remove("one"), Err("entry_gone"));
    }

    /// AC-6.
    #[test]
    fn a_key_is_written_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        let mut all = Entries::load(&StatePaths::at(dir.path()));
        let tools = ["claude-code".to_owned()];
        let mut with_key = entry("demo");
        with_key
            .variables
            .insert("SOME_API_KEY".into(), "MARKED".into());
        assert_eq!(
            all.set(with_key, "x".into(), &tools),
            Err("looks_like_a_key")
        );
        let mut in_a_word = entry("demo");
        in_a_word.args = vec!["--auth=MARKED".into()];
        let refused = all.set(in_a_word, "x".into(), &tools);
        assert_eq!(refused, Err("looks_like_a_key"));
        let mut strange = entry("demo");
        strange.variables.insert("A B".into(), "x".into());
        assert_eq!(
            all.set(strange, "x".into(), &tools),
            Err("variable_invalid")
        );
        let mut lines = entry("demo");
        lines.args.push("a\nb".into());
        assert_eq!(all.set(lines, "x".into(), &tools), Err("entry_invalid"));
        assert!(!dir.path().join("agents.json").exists());
    }
}
