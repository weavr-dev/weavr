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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyInput {
    /// Bytes for the focused pane's session.
    Forward(Vec<u8>),
    Command(TuiCommand),
}

/// Splits raw keyboard bytes into session bytes and prefix commands. A command key after
/// the prefix may be an escape sequence split across reads (arrow keys).
#[derive(Debug, Default)]
pub struct KeyParser {
    armed: bool,
    pending: Vec<u8>,
}

impl KeyParser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<KeyInput> {
        let mut out = Vec::new();
        let mut forward = Vec::new();
        let command =
            |out: &mut Vec<KeyInput>, forward: &mut Vec<u8>, cmd: Option<TuiCommand>| {
                if let Some(cmd) = cmd {
                    if !forward.is_empty() {
                        out.push(KeyInput::Forward(std::mem::take(forward)));
                    }
                    out.push(KeyInput::Command(cmd));
                }
            };
        for &byte in bytes {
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
                    command(&mut out, &mut forward, command_for_sequence(&sequence));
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
        let cases: [(&[u8], TuiCommand); 10] = [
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
}
