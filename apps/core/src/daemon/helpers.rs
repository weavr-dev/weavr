//! Which helper a command only waits for (`session-10`, H-7). The text of the command is looked
//! at here and goes no further.

use weavr_adapter::{Child, Tasks};
use weavr_session::SessionInfo;

/// Notes with each command in `work`, which `tasks` knows, the first of the `running` sessions
/// that it names, by name or by id, and that the session `starter` started.
pub(super) fn note_waiting(
    work: &mut [Child],
    starter: &str,
    running: &[SessionInfo],
    tasks: &dyn Tasks,
) {
    let by_it = |s: &&SessionInfo| {
        s.started_by
            .as_ref()
            .is_some_and(|by| by.as_str() == starter)
    };
    let helpers: Vec<&SessionInfo> = running.iter().filter(by_it).collect();
    for child in work {
        let command = child.id.as_deref().and_then(|id| tasks.command(id));
        let named = |h: &&&SessionInfo| {
            command.is_some_and(|c| names(c, h.alias.as_str()) || names(c, h.id.as_str()))
        };
        child.waits_for = helpers.iter().find(named).map(|h| h.id.to_string());
    }
}

/// Whether `word` stands in `command` by itself. As a part of something longer it is something
/// else: another name, a file, a path, a variable, an address. In doubt it does not count, since
/// a command that is taken for waiting loses its row.
fn names(command: &str, word: &str) -> bool {
    let between = |c: char| c.is_whitespace() || "\"'`()|;,".contains(c);
    let plain = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    command.split(between).any(|part| {
        // The value of an option or a variable: `--name=review-1`.
        let value = part.split_once('=').filter(|(of, _)| of.chars().all(plain));
        let part = value.map_or(part, |(_, value)| value);
        // The end of a sentence, or `&` after a command.
        part == word || part.trim_end_matches(['.', ':', '!', '?', '&']) == word
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `session-10` AC-9: nothing is hidden because of a part of something longer.
    #[test]
    fn a_command_names_a_terminal_only_with_a_whole_word() {
        for named in [
            "review-1",
            "wait.sh review-1",
            "until weavr agents wait review-1; do sleep 5; done",
            "wait.sh review-10 review-1",
            "wait.sh \"review-1\" 'docs'",
            "wait.sh review-1,docs",
            "(wait.sh review-1)",
            "wait.sh --name=review-1",
            "NAME=\"review-1\" wait.sh",
            "wait.sh review-1&",
            "wait.sh\\\n  review-1\necho done",
            "echo waiting for review-1.",
            "echo review-1: done",
            "wait.sh $(cat a) `cat b` review-1|tee log",
        ] {
            assert!(names(named, "review-1"), "{named}");
        }
        for not_named in [
            "",
            "wait.sh review-10",
            "wait.sh my-review-1",
            "wait.sh review-1_b",
            "wait.sh review-1a",
            "wait.sh review-1\u{e7}",
            "wait.sh REVIEW-1",
            "wait.sh review -1",
            "tail -f review-1.log",
            "tail -f logs/review-1",
            "cd review-1/src",
            "type C:\\logs\\review-1",
            "wait.sh --review-1",
            "review-1=5 wait.sh",
            "wait.sh $review-1 ${review-1} %review-1%",
            "ssh review-1@host host:review-1 review-1:80",
            "curl http://host/?name=review-1",
            "make >review-1",
            "ls review-1*",
            "wait.sh review-1-2",
        ] {
            assert!(!names(not_named, "review-1"), "{not_named}");
        }
        // Letters of every language belong to a word, and a name may hold signs itself.
        assert!(names("wait.sh aray\u{fc}z", "aray\u{fc}z"));
        assert!(!names("wait.sh aray\u{fc}zler", "aray\u{fc}z"));
        assert!(names("wait.sh v1.", "v1."));
        let id = format!("ses_{}", "a".repeat(32));
        assert!(names(&format!("wait.sh {id}"), &id));
        assert!(!names(&format!("wait.sh {id}b"), &id));
    }
}
