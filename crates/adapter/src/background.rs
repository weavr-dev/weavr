//! Work an agent goes on with after its turn ended — shells, monitors, subagents — read from its
//! screen with the tool's template, and named from its own record where it keeps
//! one. An agent with such work waits for a prompt but has not finished.

use std::collections::BTreeMap;

use serde::Deserialize;
use weavr_types::{Child, Kind};

use crate::template::read_row;

/// More than anyone runs; a number above it on the screen is not a count.
const MOST: usize = 99;

/// What the screen says runs in the background.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Background {
    pub children: Vec<Child>,
    /// The screen gave the number. Otherwise it listed them, and a low window cuts that list.
    exact: bool,
    /// Some of it stands only where it began, and those rows scroll away. Then the screen has
    /// not the last word on how much there is.
    passing: bool,
    /// There is no screen: only the record tells of it.
    unseen: bool,
}

impl Background {
    /// For an agent without a terminal: what runs stands in its record alone.
    pub fn of_record() -> Background {
        Background {
            passing: true,
            unseen: true,
            ..Background::default()
        }
    }

    /// Whether the record has to be read to know what runs.
    pub fn needs_record(&self) -> bool {
        self.unseen || !self.children.is_empty()
    }

    /// The same work as the agent's own record has it, with names. The screen has the last word
    /// on how much there is: a record that disagrees names only what can be told for certain.
    pub fn named_from(self, record: Vec<Child>) -> Vec<Child> {
        if self.passing {
            return record;
        }
        let cut = !self.exact && !self.children.is_empty();
        let agrees =
            record.len() == self.children.len() || (cut && record.len() > self.children.len());
        if agrees {
            record
        } else {
            matched(self.children, record)
        }
    }
}

/// Whether a row of the screen may show this work of the record.
type Fits = fn(&Child, &Child) -> bool;

/// `rows` of the screen, each as the record has the work it shows. Rows that look the same take
/// what fits them; where that is more than there are rows, they stay as the screen shows them.
fn matched(rows: Vec<Child>, mut record: Vec<Child>) -> Vec<Child> {
    let whole = |row: &Child, work: &Child| {
        row.kind == work.kind && row.name.is_some() && row.name == work.name
    };
    let cut = |row: &Child, work: &Child| {
        let start = row.name.as_deref().and_then(|n| n.strip_suffix('…'));
        let start = start.map(str::trim_end).filter(|n| !n.is_empty());
        let both = start.zip(work.name.as_deref());
        row.kind == work.kind && both.is_some_and(|(start, name)| name.starts_with(start))
    };
    let untitled = |row: &Child, work: &Child| row.name.is_none() && row.kind == work.kind;
    // Subagents have rows of their own, so what the screen only counts is something else.
    let counted = |row: &Child, work: &Child| {
        row.name.is_none() && row.kind == Kind::Task && work.kind != Kind::Subagent
    };
    let mut known: Vec<Option<Child>> = vec![None; rows.len()];
    // The surest first: a title that is cut may also fit what another row names whole.
    let ways: [Fits; 4] = [whole, cut, untitled, counted];
    for fits in ways {
        for row in &rows {
            let same = |i: &usize| known[*i].is_none() && rows[*i] == *row;
            let same: Vec<usize> = (0..rows.len()).filter(same).collect();
            let fitting: Vec<&Child> = record.iter().filter(|w| fits(row, w)).collect();
            // A title that is cut may stand for several.
            let one = fitting.windows(2).all(|two| two[0].name == two[1].name);
            if fitting.len() > same.len() || !(one || row.name.is_none()) {
                continue;
            }
            for i in same {
                let at = record.iter().position(|w| fits(row, w));
                known[i] = at.map(|at| record.remove(at));
            }
        }
    }
    let all = rows.into_iter().zip(known);
    all.map(|(row, known)| known.unwrap_or(row)).collect()
}

