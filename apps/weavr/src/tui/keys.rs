//! Keyboard bytes of the terminal interface: the prefix key (K-9) and its commands.

use weavr_session::Direction;

use crate::attach::prefix::PREFIX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuiCommand {
    Detach,
    SplitSideBySide,
    SplitStacked,
    Focus(Direction),
    Grow(Direction),
    NewTab,
    NextTab,
    PreviousTab,
    ClosePane,
    TerminatePane,
    Help,
    /// The list of workspaces.
    Workspaces,
    /// The list of open agents and what they still run.
    Agents,
    /// The focused pane's menu, as a right click opens it.
    Menu,
    RenameTab,
    CloseTab,
    Team,
    Settings,
    /// The teammate's question that waits longest.
    Question,
    /// Cuts off every browser and turns remote access off.
    CutBrowsers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    /// Movement with no button held.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Press(MouseButton),
    Release(MouseButton),
    Drag(MouseButton),
    WheelUp,
    WheelDown,
}

/// A mouse report from the user's terminal (SGR encoding, F-1); `col` and `row` count from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub col: u16,
    pub row: u16,
    /// Shift (4), Alt (8) and Ctrl (16) as the terminal reported them.
    pub mods: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyInput {
    /// Bytes for the focused pane's session.
    Forward(Vec<u8>),
    Command(TuiCommand),
    Mouse(MouseEvent),
}

/// Splits raw keyboard bytes into session bytes and prefix commands. A command key after
/// the prefix may be an escape sequence split across reads (arrow keys).
#[derive(Debug, Default)]
pub struct KeyParser {
    armed: bool,
    pending: Vec<u8>,
    /// An escape sequence that may be a mouse report (`ESC [ <`), outside the prefix.
    escape: Vec<u8>,
}

/// What a byte does to an escape sequence that may be a mouse report.
enum Escape {
    More,
    Mouse(Option<MouseEvent>),
    NotMouse,
}

impl KeyParser {
    /// Whether the prefix key was pressed and a command key is awaited.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Whether an escape sequence outside the prefix waits for more bytes. A read can end
    /// anywhere in a mouse report, so `ESC` and `ESC [` wait too; the caller flushes them
    /// when nothing follows within a moment (a lone Esc key).
    pub fn has_pending(&self) -> bool {
        !self.escape.is_empty()
    }

    /// The bytes of a waiting `ESC` or `ESC [`, for the session. A started mouse report
    /// (`ESC [ <`, which no key produces) whose end never came is dropped, not typed.
    pub fn flush_pending(&mut self) -> Vec<KeyInput> {
        let escape = std::mem::take(&mut self.escape);
        if escape.is_empty() || escape.len() > 2 {
            Vec::new()
        } else {
            vec![KeyInput::Forward(escape)]
        }
    }

    fn escape_step(&mut self, byte: u8) -> Escape {
        let fits = match self.escape.len() {
            1 => byte == b'[',
            2 => byte == b'<',
            n => {
                n < MAX_MOUSE_SEQUENCE
                    && (byte.is_ascii_digit() || byte == b';' || byte == b'M' || byte == b'm')
            }
        };
        if !fits {
            return Escape::NotMouse;
        }
        self.escape.push(byte);
        if self.escape.len() > 3 && (byte == b'M' || byte == b'm') {
            return Escape::Mouse(parse_sgr_mouse(&std::mem::take(&mut self.escape)));
        }
        Escape::More
    }
}

