//! The picture of a pairing code (`remote-4`): a QR code with the address of this computer's page
//! and the code behind the `#`, which a browser never sends to the server. Every surface draws
//! the same one, so that they cannot differ.

use std::fmt;

use qrcode::{Color, EcLevel, QrCode};

use crate::account::Account;
use crate::messages::PairCode;

/// The light edge a camera needs around the picture, in its modules.
const EDGE: usize = 4;

/// Where the picture leads: the page of this computer, with the code for it.
pub fn pair_address(account: &Account, code: &PairCode) -> String {
    let server = account.server.trim_end_matches('/');
    format!("{server}/devices/{}#pair={}", account.device_id, code.0)
}

/// Dark and light modules in a square, the light edge among them. It is drawn dark on light
/// whatever the theme, or cameras do not read it.
#[derive(Clone, PartialEq, Eq)]
pub struct PairPicture {
    width: usize,
    dark: Vec<bool>,
}

/// It holds the code.
impl fmt::Debug for PairPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairPicture(..)")
    }
}

impl PairPicture {
    /// `None` if the address is too long for a picture; the code is shown alone then.
    pub fn new(account: &Account, code: &PairCode) -> Option<PairPicture> {
        // On a screen nothing gets dirty or torn: the lowest correction gives the largest modules.
        let made = QrCode::with_error_correction_level(pair_address(account, code), EcLevel::L);
        let made = made.ok()?;
        let inner = made.width();
        let modules = made.to_colors();
        let width = inner + 2 * EDGE;
        let dark = (0..width * width).map(|at| {
            let (x, y) = (
                (at % width).checked_sub(EDGE),
                (at / width).checked_sub(EDGE),
            );
            let (Some(x), Some(y)) = (x, y) else {
                return false;
            };
            x < inner && y < inner && modules.get(y * inner + x) == Some(&Color::Dark)
        });
        let dark = dark.collect();
        Some(PairPicture { width, dark })
    }

    /// How many modules it is wide and high, with its edge.
    pub fn width(&self) -> usize {
        self.width
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.width && self.dark.get(y * self.width + x) == Some(&true)
    }

    /// For a terminal: one character is one module wide and two high. To be drawn in black on
    /// white.
    pub fn lines(&self) -> Vec<String> {
        let sign = |x, y| match (self.is_dark(x, y), self.is_dark(x, y + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        };
        let line = |y| (0..self.width).map(|x| sign(x, y)).collect();
        (0..self.width).step_by(2).map(line).collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    // The values of `crates/protocol/contract/remote-1/vectors.json`, which the web client reads
    // its address with too.
    const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";
    const ADDRESS: &str =
        "https://app.weavr.dev/devices/dev_1112131415161718191a1b1c#pair=7K3M-Q2XV-9TBD-H4NE";

    fn account(server: &str) -> Account {
        Account {
            server: server.into(),
            account_id: "acc_0102030405060708090a0b0c".into(),
            login: "elif".into(),
            device_id: "dev_1112131415161718191a1b1c".into(),
            device_name: "desk".into(),
            team: None,
        }
    }

    fn picture() -> PairPicture {
        PairPicture::new(&account("https://app.weavr.dev"), &PairCode(CODE.into())).unwrap()
    }

    #[test]
    fn ac_1_the_code_stands_behind_the_sign_that_no_browser_sends() {
        for server in ["https://app.weavr.dev", "https://app.weavr.dev/"] {
            let address = pair_address(&account(server), &PairCode(CODE.into()));
            assert_eq!(address, ADDRESS);
        }
        let (sent, kept) = ADDRESS.split_once('#').unwrap();
        assert!(!sent.contains("7K3M") && kept.ends_with(CODE));
    }

    #[test]
    fn ac_2_the_picture_has_its_light_edge_and_its_three_corners() {
        let picture = picture();
        let (width, last) = (picture.width(), picture.width() - 1);
        for at in 0..width {
            for edge in 0..EDGE {
                let sides = [(at, edge), (edge, at), (at, last - edge), (last - edge, at)];
                assert!(sides.iter().all(|(x, y)| !picture.is_dark(*x, *y)));
            }
        }
        // The pattern a camera looks for: dark, light, three dark, light, dark.
        let seen = |x: usize, y: usize| {
            (0..7)
                .map(|n| picture.is_dark(x + n, y))
                .collect::<Vec<_>>()
        };
        let ring = [true, false, true, true, true, false, true];
        for (x, y) in [
            (EDGE, EDGE),
            (width - EDGE - 7, EDGE),
            (EDGE, width - EDGE - 7),
        ] {
            assert_eq!(seen(x, y + 3), ring, "{x} {y}");
        }
        assert!(
            !picture.is_dark(width, 0) && !picture.is_dark(0, width),
            "outside is light"
        );
    }

    #[test]
    fn a_terminal_gets_two_modules_in_one_character() {
        let (picture, signs) = (picture(), picture().lines());
        assert_eq!(signs.len(), picture.width().div_ceil(2));
        for (row, line) in signs.iter().enumerate() {
            let line: Vec<char> = line.chars().collect();
            assert_eq!(line.len(), picture.width());
            for (x, sign) in line.iter().enumerate() {
                assert_eq!(matches!(sign, '█' | '▀'), picture.is_dark(x, 2 * row));
                assert_eq!(matches!(sign, '█' | '▄'), picture.is_dark(x, 2 * row + 1));
            }
        }
    }

    #[test]
    fn no_log_gets_the_picture_and_a_long_address_has_none() {
        assert_eq!(format!("{:?}", picture()), "PairPicture(..)");
        let long = format!("https://{}.example", "a".repeat(4_000));
        assert_eq!(
            PairPicture::new(&account(&long), &PairCode(CODE.into())),
            None
        );
    }
}
