//! What a program says about itself with the Program Status Protocol (OSC 7501, `adapter-9`).

use weavr_types::Said;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    /// Empty for the program's own.
    id: String,
    said: Said,
    app: Option<String>,
}

/// The last word of every program and worker of one terminal.
#[derive(Debug, Default)]
pub(crate) struct Records {
    records: Vec<Record>,
    /// Grows with every message, so that only what was looked at is forgotten.
    heard: u64,
}

/// What the programs of a terminal say together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnWord {
    pub said: Said,
    /// The name the program gives itself.
    pub app: Option<String>,
    heard: u64,
}

impl OwnWord {
    /// Whether nothing was said between the two.
    pub fn is_same_message(&self, other: &OwnWord) -> bool {
        self.heard == other.heard
    }
}

const MOST_RECORDS: usize = 64;
const LONGEST: usize = 4096;

impl Records {
    /// Takes in `report`, the part behind the number. Any program can write one, so whatever is
    /// not exactly right is left out.
    pub fn hear(&mut self, report: &[u8]) {
        self.heard += 1;
        let Some(report) = std::str::from_utf8(report)
            .ok()
            .filter(|r| r.len() <= LONGEST)
        else {
            return;
        };
        let value = |wanted: &str| {
            let pairs = report.split(':').filter_map(|pair| pair.split_once('='));
            let mut found = pairs.filter(|(key, _)| key.trim() == wanted);
            found.next_back().map(|(_, value)| value.trim())
        };
        let id = value("id").unwrap_or_default();
        if !id.is_empty() && !is_id(id) {
            return;
        }
        let said = match value("state") {
            Some("working") => Said::Working,
            Some("blocked") => Said::Blocked,
            Some("idle" | "done" | "error") => Said::Idle,
            Some("clear") => {
                let below = format!("{id}/");
                let gone = |r: &Record| id.is_empty() || r.id == id || r.id.starts_with(&below);
                self.records.retain(|r| !gone(r));
                return;
            }
            _ => return,
        };
        let app = value("app").filter(|app| is_segment(app));
        let app = app.map(str::to_owned);
        self.records.retain(|r| r.id != id);
        if self.records.len() < MOST_RECORDS {
            let id = id.to_owned();
            self.records.push(Record { id, said, app });
        }
    }

    /// The shell asks for the next command: what was going on is not any more.
    pub fn at_prompt(&mut self) {
        self.records.retain(|r| r.said == Said::Idle);
    }

    /// Whoever said `word` is gone. What was said since then stays.
    pub fn forget(&mut self, word: &OwnWord) {
        if self.heard == word.heard {
            self.records.clear();
        }
    }

    /// Somebody waits for a person, or else the program's own word. Of workers alone, that one
    /// works.
    pub fn word(&self) -> Option<OwnWord> {
        let any = |said| self.records.iter().any(|r| r.said == said);
        let own = self.records.iter().filter(|r| r.id.is_empty());
        let said = match own.clone().next() {
            _ if self.records.is_empty() => return None,
            _ if any(Said::Blocked) => Said::Blocked,
            Some(own) => own.said,
            None if any(Said::Working) => Said::Working,
            None => Said::Idle,
        };
        let app = own.chain(&self.records).find_map(|r| r.app.clone());
        let heard = self.heard;
        Some(OwnWord { said, app, heard })
    }
}

fn is_segment(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b"_.+-".contains(&b);
    (1..=32).contains(&text.len()) && text.bytes().all(fits)
}

fn is_id(id: &str) -> bool {
    id.len() <= 128 && id.split('/').count() <= 8 && id.split('/').all(is_segment)
}

/// The answer to a program that asks whether these messages are understood. The console of
/// Windows passes only keys on, so there it is typed, key by key.
pub(crate) fn understood() -> Vec<u8> {
    let reply = b"\x1b]7501;?\x1b\\";
    if !cfg!(windows) {
        return reply.to_vec();
    }
    let keys = reply.iter().map(|b| format!("\x1b[0;0;{b};1;0;1_"));
    keys.collect::<String>().into_bytes()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn said(records: &Records) -> Option<Said> {
        records.word().map(|w| w.said)
    }

    fn app(records: &Records) -> Option<String> {
        records.word().and_then(|w| w.app)
    }

    fn after(reports: &[&str]) -> Records {
        let mut records = Records::default();
        reports.iter().for_each(|r| records.hear(r.as_bytes()));
        records
    }

    #[test]
    fn ac_1_every_state_is_one_of_three_words() {
        for (state, word) in [
            ("working", Said::Working),
            ("blocked", Said::Blocked),
            ("idle", Said::Idle),
            ("done", Said::Idle),
            ("error", Said::Idle),
        ] {
            let records = after(&[&format!("state={state}:app=tool:progress=40")]);
            assert_eq!(said(&records), Some(word), "{state}");
            assert_eq!(app(&records), Some("tool".to_owned()));
        }
        // Each report takes the place of the one before, with everything in it.
        let records = after(&["state=blocked:app=tool", "state=working"]);
        assert_eq!((said(&records), app(&records)), (Some(Said::Working), None));
    }

    #[test]
    fn ac_1_a_worker_counts_when_it_waits_for_a_person() {
        let idle = ["state=idle", "state=working:id=w/1"];
        assert_eq!(said(&after(&idle)), Some(Said::Idle));
        let asks = [&idle[..], &["state=blocked:id=w/2"]].concat();
        assert_eq!(said(&after(&asks)), Some(Said::Blocked));
        // A record goes with those below it, and only with those.
        let less = [&asks[..], &["state=blocked:id=w2", "state=clear:id=w"]].concat();
        assert_eq!(after(&less).records.len(), 2);
        assert_eq!(said(&after(&[&less[..], &["state=clear"]].concat())), None);
    }

    #[test]
    fn ac_1_what_is_not_right_is_left_out() {
        let kept = "state=working";
        for bad in [
            "",
            "?",
            "blocked",
            "state=",
            "state=resting",
            "state=blocked:id=a//b",
            "state=blocked:id=a b",
            "state=blocked:id=1/2/3/4/5/6/7/8/9",
            &format!("state=blocked:msg={}", "A".repeat(LONGEST)),
        ] {
            assert_eq!(said(&after(&[kept, bad])), Some(Said::Working), "{bad:.40}");
        }
        assert_eq!(app(&after(&["state=idle:app=\u{202e}evil"])), None);
        let many: Vec<String> = (0..200).map(|n| format!("state=idle:id=w{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(after(&many).records.len(), MOST_RECORDS);
    }

    #[test]
    fn ac_5_the_texts_of_a_message_are_not_kept() {
        let records = after(&["state=blocked:title=Z2l6bGk=:msg=Z2l6bGk="]);
        assert!(!format!("{records:?}").contains("Z2l6"), "{records:?}");
    }

    #[test]
    fn what_was_going_on_ends_at_the_next_prompt() {
        let mut records = after(&["state=working"]);
        records.at_prompt();
        assert_eq!(said(&records), None);
        let mut records = after(&["state=done"]);
        records.at_prompt();
        assert_eq!(said(&records), Some(Said::Idle));
    }

    #[test]
    fn only_what_was_looked_at_is_forgotten() {
        let mut records = after(&["state=blocked"]);
        let seen = records.word().unwrap();
        records.hear(b"state=working");
        records.forget(&seen);
        assert_eq!(said(&records), Some(Said::Working));
        records.forget(&records.word().unwrap());
        assert_eq!(records.word(), None);
    }
}
