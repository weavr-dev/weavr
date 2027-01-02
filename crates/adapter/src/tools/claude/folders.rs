//! The folders in which Claude Code keeps the conversations of each project.

use std::path::{Path, PathBuf};

/// What Claude Code calls the folder with the conversations of `cwd`: its path with every
/// character other than a letter or digit replaced by `-`.
pub(crate) fn folder_name(cwd: &Path) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    cwd.to_string_lossy().chars().map(plain).collect()
}

/// Claude Code keeps a folder's conversations in `projects/<folder>` of its own, in `claude`.
pub(crate) fn claude_project_dir_in(claude: &Path, cwd: &Path) -> PathBuf {
    claude.join("projects").join(folder_name(cwd))
}

/// Claude Code keeps a folder's conversations in `projects/<folder>` of its own.
pub fn claude_project_dir(home: &Path, cwd: &Path) -> PathBuf {
    claude_project_dir_in(&crate::claude_dir(home), cwd)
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn claude_project_folder_name() {
        let dir = claude_project_dir(Path::new("H"), Path::new(r"C:\code\weavr"));
        // Below the folder the person chose for the tool, if they chose one.
        let projects = crate::claude_dir(Path::new("H")).join("projects");
        assert_eq!(dir, projects.join("C--code-weavr"));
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
        let old = std::fs::File::create(dir.join("old-1.jsonl")).unwrap();
        old.set_modified(std::time::UNIX_EPOCH).unwrap();
        std::fs::write(dir.join("new-2.jsonl"), "{}").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(
            claude_conversation(home.path(), cwd).as_deref(),
            Some("new-2")
        );
    }
}
