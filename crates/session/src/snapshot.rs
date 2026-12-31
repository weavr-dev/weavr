//! What a newly attached view receives first: the session's recent history, then its screen
//! (session-3, history after reopening a workspace).

/// History lines a snapshot carries at most; the terminal interface keeps as many.
pub const SNAPSHOT_HISTORY_LINES: usize = 1000;
/// Bytes a whole snapshot (history and screen) may take: below the 1 MiB IPC frame, with room
/// for the frame header. `weavr-cli` checks it against its frame limit in a test.
pub const SNAPSHOT_MAX_BYTES: usize = 960 * 1024;
/// Bytes of history a snapshot carries at most, well inside one IPC frame.
pub const SNAPSHOT_HISTORY_BYTES: usize = 512 * 1024;

/// Bytes of history a browser's view starts with at most (`remote-1` §3.8).
pub const VIEW_HISTORY_BYTES: usize = 128 * 1024;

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
        let rows = screen.rows_formatted(0, cols.get()).take(page);
        lines.extend(
            (0..)
                .zip(rows)
                .map(|(row, text)| Line::of(screen, row, text)),
        );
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
            size += line.text.len() + LINE_END.len();
            size <= budget
        })
        .count();
    if keep == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(size.min(budget) + closing);
    let mut kept = lines[lines.len() - keep..].iter().peekable();
    while let Some(line) = kept.next() {
        out.extend_from_slice(line.text.as_bytes());
        // Plain colours before the line feed: a terminal fills the new line with the current
        // background.
        let goes_on = line.full && kept.peek().is_some_and(|next| next.starts);
        out.extend_from_slice(if goes_on { PLAIN } else { LINE_END });
    }
    // Scroll the last of them off the screen too, so the redraw that follows does not erase
    // them.
    // The cursor ends on the bottom row, so one line feed less scrolls them all off.
    out.extend(std::iter::repeat_n(b"\r\n".as_slice(), page_rows - 1).flatten());
    out
}

/// A row of the history. A line that was broken only because its row was full is sent without a
/// line feed, so that the view breaks it itself and knows that its rows belong together.
struct Line {
    text: String,
    /// The line goes on in the next row, and this one is sent whole and up to its end.
    full: bool,
    /// The first column is taken.
    starts: bool,
}

impl Line {
    fn of(screen: &vt100::Screen, row: u16, text: String) -> Line {
        let taken = |col| {
            let cell = screen.cell(row, col);
            cell.is_some_and(|c| c.has_contents() || c.is_wide_continuation())
        };
        let cols = screen.size().1.get();
        // The history keeps rows as wide as they were; what no longer fits is not sent.
        let cut = (cols..).map_while(|col| screen.cell(row, col));
        let cut = cut.into_iter().any(vt100::Cell::has_contents);
        Line {
            text,
            full: screen.row_wrapped(row) && taken(cols - 1) && !cut,
            starts: taken(0),
        }
    }
}

const PLAIN: &[u8] = b"\x1b[m";
/// A history line's end: plain colours, then a line feed.
const LINE_END: &[u8] = b"\x1b[m\r\n";

/// The full snapshot, for an empty terminal: history, the alternate screen if a program uses it,
/// the escape sequences that redraw the screen, and the input modes. The history gets what the
/// screen leaves of `SNAPSHOT_MAX_BYTES`, so the whole fits one IPC frame.
pub fn snapshot<CB: vt100::Callbacks>(parser: &mut vt100::Parser<CB>) -> Vec<u8> {
    let screen = parser.screen().state_formatted().into_bytes();
    let left = SNAPSHOT_MAX_BYTES.saturating_sub(screen.len() + ALTERNATE_SCREEN.len());
    restorable(parser, &screen, SNAPSHOT_HISTORY_BYTES.min(left))
}

/// `screen` behind what brings an empty terminal to where it is drawn: the history, of at most
/// `history_bytes`, and the switch to the alternate screen.
fn restorable<CB: vt100::Callbacks>(
    parser: &mut vt100::Parser<CB>,
    screen: &[u8],
    history_bytes: usize,
) -> Vec<u8> {
    let mut out = if parser.screen().alternate_screen() {
        let mut out = behind_alternate_screen(parser, history_bytes);
        out.extend_from_slice(ALTERNATE_SCREEN);
        out
    } else {
        history(parser, SNAPSHOT_HISTORY_LINES, history_bytes)
    };
    out.extend_from_slice(screen);
    out
}

