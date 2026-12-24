//! What goes on in a terminal with a shell: whether closing it would end something.

use crate::ProcInfo;
use crate::procs::words;

const SHELLS: [&str; 10] = [
    "cmd",
    "powershell",
    "pwsh",
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "nu",
];

/// The name of a program without its folder, `.exe` and the dash of a login shell.
fn stem(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name.trim_start_matches('-').to_owned()
}

pub(crate) fn is_shell(program: &str) -> bool {
    SHELLS.contains(&stem(program).as_str())
}

/// Windows runs one beside every console program.
pub(crate) fn is_console(program: &str) -> bool {
    stem(program) == "conhost"
}

/// Whether a shell that was started like this waits for commands: it has no script and no
/// command of its own to run and leave. What is not known does not count as that.
pub fn waits_for_commands(program: &str, args: &[&str]) -> bool {
    let options: Vec<String> = args.iter().map(|a| a.to_ascii_lowercase()).collect();
    let is = |names: &[&str]| options.iter().any(|o| names.contains(&o.as_str()));
    match stem(program).as_str() {
        "cmd" => !options
            .iter()
            .any(|o| o.starts_with("/c") || o.starts_with("/r")),
        "powershell" | "pwsh" if is(&["-noexit"]) => true,
        "powershell" | "pwsh" => {
            let mut words = options.iter();
            while let Some(word) = words.next() {
                match word.as_str() {
                    "-executionpolicy" | "-ep" | "-ex" => drop(words.next()),
                    "-login" | "-nologo" | "-noprofile" | "-nop" | "-interactive" => {}
                    _ => return false,
                }
            }
            true
        }
        name if SHELLS.contains(&name) => args.iter().all(|a| {
            let short = a.starts_with('-') && !a.starts_with("--");
            matches!(*a, "--login" | "--interactive") || (short && !a.contains('c'))
        }),
        _ => false,
    }
}

/// A plain shell, that runs nothing of its own even at its start. `None`: the default one.
pub fn is_plain_shell(program: Option<&str>, args: &[String]) -> bool {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let quiet = |a: &&str| !["/k", "-noexit"].contains(&a.to_ascii_lowercase().as_str());
    let plain = |program| waits_for_commands(program, &args) && args.iter().all(quiet);
    program.map_or(args.is_empty(), plain)
}

/// The program that runs in the shell `root`, if one does. `line` gives the command line of a
/// process. A shell inside the shell is as good as that one, unless it runs a script or nobody
/// can tell.
pub fn runs_in_shell<'a>(
    table: &'a [ProcInfo],
    root: u32,
    line: impl Fn(&ProcInfo) -> Option<String>,
) -> Option<&'a ProcInfo> {
    let waits = |p: &ProcInfo| {
        let line = line(p).unwrap_or_default();
        let mut words = words(&line);
        let program = words.next().filter(|w| is_shell(w));
        program.is_some_and(|program| waits_for_commands(program, &words.collect::<Vec<_>>()))
    };
    let mut seen = vec![root];
    let mut at = 0;
    while at < seen.len() {
        let below = table.iter().filter(|p| p.parent == seen[at]);
        let below: Vec<&ProcInfo> = below.filter(|p| !is_console(&p.name)).collect();
        for program in below {
            if seen.contains(&program.pid) {
                continue;
            }
            if !is_shell(&program.name) || !waits(program) {
                return Some(program);
            }
            seen.push(program.pid);
        }
        at += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str, line: &str) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.into(),
            command_line: line.into(),
        }
    }

    fn found(table: &[ProcInfo]) -> Option<u32> {
        let line = |p: &ProcInfo| (!p.command_line.is_empty()).then(|| p.command_line.clone());
        runs_in_shell(table, 1, line).map(|p| p.pid)
    }

    #[test]
    fn a_shell_that_waits_is_idle_and_one_with_a_program_is_not() {
        let shell = || vec![p(1, 0, "cmd.exe", ""), p(2, 1, "conhost.exe", "")];
        assert_eq!(found(&shell()), None);
        let mut build = shell();
        build.push(p(3, 1, "cargo.exe", "cargo build"));
        assert_eq!(found(&build), Some(3));
        // Not only the first one below it counts.
        let mut inside = shell();
        inside.push(p(
            3,
            1,
            "bash.exe",
            "\"C:\\Program Files\\Git\\bash.exe\" --login -i",
        ));
        assert_eq!(found(&inside), None);
        inside.push(p(4, 3, "sleep.exe", "sleep 60"));
        assert_eq!(found(&inside), Some(4));
        let mut second = shell();
        second.push(p(3, 1, "powershell.exe", "powershell -NoLogo"));
        second.push(p(4, 1, "node.exe", "node server.js"));
        assert_eq!(found(&second), Some(4));
    }

    #[test]
    fn a_shell_with_a_script_works_and_so_does_one_nobody_can_tell() {
        let with = |line: &str| found(&[p(1, 0, "bash", ""), p(3, 1, "bash", line)]);
        assert_eq!(with("bash build.sh"), Some(3));
        assert_eq!(with("bash -lc 'make all'"), Some(3));
        assert_eq!(with(""), Some(3), "its command line cannot be read");
        assert_eq!(with("-bash -l"), None);
        // Ids that point at each other have an end.
        assert_eq!(found(&[p(1, 3, "bash", ""), p(3, 1, "bash", "bash")]), None);
    }

    #[test]
    fn a_plain_shell_begins_with_nothing_of_its_own() {
        let plain = |program: &str, args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
            is_plain_shell(Some(program), &args)
        };
        assert!(is_plain_shell(None, &[]));
        assert!(plain("cmd.exe", &["/d"]));
        assert!(plain(
            "powershell.exe",
            &["-NoLogo", "-ExecutionPolicy", "Bypass"]
        ));
        assert!(plain("/bin/zsh", &["-l"]));
        assert!(!plain("cmd.exe", &["/d", "/k", "npm run dev"]));
        assert!(!plain(
            "powershell.exe",
            &["-NoExit", "-Command", "npm run dev"]
        ));
        assert!(!plain("bash", &["deploy.sh"]));
        assert!(!plain("node", &[]));
    }
}
