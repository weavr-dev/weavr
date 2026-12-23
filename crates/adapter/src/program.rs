//! Where a provider's program is.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::Provider;

/// `WEAVR_PROVIDER_<ID>` (for example `WEAVR_PROVIDER_CLAUDE_CODE`) names another path,
/// otherwise the program is looked up on `PATH`.
pub(crate) fn program(provider: Provider) -> PathBuf {
    let id = provider.id().to_ascii_uppercase().replace('-', "_");
    if let Some(named) = std::env::var_os(format!("WEAVR_PROVIDER_{id}")) {
        return PathBuf::from(named);
    }
    let name = provider.program();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let installed = cfg!(windows).then(|| installed(&path, name)).flatten();
    installed.unwrap_or_else(|| PathBuf::from(name))
}

/// npm puts only a `.cmd` file on the `PATH` of Windows. It takes no text of several lines, and
/// ending it would leave the program behind it running, so that program is started itself.
fn installed(path: &OsStr, name: &str) -> Option<PathBuf> {
    let folders = std::env::split_paths(path).filter(|f| f.is_absolute());
    folders.into_iter().find_map(|folder| {
        let exe = folder.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(PathBuf::from(name));
        }
        let shim = std::fs::read_to_string(folder.join(format!("{name}.cmd"))).ok()?;
        behind(&shim, &folder, name).filter(|p| p.is_file())
    })
}

/// The program `name` that npm's `.cmd` file starts: `"%dp0%\node_modules\…\name.exe"   %*`.
fn behind(shim: &str, folder: &Path, name: &str) -> Option<PathBuf> {
    let end = format!("\\{name}.exe");
    let mut quoted = shim.split('"').filter_map(|q| q.strip_prefix("%dp0%\\"));
    let inside = quoted.find(|q| q.ends_with(&end))?;
    Some(folder.join(inside))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_program_behind_npms_cmd_file_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let npm = dir.path().join("npm");
        let bin = npm.join(r"node_modules\@tool\cli\bin");
        std::fs::create_dir_all(&bin).unwrap();
        let path = std::env::join_paths([Path::new("relative"), dir.path(), &npm]).unwrap();
        assert_eq!(installed(&path, "opencode"), None);
        let shim = "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n)\r\n\
            \"%dp0%\\node_modules\\@tool\\cli\\bin\\opencode.exe\"   %*\r\n";
        std::fs::write(npm.join("opencode.cmd"), shim).unwrap();
        assert_eq!(installed(&path, "opencode"), None, "it is not there");
        std::fs::write(bin.join("opencode.exe"), "").unwrap();
        assert_eq!(installed(&path, "opencode"), Some(bin.join("opencode.exe")));
        assert_eq!(installed(&path, "claude"), None);
        // One that is a script is left to the name itself.
        let script = "\"%_prog%\"  \"%dp0%\\node_modules\\x\\cli.js\" %*\r\n";
        std::fs::write(npm.join("codex.cmd"), script).unwrap();
        assert_eq!(installed(&path, "codex"), None);
        // A program found first counts.
        std::fs::write(dir.path().join("opencode.exe"), "").unwrap();
        assert_eq!(installed(&path, "opencode"), Some("opencode".into()));
    }
}
