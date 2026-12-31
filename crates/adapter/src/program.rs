//! Where a provider's program is.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::Provider;
use crate::start::NoStart;

static LOOK: OnceLock<fn() -> OsString> = OnceLock::new();

/// From now on programs are looked for on what `path` says at that moment, and not only on the
/// `PATH` this process was started with: a tool may be installed while the service runs.
pub fn look_on(path: fn() -> OsString) {
    let _ = LOOK.set(path);
}

pub(crate) fn search_path() -> OsString {
    let own = || std::env::var_os("PATH").unwrap_or_default();
    LOOK.get().map_or_else(own, |path| path())
}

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
    let own = std::env::var_os("PATH").unwrap_or_default();
    let installed = cfg!(windows).then(|| startable(&own, &search_path(), name));
    installed.flatten().unwrap_or_else(|| PathBuf::from(name))
}

/// The program that starts the tool `id`, called `name`, in a terminal, with what has to come before its own
/// arguments: a script that npm installed is run by Node.js, not through a shell, which would
/// read signs in a task.
pub(crate) fn to_start(id: &str, name: &str) -> (PathBuf, Vec<String>) {
    let program = program_of(id, name);
    let by_name = program.as_os_str() == name;
    let path = search_path();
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
        let is_script = |q: &&str| [".js", ".mjs", ".cjs"].iter().any(|end| q.ends_with(end));
        let script = folder.join(beside(&shim).find(is_script)?);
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

/// As [`installed`] on `all`. Windows looks for a bare name only on `own`, the `PATH` of this
/// process, so a program that is not there is named with its place.
fn startable(own: &OsStr, all: &OsStr, name: &str) -> Option<PathBuf> {
    let found = installed(all, name)?;
    let elsewhere = found.as_os_str() == name && on_path(own, name, &[".exe"]).is_none();
    if elsewhere {
        on_path(all, name, &[".exe"])
    } else {
        Some(found)
    }
}

/// The program `name` that npm's `.cmd` file starts: `"%dp0%\node_modules\…\name.exe"   %*`.
fn behind(shim: &str, folder: &Path, name: &str) -> Option<PathBuf> {
    let end = format!("\\{name}.exe");
    Some(folder.join(beside(shim).find(|q| q.ends_with(&end))?))
}

/// The files that a `.cmd` file names by their place beside it, as npm and others write it.
fn beside(shim: &str) -> impl Iterator<Item = &str> {
    let place = |q| str::strip_prefix(q, "%dp0%\\").or_else(|| q.strip_prefix("%~dp0\\"));
    shim.split('"').filter_map(place)
}

/// The file that `program` stands for, when it can be started without `cmd.exe`, which gives
/// signs in an argument a meaning. Exactly this file has to be started: whoever looks for a name
/// once more may look in other folders.
pub(crate) fn without_a_shell(program: PathBuf) -> Result<PathBuf, NoStart> {
    let path = search_path();
    match cfg!(windows) {
        true => direct(&program, &path),
        false => Ok(program),
    }
}

fn direct(program: &Path, path: &OsStr) -> Result<PathBuf, NoStart> {
    let name = program.to_string_lossy();
    let file = match program.components().count() {
        1 => on_path(path, &name, &WINDOWS).or_else(|| on_path(path, &name, &[""])),
        _ => Some(program.to_owned()).filter(|p| p.is_absolute() && p.is_file()),
    };
    let file = file.ok_or(NoStart::Missing)?;
    let end = file.extension().unwrap_or_default();
    let is_program = ["exe", "com"].iter().any(|e| end.eq_ignore_ascii_case(e));
    is_program.then_some(file).ok_or(NoStart::Shell)
}

const WINDOWS: [&str; 4] = [".exe", ".com", ".cmd", ".bat"];

/// The file that `name` with one of `endings` stands for on `path`.
fn on_path(path: &OsStr, name: &str, endings: &[&str]) -> Option<PathBuf> {
    let folders = std::env::split_paths(path).filter(|f| f.is_absolute());
    let mut files = folders.flat_map(|f| {
        endings
            .iter()
            .map(move |end| f.join(format!("{name}{end}")))
    });
    files.find(|file| file.is_file())
}

/// Whether the program of the tool `id`, called `name`, is on this computer.
pub(crate) fn is_there(id: &str, name: &str) -> bool {
    let program = program_of(id, name);
    if program.as_os_str() != name {
        return program.is_file();
    }
    let path = search_path();
    let endings: &[&str] = if cfg!(windows) { &WINDOWS } else { &[""] };
    on_path(&path, name, endings).is_some()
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
        let named = Path::new("codex");
        assert_eq!(direct(named, &path), Err(NoStart::Shell));
        assert_eq!(direct(&npm.join("codex.cmd"), &path), Err(NoStart::Shell));
        let exe = bin.join("opencode.exe");
        assert_eq!(direct(&exe, &path), Ok(exe));
        // What another search might find is not started with a task.
        for elsewhere in [
            Path::new("absent"),
            &npm.join("codex"),
            Path::new("x\\codex"),
        ] {
            assert_eq!(
                direct(elsewhere, &path),
                Err(NoStart::Missing),
                "{elsewhere:?}"
            );
        }
        // A folder on the `PATH` that depends on where one stands is not looked in.
        assert!(Path::new("src/lib.rs").is_file());
        let relative = direct(Path::new("lib.rs"), OsStr::new("src"));
        assert_eq!(relative, Err(NoStart::Missing));
        // It can be started all the same, once Node.js is there.
        let js = npm.join(r"node_modules\x\cli.js");
        std::fs::create_dir_all(js.parent().unwrap()).unwrap();
        std::fs::write(&js, "").unwrap();
        assert_eq!(super::script(&path, "codex"), None);
        std::fs::write(npm.join("node.exe"), "").unwrap();
        let found = Some((npm.join("node.exe"), js));
        assert_eq!(super::script(&path, "codex").as_ref(), found.as_ref());
        assert_eq!(super::script(&path, "opencode"), None);
        // As older ones and other installers write it.
        let older = "\"%~dp0\\node.exe\"  \"%~dp0\\node_modules\\x\\cli.js\" %*\r\n";
        std::fs::write(npm.join("codex.cmd"), older).unwrap();
        assert_eq!(super::script(&path, "codex"), found);
        std::fs::write(dir.path().join("codex.exe"), "").unwrap();
        assert_eq!(direct(named, &path), Ok(dir.path().join("codex.exe")));
        assert_eq!(
            direct(Path::new("codex.exe"), &path),
            Ok(dir.path().join("codex.exe"))
        );
        assert_eq!(super::script(&path, "codex"), None);
        // A program found first counts.
        std::fs::write(dir.path().join("opencode.exe"), "").unwrap();
        assert_eq!(installed(&path, "opencode"), Some("opencode".into()));
    }

    /// The service was started before the tool was installed: its own `PATH` does not lead there,
    /// so the name alone would start nothing.
    #[test]
    fn a_program_in_a_folder_that_was_added_since_is_named_with_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let [old, new] = ["old", "new"].map(|n| dir.path().join(n));
        for folder in [&old, &new] {
            std::fs::create_dir(folder).unwrap();
        }
        let all = std::env::join_paths([&old, &new]).unwrap();
        let file = new.join("codex.exe");
        assert_eq!(startable(old.as_os_str(), &all, "codex"), None);
        std::fs::write(&file, "").unwrap();
        assert_eq!(startable(old.as_os_str(), &all, "codex"), Some(file));
        std::fs::write(old.join("codex.exe"), "").unwrap();
        let by_name = startable(old.as_os_str(), &all, "codex");
        assert_eq!(by_name, Some("codex".into()), "as before");
    }
}
