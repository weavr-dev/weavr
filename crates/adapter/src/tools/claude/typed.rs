//! A Claude Code that a person typed in a shell: what of how it was started is needed to run it
//! there again, beside its conversation. Only that much of its command line and environment is
//! looked at.

use std::path::{Path, PathBuf};

use crate::Provider;

/// The longest id of a background session that is taken for one.
const LONGEST_JOB: usize = 64;
/// Its variable for the folder of its records.
const FOLDER: &str = "CLAUDE_CONFIG_DIR=";
/// The command that shows a background session in a terminal.
const VIEW: &str = "attach";

/// What it was started with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypedStart {
    /// The folder for its records, when it was given one.
    pub config: Option<PathBuf>,
    /// The background session of which it is only a view.
    pub job: Option<String>,
}

/// From its command line and the environment it was started with, which `ps` may print after that
/// line. `None` when a folder is named that cannot be read, or not yet: nothing is known then, as
/// a view would be of another account.
#[must_use]
pub fn typed_start(command_line: &str, environment: &[u8]) -> Option<TypedStart> {
    let own = Some(command_line.as_bytes()).filter(|line| !line.is_empty());
    let after = own.and_then(|line| environment.strip_prefix(line));
    let text = String::from_utf8_lossy(after.unwrap_or(environment));
    let config = match folder_in(&text) {
        None => None,
        Some(folder) => {
            let folder = PathBuf::from(folder);
            if !folder.is_absolute() || !folder.is_dir() {
                return None;
            }
            Some(folder)
        }
    };
    let job = viewed(command_line);
    Some(TypedStart { config, job })
}

/// The arguments that show the background session `job`.
#[must_use]
pub fn view_of(job: &str) -> [String; 2] {
    [VIEW.to_owned(), job.to_owned()]
}

/// `env` with the folder for the records before the tool: how a command line says it.
#[must_use]
pub fn behind_folder(config: &Path) -> (String, Vec<String>) {
    let folder = format!("{FOLDER}{}", config.display());
    let args = vec![folder, Provider::ClaudeCode.program().to_owned()];
    ("/usr/bin/env".to_owned(), args)
}

/// The id in `claude attach <id>`; any other command line is none.
fn viewed(line: &str) -> Option<String> {
    let (program, id) = line.trim().rsplit_once(&format!(" {VIEW} "))?;
    // With a space in it this may as well be a task that speaks of `attach`.
    let one = !program.contains(' ') || Path::new(program).is_file();
    let claude = one && program.rsplit('/').next()? == Provider::ClaudeCode.program();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let id_like = !id.starts_with('-') && id.len() <= LONGEST_JOB && id.chars().all(plain);
    (claude && id_like && !id.is_empty()).then(|| id.to_owned())
}

/// Entries end with a zero byte, or are separated by spaces: then a value with spaces in it ends
/// where the next name and `=` begin.
fn folder_in(environment: &str) -> Option<&str> {
    if environment.contains('\0') {
        return environment.split('\0').find_map(|e| e.strip_prefix(FOLDER));
    }
    // The last one: what stands on a command line comes before the environment.
    let at = environment.rfind(&format!(" {FOLDER}"))?;
    let rest = &environment[at + FOLDER.len() + 1..];
    let named = |word: &str| {
        let name = word.split_once('=').map(|(name, _)| name);
        name.is_some_and(|n| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    let end = rest.match_indices(' ').find(|(at, _)| {
        let next = rest[at + 1..].split(' ').next();
        next.is_some_and(named)
    });
    Some(rest[..end.map_or(rest.len(), |(at, _)| at)].trim_end())
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn only_a_plain_view_of_a_background_session_is_attached_again() {
        for line in ["claude attach 00ab-1", "/opt/tools/claude attach 00ab-1"] {
            assert_eq!(viewed(line).as_deref(), Some("00ab-1"), "{line}");
        }
        let long = format!("claude attach {}", "a".repeat(65));
        for line in [
            "claude attach",
            "claude attach -x",
            "claude attach a;b",
            "claude attach two words",
            "claude how does /bin/claude attach work",
            "claude --verbose attach 00ab",
            "claude -p attach 00ab",
            "other attach 00ab",
            long.as_str(),
        ] {
            assert_eq!(viewed(line), None, "{line}");
        }
    }

    #[test]
    fn the_folder_of_the_records_is_read_from_the_environment() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("claude work");
        std::fs::create_dir(&folder).unwrap();
        let named = format!("{FOLDER}{}", folder.display());
        let line = "claude attach x";
        for environment in [
            format!("A=1\0{named}\0B=2\0"),
            format!("{line} A=1 {named} B_2=x y\n"),
            format!("{line} {named}\n"),
        ] {
            let start = typed_start(line, environment.as_bytes()).unwrap();
            assert_eq!(start.config.as_ref(), Some(&folder), "{environment}");
            assert_eq!(start.job.as_deref(), Some("x"));
        }
        // What the command line says is not the environment.
        let line = format!("claude about {named}");
        let start = typed_start(&line, format!("{line} A=1\n").as_bytes()).unwrap();
        assert_eq!(start, TypedStart::default());
        for unusable in ["", "relative", "/no/such/folder"] {
            let environment = format!("A=1\0{FOLDER}{unusable}\0");
            assert_eq!(typed_start("claude", environment.as_bytes()), None);
        }
    }
}