impl KeyParser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<KeyInput> {
        let mut out = Vec::new();
        let mut forward = Vec::new();
        let command = |out: &mut Vec<KeyInput>, forward: &mut Vec<u8>, cmd: Option<TuiCommand>| {
            if let Some(cmd) = cmd {
                if !forward.is_empty() {
                    out.push(KeyInput::Forward(std::mem::take(forward)));
                }
                out.push(KeyInput::Command(cmd));
            }
        };
        for &byte in bytes {
            if !self.armed && !self.escape.is_empty() {
                match self.escape_step(byte) {
                    Escape::More => continue,
                    Escape::Mouse(event) => {
                        if let Some(event) = event {
                            if !forward.is_empty() {
                                out.push(KeyInput::Forward(std::mem::take(&mut forward)));
                            }
                            out.push(KeyInput::Mouse(event));
                        }
                        continue;
                    }
                    // Not a mouse report: its bytes go to the session; this byte is read below.
                    Escape::NotMouse => forward.append(&mut self.escape),
                }
            }
            if !self.armed && byte == ESC {
                self.escape.push(byte);
                continue;
            }
            if !self.armed {
                if byte == PREFIX {
                    self.armed = true;
                } else {
                    forward.push(byte);
                }
                continue;
            }
            if self.pending.is_empty() {
                if byte == ESC {
                    self.pending.push(byte);
                    continue;
                }
                self.armed = false;
                if byte == PREFIX {
                    forward.push(PREFIX);
                } else {
                    command(&mut out, &mut forward, command_for_key(byte));
                }
                continue;
            }
            self.pending.push(byte);
            let complete = self.pending.len() > 2 && (0x40..=0x7e).contains(&byte);
            let broken =
                (self.pending.len() == 2 && byte != b'[') || self.pending.len() > MAX_SEQUENCE;
            if complete || broken {
                let sequence = std::mem::take(&mut self.pending);
                self.armed = false;
                if complete {
                    if let Some(event) = parse_sgr_mouse(&sequence) {
                        if !forward.is_empty() {
                            out.push(KeyInput::Forward(std::mem::take(&mut forward)));
                        }
                        out.push(KeyInput::Mouse(event));
                    } else {
                        command(&mut out, &mut forward, command_for_sequence(&sequence));
                    }
                }
            }
        }
        if !forward.is_empty() {
            out.push(KeyInput::Forward(forward));
        }
        out
    }
}

const ESC: u8 = 0x1b;
const MAX_SEQUENCE: usize = 16;
/// `ESC [ < 999 ; 9999 ; 9999 M` with room to spare.
const MAX_MOUSE_SEQUENCE: usize = 24;

/// Parses `ESC [ < b ; x ; y M|m` (SGR mouse). Horizontal wheel and unknown codes give `None`.
fn parse_sgr_mouse(sequence: &[u8]) -> Option<MouseEvent> {
    let (&last, body) = sequence.split_last()?;
    let body = body.strip_prefix(&[ESC, b'[', b'<'])?;
    let text = std::str::from_utf8(body).ok()?;
    let mut fields = text.split(';').map(|f| f.parse::<u16>().ok());
    let (code, x, y) = (fields.next()??, fields.next()??, fields.next()??);
    // Codes from 128 are the extra buttons (back, forward): not clicks this interface knows.
    if fields.next().is_some() || !(last == b'M' || last == b'm') || code >= 128 {
        return None;
    }
    let button = match code & 0b11 {
        0 => MouseButton::Left,
        1 => MouseButton::Middle,
        2 => MouseButton::Right,
        _ => MouseButton::None,
    };
    let kind = if code & 64 != 0 {
        match code & 0b11 {
            0 => MouseKind::WheelUp,
            1 => MouseKind::WheelDown,
            _ => return None,
        }
    } else if code & 32 != 0 {
        MouseKind::Drag(button)
    } else if last == b'm' {
        MouseKind::Release(button)
    } else {
        MouseKind::Press(button)
    };
    Some(MouseEvent {
        kind,
        col: x.saturating_sub(1),
        row: y.saturating_sub(1),
        mods: u8::try_from(code & 0b1_1100).unwrap_or(0),
    })
}

fn command_for_key(key: u8) -> Option<TuiCommand> {
    Some(match key {
        b'd' => TuiCommand::Detach,
        b'%' => TuiCommand::SplitSideBySide,
        b'"' => TuiCommand::SplitStacked,
        b'c' => TuiCommand::NewTab,
        b'n' => TuiCommand::NextTab,
        b'p' => TuiCommand::PreviousTab,
        b'x' => TuiCommand::ClosePane,
        b'X' => TuiCommand::TerminatePane,
        b'?' => TuiCommand::Help,
        b'w' => TuiCommand::Workspaces,
        b'a' => TuiCommand::Agents,
        b'm' => TuiCommand::Menu,
        b',' => TuiCommand::RenameTab,
        b'&' => TuiCommand::CloseTab,
        b't' => TuiCommand::Team,
        b'q' => TuiCommand::Question,
        b's' => TuiCommand::Settings,
        b'k' => TuiCommand::CutBrowsers,
        _ => return None,
    })
}

