//! The names of team commands (`conversation-5`): those this computer shows, and those the
//! computers of teammates show. Names alone: what a command does stays with its owner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use weavr_client::ShownCommands;

/// A computer that said nothing for so long is forgotten (N-4).
const FORGOTTEN_AFTER_MS: i64 = 30 * 24 * 3600 * 1000;
/// A word that changes nothing is noted anew only after this time: teammates say theirs with each
/// link, and noting it writes the messages, too.
const NOTED_AGAIN_AFTER_MS: i64 = 3600 * 1000;
/// Computers kept of one teammate, and of all: those heard of last. The relay lets nobody have as
/// many; this only bounds what is kept should it not.
const OF_ONE: usize = 20;
const OF_ALL: usize = 500;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Commands {
    /// The account of this computer that all of it belongs to.
    account: String,
    /// What this computer shows; `None`: it never showed any. Once it did, also none is said:
    /// a teammate who was away would keep what was taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own: Option<Vec<String>>,
    /// The others of this computer's person, which they show nobody. They go to their own phone and
    /// nowhere else (`conversation-9`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden: Vec<String>,
    /// The one heard of last at the end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    theirs: Vec<Word>,
}

/// What one computer of a teammate said last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Word {
    pub account: String,
    pub device: String,
    pub names: Vec<String>,
    pub heard_ms: i64,
}

impl Commands {
    /// Nothing of an account or of its teammates is for another one on this computer.
    pub fn only_of(&mut self, account: &str) {
        if self.account != account {
            *self = Commands::default();
        }
    }

    /// `all`: whatever this person has, also what is among `names`.
    pub fn show(&mut self, account: &str, names: Vec<String>, all: Vec<String>) {
        self.only_of(account);
        let shown = |name: &String| names.iter().any(|n| n.eq_ignore_ascii_case(name));
        let hidden = all.into_iter().filter(|name| !shown(name)).collect();
        self.hidden = distinct(hidden);
        if !self.hidden.is_empty() {
            account.clone_into(&mut self.account);
        }
        if self.own.is_some() || !names.is_empty() {
            account.clone_into(&mut self.account);
            self.own = Some(distinct(names));
        }
    }

    pub fn hear(&mut self, account: &str, mut word: Word) {
        self.only_of(account);
        word.names = distinct(word.names);
        let last = self.theirs.iter().position(|w| w.is_of_the_same(&word));
        if let Some(last) = last {
            let since = word.heard_ms - self.theirs[last].heard_ms;
            let is_new = self.theirs[last].names != word.names;
            if !is_new && (0..NOTED_AGAIN_AFTER_MS).contains(&since) {
                return;
            }
            self.theirs.remove(last);
        }
        if word.names.is_empty() {
            return;
        }
        let of_them = |w: &Word| w.account == word.account;
        if self.theirs.iter().filter(|w| of_them(w)).count() >= OF_ONE
            && let Some(oldest) = self.theirs.iter().position(of_them)
        {
            self.theirs.remove(oldest);
        }
        account.clone_into(&mut self.account);
        self.theirs.push(word);
        let surplus = self.theirs.len().saturating_sub(OF_ALL);
        self.theirs.drain(..surplus);
    }

    pub fn forget_old(&mut self, now: i64) {
        self.theirs
            .retain(|w| now - w.heard_ms < FORGOTTEN_AFTER_MS);
    }

    /// What teammates are to be told: `None` as long as there is nothing to say.
    pub fn own(&self, account: &str) -> Option<&[String]> {
        self.own.as_deref().filter(|_| self.account == account)
    }

    /// All that the person of `account` has, for themselves.
    pub fn mine(&self, account: &str) -> Vec<String> {
        if self.account != account {
            return Vec::new();
        }
        let shown = self.own.iter().flatten();
        distinct(shown.chain(&self.hidden).cloned().collect())
    }

    /// What the teammates of `account` show.
    pub fn shown(&self, account: Option<&str>) -> Vec<ShownCommands> {
        if account != Some(&self.account) {
            return Vec::new();
        }
        self.all_shown()
    }

    pub fn all_shown(&self) -> Vec<ShownCommands> {
        let mut all: BTreeMap<&String, Vec<String>> = BTreeMap::new();
        for word in &self.theirs {
            let names = all.entry(&word.account).or_default();
            names.extend(word.names.iter().cloned());
        }
        let of_one = |(account, names): (&String, _)| ShownCommands {
            account: account.clone(),
            names: distinct(names),
        };
        all.into_iter().map(of_one).collect()
    }
}

impl Word {
    fn is_of_the_same(&self, other: &Word) -> bool {
        (&self.account, &self.device) == (&other.account, &other.device)
    }
}

