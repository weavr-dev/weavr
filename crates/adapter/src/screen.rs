//! An agent's state read from the bottom of its terminal screen: working, waiting for its
//! owner, or idle. Agents' interfaces say this in words ("esc to interrupt", "Do you want to
//! proceed?"); a file's modification time cannot tell a long tool run or a permission prompt.
//! Idle never means "safe to type into": an unknown prompt reads as idle.

use crate::Provider;

/// What the screen says the agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenState {
    Working,
    /// Waiting for its owner: a permission or confirmation prompt.
    Blocked,
    Idle,
}

/// How many of the last non-empty lines are read.
const TAIL: usize = 12;

/// The agent's state from the text of its screen; `None` when the screen is empty.
pub fn screen_state(provider: Provider, screen: &str) -> Option<ScreenState> {
    let lines: Vec<String> = screen
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_lowercase)
        .collect();
    if lines.is_empty() {
        return None;
    }
    let tail = lines[lines.len().saturating_sub(TAIL)..].join("\n");
    let has = |s: &str| tail.contains(s);
    // A prompt for the owner wins over everything else on the screen.
    let blocked = (has("esc to cancel") && has("enter to confirm"))
        || has("do you want to proceed")
        || has("do you want to make this edit")
        || has("do you want to create")
        || has("allow command?")
        || has("approval required")
        || has("action required")
        || has("waiting for your approval");
    if blocked {
        return Some(ScreenState::Blocked);
    }
    let working = has("esc to interrupt")
        || has("ctrl+c to interrupt")
        || (provider != Provider::ClaudeCode && has("esc to cancel"))
        || has("working (")
        || has("thinking…");
    Some(if working {
        ScreenState::Working
    } else {
        ScreenState::Idle
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_working_waiting_and_idle() {
        let working = "> fix the tests\n\n✻ Pondering… (12s · ↑ 1.2k tokens · esc to interrupt)\n\n╭──╮\n│ > │\n╰──╯";
        assert_eq!(
            screen_state(Provider::ClaudeCode, working),
            Some(ScreenState::Working)
        );
        let asking = "Bash command\n  cargo test\nDo you want to proceed?\n❯ 1. Yes\n  2. No, and tell Claude what to do differently (esc)";
        assert_eq!(
            screen_state(Provider::ClaudeCode, asking),
            Some(ScreenState::Blocked)
        );
        let confirm = "Edit file src/lib.rs\nEnter to confirm · Esc to cancel";
        assert_eq!(
            screen_state(Provider::ClaudeCode, confirm),
            Some(ScreenState::Blocked)
        );
        let idle = "● Done. All 12 tests pass.\n\n╭──────╮\n│ >    │\n╰──────╯\n  ? for shortcuts";
        assert_eq!(
            screen_state(Provider::ClaudeCode, idle),
            Some(ScreenState::Idle)
        );
    }

    #[test]
    fn other_agents() {
        let codex = "• Running cargo test\n\n▌ Working (8s • Esc to interrupt)";
        assert_eq!(
            screen_state(Provider::Codex, codex),
            Some(ScreenState::Working)
        );
        let codex_ask = "Allow command?\n  $ rm -rf target\n  › Yes   No";
        assert_eq!(
            screen_state(Provider::Codex, codex_ask),
            Some(ScreenState::Blocked)
        );
        let gemini = "⠏ Reading files (esc to cancel, 4s)";
        assert_eq!(
            screen_state(Provider::Antigravity, gemini),
            Some(ScreenState::Working)
        );
    }

    #[test]
    fn only_the_bottom_counts_and_empty_says_nothing() {
        let mut old = String::from("Do you want to proceed?\n");
        for n in 0..20 {
            old.push_str(&format!("line {n}\n"));
        }
        assert_eq!(
            screen_state(Provider::ClaudeCode, &old),
            Some(ScreenState::Idle)
        );
        assert_eq!(screen_state(Provider::ClaudeCode, "  \n\n "), None);
    }
}