/// Bytes that are kept of a session that ended.
pub const LAST_BYTES: usize = 128 * 1024;

/// What is kept of a session that ended: a snapshot with as much history as fits. A screen that
/// is too large by itself is kept as plain text; `None` if even that is.
pub fn last<CB: vt100::Callbacks>(parser: &mut vt100::Parser<CB>) -> Option<Vec<u8>> {
    let screen = parser.screen().contents_formatted().into_bytes();
    let Some(left) = LAST_BYTES.checked_sub(screen.len()) else {
        let plain = parser.screen().contents().replace('\n', "\r\n");
        return (plain.len() <= LAST_BYTES).then(|| plain.into_bytes());
    };
    let mut out = history(parser, SNAPSHOT_HISTORY_LINES, left);
    out.extend_from_slice(&screen);
    Some(out)
}

/// What a browser's view of the session starts with (`remote-1` §3.8), for an empty terminal:
/// the recent history, the alternate screen if a program uses it, the screen, the input modes.
///
/// Unlike `snapshot`, the history is also there while a program covers it on the alternate
/// screen, so it appears once the program ends.
pub fn view_snapshot<CB: vt100::Callbacks>(parser: &mut vt100::Parser<CB>) -> Vec<u8> {
    let screen = parser.screen().state_formatted().into_bytes();
    restorable(parser, &screen, VIEW_HISTORY_BYTES)
}

/// What brings a view up to date after it was left out of some output: the screen
/// and the input modes. The view is not empty, so what they do not mention is undone first.
pub fn view_screen<CB: vt100::Callbacks>(parser: &vt100::Parser<CB>) -> Vec<u8> {
    let screen = parser.screen();
    let mut out = MOUSE_OFF.to_vec();
    out.extend_from_slice(if screen.alternate_screen() {
        ALTERNATE_SCREEN
    } else {
        NORMAL_SCREEN
    });
    out.extend_from_slice(WHOLE_SCREEN);
    out.extend_from_slice(screen.state_formatted().as_bytes());
    out
}

const ALTERNATE_SCREEN: &[u8] = b"\x1b[?1049h";
const NORMAL_SCREEN: &[u8] = b"\x1b[?1049l";
/// The formatted input modes name a mouse mode only when one is on.
const MOUSE_OFF: &[u8] = b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l";
/// No margins, no origin mode, the usual characters: a view that missed the end of a partial
/// scroll or of a line drawing would show the redrawn screen in the wrong place or letters.
const WHOLE_SCREEN: &[u8] = b"\x1b[?6l\x1b[r\x1b(B\x0f";

