//! Every command of the interface with its key after the prefix, in one table. The key parser,
//! the command list and every place that shows a shortcut read it.

use weavr_types::Direction;

use super::keys::TuiCommand;

/// What a command is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Terminals,
    Panes,
    Tabs,
    Go,
    Team,
    Weavr,
}

/// What must be there for a command to do anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Pane,
    /// A program that still runs in the focused pane.
    Running,
    Question,
}

#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub id: TuiCommand,
    /// What the key sends.
    pub bytes: &'static [u8],
    /// What is written on it.
    pub key: &'static str,
    /// Its text is `tui.cmd.<name>` in the catalogs.
    pub name: &'static str,
    pub group: Group,
    pub needs: Needs,
}

const fn command(
    id: TuiCommand,
    (bytes, key): (&'static [u8], &'static str),
    name: &'static str,
    group: Group,
    needs: Needs,
) -> Command {
    Command {
        id,
        bytes,
        key,
        name,
        group,
        needs,
    }
}

use Direction::{Down, Left, Right, Up};
use Group::{Go, Panes, Tabs, Team, Terminals, Weavr};
use Needs::{Nothing, Pane, Question, Running};
use TuiCommand as Do;

/// In the order in which the command list offers them.
pub const COMMANDS: &[Command] = &[
    command(
        Do::NewTerminal,
        (b"C", "C"),
        "new_terminal",
        Terminals,
        Nothing,
    ),
    command(Do::SplitSideBySide, (b"%", "%"), "split_side", Panes, Pane),
    command(
        Do::SplitStacked,
        (b"\"", "\""),
        "split_stacked",
        Panes,
        Pane,
    ),
    command(
        Do::RenameTerminal,
        (b"r", "r"),
        "rename",
        Terminals,
        Running,
    ),
    command(Do::ShareTerminal, (b"S", "S"), "share", Team, Running),
    command(Do::NewWorkspace, (b"N", "N"), "new_workspace", Go, Nothing),
    command(Do::NewTab, (b"c", "c"), "new_tab", Terminals, Nothing),
    command(Do::Agents, (b"a", "a"), "agents", Go, Nothing),
    command(Do::Workspaces, (b"w", "w"), "workspaces", Go, Nothing),
    command(Do::ClosePane, (b"x", "x"), "close_pane", Terminals, Pane),
    command(
        Do::TerminatePane,
        (b"X", "X"),
        "terminate",
        Terminals,
        Running,
    ),
    command(Do::Menu, (b"m", "m"), "menu", Panes, Pane),
    command(Do::NextTab, (b"n", "n"), "next_tab", Tabs, Nothing),
    command(Do::PreviousTab, (b"p", "p"), "previous_tab", Tabs, Nothing),
    command(Do::RenameTab, (b",", ","), "rename_tab", Tabs, Pane),
    command(Do::CloseTab, (b"&", "&"), "close_tab", Tabs, Pane),
    command(Do::Focus(Left), (b"\x1b[D", "←"), "focus_left", Panes, Pane),
    command(
        Do::Focus(Right),
        (b"\x1b[C", "→"),
        "focus_right",
        Panes,
        Pane,
    ),
    command(Do::Focus(Up), (b"\x1b[A", "↑"), "focus_up", Panes, Pane),
    command(Do::Focus(Down), (b"\x1b[B", "↓"), "focus_down", Panes, Pane),
    command(
        Do::Grow(Left),
        (b"\x1b[1;5D", "Ctrl+←"),
        "grow_left",
        Panes,
        Pane,
    ),
    command(
        Do::Grow(Right),
        (b"\x1b[1;5C", "Ctrl+→"),
        "grow_right",
        Panes,
        Pane,
    ),
    command(
        Do::Grow(Up),
        (b"\x1b[1;5A", "Ctrl+↑"),
        "grow_up",
        Panes,
        Pane,
    ),
    command(
        Do::Grow(Down),
        (b"\x1b[1;5B", "Ctrl+↓"),
        "grow_down",
        Panes,
        Pane,
    ),
    command(Do::CutBrowsers, (b"k", "k"), "cut", Team, Nothing),
    command(Do::Detach, (b"d", "d"), "leave", Weavr, Nothing),
    command(Do::Settings, (b"s", "s"), "settings", Team, Nothing),
    command(Do::Team, (b"t", "t"), "team", Team, Nothing),
    command(Do::Help, (b"?", "?"), "help", Weavr, Nothing),
    command(Do::Question, (b"q", "q"), "question", Team, Question),
    command(Do::Commands, (b" ", "Space"), "commands", Weavr, Nothing),
];

/// The command whose key sends exactly `bytes` after the prefix.
pub fn command_for(bytes: &[u8]) -> Option<TuiCommand> {
    let found = COMMANDS.iter().find(|c| c.bytes == bytes);
    found.map(|c| c.id)
}

/// How to press `command`: `Ctrl+B x`.
pub fn shortcut(command: TuiCommand) -> Option<String> {
    let found = COMMANDS.iter().find(|c| c.id == command)?;
    Some(format!("Ctrl+B {}", found.key))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::keys::{KeyInput, KeyParser};
    use super::*;
    use crate::attach::prefix::PREFIX;

    #[test]
    fn every_key_in_the_table_gives_its_command_and_no_other() {
        let mut keys = HashSet::new();
        let mut names = HashSet::new();
        for (index, c) in COMMANDS.iter().enumerate() {
            let same = COMMANDS.iter().filter(|other| other.id == c.id).count();
            assert_eq!(same, 1, "{:?} is there once", c.id);
            assert!(keys.insert(c.key) && names.insert(c.name), "{}", c.key);
            // What is written on a key is what it sends.
            if let [byte @ 0x21..=0x7e] = c.bytes {
                assert_eq!(c.key, char::from(*byte).to_string());
            }
            // Also when its bytes come one by one.
            let all = [&[PREFIX], c.bytes].concat();
            for cut in 1..=all.len() {
                let mut parser = KeyParser::default();
                let mut got = parser.feed(&all[..cut]);
                got.extend(parser.feed(&all[cut..]));
                assert_eq!(got, [KeyInput::Command(c.id)], "{index}: {}", c.key);
                assert!(!parser.armed());
            }
        }
    }

    /// The compiler names the place to add a new command to the table.
    #[test]
    fn every_command_is_in_the_table() {
        let count = |id: TuiCommand| match id {
            Do::Focus(_) | Do::Grow(_) => 4,
            Do::Detach
            | Do::SplitSideBySide
            | Do::SplitStacked
            | Do::NewTab
            | Do::NewTerminal
            | Do::NextTab
            | Do::PreviousTab
            | Do::ClosePane
            | Do::TerminatePane
            | Do::Help
            | Do::Workspaces
            | Do::Agents
            | Do::Menu
            | Do::RenameTab
            | Do::CloseTab
            | Do::Team
            | Do::Settings
            | Do::Question
            | Do::CutBrowsers
            | Do::Commands
            | Do::RenameTerminal
            | Do::ShareTerminal
            | Do::NewWorkspace => 1,
        };
        let kinds = 23 + 2;
        let found: HashSet<_> = COMMANDS
            .iter()
            .map(|c| std::mem::discriminant(&c.id))
            .collect();
        assert_eq!(found.len(), kinds);
        for c in COMMANDS {
            let kind = std::mem::discriminant(&c.id);
            let same = COMMANDS.iter().map(|o| std::mem::discriminant(&o.id));
            assert_eq!(
                same.filter(|k| *k == kind).count(),
                count(c.id),
                "{:?}",
                c.id
            );
        }
    }
}
