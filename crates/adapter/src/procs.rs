//! The machine's process table, to find which provider program runs inside a session.

use std::io;

use crate::Provider;
use crate::shell::{is_console, is_shell};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub command_line: String,
}

/// The provider program running under `root` (the session's own process), nearest first.
pub fn find_agent(table: &[ProcInfo], root: u32) -> Option<(Provider, ProcInfo)> {
    find_program(table, root, |p| Provider::from_program(&p.name))
}

/// The nearest program under `root`, itself included, that `known` recognises.
pub fn find_program<T>(
    table: &[ProcInfo],
    root: u32,
    known: impl Fn(&ProcInfo) -> Option<T>,
) -> Option<(T, ProcInfo)> {
    let recognise = |p: &ProcInfo| known(p).map(|found| (found, p.clone()));
    // `weavr session start -- claude` makes the agent the session's own process.
    if let Some(found) = table.iter().find(|p| p.pid == root).and_then(recognise) {
        return Some(found);
    }
    let mut seen = vec![root];
    let mut level = vec![root];
    while !level.is_empty() {
        let children: Vec<&ProcInfo> = table
            .iter()
            .filter(|p| level.contains(&p.parent) && !seen.contains(&p.pid))
            .collect();
        if let Some(found) = children.iter().find_map(|p| recognise(p)) {
            return Some(found);
        }
        level = children.iter().map(|p| p.pid).collect();
        seen.extend(&level);
    }
    None
}

/// The program that a person of the terminal `root` looks at: `root` itself, or the nearest one
/// below it that is no shell. `None`: a shell waits for a command.
pub fn front_program(table: &[ProcInfo], root: u32) -> Option<&ProcInfo> {
    let mut at = table.iter().find(|p| p.pid == root)?;
    // Bounded: parent ids can be reused and even form a loop.
    for _ in 0..64 {
        if !is_shell(&at.name) {
            return Some(at);
        }
        // Windows runs a `conhost` beside every console program.
        let below = |p: &&ProcInfo| p.parent == at.pid && p.pid != at.pid && !is_console(&p.name);
        at = table.iter().find(below)?;
    }
    None
}

/// The script that a program such as Node.js runs, read from its command line. Many tools are
/// installed that way, and their process has the other program's name.
pub(crate) struct Script(String);

impl Script {
    const RUNNERS: [&str; 3] = ["node", "bun", "deno"];

    pub(crate) fn has_runner_name(program: &str) -> bool {
        let program = program.rsplit(['/', '\\']).next().unwrap_or(program);
        let program = program.to_lowercase();
        let stem = program.strip_suffix(".exe").unwrap_or(&program);
        Script::RUNNERS.contains(&stem)
    }

    /// The first word that is no option; `None` when the program runs no scripts.
    pub(crate) fn of(command_line: &str) -> Option<Script> {
        let mut words = words(command_line);
        words
            .next()
            .filter(|program| Script::has_runner_name(program))?;
        words.find(|word| !word.starts_with('-')).map(Script::at)
    }

    pub(crate) fn at(path: &str) -> Script {
        Script(path.replace('\\', "/").to_lowercase())
    }

    /// Whether it lies in a folder whose path ends with `folder`.
    pub(crate) fn is_in(&self, folder: &str) -> bool {
        self.0.contains(&format!("/{}/", folder.to_lowercase()))
    }

    /// Whether it is the command `name` itself, as the links are that npm makes.
    pub(crate) fn is_called(&self, name: &str) -> bool {
        self.0.rsplit('/').next() == Some(&name.to_lowercase())
    }
}

/// The program and the arguments in the command line of a process. `quoted`: whether the system
/// keeps the quotes in it, as Windows does. `None` where it is not certain how the program itself
/// read it.
pub fn program_and_args(line: &str, quoted: bool) -> Option<(String, Vec<String>)> {
    let mut all = words(line).map(str::to_owned);
    let (program, args) = (all.next()?, all.collect::<Vec<_>>());
    let is_value = |word: &String| !word.starts_with('-');
    let unsure = match quoted {
        true => args.iter().any(|word| word.contains('"')),
        // Two of them may be one with a space in it.
        false => args.windows(2).any(|pair| pair.iter().all(is_value)),
    };
    (!unsure).then_some((program, args))
}

/// The words of a command line; quotes keep the spaces of a path together.
pub(crate) fn words(line: &str) -> impl Iterator<Item = &str> {
    let mut rest = line.trim_start();
    std::iter::from_fn(move || {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        rest = after.trim_start();
        (!word.is_empty()).then_some(word)
    })
}

/// All processes of this machine: a CIM query on Windows, `ps` elsewhere. On Windows a parent may
/// be one that has ended and whose number another process has now; the service asks with
/// `platform::processes`, which leaves such a parent out.
pub fn process_table() -> io::Result<Vec<ProcInfo>> {
    let output = table_command().output()?;
    if !output.status.success() {
        return Err(io::Error::other("the process list could not be read"));
    }
    Ok(parse_table(&String::from_utf8_lossy(&output.stdout)))
}

