//! Codex on the terminal's normal screen, so that what went by stays in its history (`session-15`).

use weavr_types::{Provider, tool_in};

/// It has no variable for this, only this option.
const NORMAL_SCREEN: &str = "--no-alt-screen";

/// The arguments of `program` with the option, if that is Codex.
pub fn on_the_normal_screen(program: Option<&str>, args: &[String]) -> Vec<String> {
    match tool_in(program, args) {
        Some((Provider::Codex, before)) => told(args, before, true),
        _ => args.to_vec(),
    }
}

/// So many arguments stand before the tool's own where a list of Weavr starts it below a shell.
const BELOW_A_SHELL: usize = 4;

/// The same for a command line that a list of Weavr made, below a shell: with the option while the
/// switch is `on`, and without it otherwise. What a person wrote stays as it is.
pub fn from_a_list(program: Option<&str>, args: &[String], on: bool) -> Vec<String> {
    match tool_in(program, args) {
        Some((Provider::Codex, BELOW_A_SHELL)) => told(args, BELOW_A_SHELL, on),
        _ => args.to_vec(),
    }
}

/// `args`, of which the tool's own begin at `before`, with the option once or not at all. What
/// stands behind `--` is a task.
fn told(args: &[String], before: usize, on: bool) -> Vec<String> {
    let (shell, own) = args.split_at(before.min(args.len()));
    let options = own.iter().take_while(|word| *word != "--").count();
    let (options, task) = own.split_at(options);
    let option = on.then(|| NORMAL_SCREEN.to_owned());
    let others = options.iter().filter(|word| *word != NORMAL_SCREEN);
    let own = option.into_iter().chain(others.cloned());
    shell
        .iter()
        .cloned()
        .chain(own)
        .chain(task.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use weavr_types::below_a_shell;

    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn listed(tool: Provider, windows: bool) -> (String, Vec<String>) {
        let file = format!("{}.cmd", tool.program());
        below_a_shell(tool, windows, Path::new(&file), Some("/bin/zsh"))
    }

    /// AC-2.
    #[test]
    fn ac_2_a_line_from_a_list_follows_the_switch() {
        for windows in [true, false] {
            let (program, args) = listed(Provider::Codex, windows);
            let program = Some(program.as_str());
            let with = from_a_list(program, &args, true);
            assert_eq!(with, [&args[..], &words("--no-alt-screen")].concat());
            assert_eq!(from_a_list(program, &with, true), with, "once is enough");
            assert_eq!(from_a_list(program, &with, false), args);
            assert_eq!(tool_in(program, &with).map(|t| t.0), Some(Provider::Codex));
        }
    }

    /// AC-2: before the task, which stands behind `--`.
    #[test]
    fn ac_2_an_agent_that_weavr_starts_gets_it_before_its_task() {
        let args = words("--model m-1 -- --no-alt-screen please");
        let with = on_the_normal_screen(Some("codex.exe"), &args);
        assert_eq!(with, [&words("--no-alt-screen")[..], &args].concat());
        assert_eq!(on_the_normal_screen(Some("codex.exe"), &with), with);
        let script = words("C:/npm/codex.js --model m-1");
        assert_eq!(
            on_the_normal_screen(Some("node.exe"), &script),
            words("C:/npm/codex.js --no-alt-screen --model m-1")
        );
    }

    /// AC-3.
    #[test]
    fn ac_3_what_a_person_wrote_and_other_tools_stay_as_they_are() {
        for line in ["resume", "--no-alt-screen", ""] {
            for on in [true, false] {
                assert_eq!(from_a_list(Some("codex"), &words(line), on), words(line));
            }
        }
        assert!(from_a_list(None, &[], true).is_empty());
        let claude = listed(Provider::ClaudeCode, true);
        assert_eq!(from_a_list(Some(&claude.0), &claude.1, true), claude.1);
        assert_eq!(
            on_the_normal_screen(Some("agy"), &words("-i x")),
            words("-i x")
        );
    }
}
