//! The machine's process table, to find which provider program runs inside a session.

use std::io;

use crate::Provider;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub command_line: String,
}

/// The provider program running under `root` (the session's own process), nearest first.
pub fn find_agent(table: &[ProcInfo], root: u32) -> Option<(Provider, ProcInfo)> {
    find_program(table, root, Provider::from_program)
}

/// The nearest program under `root`, itself included, whose name `known` recognises.
pub fn find_program<T>(
    table: &[ProcInfo],
    root: u32,
    known: impl Fn(&str) -> Option<T>,
) -> Option<(T, ProcInfo)> {
    let recognise = |p: &ProcInfo| known(&p.name).map(|found| (found, p.clone()));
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

/// All processes of this machine: a CIM query on Windows, `ps` elsewhere.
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

#[cfg(not(windows))]
fn table_command() -> std::process::Command {
    let mut cmd = std::process::Command::new("sh");
    cmd.args(["-c", "ps -eo pid=,ppid=,comm=,args= | awk '{pid=$1; ppid=$2; comm=$3; $1=$2=$3=\"\"; sub(/^ +/, \"\"); print pid \"\\t\" ppid \"\\t\" comm \"\\t\" $0}'"]);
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
    fn a_cycle_in_the_table_does_not_hang() {
        let table = vec![p(1, 2, "cmd.exe"), p(2, 1, "cmd.exe")];
        assert!(find_agent(&table, 1).is_none());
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
