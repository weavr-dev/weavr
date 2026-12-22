//! Output passed to a real terminal must not carry what only the service may answer or
//! what would change how that terminal encodes keys.

const REMOVED: [&[u8]; 4] = [b"\x1b[6n", b"\x1b[5n", b"\x1b[?9001h", b"\x1b[?9001l"];

/// Removes cursor-position and status queries (the service already answered them) and
/// requests to switch win32-input-mode (the prefix key would stop arriving as Ctrl+B).
pub fn strip_for_terminal(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(seq) = REMOVED.iter().find(|seq| bytes[i..].starts_with(seq)) {
            i += seq.len();
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// [`strip_for_terminal`] for output that arrives in pieces: a request cut in two by the end
/// of a piece is found as well.
#[derive(Debug, Default)]
pub struct Stripper {
    /// The start of what may become a request.
    held: Vec<u8>,
}

impl Stripper {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(bytes);
        let all = std::mem::take(&mut self.held);
        // Only a last escape character can begin a request that is not complete.
        let last = all.iter().rposition(|b| *b == 0x1b).unwrap_or(all.len());
        let open = |r: &&[u8]| r.len() > all.len() - last && r.starts_with(&all[last..]);
        let clear = if last < all.len() && REMOVED.iter().any(open) {
            last
        } else {
            all.len()
        };
        self.held = all[clear..].to_vec();
        strip_for_terminal(&all[..clear])
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn device_queries_are_removed() {
        assert_eq!(strip_for_terminal(b"a\x1b[6nb\x1b[5nc"), b"abc".to_vec());
    }

    #[test]
    fn a_request_cut_in_two_is_removed_as_well() {
        let text = "a\x1b[6nş\x1b[?9001h\x1b[?90\x1b[5n\x1b[31mx\x1b[?9001lz".as_bytes();
        let whole = strip_for_terminal(text);
        for size in 1..=text.len() {
            let mut stripper = Stripper::default();
            let pieces = text.chunks(size).map(|piece| stripper.feed(piece));
            assert_eq!(pieces.collect::<Vec<_>>().concat(), whole, "{size}");
        }
        let mut stripper = Stripper::default();
        assert_eq!(stripper.feed(b"ab\x1b["), b"ab", "kept until it is clear");
        assert_eq!(stripper.feed(b"m"), b"\x1b[m");
    }

    #[test]
    fn win32_input_mode_requests_are_removed() {
        assert_eq!(
            strip_for_terminal(b"\x1b[?9001hx\x1b[?9001l"),
            b"x".to_vec()
        );
    }

    #[test]
    fn other_sequences_are_kept() {
        let text = "\x1b[?1049h\x1b[31mkırmızı\x1b[0m\x1b[2J\x1b[6;1H".as_bytes();
        assert_eq!(strip_for_terminal(text), text.to_vec());
    }
}
