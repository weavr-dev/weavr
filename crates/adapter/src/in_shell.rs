//! A tool that somebody typed in a shell, started again in that shell: the shell begins as it did,
//! runs the tool, and is there when the tool ends.
//!
//! Only shells whose own words Weavr knows. One that was started with a command of its own is left
//! alone: that would run once more, or be lost.

use std::path::{Path, PathBuf};

use weavr_types::{Provider, below_a_shell, script_with_config};

/// What this computer says about its shells and tools.
#[derive(Debug, Clone, Default)]
struct Here {
    /// The shell of a terminal that nothing was named for.
    shell: Option<String>,
    /// Where the tool is.
    found: Option<PathBuf>,
}

/// The program and its arguments that run `tool` with the arguments `more` in the shell that was
/// started as `program` with `args`; `None` when that cannot be done for certain.
pub fn in_shell(
    tool: Provider,
    program: Option<&str>,
    args: &[String],
    more: &[String],
) -> Option<(String, Vec<String>)> {
    let shell = if cfg!(windows) { "ComSpec" } else { "SHELL" };
    let here = Here {
        shell: std::env::var(shell).ok().filter(|s| !s.is_empty()),
        found: found(tool),
    };
    run_in(&here, tool, program, args, more)
}

/// The same with `config` as the folder for the records of a Claude Code; only in a Unix shell.
pub fn in_shell_with_config(
    tool: Provider,
    program: Option<&str>,
    args: &[String],
    config: &str,
    more: &[String],
) -> Option<(String, Vec<String>)> {
    let (shell, mut out) = in_shell(tool, program, args, &[])?;
    let script = out.iter().position(|word| word == "-c")? + 1;
    *out.get_mut(script)? = script_with_config(tool);
    out.push(config.to_owned());
    out.extend(more.iter().cloned());
    Some((shell, out))
}

fn run_in(
    here: &Here,
    tool: Provider,
    program: Option<&str>,
    args: &[String],
    more: &[String],
) -> Option<(String, Vec<String>)> {
    let shell = program.or(here.shell.as_deref())?;
    let name = shell.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let mut out = match name.strip_suffix(".exe").unwrap_or(&name) {
        "cmd" => cmd(args, here.found.as_deref()?)?,
        "powershell" | "pwsh" => {
            // These words become a script: nothing in them may mean more than itself.
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            if !more.iter().all(|word| word.chars().all(plain)) {
                return None;
            }
            let quotes = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];
            let found = here.found.as_deref().and_then(Path::to_str);
            let found = found.filter(|f| !f.contains(quotes));
            let tool = found.map_or(tool.program().to_owned(), |f| format!("& '{f}'"));
            let line = [&[tool][..], more].concat().join(" ");
            let mut out = powershell(args)?;
            out.extend(["-NoExit", "-Command", &line].map(str::to_owned));
            return Some((shell.to_owned(), out));
        }
        "bash" | "zsh" | "sh" | "dash" | "ksh" => {
            // A terminal nothing was named for has a login shell.
            let mut out = unix(args, program.is_none())?;
            out.extend(below_a_shell(tool, false, Path::new(""), Some(shell)).1);
            out
        }
        _ => return None,
    };
    out.extend(more.iter().cloned());
    Some((shell.to_owned(), out))
}

/// By its name alone, a file of that name in the project would run instead.
fn cmd(args: &[String], found: &Path) -> Option<Vec<String>> {
    let known = |arg: &String| {
        let arg = arg.to_ascii_lowercase();
        let with_value = ["/e:", "/f:", "/v:"].iter().any(|o| arg.starts_with(o));
        with_value || ["/a", "/d", "/q", "/u"].contains(&arg.as_str())
    };
    let mut out = args.to_vec();
    out.extend(["/k", "call"].map(str::to_owned));
    out.push(found.to_str()?.to_owned());
    args.iter().all(known).then_some(out)
}

fn powershell(args: &[String]) -> Option<Vec<String>> {
    const PLAIN: [&str; 5] = ["-login", "-nologo", "-noprofile", "-nop", "-interactive"];
    const WITH_VALUE: [&str; 3] = ["-executionpolicy", "-ep", "-ex"];
    let mut out = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let option = word.to_ascii_lowercase();
        if WITH_VALUE.contains(&option.as_str()) {
            out.extend([word.clone(), words.next()?.clone()]);
        } else if PLAIN.contains(&option.as_str()) {
            out.push(word.clone());
        } else if option != "-noexit" {
            return None;
        }
    }
    Some(out)
}