/// The history and the normal screen while a program uses the alternate one, together at most
/// `most` bytes. The session is left as it was.
fn behind_alternate_screen<CB: vt100::Callbacks>(
    parser: &mut vt100::Parser<CB>,
    most: usize,
) -> Vec<u8> {
    let (rows, cols) = parser.screen().size();
    // The session's own parser may be in the middle of a sequence, so another one, holding the
    // session's screen meanwhile, does the switching. Mode 47 changes nothing but the switch.
    let mut other = vt100::Parser::new(rows, cols, 0);
    std::mem::swap(parser.screen_mut(), other.screen_mut());
    other.process(b"\x1b[?47l");
    let screen = other.screen().contents_formatted();
    let left = most.checked_sub(screen.len());
    let mut out = left.map_or_else(Vec::new, |left| {
        history(&mut other, SNAPSHOT_HISTORY_LINES, left)
    });
    if left.is_some() {
        out.extend_from_slice(screen.as_bytes());
    }
    other.process(b"\x1b[?47h");
    std::mem::swap(parser.screen_mut(), other.screen_mut());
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
    fn a_last_screen_is_bounded() {
        let mut short = session_with_lines(30);
        let screen = short.screen().contents();
        let (history, shown, _) = replay(&last(&mut short).unwrap());
        assert_eq!(shown, screen);
        assert!(history.iter().any(|line| line.trim_end() == "satir 25"));

        let mut long = session_with_lines(9_000);
        assert!(last(&mut long).unwrap().len() <= LAST_BYTES);

        // Every cell in a colour of its own: more than is kept, so the colours go.
        let side = |n| std::num::NonZeroU16::new(n).unwrap();
        let mut full = vt100::Parser::new(side(200), side(400), 0);
        for n in 0..80_000_u32 {
            let (r, g) = (n % 251, n % 241);
            full.process(format!("\x1b[38;2;{r};{g};7mx").as_bytes());
        }
        let plain = last(&mut full).unwrap();
        assert!(plain.len() <= LAST_BYTES);
        assert!(plain.starts_with(b"xxx"));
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
    fn rows_of_one_long_line_still_belong_together() {
        let mut session = session_with_lines(0);
        for i in 0..9 {
            // Wide letters, colours, a gap where a row begins, and exactly full rows.
            session.process(format!("\x1b[4{i}m{}{i}\x1b[m\r\n", "abcdefg".repeat(6)).as_bytes());
            session.process(format!("{}\r\n", "日".repeat(23)).as_bytes());
            session.process(format!("{}\x1b[5C{i}\r\n", "x".repeat(20)).as_bytes());
            session.process(format!("{}{i}\r\n", " ".repeat(25)).as_bytes());
        }
        let rows = |parser: &mut vt100::Parser| {
            let screen = parser.screen_mut();
            let mut rows = Vec::new();
            for up in (1..=screen.scrollback_len()).rev() {
                screen.set_scrollback(up);
                rows.push((screen.rows_formatted(0, 20).next(), screen.row_wrapped(0)));
            }
            screen.set_scrollback(0);
            rows
        };
        let sent = snapshot(&mut session);
        let (_, _, mut view) = replay(&sent);
        let (view, session) = (rows(&mut view), rows(&mut session));
        assert!(session.iter().filter(|(_, wrapped)| *wrapped).count() > 20);
        // Blank rows push the last one up, so a line that goes on in the screen is cut there.
        let but_last = session.len() - 1;
        assert_eq!(view[..but_last], session[..but_last]);
    }

    #[test]
    fn rows_cut_by_a_narrower_terminal_are_not_joined() {
        let mut session = session_with_lines(0);
        session.process(b"0123456789abcdefghijKLMNOPQRST\r\n");
        for i in 0..9 {
            session.process(format!("{i}\r\n").as_bytes());
        }
        let size = |n| std::num::NonZeroU16::new(n).unwrap();
        session.screen_mut().set_size(size(5), size(12));
        let mut view = vt100::Parser::new(size(5), size(12), 100);
        view.process(&snapshot(&mut session));
        let screen = view.screen_mut();
        screen.set_scrollback(usize::MAX);
        assert_eq!(screen.rows(0, 12).next().unwrap(), "0123456789ab");
        assert!(!screen.row_wrapped(0), "what stood between is not there");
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
            session.screen().state_formatted().into_bytes()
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

    /// Every input mode set, on the alternate screen, over a normal screen with history.
    const PROGRAM: &[u8] =
        b"\x1b[?1049h\x1b[2J\x1b[3;4Hdosya\x1b[?1h\x1b=\x1b[?2004h\x1b[?1002h\x1b[?1006h\x1b[?25l";
    /// Every input mode off again, back on the normal screen.
    const PROGRAM_END: &[u8] =
        b"\x1b[?1h\x1b[?1l\x1b>\x1b[?2004l\x1b[?1002l\x1b[?1006l\x1b[?25h\x1b[?1049l";

    fn assert_same_terminal(view: &vt100::Parser, session: &vt100::Parser) {
        let (view, session) = (view.screen(), session.screen());
        assert_eq!(view.contents(), session.contents());
        assert_eq!(view.alternate_screen(), session.alternate_screen());
        assert_eq!(view.cursor_position(), session.cursor_position());
        assert_eq!(view.application_cursor(), session.application_cursor());
        assert_eq!(view.bracketed_paste(), session.bracketed_paste());
        assert_eq!(view.mouse_protocol_mode(), session.mouse_protocol_mode());
        assert_eq!(
            view.mouse_protocol_encoding(),
            session.mouse_protocol_encoding()
        );
        assert_eq!(view.state_formatted(), session.state_formatted());
    }

    #[test]
    fn a_browser_view_starts_with_the_same_terminal() {
        let mut session = session_with_lines(30);
        let (history, _, view) = replay(&view_snapshot(&mut session));
        assert_same_terminal(&view, &session);
        assert_eq!(history.first().map(|l| l.trim_end()), Some("satir 0"));

        session.process(PROGRAM);
        let (_, _, view) = replay(&view_snapshot(&mut session));
        assert!(view.screen().alternate_screen());
        assert_same_terminal(&view, &session);
    }

    /// A window that opens while a full-screen program runs has its modes, or the wheel, the arrows
    /// and a paste would not reach it; and what was there before it is there when it ends.
    #[test]
    fn a_reattached_view_has_the_modes_of_a_full_screen_program() {
        let mut session = session_with_lines(30);
        session.process(PROGRAM);
        let (_, _, mut view) = replay(&snapshot(&mut session));
        assert_same_terminal(&view, &session);
        session.process(PROGRAM_END);
        view.process(PROGRAM_END);
        assert_same_terminal(&view, &session);
        assert_eq!(
            view.screen().scrollback_len(),
            session.screen().scrollback_len()
        );
    }

    /// A program on the alternate screen hides the normal one; it is there when it ends.
    #[test]
    fn a_browser_view_opened_during_a_program_still_has_what_was_before_it() {
        let mut session = session_with_lines(30);
        let before = session.screen().state_formatted();
        session.process(PROGRAM);
        let during = session.screen().state_formatted();
        let bytes = view_snapshot(&mut session);
        assert_eq!(
            session.screen().state_formatted(),
            during,
            "the session itself is untouched"
        );
        assert!(session.screen().alternate_screen());
        let (_, _, mut view) = replay(&bytes);
        session.process(PROGRAM_END);
        view.process(PROGRAM_END);
        assert_eq!(session.screen().state_formatted(), before);
        assert_same_terminal(&view, &session);
        assert_eq!(
            view.screen().scrollback_len(),
            session.screen().scrollback_len()
        );
    }

    #[test]
    fn a_browser_view_that_fell_behind_gets_the_same_terminal_without_a_reset() {
        // Each side of the switch, over what the view last saw of the other side.
        for (seen, missed) in [(&b""[..], PROGRAM), (PROGRAM, PROGRAM_END)] {
            let mut session = session_with_lines(30);
            session.process(seen);
            let (_, _, mut view) = replay(&view_snapshot(&mut session));
            session.process(missed);
            view.process(&view_screen(&session));
            assert_same_terminal(&view, &session);
            session.process(b"devam");
            view.process(b"devam");
            assert_same_terminal(&view, &session);
            assert_eq!(
                view.screen().scrollback_len(),
                session.screen().scrollback_len(),
                "its history stays"
            );
        }
    }

    /// The view stopped listening while a program scrolled only a part of the screen.
    #[test]
    fn a_browser_view_left_with_margins_is_redrawn_whole() {
        let mut session = session_with_lines(30);
        session.process(b"\x1b[2;4r\x1b[?6h");
        let mut view = vt100::Parser::new(
            std::num::NonZeroU16::new(5).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            2000,
        );
        view.process(b"\x1b[2;4r\x1b[?6h");
        session.process(b"\x1b[?6l\x1b[r\x1b[2J\x1b[H1\r\n2\r\n3\r\n4\r\n5");
        view.process(&view_screen(&session));
        assert_same_terminal(&view, &session);
        assert_eq!(view.screen().contents(), "1\n2\n3\n4\n5");
    }

    #[test]
    fn the_history_of_a_browser_view_is_limited() {
        let mut session = vt100::Parser::new(
            std::num::NonZeroU16::new(5).unwrap(),
            std::num::NonZeroU16::new(200).unwrap(),
            10_000,
        );
        for _ in 0..3000 {
            session.process("x".repeat(190).as_bytes());
            session.process(b"\r\n");
        }
        for during in [&b""[..], PROGRAM] {
            session.process(during);
            let screen = session.screen().state_formatted().len();
            let total = view_snapshot(&mut session).len();
            assert!(
                (100 * 1024..=VIEW_HISTORY_BYTES + screen + 16).contains(&total),
                "{total}"
            );
        }
    }
}
