//! Which version of each tool is on this computer, and how it updates itself (`adapter-19`).

use std::time::Duration;

use weavr_types::Provider;

use crate::ask::{quiet, said};
use crate::program::{is_there, to_start};
use crate::template::Templates;
use crate::tools::of;

/// One tool that is installed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub name: String,
    /// `None`: it did not say one in time.
    pub version: Option<String>,
    /// The program and its arguments; empty where Weavr does not know how.
    pub update: Vec<String>,
}

/// Longer is no version (V-2).
const LONGEST: usize = 24;

/// The first `1.2` or longer in what a program says of itself.
fn version_in(printed: &str) -> Option<String> {
    let words = printed.split(|c: char| !c.is_ascii_digit() && c != '.');
    let mut words = words.map(|word| word.trim_matches('.'));
    let fits = |word: &&str| {
        word.len() <= LONGEST && word.contains('.') && word.split('.').all(|n| !n.is_empty())
    };
    words.find(fits).map(str::to_owned)
}

fn update_of(provider: Provider) -> Vec<String> {
    let (program, mut line) = to_start(provider.id(), provider.program());
    line.insert(0, program.to_string_lossy().into_owned());
    line.push(of(provider).updates().to_owned());
    line
}

/// Asks all of them at once and waits for none longer than `timeout` (V-1).
pub fn versions(templates: &Templates, timeout: Duration) -> Vec<Installed> {
    let own = Provider::ALL.into_iter();
    let own = own.map(|p| {
        (
            p.id().to_owned(),
            p.name().to_owned(),
            p.program(),
            update_of(p),
        )
    });
    let others = templates.list.iter().filter(|t| t.starts());
    let others = others.filter(|t| Provider::ALL.iter().all(|p| p.id() != t.id));
    let others = others.map(|t| {
        (
            t.id.clone(),
            t.name.clone(),
            t.programs[0].as_str(),
            Vec::new(),
        )
    });
    let there = own
        .chain(others)
        .filter(|(id, _, name, _)| is_there(id, name));
    std::thread::scope(|all| {
        let asked = there.map(|(id, name, program, update)| {
            all.spawn(move || {
                let (program, before) = to_start(&id, program);
                let mut command = quiet(&program);
                command.args(before).arg("--version");
                let printed = said(command, timeout).map(|(_, printed)| printed);
                let version = printed.as_deref().and_then(version_in);
                Installed {
                    id,
                    name,
                    version,
                    update,
                }
            })
        });
        let asked: Vec<_> = asked.collect();
        asked
            .into_iter()
            .filter_map(|one| one.join().ok())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-1. As the tools said it on 2027-01-01.
    #[test]
    fn a_version_is_read_from_what_a_tool_prints() {
        for (printed, version) in [
            ("2.1.358 (Claude Code)", Some("2.1.358")),
            ("codex-cli 0.180.0\n", Some("0.180.0")),
            ("1.6.7", Some("1.6.7")),
            ("opencode v2.7.0", Some("2.7.0")),
            ("GitHub Copilot CLI 1.0.129.", Some("1.0.129")),
            ("sürüm 2026.12.29-a1b2", Some("2026.12.29")),
            ("error: 4 problems", None),
            ("1111111111.2222222222.3333333333", None),
            ("", None),
        ] {
            assert_eq!(version_in(printed).as_deref(), version, "{printed}");
        }
    }

    /// AC-2.
    #[test]
    fn a_tool_is_updated_with_its_own_word_and_nothing_else() {
        for provider in Provider::ALL {
            let line = update_of(provider);
            let word = line.last().map(String::as_str);
            assert!(matches!(word, Some("update" | "upgrade")), "{line:?}");
            assert!(line.len() <= 3, "{line:?}");
        }
    }
}
