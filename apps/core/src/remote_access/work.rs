//! What a browser gets when it looks into a piece of background work (`remote-3` §5).

use weavr_adapter::{Work, plain_text};
use weavr_protocol::remote::{
    MAX_ABOUT, MAX_ROW, MAX_ROWS, MAX_WORK_ANSWER, MAX_WORK_ID, WorkBody,
};

use super::state::{kind, length, title};

/// What the message's `type` and `id` add to its body.
const HEAD: usize = r#""type":"work","id":4294967295,"#.len();

/// Whether a browser may name a piece like this (`remote-3` §5).
pub fn is_id(id: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "-_/".contains(c);
    (1..=MAX_WORK_ID).contains(&id.len()) && id.chars().all(fits)
}

/// `work` within the limits of C-1. The oldest rows go first, and what a program wrote goes out
/// without what cannot be seen (P-3).
pub fn answer(work: Work) -> WorkBody {
    let mut cut = work.cut;
    let mut start = |text: &str, most: usize| {
        let end = text.char_indices().nth(most).map(|(at, _)| at);
        cut |= end.is_some();
        text[..end.unwrap_or(text.len())].to_owned()
    };
    let about = work.about.as_deref().map(plain_text);
    let about = about.map(|about| start(about.trim(), MAX_ABOUT));
    let from = work.rows.len().saturating_sub(MAX_ROWS);
    let rows = work.rows[from..].iter().map(|row| {
        let row = plain_text(row).replace(['\n', '\t'], " ");
        start(row.trim_end(), MAX_ROW)
    });
    let rows = rows.collect();
    let mut body = WorkBody {
        kind: kind(work.kind),
        name: work.name.as_deref().and_then(title),
        about: about.filter(|about| !about.is_empty()),
        rows,
        running: work.running,
        cut: cut || from > 0,
    };
    let mut over = (length(&body) + HEAD).saturating_sub(MAX_WORK_ANSWER);
    let gone = body.rows.iter().take_while(|row| {
        let goes = over > 0;
        over = over.saturating_sub(length(row) + 1);
        goes
    });
    let gone = gone.count();
    body.rows.drain(..gone);
    body.cut |= gone > 0;
    body
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use weavr_adapter::Kind;
    use weavr_protocol::remote::{MAX_WORK_NAME, ToBrowser, WorkKind};

    use super::*;

    fn work(about: Option<String>, rows: Vec<String>) -> Work {
        Work {
            kind: Kind::Shell,
            name: Some("Build".into()),
            about,
            rows,
            running: true,
            cut: false,
        }
    }

    fn sent(work: &WorkBody) -> usize {
        let (id, work) = (u32::MAX, work.clone());
        serde_json::to_vec(&ToBrowser::Work { id, work })
            .unwrap()
            .len()
    }

    /// AC-8: each limit at its value and one above, and that something is missing is said.
    #[test]
    fn ac_8_the_limits_of_an_answer() {
        for (above, cut) in [(0, false), (1, true)] {
            let told = answer(work(Some("ş".repeat(MAX_ABOUT + above)), vec![]));
            assert_eq!(told.about.unwrap().chars().count(), MAX_ABOUT);
            assert_eq!(told.cut, cut, "about");

            let rows = (0..MAX_ROWS + above).map(|n| n.to_string()).collect();
            let told = answer(work(None, rows));
            assert_eq!(told.rows.len(), MAX_ROWS);
            assert_eq!(told.rows[0], above.to_string(), "the oldest goes");
            assert_eq!(told.cut, cut, "rows");

            let told = answer(work(None, vec!["ş".repeat(MAX_ROW + above)]));
            assert_eq!(told.rows[0].chars().count(), MAX_ROW);
            assert_eq!(told.cut, cut, "a row");
        }
        // What the adapter left out is missing here too.
        let short = Work {
            cut: true,
            ..work(None, vec![])
        };
        assert!(answer(short).cut);
        let long = Work {
            name: Some("x".repeat(MAX_WORK_NAME + 1)),
            ..work(None, vec![])
        };
        assert_eq!(answer(long).name.unwrap().len(), MAX_WORK_NAME);
    }

    /// AC-8: the whole answer, whatever stands in it.
    #[test]
    fn ac_8_an_answer_fits_into_32_kib_and_keeps_the_newest_rows() {
        let about = || Some("\"".repeat(MAX_ABOUT));
        let row = |n: usize| format!("{n:3} {}", "x".repeat(200));
        let all: Vec<String> = (0..MAX_ROWS).map(row).collect();
        let told = answer(work(about(), all.clone()));
        assert!(told.cut);
        assert_eq!(told.about.as_deref(), about().as_deref(), "it stays whole");
        assert!(sent(&told) <= MAX_WORK_ANSWER);
        assert_eq!(told.rows[..], all[MAX_ROWS - told.rows.len()..]);
        // No more than has to go: with the row before it, it would be too long.
        let one_more = sent(&told) + serde_json::to_vec(&row(0)).unwrap().len() + 1;
        assert!(one_more > MAX_WORK_ANSWER);

        // At the limit and one byte above.
        let room = MAX_WORK_ANSWER - sent(&answer(work(None, vec![String::new(); 80])));
        let filled = |more: usize| {
            let mut rows = vec!["x".repeat(MAX_ROW); room / MAX_ROW];
            rows.resize(80, String::new());
            rows[79] = "x".repeat(room % MAX_ROW + more);
            answer(work(None, rows))
        };
        let fits = filled(0);
        assert_eq!((sent(&fits), fits.rows.len()), (MAX_WORK_ANSWER, 80));
        assert!(!fits.cut);
        let over = filled(1);
        assert_eq!(over.rows.len(), 79);
        assert!(over.cut);

        // The widest letters in the longest text still leave it whole.
        let wide = "\u{1f6d2}".repeat(MAX_ROW);
        let told = answer(work(
            Some("\u{1f6d2}".repeat(MAX_ABOUT)),
            vec![wide; MAX_ROWS],
        ));
        assert!(sent(&told) <= MAX_WORK_ANSWER);
        assert_eq!(told.about.unwrap().chars().count(), MAX_ABOUT);
        assert!(!told.rows.is_empty());
    }

    /// AC-7: whatever a program wrote, and whatever the adapter let through.
    #[test]
    fn ac_7_what_cannot_be_seen_does_not_go_out() {
        let dirty = "\u{1b}[31mBu\u{200b}ild\u{1b}[0m\u{202e} it\u{7}";
        let link = "\u{1b}]8;;https://shop.example\u{7}open\u{1b}]8;;\u{7}";
        let work = Work {
            name: Some(dirty.into()),
            ..work(
                Some(format!("{dirty}\r\n\tnow")),
                vec![format!("{dirty}\tok\n"), link.into(), " \u{200b}".into()],
            )
        };
        let told = answer(work);
        assert_eq!(told.kind, WorkKind::Shell);
        assert_eq!(told.name.as_deref(), Some("Build it"));
        assert_eq!(told.about.as_deref(), Some("Build it\n\tnow"));
        assert_eq!(told.rows, ["Build it ok", "open", ""]);
        assert!(!told.cut, "nothing that could be read is missing");
        assert_eq!(
            answer(self::work(Some(" \u{200b}".into()), vec![])).about,
            None
        );
    }

    #[test]
    fn an_id_has_only_the_signs_of_the_contract() {
        let longest = "x".repeat(MAX_WORK_ID);
        for id in ["b1", "conv-1/task_2", &longest] {
            assert!(is_id(id), "{id}");
        }
        for id in ["", "../b1", "b 1", "ş", "a\nb", &format!("{longest}x")] {
            assert!(!is_id(id), "{id}");
        }
    }
}
