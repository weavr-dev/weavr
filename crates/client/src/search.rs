//! Where the person's own programs are looked for.
//!
//! What starts outside a shell, as an app from its icon does on macOS, has a `PATH` with only the
//! folders of the system. The folders a person added are in the files their shell reads, so the
//! shell is asked. The local service gets the same `PATH` when it is started, and through it every
//! terminal.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use weavr_types::Provider;

/// Looks only where this program's own `PATH` leads. For tests, and for whoever wants it so.
#[cfg(windows)]
const ONLY_PATH_ENV: &str = "WEAVR_ONLY_PATH";

/// The `PATH` that programs are looked for on. The first call may ask the person's shell, which
/// takes as long as the shell takes to begin, and at most three seconds.
///
/// On Windows it is made anew each time: an installer adds its folder to what Windows keeps, and
/// a program that already runs is not told. So a tool that was just installed is found at once.
pub fn search_path() -> OsString {
    static PATH: OnceLock<OsString> = OnceLock::new();
    let own = PATH.get_or_init(|| {
        let own = std::env::var_os("PATH").unwrap_or_default();
        #[cfg(unix)]
        let own = unix::with_more(own, crate::user_home().as_deref());
        own
    });
    #[cfg(windows)]
    if std::env::var_os(ONLY_PATH_ENV).is_none() {
        return with_added(own, windows::added());
    }
    own.clone()
}

/// The folders of `own` first, then those of `added` that are not in it.
#[cfg(any(windows, test))]
fn with_added(own: &OsStr, added: Vec<OsString>) -> OsString {
    let all = joined([own.to_owned()].into_iter().chain(added));
    // A folder with a sign that no `PATH` can hold spoils the whole.
    if all.is_empty() { own.to_owned() } else { all }
}

#[cfg(windows)]
mod windows {
    use std::ffi::{OsStr, OsString};

    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    /// What Windows gives a program that starts now: the computer's folders, then the person's.
    pub fn added() -> Vec<OsString> {
        let system = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
        let read = |root, key| {
            let key = RegKey::predef(root).open_subkey(key).ok()?;
            let path: OsString = key.get_value("Path").ok()?;
            Some(filled(&path, |name| std::env::var_os(name)))
        };
        let all = [
            read(HKEY_LOCAL_MACHINE, system),
            read(HKEY_CURRENT_USER, "Environment"),
        ];
        all.into_iter().flatten().collect()
    }

    /// `%NAME%` in what Windows keeps stands for a variable. One that nobody knows stays.
    pub fn filled(text: &OsStr, known: impl Fn(&str) -> Option<OsString>) -> OsString {
        let text = text.to_string_lossy();
        let (mut out, mut rest) = (OsString::new(), text.as_ref());
        while let Some((before, after)) = rest.split_once('%') {
            out.push(before);
            let named = after.split_once('%');
            match named.and_then(|(name, next)| Some((known(name)?, next))) {
                Some((value, next)) => {
                    out.push(value);
                    rest = next;
                }
                None => {
                    out.push("%");
                    rest = after;
                }
            }
        }
        out.push(rest);
        out
    }
}

/// The files that `tool` may start from, the one a shell would take first.
fn files(path: &OsStr, tool: Provider) -> impl Iterator<Item = PathBuf> {
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|f| f.is_absolute())
        .collect();
    let name = tool.program();
    let files = folders
        .into_iter()
        .flat_map(move |f| endings.iter().map(move |e| f.join(format!("{name}{e}"))));
    files.filter(|file| file.is_file())
}

/// Whether `tool` is on this computer.
pub fn installed(tool: Provider) -> bool {
    files(&search_path(), tool).next().is_some()
}

/// The file that `tool` starts from in a terminal.
pub fn find(tool: Provider) -> Option<PathBuf> {
    find_on(&search_path(), tool)
}

fn find_on(path: &OsStr, tool: Provider) -> Option<PathBuf> {
    // A shell would read these in a folder's name as its own signs.
    let signs = ['&', '|', '<', '>', '^', '%', '"'];
    let plain = |file: &PathBuf| !file.parent().is_some_and(|f| has(f, &signs));
    files(path, tool).find(plain)
}

fn has(folder: &Path, signs: &[char]) -> bool {
    folder.to_string_lossy().contains(signs)
}

fn joined(parts: impl IntoIterator<Item = OsString>) -> OsString {
    let mut all: Vec<PathBuf> = Vec::new();
    for part in parts {
        for folder in std::env::split_paths(&part) {
            if !folder.as_os_str().is_empty() && !all.contains(&folder) {
                all.push(folder);
            }
        }
    }
    std::env::join_paths(all).unwrap_or_default()
}

