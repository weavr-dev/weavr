//! What a newly attached view receives first: the session's recent history, then its screen
//! (session-3, history after reopening a workspace).

/// History lines a snapshot carries at most; the terminal interface keeps as many.
pub const SNAPSHOT_HISTORY_LINES: usize = 1000;
/// Bytes a whole snapshot (history and screen) may take: below the 1 MiB IPC frame, with room
/// for the frame header. `weavr-cli` checks it against its frame limit in a test.
pub const SNAPSHOT_MAX_BYTES: usize = 960 * 1024;
/// Bytes of history a snapshot carries at most, well inside one IPC frame.
pub const SNAPSHOT_HISTORY_BYTES: usize = 512 * 1024;

/// Escape sequences that put up to `max_lines` of the screen's history (oldest first, with
/// colours) into an empty terminal's scrollback and leave its screen blank. The oldest lines
/// are left out when the history is larger than `max_bytes`.
pub fn history<CB: vt100::Callbacks>(
    parser: &mut vt100::Parser<CB>,
    max_lines: usize,
    max_bytes: usize,
) -> Vec<u8> {
    let screen = parser.screen_mut();
    let total = screen.scrollback_len();
    let take = total.min(max_lines);
    if take == 0 {
        return Vec::new();
    }
    let (rows, cols) = screen.size();
    let page_rows = usize::from(rows.get());
    // Scrolled back by `offset`, visible row `i < offset` shows history line `total - offset + i`:
    // walk the history a page at a time, oldest first, then return to the live screen.
    let mut lines = Vec::with_capacity(take);
    let mut offset = take;
    while offset > 0 {
        screen.set_scrollback(offset);
        let page = offset.min(page_rows);
        lines.extend(screen.rows_formatted(0, cols.get()).take(page));
        offset -= page;
    }
    screen.set_scrollback(0);

    // Newest lines win when the bytes do not fit; the closing line feeds count too.
    let closing = 3 + 2 * page_rows;
    let budget = max_bytes.saturating_sub(closing);
    let mut size = 0;
    let keep = lines
        .iter()
        .rev()
        .take_while(|line| {
            size += line.len() + LINE_END.len();
            size <= budget
        })
        .count();
    if keep == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(size.min(budget) + closing);
    for line in &lines[lines.len() - keep..] {
        out.extend_from_slice(line.as_bytes());
        // Plain colours before the line feed: a terminal fills the new line with the current
        // background.
        out.extend_from_slice(LINE_END);
    }
    // Scroll the last of them off the screen too, so the redraw that follows does not erase
    // them.
    // The cursor ends on the bottom row, so one line feed less scrolls them all off.
    out.extend(std::iter::repeat_n(b"\r\n".as_slice(), page_rows - 1).flatten());
    out
}

/// A history line's end: plain colours, then a line feed.
const LINE_END: &[u8] = b"\x1b[m\r\n";

