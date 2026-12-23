//! Where a provider's program is.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::Provider;

/// `WEAVR_PROVIDER_<ID>` (for example `WEAVR_PROVIDER_CLAUDE_CODE`) names another path,
/// otherwise the program is looked up on `PATH`.
pub(crate) fn program(provider: Provider) -> PathBuf {
    program_of(provider.id(), provider.program())
}

fn program_of(id: &str, name: &str) -> PathBuf {
    let id = id.to_ascii_uppercase().replace('-', "_");
    if let Some(named) = std::env::var_os(format!("WEAVR_PROVIDER_{id}")) {
        return PathBuf::from(named);
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let installed = cfg!(windows).then(|| installed(&path, name)).flatten();
    installed.unwrap_or_else(|| PathBuf::from(name))
}

/// The program that starts the tool `id`, called `name`, in a terminal, with what has to come before its own
/// arguments: a script that npm installed is run by Node.js, not through a shell, which would
/// read signs in a task.
pub(crate) fn to_start(id: &str, name: &str) -> (PathBuf, Vec<String>) {
    let program = program_of(id, name);
    let by_name = program.as_os_str() == name;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let script = (cfg!(windows) && by_name).then(|| script(&path, name));
    match script.flatten() {
        Some((node, script)) => (node, vec![script.to_string_lossy().into_owned()]),
        None => (program, Vec::new()),
    }
}

/// The Node.js and the script behind npm's `.cmd` file for `name`, unless a program comes first.
fn script(path: &OsStr, name: &str) -> Option<(PathBuf, PathBuf)> {
    let folders = || std::env::split_paths(path).filter(|f| f.is_absolute());
    for folder in folders() {
        if folder.join(format!("{name}.exe")).is_file() {
            return None;
        }
        let Ok(shim) = std::fs::read_to_string(folder.join(format!("{name}.cmd"))) else {
            continue;
        };
        let mut quoted = shim.split('"').filter_map(|q| q.strip_prefix("%dp0%\\"));
        let script = folder.join(quoted.find(|q| q.ends_with(".js"))?);
        // As the `.cmd` file does: the one beside it, or else the one on the `PATH`.
        let beside = std::iter::once(folder.clone()).chain(folders());
        let node = beside.map(|f| f.join("node.exe")).find(|n| n.is_file())?;
        return script.is_file().then_some((node, script));
    }
    None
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

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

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
        // It can be started all the same, once Node.js is there.
        let js = npm.join(r"node_modules\x\cli.js");
        std::fs::create_dir_all(js.parent().unwrap()).unwrap();
        std::fs::write(&js, "").unwrap();
        assert_eq!(super::script(&path, "codex"), None);
        std::fs::write(npm.join("node.exe"), "").unwrap();
        let found = Some((npm.join("node.exe"), js));
        assert_eq!(super::script(&path, "codex"), found);
        assert_eq!(super::script(&path, "opencode"), None);
        std::fs::write(dir.path().join("codex.exe"), "").unwrap();
        assert_eq!(super::script(&path, "codex"), None);
        // A program found first counts.
        std::fs::write(dir.path().join("opencode.exe"), "").unwrap();
        assert_eq!(installed(&path, "opencode"), Some("opencode".into()));
    }
}