#[cfg(unix)]
mod unix {
    use std::io::{IsTerminal, Read};
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use weavr_types::SERVICE_MARKER_ENV;

    use super::*;

    const WAIT: Duration = Duration::from_secs(3);
    /// What the shell's own files print comes before it.
    const MARK: &[u8] = b"weavr-search-path:";

    pub fn with_more(own: OsString, home: Option<&Path>) -> OsString {
        // Whoever types a command has the `PATH` of their shell, and the service has got it.
        let has_it =
            std::io::stdin().is_terminal() || std::env::var_os(SERVICE_MARKER_ENV).is_some();
        let shell = (!has_it).then(|| ask(&shell(), WAIT)).flatten();
        let more = home.map(usual).unwrap_or_default();
        joined([own].into_iter().chain(shell).chain(more))
    }

    fn shell() -> PathBuf {
        let named = std::env::var_os("SHELL").filter(|s| !s.is_empty());
        let usual = if cfg!(target_os = "macos") {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        named.map_or_else(|| usual.into(), PathBuf::from)
    }

    /// Where the tools put themselves when nobody says otherwise, as far as it exists.
    pub fn usual(home: &Path) -> Vec<OsString> {
        let own = [
            ".local/bin",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ]
        .map(|f| home.join(f));
        let tools = Provider::ALL
            .into_iter()
            .flat_map(|tool| tool.folders_in(home));
        let system = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
        let all = own.into_iter().chain(tools).chain(system);
        all.filter(|f| f.is_dir())
            .map(PathBuf::into_os_string)
            .collect()
    }

    /// The `PATH` in a new terminal of this person: as there, the shell reads all of its files.
    pub fn ask(shell: &Path, wait: Duration) -> Option<OsString> {
        let line = format!(
            "printf '\\n%s%s\\n' '{}' \"$PATH\"",
            String::from_utf8_lossy(MARK)
        );
        let mut child = Command::new(shell)
            .args(["-l", "-i", "-c", &line])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // It may want to have the terminal, if there is one: not that of this program.
            .process_group(0)
            .spawn()
            .ok()?;
        let mut said = child.stdout.take()?;
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let _ = said.read_to_end(&mut all);
            let _ = tell.send(all);
        });
        let said = told.recv_timeout(wait).ok();
        if said.is_none() {
            let _ = child.kill();
        }
        let _ = child.wait();
        answer(&said?)
    }

    fn answer(said: &[u8]) -> Option<OsString> {
        let line = said
            .split(|b| *b == b'\n')
            .rev()
            .find_map(|line| line.strip_prefix(MARK))?;
        (!line.is_empty()).then(|| OsString::from_vec(line.to_vec()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn path(folders: &[&Path]) -> OsString {
        std::env::join_paths(folders).unwrap()
    }

    #[test]
    fn a_tool_is_found_where_the_path_leads_but_not_behind_signs_of_the_shell() {
        let dir = tempfile::tempdir().unwrap();
        let end = if cfg!(windows) { ".cmd" } else { "" };
        let name = format!("{}{end}", Provider::ClaudeCode.program());
        let (odd, good) = (dir.path().join("a&b"), dir.path().join("my tools"));
        for folder in [&odd, &good] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join(&name), "").unwrap();
        }
        let found = |folders: &[&Path]| find_on(&path(folders), Provider::ClaudeCode);
        assert_eq!(found(&[&odd, &good]), Some(good.join(&name)));
        assert_eq!(found(&[&odd]), None);
        assert_eq!(
            files(&path(&[&odd]), Provider::ClaudeCode).count(),
            1,
            "it is installed"
        );
        assert_eq!(find_on(&path(&[&good]), Provider::Codex), None);
        assert_eq!(find_on(OsStr::new("relative"), Provider::ClaudeCode), None);
    }

    #[test]
    fn the_folders_of_the_shell_come_after_the_own_ones_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| dir.path().join(n));
        let all = joined([path(&[&a, &b]), path(&[&b, &c, &a])]);
        assert_eq!(all, path(&[&a, &b, &c]));
    }

    /// What an installer wrote after this program was started counts, and what this program
    /// itself was given comes first.
    #[test]
    fn a_folder_that_was_added_since_is_looked_in_after_the_own_ones() {
        let dir = tempfile::tempdir().unwrap();
        let [own, new] = ["own", "new"].map(|n| dir.path().join(n));
        let end = if cfg!(windows) { ".exe" } else { "" };
        std::fs::create_dir(&new).unwrap();
        let tool = new.join(format!("{}{end}", Provider::Codex.program()));
        std::fs::write(&tool, "").unwrap();
        let look =
            |added: Vec<OsString>| find_on(&with_added(&path(&[&own]), added), Provider::Codex);
        assert_eq!(look(Vec::new()), None);
        assert_eq!(look(vec![path(&[&own, &new])]), Some(tool));
        let all = with_added(&path(&[&own]), vec![path(&[&new, &own])]);
        assert_eq!(all, path(&[&own, &new]));
    }

    #[cfg(windows)]
    mod of_windows {
        use super::*;

        #[test]
        fn names_between_percent_signs_are_filled_in() {
            let known =
                |name: &str| (name == "USERPROFILE").then(|| OsString::from(r"C:\Users\elif"));
            let full = |text: &str| {
                windows::filled(OsStr::new(text), known)
                    .into_string()
                    .unwrap()
            };
            assert_eq!(full(r"%USERPROFILE%\bin;C:\x"), r"C:\Users\elif\bin;C:\x");
            assert_eq!(
                full(r"%NOBODY%\bin;%USERPROFILE%"),
                r"%NOBODY%\bin;C:\Users\elif"
            );
            assert_eq!(full(r"C:\100%;D:\%"), r"C:\100%;D:\%");
        }

        /// Another program is asked what Windows has, so that this does not test itself.
        #[test]
        fn every_folder_that_windows_has_now_is_looked_in() {
            let ask = "[Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')";
            let said = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", ask])
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&said.stdout).trim().to_owned();
            let looked: Vec<PathBuf> =
                std::env::split_paths(&with_added(OsStr::new(""), windows::added())).collect();
            let mut some = 0;
            // The console may write a letter that is not ASCII otherwise.
            for folder in said.split(';').filter(|f| !f.is_empty() && f.is_ascii()) {
                assert!(looked.contains(&PathBuf::from(folder)), "{folder}");
                some += 1;
            }
            assert!(some > 0);
        }
    }

    #[cfg(unix)]
    mod a_shell {
        use std::time::{Duration, Instant};

        use super::*;

        fn shell(dir: &Path, script: &str) -> PathBuf {
            let file = dir.join("shell");
            // Another program writes it. A test beside this one that starts a program would take the
            // open file along for a moment, and Linux starts nothing that is open for writing.
            let written = std::process::Command::new("/bin/sh")
                .args([
                    "-c",
                    "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
                    "sh",
                ])
                .arg(format!("#!/bin/sh\n{script}\n"))
                .arg(&file)
                .status();
            assert!(written.unwrap().success());
            file
        }

        /// The files that a shell reads may print something, before and after.
        #[test]
        fn is_asked_for_its_path() {
            let dir = tempfile::tempdir().unwrap();
            let script = "echo Welcome; PATH=/home/me/tools:$PATH; eval \"$4\"; echo Bye";
            let found = unix::ask(&shell(dir.path(), script), Duration::from_secs(20)).unwrap();
            let first = std::env::split_paths(&found).next().unwrap();
            assert_eq!(first, Path::new("/home/me/tools"));
        }

        #[test]
        fn that_says_nothing_or_never_ends_is_given_up() {
            let dir = tempfile::tempdir().unwrap();
            assert_eq!(
                unix::ask(&shell(dir.path(), "exit 1"), Duration::from_secs(20)),
                None
            );
            assert_eq!(
                unix::ask(Path::new("/no/such/shell"), Duration::from_secs(20)),
                None
            );
            let begun = Instant::now();
            let hangs = shell(dir.path(), "exec sleep 60");
            assert_eq!(unix::ask(&hangs, Duration::from_millis(200)), None);
            assert!(begun.elapsed() < Duration::from_secs(20));
        }

        #[test]
        fn is_not_needed_for_the_usual_folders() {
            let home = tempfile::tempdir().unwrap();
            let own = home.path().join(".local/bin");
            let tools = Provider::ClaudeCode.folders_in(home.path());
            for folder in std::iter::once(&own).chain(&tools) {
                std::fs::create_dir_all(folder).unwrap();
            }
            std::fs::write(tools[0].join(Provider::ClaudeCode.program()), "").unwrap();
            let usual = joined(unix::usual(home.path()));
            assert!(std::env::split_paths(&usual).any(|f| f == own));
            let found = find_on(&usual, Provider::ClaudeCode).unwrap();
            assert_eq!(found.parent(), Some(tools[0].as_path()));
        }
    }
}