/// Each name once, since capital and small letters are the same in a command, and in an order that
/// does not depend on who said it first.
fn distinct(mut names: Vec<String>) -> Vec<String> {
    names.sort_by_cached_key(|name| (name.to_ascii_lowercase(), name.clone()));
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_MS: i64 = 24 * 3600 * 1000;

    fn word(account: &str, device: &str, names: &[&str], heard_ms: i64) -> Word {
        let (account, device) = (account.to_owned(), device.to_owned());
        let names = names.iter().map(|&n| n.to_owned()).collect();
        Word {
            account,
            device,
            names,
            heard_ms,
        }
    }

    fn heard(words: &[Word]) -> Commands {
        let mut commands = Commands::default();
        for word in words {
            commands.hear("acc_deniz", word.clone());
        }
        commands
    }

    fn shown(commands: &Commands) -> Vec<(String, String)> {
        let shown = commands.shown(Some("acc_deniz")).into_iter();
        shown.map(|s| (s.account, s.names.join(" "))).collect()
    }

    fn is(account: &str, names: &str) -> (String, String) {
        (account.to_owned(), names.to_owned())
    }

    #[test]
    fn a_word_replaces_the_last_one_of_its_computer_and_an_account_has_those_of_all() {
        let mut commands = heard(&[
            word("acc_elif", "dev_1", &["ship", "review"], 1),
            word("acc_elif", "dev_2", &["Review", "ask"], 2),
            word("acc_can", "dev_3", &["test"], 3),
        ]);
        let all = [is("acc_can", "test"), is("acc_elif", "ask Review ship")];
        assert_eq!(shown(&commands), all);
        commands.hear("acc_deniz", word("acc_elif", "dev_1", &["build"], 4));
        commands.hear("acc_deniz", word("acc_can", "dev_3", &[], 5));
        assert_eq!(shown(&commands), [is("acc_elif", "ask build Review")]);
    }

    /// N-4, on both sides of the edge.
    #[test]
    fn a_computer_that_says_nothing_for_30_days_is_forgotten() {
        let mut commands = heard(&[
            word("acc_elif", "dev_1", &["review"], 0),
            word("acc_can", "dev_2", &["test"], 0),
        ]);
        commands.hear("acc_deniz", word("acc_can", "dev_2", &["test"], DAY_MS));
        commands.forget_old(30 * DAY_MS - 1);
        assert_eq!(shown(&commands).len(), 2);
        commands.forget_old(30 * DAY_MS);
        assert_eq!(shown(&commands), [is("acc_can", "test")]);
        // The clock was a year ahead when it was heard, and is right again.
        let ahead = word("acc_elif", "dev_1", &["review"], 365 * DAY_MS);
        commands.hear("acc_deniz", ahead);
        commands.hear("acc_deniz", word("acc_elif", "dev_1", &["review"], DAY_MS));
        commands.forget_old(31 * DAY_MS);
        assert_eq!(shown(&commands), []);
    }

    #[test]
    fn what_is_kept_has_an_end_and_nobody_takes_the_place_of_others() {
        let mut commands = heard(&[word("acc_can", "dev_c", &["test"], 0)]);
        for i in 0..=OF_ONE {
            let name = format!("n{i}");
            commands.hear(
                "acc_deniz",
                word("acc_elif", &format!("dev_{i}"), &[&name], 1),
            );
        }
        assert_eq!(commands.theirs.len(), OF_ONE + 1);
        let all = shown(&commands);
        assert_eq!(all[0], is("acc_can", "test"));
        assert!(!all[1].1.split(' ').any(|n| n == "n0"), "the oldest went");
        for i in 0..OF_ALL {
            commands.hear("acc_deniz", word(&format!("acc_{i}"), "dev_1", &["a"], 2));
        }
        assert_eq!(commands.theirs.len(), OF_ALL);
        assert!(!shown(&commands).contains(&is("acc_can", "test")));
    }

    #[test]
    fn none_is_said_only_after_a_name_was_shown() {
        let mut commands = Commands::default();
        commands.show("acc_deniz", Vec::new(), Vec::new());
        assert_eq!(commands, Commands::default());
        let names = ["ship", "Review", "review"].map(str::to_owned);
        commands.show("acc_deniz", names.to_vec(), Vec::new());
        let own = ["Review", "ship"].map(str::to_owned);
        assert_eq!(commands.own("acc_deniz"), Some(&own[..]));
        commands.show("acc_deniz", Vec::new(), Vec::new());
        assert_eq!(commands.own("acc_deniz"), Some(&[][..]));
    }

    #[test]
    fn another_account_on_this_computer_starts_without_any() {
        let mut commands = heard(&[word("acc_elif", "dev_1", &["review"], 1)]);
        commands.show("acc_deniz", vec!["ship".to_owned()], Vec::new());
        assert_eq!(commands.own("acc_mert"), None);
        assert_eq!(commands.shown(Some("acc_mert")), []);
        assert_eq!(commands.shown(None), []);
        let before = commands.clone();
        commands.only_of("acc_deniz");
        assert_eq!(commands, before);
        commands.only_of("acc_mert");
        assert_eq!(commands, Commands::default());
    }
}
