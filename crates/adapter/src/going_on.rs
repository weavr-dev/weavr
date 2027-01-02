//! Whether the conversation of a tool that ended goes on, and with which arguments. Claude Code says
//! which one it has open (`adapter-13`); of the others its screen does (`adapter-18`).

use std::path::Path;

use weavr_types::{Continues, tool_in};

use crate::chat::{Speaks, on_screen};
use crate::tools::claude::{self, Known};
use crate::tools::of;

/// How a tool speaks whose conversation only its screen tells.
fn told_by_its_screen(program: Option<&str>, args: &[String]) -> Option<&'static dyn Speaks> {
    let tool = of(tool_in(program, args)?.0);
    match tool.conversations() {
        // It says so itself.
        Some(_) => None,
        None => tool.speaks(),
    }
}

/// Whether the conversation of a tool that ran in `folder` can go on. `None` when it is no tool.
pub fn continues(
    home: &Path,
    folder: &Path,
    (program, args): (Option<&str>, &[String]),
    known: Known<'_>,
) -> Option<Continues> {
    let Some(speaks) = told_by_its_screen(program, args) else {
        return claude::continues(home, folder, (program, args), known);
    };
    // R-5: it does not let its person choose, so it is this one or none.
    let id = known.last.map(str::to_owned).or_else(|| {
        // Nobody looked at it: then the one it was started with, if that was written to last (R-4).
        let named = speaks.named(program, args)?;
        let all = speaks.latest(home, folder);
        let own = all.iter().find(|one| one.conversation == named)?.written_ms;
        let since = own.max(known.started_at_ms);
        let others = all
            .iter()
            .filter(|one| !known.others.contains(&one.conversation));
        let mut others = others.filter(|one| one.conversation != named);
        (!others.any(|one| one.written_ms > since)).then_some(named)
    });
    let goes_on = id.is_some_and(|id| {
        !known.open.contains(&id)
            && speaks.back(program, args, &id).is_some()
            && speaks.has(home, &id)
    });
    Some(if goes_on {
        Continues::Yes
    } else {
        Continues::No
    })
}

/// The arguments that take up the conversation `last`, or have the tool ask which one; `None` when
/// there is nothing to take up.
pub fn continuing(
    program: Option<&str>,
    args: &[String],
    last: Option<&str>,
    how: Continues,
) -> Option<Vec<String>> {
    match told_by_its_screen(program, args) {
        Some(speaks) if how == Continues::Yes => {
            let named = speaks.named(program, args);
            speaks.back(program, args, last.or(named.as_deref())?)
        }
        Some(_) => None,
        None => claude::continuing(program, args, last, how),
    }
}

/// The arguments to start again with, in a new conversation.
pub fn afresh(program: Option<&str>, args: &[String], random: &str) -> Vec<String> {
    let own = told_by_its_screen(program, args).and_then(|speaks| speaks.afresh(program, args));
    own.unwrap_or_else(|| claude::afresh(program, args, random))
}

/// The conversation that a command line names.
pub fn named_conversation(program: Option<&str>, args: &[String]) -> Option<String> {
    match told_by_its_screen(program, args) {
        Some(speaks) => speaks.named(program, args),
        None => claude::named_conversation(program, args),
    }
}

/// A look at the terminal of an agent that rests.
#[derive(Debug, Clone, Copy)]
pub struct AtRest<'a> {
    pub folder: &'a Path,
    pub rows: &'a [String],
    pub started_at_ms: i64,
    /// The conversation it was last known to have, and the one it was started with.
    pub kept: Option<&'a str>,
    pub named: Option<&'a str>,
    /// Those of the other terminals.
    pub others: &'a [String],
}