/// How a tool shows its background work; [`read_row`] explains the patterns of the names.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BackgroundRows {
    /// The row starting with this is the last one above the footer, in a tool whose input row
    /// does not say where the footer begins.
    #[serde(default)]
    edge: Option<String>,
    /// How the footer's rows start. While a menu or another view stands in its place nothing can
    /// be told; without this list the first row will do.
    #[serde(default)]
    footer: Vec<String>,
    /// Rows starting with one of these mean that another agent's screen is shown.
    #[serde(default)]
    hidden: Vec<String>,
    /// Words after a number in the footer ("2 shells"), in the singular.
    #[serde(default)]
    counts: BTreeMap<String, Kind>,
    /// Rows under the input row that each stand for one.
    #[serde(default)]
    rows: Vec<ChildRow>,
    /// Rows elsewhere that name what the footer counts.
    #[serde(default)]
    names: Vec<NameRow>,
    /// As `counts`, in the last row above the input row, for a tool that counts there.
    #[serde(default)]
    above: BTreeMap<String, Kind>,
    /// Rows in the conversation that say that one began or ended.
    #[serde(default)]
    begun: Vec<BegunRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct BegunRow {
    kind: Kind,
    starts: String,
    ends: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChildRow {
    kind: Kind,
    starts: String,
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct NameRow {
    kind: Kind,
    name: String,
}

impl BackgroundRows {
    /// The place in `rows` of the input row, or of the last row of what is drawn around it.
    pub(crate) fn input_at(&self, rows: &[&str], signs: &[String]) -> Option<usize> {
        let sign = |row: &str| signs.iter().any(|s| row.starts_with(s.as_str()));
        match &self.edge {
            Some(edge) => rows.iter().rposition(|r| r.starts_with(edge.as_str())),
            // A rule stands above the input row, and above nothing else that begins like it.
            None => (1..rows.len())
                .rev()
                .find(|i| sign(rows[*i]) && rows[*i - 1].starts_with('─')),
        }
    }

    /// `rows` are the screen's non-empty rows without the space around them; one of `signs` starts
    /// the input row. `None` when the screen does not tell.
    pub(crate) fn read(&self, rows: &[&str], signs: &[String]) -> Option<Background> {
        let starts = |row: &str, with: &[String]| with.iter().any(|w| row.starts_with(w.as_str()));
        let top = self.input_at(rows, signs)?;
        let (above, below) = rows.split_at(top + 1);
        if rows[top..].iter().any(|r| starts(r, &self.hidden)) {
            return None;
        }
        if !self.begun.is_empty() || !self.above.is_empty() {
            return Some(self.read_above(&rows[..top]));
        }
        let footer = |r: &&&str| self.footer.is_empty() || starts(r, &self.footer);
        let footers: Vec<&&str> = below.iter().filter(footer).collect();
        // Without a known beginning only the first row under the input row is one.
        let last = if self.footer.is_empty() {
            1
        } else {
            footers.len()
        };
        let counted: Vec<(Kind, usize)> = footers
            .get(..last)
            .filter(|f| !f.is_empty())?
            .iter()
            .flat_map(|row| numbers(row))
            .filter_map(|(n, word)| Some((self.kind_of(word)?, n.min(MOST))))
            .collect();
        let mut children: Vec<Child> = Vec::new();
        for row in below {
            if let Some(known) = self.rows.iter().find(|k| row.starts_with(&k.starts)) {
                let name = read_row(&known.name, row).flatten();
                children.push(Child::new(known.kind, name));
            }
        }
        for &(kind, number) in &counted {
            // A number of tasks is that of all of them, whatever else is told about some.
            let told = |c: &&Child| kind == Kind::Task || c.kind == kind;
            let missing = number.saturating_sub(children.iter().filter(told).count());
            let patterns = self.names.iter().filter(|p| p.kind == kind);
            let names: Vec<String> = patterns
                .flat_map(|p| above.iter().filter_map(|r| read_row(&p.name, r)?))
                .collect();
            let known = names.len() == missing;
            let mut names = names.into_iter().filter(|_| known);
            children.extend((0..missing).map(|_| Child::new(kind, names.next())));
        }
        Some(Background {
            children,
            exact: !counted.is_empty(),
            ..Background::default()
        })
    }

    /// For a tool that shows its work above the input row; `rows` end with the rule over that.
    fn read_above(&self, rows: &[&str]) -> Background {
        let mut children: Vec<Child> = Vec::new();
        let name_in = |pattern: &String, row: &str| read_row(pattern, row).flatten();
        for row in rows {
            for known in &self.begun {
                if let Some(name) = name_in(&known.starts, row) {
                    children.push(Child::new(known.kind, Some(name)));
                } else if let Some(name) = known.ends.iter().find_map(|end| name_in(end, row)) {
                    children.retain(|c| c.kind != known.kind || c.name.as_ref() != Some(&name));
                }
            }
        }
        let last = rows.iter().rev().nth(1).copied().unwrap_or_default();
        // Its end is cut in a narrow window, without a sign.
        let is = |known: &str, word: &str| {
            known == word || (word.len() > 3 && last.ends_with(word) && known.starts_with(word))
        };
        let counted = numbers(last).filter_map(|(n, word)| {
            let (_, kind) = self.above.iter().find(|(known, _)| is(known, word))?;
            Some((*kind, n.min(MOST)))
        });
        let counted: Vec<(Kind, usize)> = counted.collect();
        children.extend(
            counted
                .iter()
                .flat_map(|&(kind, n)| (0..n).map(move |_| Child::new(kind, None))),
        );
        Background {
            children,
            passing: !self.begun.is_empty(),
            ..Background::default()
        }
    }

    /// `word` may be a plural, and cut where the window ends ("she…").
    fn kind_of(&self, word: &str) -> Option<Kind> {
        let one = word.strip_suffix("(s)").or(word.strip_suffix('s'));
        let cut = word.strip_suffix('…').filter(|c| !c.is_empty());
        let same = |known: &str| {
            known == word || one == Some(known) || cut.is_some_and(|c| known.starts_with(c))
        };
        let found = self.counts.iter().find(|(known, _)| same(known));
        found.map(|(_, kind)| *kind)
    }
}

/// The numbers a footer row gives with the words after them: "2 shells, 1 monitor · 3%".
fn numbers(row: &str) -> impl Iterator<Item = (usize, &str)> {
    let parts = row.split(['·', ',']).flat_map(|p| p.split("  "));
    parts.filter_map(|part| {
        let part = part.trim().trim_start_matches("↓ ");
        let (number, word) = part.split_once(' ')?;
        Some((number.parse().ok()?, word.trim()))
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::{Stage, Templates};

    /// `session-22`, S-8.
    #[test]
    fn without_a_screen_the_record_says_all() {
        let work = vec![Child::new(Kind::Shell, Some("Testleri koş".into()))];
        let unseen = Background::of_record();
        assert!(unseen.needs_record());
        assert_eq!(unseen.named_from(work.clone()), work);
        assert!(!Background::default().needs_record());
        assert_eq!(Background::default().named_from(work), []);
    }

    fn read(program: &str, screen: &str) -> Option<Vec<Child>> {
        let templates = Templates::load(None);
        let template = templates.of_program(program).unwrap();
        template.background(screen).map(|b| b.children)
    }

    fn stage(program: &str, screen: &str) -> Stage {
        let templates = Templates::load(None);
        templates
            .of_program(program)
            .unwrap()
            .stage(screen)
            .unwrap()
    }

    fn some(kind: Kind, name: &str) -> Child {
        Child::new(kind, Some(name.into()))
    }

    fn unnamed(kind: Kind) -> Child {
        Child::new(kind, None)
    }

    // The screens below were taken from the tools themselves (Claude Code 2.1.355,
    // Antigravity 1.6.2, OpenCode 2.0.32) while they ran sleeps and pings.

    const RULE: &str = "────────────────────────────────────────";

    /// Claude Code with `above` as the end of its conversation and `footer` under its input.
    fn claude(above: &str, footer: &str) -> String {
        format!("❯ Start it\n{above}\n{RULE}\n❯\u{a0}\n{RULE}\n{footer}")
    }

    #[test]
    fn claude_codes_footer_counts_shells_and_monitors() {
        let done = "● OK\n✻ Sautéed for 7s · done 17:51 · 1 shell still running";
        let screen = claude(done, "  ⏵⏵ auto mode on · 1 shell · ↓ to manage");
        assert_eq!(read("claude", &screen), Some(vec![unnamed(Kind::Shell)]));
        assert_eq!(stage("claude", &screen), Stage::Idle, "it takes a prompt");
        let both = "  ⏸ plan mode on · 1 shell, 1 monitor · /tasks to see subagents · ↓ to manage";
        assert_eq!(
            read("claude", &claude(done, both)),
            Some(vec![unnamed(Kind::Shell), unnamed(Kind::Monitor)])
        );
        for footer in [
            "  ⏵⏵ auto mode on · 2 shells · enter to view tasks",
            "  ⏸ manual mode on · 2 shells · esc to interrupt · ↓ to manage",
            "  ⏵⏵ auto mode on · 2 shells · ↓ to ma…",
            "  ⏵⏵ auto mode on · 2 she…",
        ] {
            let found = read("claude", &claude(done, footer)).unwrap();
            assert_eq!(found, [unnamed(Kind::Shell), unnamed(Kind::Shell)]);
        }
    }

    #[test]
    fn claude_codes_plain_sign_begins_the_footer_too() {
        let footer = "  ⏵⏵ auto mode on · 1 shell · ↓ to manage";
        let screen = claude("● OK", footer).replace("❯\u{a0}", ">\u{a0}");
        assert_eq!(read("claude", &screen), Some(vec![unnamed(Kind::Shell)]));
        // What the conversation quotes is above the last rule.
        let old = format!("{RULE}\n> 3 shells\n{RULE}\n  ⏵⏵ 3 shells\n● OK");
        let screen = claude(&old, footer).replace("❯\u{a0}", ">\u{a0}");
        assert_eq!(read("claude", &screen), Some(vec![unnamed(Kind::Shell)]));
    }

    #[test]
    fn claude_code_lists_its_subagents_under_the_input() {
        let agents = "  ⏵⏵ auto mode on (shift+tab to cycle) · ↓ to manage\n  ● main\n  \
            ◯ general-purpose  Count the files                    3s · ↓ 38.3k tokens\n  \
            ◯ general-purpose  Dosyaları oku                      3s · ↓ 38.3k tokens";
        let two = [
            some(Kind::Subagent, "Count the files"),
            some(Kind::Subagent, "Dosyaları oku"),
        ];
        assert_eq!(read("claude", &claude("● OK", agents)).unwrap(), two);
        // The number counts the shells and the monitor too.
        let mixed = "  ⏵⏵ auto mode on · 3 background tasks · ↓ to manage\n  ● main\n  \
            ◯ general-purpose  Review the diff                   26s · ↓ 38.5k tokens";
        let tasks = [
            some(Kind::Subagent, "Review the diff"),
            unnamed(Kind::Task),
            unnamed(Kind::Task),
        ];
        assert_eq!(read("claude", &claude("● OK", mixed)).unwrap(), tasks);
        // At 40 columns there is no room for what it does.
        let narrow = "  ⏵⏵ auto mode on (shift+tab to cycle)\n  ● main\n  \
            ◯ general-purpose 7s · ↓ 38.0k tokens";
        assert_eq!(
            read("claude", &claude("● OK", narrow)).unwrap(),
            [unnamed(Kind::Subagent)]
        );
    }

    /// Codex counts its commands and says of a subagent only that it began.
    #[test]
    fn where_rows_scroll_away_the_record_has_the_last_word() {
        let templates = Templates::load(None);
        let codex = templates.of_program("codex").unwrap();
        let screen = format!("• OK\n  1 background terminal running\n{RULE}\n›\n{RULE}\n");
        let shown = codex.background(&screen).unwrap();
        assert_eq!(shown.children, [unnamed(Kind::Shell)]);
        let known = vec![some(Kind::Subagent, "one"), unnamed(Kind::Shell)];
        assert_eq!(shown.named_from(known.clone()), known);
        // Not even one row is left.
        let none = codex.background(&format!("• OK\n{RULE}\n›\n{RULE}\n"));
        let one = vec![some(Kind::Subagent, "one")];
        assert_eq!(none.unwrap().named_from(one.clone()), one);
    }

    /// Claude Code leaves these on the screen after the work has ended.
    #[test]
    fn what_the_conversation_says_is_not_counted() {
        let old = "● 2 background agents launched (↓ to manage)\n   ├ Count the files\n   └ \
            Dosyaları oku\n✻ Waiting for 2 background agents to finish\n● Now 2 shells · 1 shell \
            · run\n✻ Brewed for 1s · done 18:09";
        let footer = "  ⏵⏵ auto mode on (shift+tab to cycle) · /tasks to see subagents";
        assert_eq!(read("claude", &claude(old, footer)), Some(vec![]));
        assert_eq!(
            read("claude", &claude(old, "  ? for shortcuts")),
            Some(vec![])
        );
    }

    #[test]
    fn a_menu_or_another_agents_screen_says_nothing_about_the_work() {
        let list = "❯ Start it\n● OK\n▔▔▔▔▔▔▔▔▔▔\n  Background\n  3 background tasks\n    Shells\n  \
            ❯ ● sleep 200   running\n  ↑/↓ to navigate · x to stop · enter to view · esc to close";
        assert_eq!(read("claude", list), None);
        let one = format!(
            "❯ Start it\n● OK\n{RULE}\n  Uzun is\n  shell\n  Status:   running\n  \
             ← to go back · x to stop · enter/space to close · esc to close"
        );
        assert_eq!(read("claude", &one), None);
        let choosing = "  ↑/↓ to select\n❯ ● main\n  ◯ general-purpose  Kod oku   26s";
        assert_eq!(read("claude", &claude("● OK", choosing)), None);
        let inside = "  ⏵⏵ auto mode on\n  ◯ main\n  ● general-purpose  Kod oku   29s";
        assert_eq!(read("claude", &claude("● OK", inside)), None);
        let asks =
            " Do you want to create a.txt?\n ❯ 1. Yes\n   3. No\n tab to amend · esc to cancel";
        assert_eq!(read("claude", asks), None);
    }

    #[test]
    fn antigravity_names_its_work_under_the_input() {
        let at = |panel: &str, footer: &str| {
            read("agy", &format!("  OK\n{RULE}\n>\n{RULE}\n{panel}{footer}"))
        };
        let agent = "  ● Agent(self: Ping Runner) · Gemini Helium  Running command · 8s\n";
        let shell = "  ● [18:11:34] ping -n 45 127.0.0.1 running\n";
        let both = [
            some(Kind::Subagent, "self: Ping Runner"),
            some(Kind::Shell, "ping -n 45 127.0.0.1"),
        ];
        for footer in [
            "? for shortcuts   auto · Gemini Helium · high · 1 subagent · /agents · 1 task(s) · /tasks",
            "esc to cancel   auto · high · 1 subagent · /agents · 1 task(s) · /tasks · ⚑ 1 needs you",
            // At 58 columns the numbers are left out.
            "? for shortcuts                auto · Gemini Helium · high",
        ] {
            let found = at(&format!("{agent}{shell}{RULE}\n"), footer);
            assert_eq!(found.unwrap(), both, "{footer}");
        }
        assert_eq!(
            at("", "? for shortcuts      auto · Gemini Helium · high"),
            Some(vec![])
        );
        let panel = "Tasks\nAgent Backgrounded\n> ● [18:16:42] ping -n 40 localhost      running\n";
        assert_eq!(
            at(panel, "auto · Gemini Helium · high · 1 task(s) · /tasks"),
            None
        );
    }

    #[test]
    fn opencode_counts_in_its_footer_and_names_in_its_conversation() {
        let at = |body: &str, footer: &str| {
            let input = "  ┃\n  ┃  Build · Model\n  ╹▀▀▀▀▀▀▀▀▀▀▀▀";
            read("opencode", &format!("{body}\n{input}\n  {footer}"))
        };
        let body = "  ┃  Run it   3 shells\n  ┃  ⠸ ping -n 60 127.0.0.1             $0.17 spent\n  ┃   \
            Background\n  ┃  ⠧ ping -n 50 localhost\n     ⠙ General Subagent — Check ping  Background";
        let footer = "C:\\…\\w3   ↓ 1 subagent · 2 shells · 15.2K (2%) · $0.17  ctrl+p commands";
        assert_eq!(
            at(body, footer).unwrap(),
            [
                some(Kind::Subagent, "Check ping"),
                some(Kind::Shell, "ping -n 60 127.0.0.1"),
                some(Kind::Shell, "ping -n 50 localhost"),
            ]
        );
        // One of the two has scrolled away: which one is left cannot be told.
        let less = "  ┃  ⠧ ping -n 50 localhost";
        let two = at(less, "C:\\w3   ↓ 2 shells · 15.6K (2%)").unwrap();
        assert_eq!(two, [unnamed(Kind::Shell), unnamed(Kind::Shell)]);
        assert_eq!(at(less, "C:\\w3   15.1K (2%) · $0.05"), Some(vec![]));
    }

    #[test]
    fn a_tool_whose_background_work_is_not_known_has_none() {
        assert_eq!(read("cursor-agent", "• 2 shells\n▌ 2 shells"), Some(vec![]));
    }

    #[test]
    fn the_record_names_what_the_screen_counts() {
        let templates = Templates::load(None);
        let template = templates.of_program("claude").unwrap();
        let shown = |footer: &str| template.background(&claude("● OK", footer)).unwrap();
        let one = vec![some(Kind::Shell, "Derleme izle")];
        let two = vec![one[0].clone(), some(Kind::Shell, "Test izle")];
        let count = "⏵⏵ auto mode on · 1 shell · ↓ to manage";
        assert_eq!(shown(count).named_from(one.clone()), one);
        assert_eq!(shown(count).named_from(two.clone()), [unnamed(Kind::Shell)]);
        assert_eq!(shown(count).named_from(vec![]), [unnamed(Kind::Shell)]);
        // A low window lists only the first subagents.
        let listed = "⏵⏵ auto mode on\n● main\n◯ general-purpose  Agent one   15s";
        assert_eq!(shown(listed).named_from(two.clone()), two);
        assert_eq!(shown("⏵⏵ auto mode on").named_from(vec![]), []);
        // Nothing runs any more, whatever a record has not heard of yet.
        assert_eq!(shown("⏵⏵ auto mode on").named_from(one), []);
    }

    /// What the screen shows, and the record's work with ids `1`, `2`, … in its order.
    fn named(footer: &str, record: &[(Kind, &str)]) -> Vec<String> {
        let templates = Templates::load(None);
        let template = templates.of_program("claude").unwrap();
        let shown = template.background(&claude("● OK", footer)).unwrap();
        let with_id = |(i, (kind, name)): (usize, &(Kind, &str))| Child {
            id: Some(format!("{}", i + 1)),
            ..some(*kind, name)
        };
        let named = shown.named_from(record.iter().enumerate().map(with_id).collect());
        let row = |c: Child| {
            let (name, id) = (c.name.unwrap_or("?".into()), c.id.unwrap_or("-".into()));
            format!("{:?} {name} {id}", c.kind)
        };
        named.into_iter().map(row).collect()
    }

    /// A footer with this number of tasks, and a row for each subagent.
    fn listed(number: usize, subagents: &[&str]) -> String {
        let row = |name: &&str| format!("\n  ◯ general-purpose  {name}     15s · ↓ 38.5k tokens");
        let rows: String = subagents.iter().map(row).collect();
        format!("  ⏵⏵ auto mode on · {number} background tasks · ↓ to manage\n  ● main{rows}")
    }

    /// `adapter-5` AC-6.
    #[test]
    fn work_that_cannot_be_named_does_not_take_the_titles_of_the_others() {
        use Kind::{Monitor, Shell, Subagent};
        let two = ["Check the first part", "Check the second part"];
        let record = [(Subagent, two[0]), (Subagent, two[1])];
        assert_eq!(
            named(&listed(3, &two), &record),
            [
                "Subagent Check the first part 1",
                "Subagent Check the second part 2",
                "Task ? -"
            ]
        );
        // A title the record does not have stays as the screen shows it.
        assert_eq!(
            named(&listed(3, &two), &record[1..]),
            [
                "Subagent Check the first part -",
                "Subagent Check the second part 1",
                "Task ? -"
            ]
        );
        // Where the screen gives numbers only.
        let count = "  ⏵⏵ auto mode on · 2 shells, 1 monitor · ↓ to manage";
        assert_eq!(
            named(count, &[(Shell, "Build")]),
            ["Shell Build 1", "Shell ? -", "Monitor ? -"]
        );
        // The record has more of a kind: which one ended cannot be told.
        let three = [(Shell, "Build"), (Shell, "Test"), (Shell, "Serve")];
        let mut all = three.to_vec();
        all.push((Monitor, "Log"));
        assert_eq!(
            named(count, &all),
            ["Shell ? -", "Shell ? -", "Monitor Log 4"]
        );
        let more = [record[0], record[1], three[0], three[1]];
        assert_eq!(
            named(&listed(3, &two), &more),
            [
                "Subagent Check the first part 1",
                "Subagent Check the second part 2",
                "Task ? -"
            ]
        );
    }

    #[test]
    fn a_title_that_the_screen_cuts_is_matched_when_only_one_fits() {
        use Kind::Subagent;
        let record = [
            (Subagent, "Check the first part"),
            (Subagent, "Check the fifth part"),
        ];
        let named = |rows: &[&str], record: &[(Kind, &str)]| {
            let mut named = named(&listed(rows.len() + 1, rows), record);
            assert_eq!(named.pop().as_deref(), Some("Task ? -"));
            named
        };
        assert_eq!(
            named(&["Check the fir…"], &record[..1]),
            ["Subagent Check the first part 1"]
        );
        // One of them has a row, and it cannot be told which.
        let three = [record[0], record[1], (Subagent, "Read")];
        assert_eq!(
            named(&["Check the fi…"], &three),
            ["Subagent Check the fi… -"]
        );
        // A whole title is not the beginning of another one.
        assert_eq!(
            named(&["Check the first"], &record[..1]),
            ["Subagent Check the first -"]
        );
        // The same title twice: each has its own, and with one row it is not known whose it is.
        let same = [(Subagent, "Check"), (Subagent, "Check")];
        assert_eq!(
            named(&["Check", "Check"], &same),
            ["Subagent Check 1", "Subagent Check 2"]
        );
        let more = [same[0], same[1], (Subagent, "Read")];
        assert_eq!(named(&["Check"], &more), ["Subagent Check -"]);
    }
}
