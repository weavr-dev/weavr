//! Which provider conversation belongs to a session (`find_session`).

use std::path::{Path, PathBuf};

/// Where Claude Code keeps its files: `CLAUDE_CONFIG_DIR`, otherwise `~/.claude`.
pub fn claude_dir(home: &Path) -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from)
}

/// Claude Code keeps a folder's conversations in `~/.claude/projects/<folder>`, the folder's
/// path with every character other than a letter or digit replaced by `-`.
pub fn claude_project_dir(home: &Path, cwd: &Path) -> PathBuf {
    let name: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    home.join(".claude").join("projects").join(name)
}

/// The newest conversation of `cwd`; `None` when there is none.
pub fn claude_conversation(home: &Path, cwd: &Path) -> Option<String> {
    std::fs::read_dir(claude_project_dir(home, cwd))
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(modified, _)| *modified)
        .and_then(|(_, path)| Some(path.file_stem()?.to_string_lossy().into_owned()))
}

/// Options that name a conversation on a provider's command line.
const CONVERSATION_OPTIONS: [&str; 6] = [
    "--resume",
    "-r",
    "--session-id",
    "--conversation",
    "-s",
    "--session",
];

/// A conversation id given on the provider's command line (`--resume <id>`, `-r <id>`,
/// `--session-id <id>`, `--conversation <id>`, `-s <id>`).
pub fn conversation_from_args(command_line: &str) -> Option<String> {
    let words: Vec<&str> = command_line.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        for option in CONVERSATION_OPTIONS {
            if let Some(value) = word
                .strip_prefix(option)
                .and_then(|rest| rest.strip_prefix('='))
            {
                return (!value.is_empty()).then(|| value.trim_matches('"').to_owned());
            }
            if *word == option {
                return words
                    .get(i + 1)
                    .filter(|next| !next.starts_with('-'))
                    .map(|next| next.trim_matches('"').to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn claude_project_folder_name() {
        let dir = claude_project_dir(Path::new("H"), Path::new(r"C:\code\weavr"));
        assert_eq!(
            dir,
            Path::new("H")
                .join(".claude")
                .join("projects")
                .join("C--code-weavr")
        );
        let dir = claude_project_dir(Path::new("H"), Path::new(r"C:\proje\ön yüz.v2"));
        assert_eq!(dir.file_name().unwrap(), "C--proje--n-y-z-v2");
    }

    #[test]
    fn claude_conversation_of_a_folder_is_the_newest() {
        let home = tempfile::tempdir().unwrap();
        let cwd = Path::new(r"C:\demo");
        let dir = claude_project_dir(home.path(), cwd);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(claude_conversation(home.path(), cwd), None);
        std::fs::write(dir.join("old-1.jsonl"), "{}").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(dir.join("new-2.jsonl"), "{}").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(
            claude_conversation(home.path(), cwd).as_deref(),
            Some("new-2")
        );
    }

    #[test]
    fn conversation_ids_on_command_lines() {
        assert_eq!(
            conversation_from_args("claude --resume abc-1 --x").as_deref(),
            Some("abc-1")
        );
        assert_eq!(
            conversation_from_args("claude.exe -r abc-2").as_deref(),
            Some("abc-2")
        );
        assert_eq!(
            conversation_from_args("\"C:\\a b\\claude.exe\" --session-id=abc-3").as_deref(),
            Some("abc-3")
        );
        assert_eq!(
            conversation_from_args("agy --conversation c-4").as_deref(),
            Some("c-4")
        );
        assert_eq!(
            conversation_from_args("opencode -s ses_5").as_deref(),
            Some("ses_5")
        );
        assert_eq!(conversation_from_args("claude"), None);
        assert_eq!(conversation_from_args("claude --resume"), None);
    }
}
