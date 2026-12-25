//! What a program tells the terminal without drawing it: a title, the folder it is in, the
//! clipboard, the target of a link (OSC), and the other strings (DCS, APC, PM, SOS).

/// Takes those strings out of output that arrives in pieces, so that what is left is what can be
/// seen. A string ends where the screen of Weavr ends it; where terminals disagree about its end
/// more is taken out, not less.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnlyDrawn(At);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum At {
    #[default]
    Drawn,
    /// An escape character came and is held back.
    Escape,
    /// The first byte of a character that may be one of the control characters U+0080 to U+009F.
    Wide,
    In(Text),
    /// The same first byte inside a string that began with such a character.
    WideIn(Text),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Text {
    /// A bell ends it.
    bell: bool,
    /// It began with one character (U+0090, U+0098, U+009D to U+009F), and may end with one.
    wide: bool,
}

const ESC: u8 = 0x1b;
const BELL: u8 = 0x07;
/// They cancel whatever is under way.
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;
/// The first byte of U+0080 to U+00BF in UTF-8.
const WIDE: u8 = 0xc2;

impl OnlyDrawn {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        self.pass(bytes, &mut out);
        out
    }

    /// Only follows where in the output a string begins and ends.
    pub fn follow(&mut self, bytes: &[u8]) {
        struct Nowhere;
        impl Extend<u8> for Nowhere {
            fn extend<T: IntoIterator<Item = u8>>(&mut self, _: T) {}
        }
        self.pass(bytes, &mut Nowhere);
    }

    fn pass(&mut self, bytes: &[u8], out: &mut impl Extend<u8>) {
        for byte in bytes {
            self.0 = self.0.next(*byte, out);
        }
    }
}