fn direction(final_byte: u8) -> Option<Direction> {
    Some(match final_byte {
        b'A' => Direction::Up,
        b'B' => Direction::Down,
        b'C' => Direction::Right,
        b'D' => Direction::Left,
        _ => return None,
    })
}

/// Arrows (`ESC [ A`) move the focus; Ctrl+arrows (`ESC [ 1 ; 5 A`) resize.
fn command_for_sequence(sequence: &[u8]) -> Option<TuiCommand> {
    let (&last, body) = sequence.split_last()?;
    let dir = direction(last)?;
    match body {
        [ESC, b'['] => Some(TuiCommand::Focus(dir)),
        [ESC, b'[', b'1', b';', b'5'] => Some(TuiCommand::Grow(dir)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use TuiCommand::*;

    fn feed(parser: &mut KeyParser, bytes: &[u8]) -> Vec<KeyInput> {
        parser.feed(bytes)
    }

    #[test]
    fn plain_bytes_are_forwarded() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, "ls çğş\r".as_bytes()),
            vec![KeyInput::Forward("ls çğş\r".as_bytes().to_vec())]
        );
    }

    #[test]
    fn prefix_commands_map_to_k9_keys() {
        let mut p = KeyParser::default();
        let cases: [(&[u8], TuiCommand); 11] = [
            (b"a", Agents),
            (b"d", Detach),
            (b"%", SplitSideBySide),
            (b"\"", SplitStacked),
            (b"c", NewTab),
            (b"n", NextTab),
            (b"p", PreviousTab),
            (b"x", ClosePane),
            (b"X", TerminatePane),
            (b"?", Help),
            (b"\x1b[C", Focus(Direction::Right)),
        ];
        for (key, command) in cases {
            let mut bytes = vec![PREFIX];
            bytes.extend_from_slice(key);
            assert_eq!(
                feed(&mut p, &bytes),
                vec![KeyInput::Command(command)],
                "{key:?}"
            );
        }
    }

    #[test]
    fn ctrl_arrows_after_prefix_grow_the_pane() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"\x02\x1b[1;5A"),
            vec![KeyInput::Command(Grow(Direction::Up))]
        );
        assert_eq!(
            feed(&mut p, b"\x02\x1b[1;5D"),
            vec![KeyInput::Command(Grow(Direction::Left))]
        );
    }

    #[test]
    fn arrow_split_across_reads_after_prefix() {
        let mut p = KeyParser::default();
        assert_eq!(feed(&mut p, b"\x02"), vec![]);
        assert_eq!(feed(&mut p, b"\x1b["), vec![]);
        assert_eq!(
            feed(&mut p, b"Bab"),
            vec![
                KeyInput::Command(Focus(Direction::Down)),
                KeyInput::Forward(b"ab".to_vec())
            ]
        );
    }

    #[test]
    fn prefix_twice_forwards_a_literal_prefix() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"a\x02\x02b"),
            vec![KeyInput::Forward(vec![b'a', PREFIX, b'b'])]
        );
    }

    #[test]
    fn unknown_key_after_prefix_is_dropped() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"\x02zq"),
            vec![KeyInput::Forward(b"q".to_vec())]
        );
    }

    fn mouse(kind: MouseKind, col: u16, row: u16) -> KeyInput {
        KeyInput::Mouse(MouseEvent {
            kind,
            col,
            row,
            mods: 0,
        })
    }

    #[test]
    fn sgr_mouse_press_is_parsed_and_not_forwarded() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"ab\x1b[<0;10;5Mcd"),
            vec![
                KeyInput::Forward(b"ab".to_vec()),
                mouse(MouseKind::Press(MouseButton::Left), 9, 4),
                KeyInput::Forward(b"cd".to_vec()),
            ]
        );
    }

    #[test]
    fn sgr_release_drag_wheel_and_modifiers() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(
                &mut p,
                b"\x1b[<0;1;1m\x1b[<32;2;3M\x1b[<64;5;5M\x1b[<65;5;5M\x1b[<2;7;8M"
            ),
            vec![
                mouse(MouseKind::Release(MouseButton::Left), 0, 0),
                mouse(MouseKind::Drag(MouseButton::Left), 1, 2),
                mouse(MouseKind::WheelUp, 4, 4),
                mouse(MouseKind::WheelDown, 4, 4),
                mouse(MouseKind::Press(MouseButton::Right), 6, 7),
            ]
        );
        assert_eq!(
            feed(&mut p, b"\x1b[<4;1;1M"),
            vec![KeyInput::Mouse(MouseEvent {
                kind: MouseKind::Press(MouseButton::Left),
                col: 0,
                row: 0,
                mods: 4,
            })]
        );
    }

    #[test]
    fn mouse_sequence_split_across_reads() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"x\x1b[<0;1"),
            vec![KeyInput::Forward(b"x".to_vec())]
        );
        assert_eq!(
            feed(&mut p, b"0;5M"),
            vec![mouse(MouseKind::Press(MouseButton::Left), 9, 4)]
        );
    }

    #[test]
    fn lone_escape_waits_until_flushed_and_other_sequences_go_at_once() {
        let mut p = KeyParser::default();
        assert_eq!(feed(&mut p, b"\x1b"), vec![]);
        assert!(p.has_pending());
        assert_eq!(p.flush_pending(), vec![KeyInput::Forward(vec![ESC])]);
        assert!(!p.has_pending());
        assert_eq!(
            feed(&mut p, b"\x1b[A"),
            vec![KeyInput::Forward(b"\x1b[A".to_vec())]
        );
        assert_eq!(
            feed(&mut p, b"\x1b[200~hi\x1b[201~"),
            vec![KeyInput::Forward(b"\x1b[200~hi\x1b[201~".to_vec())]
        );
        assert_eq!(
            feed(&mut p, b"\x1ba"),
            vec![KeyInput::Forward(b"\x1ba".to_vec())]
        );
    }

    #[test]
    fn mouse_after_prefix_is_still_a_mouse_event() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"\x02\x1b[<0;3;3M"),
            vec![mouse(MouseKind::Press(MouseButton::Left), 2, 2)]
        );
    }

    #[test]
    fn mouse_report_split_right_after_escape_or_bracket_stays_a_mouse_event() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed(&mut p, b"a\x1b"),
            vec![KeyInput::Forward(b"a".to_vec())]
        );
        assert_eq!(
            feed(&mut p, b"[<35;40;12M"),
            vec![mouse(MouseKind::Drag(MouseButton::None), 39, 11)]
        );
        assert_eq!(feed(&mut p, b"\x1b["), vec![]);
        assert_eq!(
            feed(&mut p, b"<0;1;1M"),
            vec![mouse(MouseKind::Press(MouseButton::Left), 0, 0)]
        );
        assert!(!p.has_pending());
    }

    #[test]
    fn a_partial_mouse_report_is_dropped_not_typed_when_flushed() {
        let mut p = KeyParser::default();
        assert_eq!(feed(&mut p, b"\x1b[<0;1"), vec![]);
        assert_eq!(p.flush_pending(), vec![]);
        assert!(!p.has_pending());
        assert_eq!(feed(&mut p, b"\x1b["), vec![]);
        assert_eq!(
            p.flush_pending(),
            vec![KeyInput::Forward(b"\x1b[".to_vec())]
        );
    }

    #[test]
    fn side_buttons_are_not_left_clicks() {
        let mut p = KeyParser::default();
        assert_eq!(feed(&mut p, b"\x1b[<128;5;5M\x1b[<129;5;5M"), vec![]);
    }
}