fn unix(args: &[String], login: bool) -> Option<Vec<String>> {
    let known = ["-i", "-l", "--login", "-il", "-li"];
    let login = login || args.iter().any(|a| a.contains('l'));
    let all = args.iter().all(|a| known.contains(&a.as_str()));
    all.then(|| login.then(|| "-l".to_owned()).into_iter().collect())
}

/// Whether a shell reads the path of a folder as one word: none of its own signs is in it.
fn whole(path: &Path) -> bool {
    let signs = ['&', '|', '<', '>', '^', '%', '"', ',', ';', '='];
    !path.to_string_lossy().contains(signs)
}

/// Where the tool is installed.
fn found(tool: Provider) -> Option<PathBuf> {
    let path = crate::program::search_path();
    let folders = std::env::split_paths(&path).filter(|f| f.is_absolute() && whole(f));
    let files = folders.flat_map(|folder| {
        let file = move |end| folder.join(format!("{}{end}", tool.program()));
        [".exe", ".cmd", ".bat"].map(file)
    });
    files.into_iter().find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn run(shell: Option<&str>, args: &str, more: &str) -> Option<String> {
        let here = Here {
            shell: Some("/bin/zsh".to_owned()),
            found: Some(PathBuf::from("C:\\My tools\\claude.exe")),
        };
        let words =
            |line: &str| -> Vec<String> { line.split_whitespace().map(str::to_owned).collect() };
        let (args, more) = (words(args), words(more));
        let (program, args) = run_in(&here, Provider::ClaudeCode, shell, &args, &more)?;
        Some(format!("{program} {}", args.join("|")))
    }

    #[test]
    fn a_shell_keeps_its_own_words_and_runs_the_tool() {
        let cmd = |args| run(Some("cmd.exe"), args, "--resume 1-a").unwrap();
        let call = "/k|call|C:\\My tools\\claude.exe|--resume|1-a";
        assert_eq!(cmd(""), format!("cmd.exe {call}"));
        assert_eq!(cmd("/D /v:on"), format!("cmd.exe /D|/v:on|{call}"));
        let power = |args| run(Some(r"C:\bin\pwsh.exe"), args, "--resume 1-a").unwrap();
        let line = "-NoExit|-Command|& 'C:\\My tools\\claude.exe' --resume 1-a";
        assert_eq!(power("-NoExit"), format!(r"C:\bin\pwsh.exe {line}"));
        assert_eq!(
            power("-NoLogo -ep Bypass"),
            format!(r"C:\bin\pwsh.exe -NoLogo|-ep|Bypass|{line}")
        );
        let script = |shell| format!("-i|-c|claude \"$@\"; exec \"$0\" -i|{shell}|--resume");
        let bash = run(Some("bash"), "-i", "--resume").unwrap();
        assert_eq!(bash, format!("bash {}", script("bash")));
        let bash = run(Some("bash"), "--login -i", "--resume").unwrap();
        assert_eq!(bash, format!("bash -l|{}", script("bash")));
        let own = run(None, "", "--resume").unwrap();
        assert_eq!(own, format!("/bin/zsh -l|{}", script("/bin/zsh")));
    }

    /// `cmd` takes these for the end of a word, also in a path without a space.
    #[test]
    fn a_folder_that_a_shell_would_cut_is_passed_over() {
        for folder in ["C:\\a,b", "C:\\a;b", "C:\\a=b", "C:\\a&b"] {
            assert!(!whole(Path::new(folder)), "{folder}");
        }
        assert!(whole(Path::new("C:\\My tools (new)\\bin")));
    }

    #[test]
    fn a_shell_with_a_command_of_its_own_and_an_unknown_one_are_left_alone() {
        for (shell, args) in [
            ("cmd.exe", "/k setup.bat"),
            ("cmd.exe", "/c build"),
            ("powershell.exe", "-File x.ps1"),
            ("pwsh", "-Command ls"),
            ("bash", "-c ls"),
            ("bash", "run.sh"),
            ("fish", ""),
            ("node", ""),
        ] {
            assert_eq!(run(Some(shell), args, ""), None, "{shell} {args}");
        }
        assert_eq!(run(Some("pwsh"), "", "--resume 1;ls"), None);
        let nowhere = Here::default();
        let claude = Provider::ClaudeCode;
        let (_, by_name) = run_in(&nowhere, claude, Some("pwsh"), &[], &[]).unwrap();
        assert_eq!(
            by_name.last().unwrap(),
            "claude",
            "it does not look into the folder"
        );
        assert_eq!(run_in(&nowhere, claude, Some("cmd.exe"), &[], &[]), None);
        assert_eq!(run_in(&nowhere, claude, None, &[], &[]), None);
    }
}