impl At {
    fn next(self, byte: u8, out: &mut impl Extend<u8>) -> At {
        match (self, byte) {
            (At::Drawn | At::Escape, ESC) => At::Escape,
            (At::Drawn, WIDE) => At::Wide,
            (At::Drawn, _) => {
                out.extend([byte]);
                At::Drawn
            }
            (At::Escape, b'P' | b'X' | b']' | b'^' | b'_') => At::In(Text {
                bell: byte == b']',
                wide: false,
            }),
            (At::Escape, CAN | SUB) => At::Drawn.next(byte, out),
            // Carried out in the middle of the sequence, which goes on.
            (At::Escape, ..=0x1f) => {
                out.extend([byte]);
                At::Escape
            }
            // Nobody draws it, and the sequence goes on.
            (At::Escape, 0x7f..) => At::Escape,
            (At::Escape, _) => {
                out.extend([ESC, byte]);
                At::Drawn
            }
            (At::Wide, 0x90 | 0x98 | 0x9d..=0x9f) => At::In(Text {
                bell: byte == 0x9d,
                wide: true,
            }),
            (At::Wide, 0x80..=0xbf) => {
                out.extend([WIDE, byte]);
                At::Drawn
            }
            // No character at all: its half could make one with what comes after a string.
            (At::Wide, _) => At::Drawn.next(byte, out),
            (At::In(_) | At::WideIn(_), ESC) => At::Escape,
            (At::In(_) | At::WideIn(_), CAN | SUB) => At::Drawn,
            (At::In(text) | At::WideIn(text), BELL) if text.bell => At::Drawn,
            (At::In(text) | At::WideIn(text), WIDE) if text.wide => At::WideIn(text),
            (At::WideIn(_), 0x9c) => At::Drawn,
            (At::In(text) | At::WideIn(text), _) => At::In(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(pieces: &[&[u8]]) -> Vec<u8> {
        let mut only = OnlyDrawn::default();
        let fed = pieces.iter().map(|piece| only.feed(piece));
        fed.collect::<Vec<_>>().concat()
    }

    /// Whole, and cut at every place.
    #[track_caller]
    fn leaves(bytes: &[u8], left: &[u8]) {
        for cut in 0..=bytes.len() {
            let (before, after) = bytes.split_at(cut);
            let got = fed(&[before, after]);
            assert_eq!(
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(left),
                "{:?} cut at {cut}",
                String::from_utf8_lossy(bytes)
            );
        }
        let single: Vec<&[u8]> = bytes.chunks(1).collect();
        assert_eq!(fed(&single), left);
    }

    #[test]
    fn what_is_not_drawn_is_taken_out() {
        for introducer in ["\x1b]", "\x1bP", "\x1b_", "\x1b^", "\x1bX"] {
            leaves(
                format!("a{introducer}7;file:///projeler/gizli\x1b\\b").as_bytes(),
                b"a\x1b\\b",
            );
        }
        for c1 in ['\u{90}', '\u{98}', '\u{9d}', '\u{9e}', '\u{9f}'] {
            leaves(format!("a{c1}0;gizli\u{9c}b").as_bytes(), b"ab");
        }
        // A bell ends only the first kind; cancelled ones are over too.
        leaves(b"a\x1b]0;gizli\x07b", b"ab");
        leaves(b"a\x1b_gizli\x07gizli\x1b[mb", b"a\x1b[mb");
        leaves(b"a\x1b]0;gizli\x18b\x1bPgizli\x1ac", b"abc");
        // One right after the other, and one that another interrupts.
        leaves(b"\x1b]0;gizli\x1b]52;c;Z2l6bGk=\x07b", b"b");
        // The screen of Weavr does not end these there: what follows was not seen.
        leaves("a\x1b]0;x\u{9c}gizli\x07b".as_bytes(), b"ab");
        leaves(b"a\x1b]0;x\x9cgizli\x07b", b"ab");
        // Never ended: nothing of it, however long.
        leaves(b"a\x1b]0;gizli gizli", b"a");
    }

    #[test]
    fn what_is_drawn_stays_as_it_is() {
        let text = "\x1b[?1049h\x1b[38;2;1;2;3mIşık şğĞÜİ “tırnak” 👍🏽\x1b(B\x1b7\x1b8\r\n\x07\
                    \x1b[1;24r\x1bM\x1b=\x1b[2J ]0; P _ ^ X \\ \u{85}\u{9b}31m é©\x1b[0m";
        leaves(text.as_bytes(), text.as_bytes());
    }

    /// What is taken out never joins what stood around it into a new string.
    #[test]
    fn nothing_new_begins_where_something_was_taken_out() {
        leaves(b"\x1b\x1b]0;gizli\x07]0;b", b"]0;b");
        leaves(b"\xc2\x1b]0;gizli\x07\x9d0;b", b"\x9d0;b");
        // The terminal goes on with the sequence after a control character or a stray byte.
        leaves(b"\x1b\n]0;gizli\x07b", b"\nb");
        leaves("\x1bş]0;gizli\x07b".as_bytes(), b"b");

        const ALPHABET: [&[u8]; 20] = [
            b"\x1b",
            b"]",
            b"P",
            b"_",
            b"^",
            b"X",
            b"\\",
            b"\x07",
            b"\x18",
            b"\xc2",
            b"\x9d",
            b"\x90",
            b"\x9c",
            b"\x9f",
            b"[",
            b"m",
            b"0;",
            b"\xc5\x9f",
            b"\n",
            b"(",
        ];
        let mut seed = 7_u64;
        for _ in 0..200_000 {
            let mut bytes = Vec::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let at = usize::try_from(seed >> 33).unwrap_or_default() % ALPHABET.len();
                bytes.extend_from_slice(ALPHABET[at]);
            }
            let once = fed(&[&bytes]);
            assert_eq!(fed(&[&once]), once, "{bytes:?}");
            let (mut fed, mut followed) = (OnlyDrawn::default(), OnlyDrawn::default());
            fed.feed(&bytes);
            followed.follow(&bytes);
            assert_eq!(fed, followed, "{bytes:?}");
        }
    }
}