/// One process per line: pid, parent, name and command line separated by tabs.
fn parse_table(text: &str) -> Vec<ProcInfo> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '\t');
            let pid = fields.next()?.trim().parse().ok()?;
            let parent = fields.next()?.trim().parse().ok()?;
            // On macOS this is the program as it was called, often with its path.
            let name = fields.next()?.trim();
            let name = name.rsplit('/').next().unwrap_or(name).to_owned();
            let command_line = fields.next().unwrap_or("").trim().to_owned();
            Some(ProcInfo {
                pid,
                parent,
                name,
                command_line,
            })
        })
        .collect()
}

#[cfg(windows)]
fn table_command() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-CimInstance Win32_Process | \
         ForEach-Object { \"$($_.ProcessId)`t$($_.ParentProcessId)`t$($_.Name)`t$($_.CommandLine)\" }",
    ])
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// `ps` of macOS cuts a program after 16 characters unless its column is the last, so the
/// programs are listed on their own first. Only a path is taken whole, for its spaces: a title
/// that a program gave itself (`npm exec @openai/codex`) counts by its first word.
#[cfg(target_os = "macos")]
fn table_command() -> std::process::Command {
    const JOIN: &str = r#"
        NF == 0 { listed = 1; next }
        !listed { pid = $1; sub(/^ *[0-9]+ +/, ""); name[pid] = /^\// ? $0 : $1; next }
        {
            pid = $1; ppid = $2; $1 = $2 = ""; sub(/^ +/, "")
            print pid "\t" ppid "\t" (pid in name ? name[pid] : $1) "\t" $0
        }"#;
    let mut cmd = std::process::Command::new("sh");
    let lists = "{ ps -ww -eo pid=,comm=; echo; ps -ww -eo pid=,ppid=,args=; } | awk \"$0\"";
    cmd.args(["-c", lists, JOIN]);
    cmd
}

/// A program that ended is listed until its parent asks how. It stands there for what it started,
/// and without a name: it is no tool that runs.
#[cfg(not(any(windows, target_os = "macos")))]
fn table_command() -> std::process::Command {
    const LINE: &str = r#"
        {
            pid = $1; ppid = $2; comm = $3 ~ /^Z/ ? "" : $4; $1 = $2 = $3 = $4 = ""; sub(/^ +/, "")
            print pid "\t" ppid "\t" comm "\t" $0
        }"#;
    let mut cmd = std::process::Command::new("sh");
    let list = "ps -eo pid=,ppid=,stat=,comm=,args= | awk \"$0\"";
    cmd.args(["-c", list, LINE]);
    cmd
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn p(pid: u32, parent: u32, name: &str) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.into(),
            command_line: format!("{name} args"),
        }
    }

    #[test]
    fn a_line_is_taken_apart_only_where_it_is_certain() {
        let line = r#""C:\my tools\claude.exe"  --resume c-1 --name "iki söz""#;
        let (program, args) = program_and_args(line, true).unwrap();
        assert_eq!(program, r"C:\my tools\claude.exe");
        assert_eq!(args, ["--resume", "c-1", "--name", "iki söz"]);
        for unsure in [r#"claude --settings={"a":1}"#, r#"claude "a \" b""#, ""] {
            assert_eq!(program_and_args(unsure, true), None, "{unsure}");
        }
        assert!(program_and_args("claude --model opus -c", false).is_some());
        assert_eq!(program_and_args("claude --name iki söz", false), None);
    }

    #[test]
    fn agent_is_found_among_descendants() {
        let table = vec![
            p(1, 0, "explorer.exe"),
            p(10, 1, "cmd.exe"),
            p(11, 10, "node.exe"),
            p(12, 11, "claude.exe"),
            p(20, 1, "cmd.exe"),
            p(21, 20, "agy.exe"),
        ];
        let (provider, proc) = find_agent(&table, 10).unwrap();
        assert_eq!((provider, proc.pid), (Provider::ClaudeCode, 12));
        assert_eq!(find_agent(&table, 20).unwrap().0, Provider::Antigravity);
        assert!(
            find_agent(&table, 1).is_some(),
            "a grandchild of the root counts"
        );
        assert!(find_agent(&[p(5, 0, "cmd.exe")], 5).is_none());
    }

    #[test]
    fn the_session_process_itself_may_be_the_agent() {
        let table = vec![p(30, 1, "claude.exe"), p(31, 30, "node.exe")];
        assert_eq!(find_agent(&table, 30).unwrap().1.pid, 30);
    }

    /// `ps` of macOS prints the program as it was called, often with its whole path.
    #[test]
    fn a_program_is_known_by_the_last_part_of_its_path() {
        let ps = "10\t1\t-zsh\t-zsh\n\
            11\t10\t/Users/elif/.local/bin/claude\t/Users/elif/.local/bin/claude --resume c-1\n";
        let table = parse_table(ps);
        let (provider, agent) = find_agent(&table, 10).unwrap();
        assert_eq!((provider, agent.pid), (Provider::ClaudeCode, 11));
        assert!(agent.command_line.ends_with("--resume c-1"));
    }

    #[test]
    fn a_script_is_told_by_what_the_program_was_told_to_run() {
        let runs = |line: &str| Script::of(line);
        let entry = r"C:\Users\elif\AppData\Roaming\npm\node_modules\@qwen-code\qwen-code\cli.js";
        for line in [
            format!(r#""C:\Program Files\nodejs\node.exe"  "{entry}" --resume"#),
            format!("node --expose-gc {entry}"),
        ] {
            let script = runs(&line).unwrap();
            assert!(script.is_in("node_modules/@qwen-code/qwen-code"), "{line}");
            assert!(!script.is_in("node_modules/qwen-code"), "{line}");
            assert!(!script.is_called("cli"), "{line}");
        }
        // On Linux and macOS the program is a link to the script.
        let script = runs("/usr/bin/node /usr/local/bin/qwen --model x").unwrap();
        assert!(script.is_called("qwen") && !script.is_in("qwen"));
        // A project's own file, a value that only names the package, and no script at all.
        assert!(!runs("node qwen.js").unwrap().is_called("qwen"));
        let other = runs("node build.js node_modules/@qwen-code/qwen-code/cli.js").unwrap();
        assert!(!other.is_in("@qwen-code/qwen-code"));
        for line in ["node", "node -v", "", "npm run dev", "\"node"] {
            assert!(runs(line).is_none(), "{line}");
        }
    }

    /// `adapter-9` P-5: nobody is left whose word would count once the shell is alone.
    #[test]
    fn the_program_below_a_shell_is_the_one_in_front() {
        let shell = [p(1, 0, "cmd.exe"), p(2, 1, "conhost.exe")];
        let front = |table: &[ProcInfo]| front_program(table, 1).map(|p| p.pid);
        assert_eq!(front(&shell), None);
        assert_eq!(
            front(&[&shell[..], &[p(3, 1, "planner.exe")]].concat()),
            Some(3)
        );
        assert_eq!(front(&[p(1, 0, "-zsh")]), None);
        // A shell in a shell is still one; what a program starts is not in front of it.
        let nested = [p(1, 0, "cmd.exe"), p(3, 1, "bash.exe")];
        assert_eq!(front(&nested), None);
        assert_eq!(
            front(&[&nested[..], &[p(4, 3, "planner.exe")]].concat()),
            Some(4)
        );
        assert_eq!(front(&[p(1, 0, "planner"), p(2, 1, "make")]), Some(1));
        assert_eq!(front(&[p(1, 2, "sh"), p(2, 1, "sh")]), None);
        assert_eq!(front(&[p(1, 0, "planner")]), Some(1));
    }

    #[test]
    fn a_cycle_in_the_table_does_not_hang() {
        let table = vec![p(1, 2, "cmd.exe"), p(2, 1, "cmd.exe")];
        assert!(find_agent(&table, 1).is_none());
    }

    /// `ps` of macOS cuts the program after 16 characters wherever another column follows it.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_called_by_a_long_path_keeps_its_name() {
        use std::os::unix::process::CommandExt;
        // As `ps` shows them: the name a program was called by, or the title it gave itself.
        let name_of = |called: &str| {
            let mut sleep = std::process::Command::new("/bin/sleep");
            let mut child = sleep.arg0(called).arg("60").spawn().unwrap();
            let table = process_table();
            child.kill().unwrap();
            child.wait().unwrap();
            let found = table.unwrap().into_iter().find(|p| p.pid == child.id());
            let found = found.unwrap();
            assert_eq!(found.parent, std::process::id());
            assert!(found.command_line.ends_with(" 60"), "{found:?}");
            found.name
        };
        for path in [
            "claude",
            "/opt/claude",
            "/Users/elif/.local/bin/claude",
            "/Users/elif/my own tools/bin/claude",
        ] {
            assert_eq!(name_of(path), "claude", "{path}");
        }
        assert_eq!(name_of("npm exec @openai/codex"), "npm");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_that_ended_is_listed_without_its_name() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let listed = || {
            let table = process_table().unwrap();
            table.into_iter().find(|p| p.pid == child.id()).unwrap()
        };
        // For a moment a program that just began has its name and no command line yet.
        let begun = std::time::Instant::now();
        while listed().command_line != "sleep 60" {
            assert!(begun.elapsed().as_secs() < 20, "{:?}", listed());
        }
        assert_eq!(listed().name, "sleep");
        std::process::Command::new("kill")
            .arg(child.id().to_string())
            .status()
            .unwrap();
        let begun = std::time::Instant::now();
        while !listed().name.is_empty() {
            assert!(begun.elapsed().as_secs() < 20);
        }
        assert_eq!(listed().parent, std::process::id());
        child.wait().unwrap();
    }

    #[test]
    fn the_real_table_contains_this_process() {
        let me = std::process::id();
        let table = process_table().unwrap();
        assert!(
            table.iter().any(|p| p.pid == me),
            "{} processes",
            table.len()
        );
    }
}