/// The conversation that it has open now (R-1, R-3, R-4); `None` where that is not certain.
pub fn open_at_rest(speaks: &dyn Speaks, home: &Path, look: AtRest<'_>) -> Option<String> {
    let all = speaks.latest(home, look.folder);
    if let Some(shown) = on_screen(look.rows, &all, look.started_at_ms, look.named) {
        return Some(shown.conversation.clone());
    }
    let kept = look.kept.or(look.named)?;
    let own = all.iter().find(|one| one.conversation == kept);
    let own = own.map_or(look.started_at_ms, |one| one.written_ms);
    let later = all.iter().any(|one| {
        one.written_ms > own.max(look.started_at_ms)
            && one.conversation != kept
            && !look.others.contains(&one.conversation)
    });
    (!later && speaks.has(home, kept)).then(|| kept.to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    const ONE: &str = "11111111-2222-4333-8444-555555555555";
    const TWO: &str = "22222222-2222-4333-8444-555555555555";

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// AC-1, AC-5.
    #[test]
    fn each_tool_goes_on_with_its_options_and_without_its_task() {
        let cases = [
            (
                "codex",
                "--no-alt-screen --model gpt-6 -- mend it",
                ONE,
                format!("resume {ONE} --no-alt-screen --model gpt-6"),
                "--no-alt-screen --model gpt-6",
            ),
            (
                "agy",
                "--model pro --prompt-interactive=mend",
                ONE,
                format!("--model pro --conversation {ONE}"),
                "--model pro",
            ),
            (
                "opencode",
                "--auto --prompt=mend",
                "ses_1a",
                "--auto --session ses_1a".to_owned(),
                "--auto",
            ),
        ];
        for (program, given, id, wanted, new) in cases {
            let on = |args: &[String], id: &str| {
                continuing(Some(program), args, Some(id), Continues::Yes)
            };
            let went = on(&words(given), id).expect(program);
            assert_eq!(went, words(&wanted));
            assert_eq!(on(&went, id).expect(program), went, "the time after that");
            let named = named_conversation(Some(program), &went);
            assert_eq!(named.as_deref(), Some(id), "{program}");
            assert_eq!(afresh(Some(program), &went, ""), words(new), "{program}");
            assert_eq!(on(&words("--not-known x"), id), None, "{program}");
            assert_eq!(on(&went, "../x y"), None, "{program}");
            let choose = continuing(Some(program), &went, Some(id), Continues::Choose);
            assert_eq!(choose, None, "{program}");
        }
        // As Weavr starts it from a list: its own option stands first.
        let listed = words(&format!("--no-alt-screen resume {ONE} --search"));
        let named = named_conversation(Some("codex"), &listed);
        assert_eq!(named.as_deref(), Some(ONE));
    }

    /// Antigravity's records: a conversation with one question and its answer.
    fn said(home: &Path, id: &str, answer: &str) -> PathBuf {
        let logs = home
            .join(".gemini/antigravity-cli/brain")
            .join(id)
            .join(".system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let lines = [
            json!({"type": "USER_INPUT", "content": "Hangi kapı?"}),
            json!({"type": "PLANNER_RESPONSE", "step_index": 1, "content": answer, "status": "DONE"}),
        ];
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let file = logs.join("transcript_full.jsonl");
        std::fs::write(&file, text).unwrap();
        file
    }

    /// AC-2.
    #[test]
    fn only_a_known_conversation_that_is_there_and_free_goes_on() {
        let home = tempfile::tempdir().unwrap();
        said(
            home.path(),
            ONE,
            "Ödeme servisi 4000 numaralı kapıyı dinliyor.",
        );
        let goes = |last: Option<&str>, open: &[String], args: &str| {
            let known = Known {
                started_at_ms: 0,
                last,
                others: &[],
                open,
                elsewhere: &[],
            };
            let args = words(args);
            continues(home.path(), Path::new("/shop"), (Some("agy"), &args), known)
        };
        assert_eq!(goes(Some(ONE), &[], "--model pro"), Some(Continues::Yes));
        assert_eq!(goes(None, &[], ""), Some(Continues::No));
        assert_eq!(goes(Some(TWO), &[], ""), Some(Continues::No), "gone");
        let open = [ONE.to_owned()];
        assert_eq!(goes(Some(ONE), &open, ""), Some(Continues::No));
        assert_eq!(goes(Some(ONE), &[], "--what x"), Some(Continues::No));
    }

    /// One whose records the test says itself.
    struct Told(Vec<crate::Latest>);

    impl Speaks for Told {
        fn line(&self, _: &str, _: &[String], _: &str) -> Option<crate::ChatLine> {
            None
        }
        fn back(&self, _: Option<&str>, _: &[String], _: &str) -> Option<Vec<String>> {
            None
        }
        fn modes(&self) -> &'static [weavr_types::ChatMode] {
            &[]
        }
        fn greets(&self) -> String {
            String::new()
        }
        fn says(&self, _: &crate::Open, _: &str, _: weavr_types::ChatMode) -> String {
            String::new()
        }
        fn answers(&self, _: &crate::Asking, _: bool) -> String {
            String::new()
        }
        fn cannot(&self, _: &str) -> String {
            String::new()
        }
        fn mode(&self, _: &crate::Open, _: weavr_types::ChatMode) -> Option<String> {
            None
        }
        fn stops(&self, _: &crate::Open, _: Option<&str>) -> Option<String> {
            None
        }
        fn hears(&self, _: &crate::Open, _: &serde_json::Value) -> Vec<crate::Heard> {
            Vec::new()
        }
        fn latest(&self, _: &Path, _: &Path) -> Vec<crate::Latest> {
            self.0.clone()
        }
        fn has(&self, _: &Path, id: &str) -> bool {
            id != "gone"
        }
    }

    /// AC-3.
    #[test]
    fn what_stands_on_the_screen_is_kept_until_another_one_is_written_to() {
        let one = |id: &str, written_ms: i64, answer: &str| crate::Latest {
            conversation: id.into(),
            written_ms,
            said: "Hangi kapı?".into(),
            answer: answer.into(),
        };
        let port = "Ödeme servisi 4000 numaralı kapıyı dinliyor ve yeniden denemeyi sayıyor.";
        let long = "Bambaşka bir konuşmanın uzun uzun anlatılan son cevabı burada duruyor.";
        let looks = |all: &[crate::Latest], rows: &str, kept, named, others: &[String]| {
            let rows = [rows.to_owned()];
            let look = AtRest {
                folder: Path::new("/shop"),
                rows: &rows,
                started_at_ms: 10,
                kept,
                named,
                others,
            };
            open_at_rest(&Told(all.to_vec()), Path::new("/"), look)
        };
        let all = [one("b", 9, long), one("a", 20, port)];
        assert_eq!(looks(&all, port, None, None, &[]).as_deref(), Some("a"));
        assert_eq!(looks(&all, "> ", None, None, &[]), None, "never compared");
        assert_eq!(
            looks(&all, "> ", Some("a"), None, &[]).as_deref(),
            Some("a")
        );
        // R-4: it went on, and nobody said anything.
        let old = [one("a", 5, port), one("b", 4, long)];
        assert_eq!(
            looks(&old, "> ", None, Some("a"), &[]).as_deref(),
            Some("a")
        );
        assert_eq!(looks(&old, "> ", None, Some("gone"), &[]), None);
        // R-3.
        let later = [one("a", 20, port), one("b", 30, long)];
        assert_eq!(looks(&later, "> ", Some("a"), None, &[]), None);
        let others = ["b".to_owned()];
        let kept = looks(&later, "> ", Some("a"), None, &others);
        assert_eq!(kept.as_deref(), Some("a"));
    }
}