/// The full snapshot: history, then the escape sequences that redraw the screen. The history
/// gets what the screen leaves of `SNAPSHOT_MAX_BYTES`, so the whole fits one IPC frame.
pub fn snapshot<CB: vt100::Callbacks>(parser: &mut vt100::Parser<CB>) -> Vec<u8> {
    let screen = parser.screen().contents_formatted().into_bytes();
    let budget = SNAPSHOT_HISTORY_BYTES.min(SNAPSHOT_MAX_BYTES.saturating_sub(screen.len()));
    let mut out = history(parser, SNAPSHOT_HISTORY_LINES, budget);
    out.extend_from_slice(&screen);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn session_with_lines(n: usize) -> vt100::Parser {
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(5).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            10_000,
        );
        for i in 0..n {
            parser.process(format!("\x1b[31msatir\x1b[m {i}\r\n").as_bytes());
        }
        parser
    }

    /// Replays `bytes` into a fresh terminal of the same size and lists its history text.
    fn replay(bytes: &[u8]) -> (Vec<String>, String, vt100::Parser) {
        let mut view = vt100::Parser::new(
            std::num::NonZeroU16::new(5).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            2000,
        );
        view.process(bytes);
        let screen = view.screen().contents();
        let len = view.screen().scrollback_len();
        let mut lines = Vec::new();
        for offset in (1..=len).rev() {
            view.screen_mut().set_scrollback(offset);
            lines.push(view.screen().rows(0, 20).next().unwrap());
        }
        view.screen_mut().set_scrollback(0);
        (lines, screen, view)
    }

    #[test]
    fn a_reattached_view_gets_the_history_and_the_same_screen() {
        let mut session = session_with_lines(30);
        let expected_screen = session.screen().contents();
        let (history, screen, view) = replay(&snapshot(&mut session));
        let text: Vec<&str> = history
            .iter()
            .map(|l| l.trim_end())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(text.first(), Some(&"satir 0"));
        assert_eq!(
            text.last(),
            Some(&"satir 25"),
            "the last history line comes right before the screen"
        );
        assert_eq!(text.len(), 26);
        assert_eq!(
            history.last().map(|l| l.trim_end()),
            Some("satir 25"),
            "no blank line between the history and the screen"
        );
        assert_eq!(screen, expected_screen);
        assert_eq!(
            session.screen().scrollback(),
            0,
            "the session's own view is not moved"
        );
        let _ = view;
    }

    #[test]
    fn history_keeps_its_colours() {
        let mut session = session_with_lines(10);
        let (_, _, mut view) = replay(&snapshot(&mut session));
        let len = view.screen().scrollback_len();
        assert!(len >= 5, "the history arrived");
        view.screen_mut().set_scrollback(len);
        let cell = view.screen().cell(0, 0).unwrap();
        assert_eq!(cell.contents(), "s");
        assert_eq!(cell.fgcolor(), vt100::Color::Idx(1));
    }

    #[test]
    fn history_is_limited_by_lines_and_bytes_keeping_the_newest() {
        let mut session = session_with_lines(50);
        let (lines, _, _) = replay(&history(&mut session, 10, usize::MAX));
        let text: Vec<&str> = lines
            .iter()
            .map(|l| l.trim_end())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(text.first(), Some(&"satir 36"));
        assert_eq!(text.len(), 10);
        let small = history(&mut session, 1000, 200);
        assert!(small.len() <= 200, "{} bytes", small.len());
        let (lines, _, _) = replay(&small);
        let text: Vec<&str> = lines
            .iter()
            .map(|l| l.trim_end())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(text.last(), Some(&"satir 45"), "the newest lines are kept");
    }

    #[test]
    fn a_session_without_history_sends_only_its_screen() {
        let mut session = session_with_lines(2);
        assert!(history(&mut session, 1000, usize::MAX).is_empty());
        assert_eq!(
            snapshot(&mut session),
            session.screen().contents_formatted().into_bytes()
        );
    }

    #[test]
    fn a_dense_colour_screen_and_its_history_still_fit_one_frame() {
        let mut session = vt100::Parser::new(
            std::num::NonZeroU16::new(70).unwrap(),
            std::num::NonZeroU16::new(250).unwrap(),
            10_000,
        );
        // Every cell with its own true-colour foreground and background, like an image.
        for line in 0..400u32 {
            let mut row = String::new();
            for col in 0..250u32 {
                let (r, g, b) = (
                    (line * 7 + col) % 256,
                    (col * 3) % 256,
                    (line + col * 5) % 256,
                );
                row.push_str(&format!("\x1b[38;2;{r};{g};{b}m\x1b[48;2;{b};{r};{g}m#"));
            }
            row.push_str("\x1b[m\r\n");
            session.process(row.as_bytes());
        }
        let screen = session.screen().contents_formatted().len();
        assert!(
            screen < SNAPSHOT_MAX_BYTES,
            "the screen alone fits ({screen} bytes)"
        );
        let total = snapshot(&mut session).len();
        assert!(
            total <= SNAPSHOT_MAX_BYTES,
            "{total} bytes > {SNAPSHOT_MAX_BYTES}"
        );
    }

    #[test]
    fn colours_are_reset_before_every_line_break_of_the_history() {
        let mut session = vt100::Parser::new(
            std::num::NonZeroU16::new(5).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            100,
        );
        for i in 0..20 {
            session.process(format!("\x1b[44msatir {i}\x1b[K\r\n").as_bytes());
        }
        let out = history(&mut session, 1000, usize::MAX);
        for (i, pair) in out.windows(2).enumerate() {
            if pair == b"\r\n" {
                let before = &out[..i];
                assert!(
                    before.ends_with(b"\x1b[m") || before.ends_with(b"\r\n"),
                    "a line break while colours are set at byte {i}"
                );
            }
        }
    }
}
