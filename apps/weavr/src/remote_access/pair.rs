//! The one-time code that introduces a browser to this computer (`remote-1` §3.2).

use std::fmt;
use std::io;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::RemoteLimits;
use super::noise::psk_from_code;

/// Crockford's base 32: digits and capital letters without I, L, O and U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A code as it is shown: `7K3M-Q2XV-9TBD-H4NE`. It never gets into a log or an error text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PairCode(pub String);

impl fmt::Debug for PairCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairCode(..)")
    }
}

/// What came of the last code, for the surface that shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PairState {
    /// No code was asked for yet.
    #[default]
    None,
    Waiting {
        expires_in_secs: u32,
    },
    Paired {
        browser_id: String,
        label: String,
    },
    Expired,
    /// Wrong codes used up its attempts.
    UsedUp,
    /// Remote access was turned off, or this computer left its account.
    Withdrawn,
    /// The browser knew the code, but could not be saved.
    NotSaved,
}

/// The code on offer; there is one at most. It has no `Debug`, and keeps no copy of the code
/// itself, only the key made of it.
pub struct PairSlot {
    limits: RemoteLimits,
    offer: Option<Offer>,
    /// Counts the codes, so that who shows one knows whether an outcome is about it.
    number: u64,
    /// How the last code ended.
    ended: PairState,
}

struct Offer {
    psk: [u8; 32],
    since: Instant,
    tries: u32,
}

impl PairSlot {
    pub fn new(limits: RemoteLimits) -> Self {
        PairSlot {
            limits,
            offer: None,
            number: 0,
            ended: PairState::None,
        }
    }

    /// The number of the last code; 0 before the first.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// What came of the last code; `trying` while an attempt with it is still going on.
    pub fn state(&mut self, now: Instant, trying: bool) -> PairState {
        let (life, tries) = (self.limits.code_life, self.limits.code_tries);
        let Some(offer) = self.alive(now) else {
            return self.ended.clone();
        };
        if offer.tries >= tries && !trying {
            return PairState::UsedUp;
        }
        let left = life.saturating_sub(now.saturating_duration_since(offer.since));
        PairState::Waiting {
            expires_in_secs: u32::try_from(left.as_millis().div_ceil(1000)).unwrap_or(u32::MAX),
        }
    }

    /// What became of the browser that used the code up.
    pub fn ended(&mut self, state: PairState) {
        self.ended = state;
    }

    /// A new code. The one before it no longer works.
    pub fn offer(&mut self, now: Instant) -> io::Result<PairCode> {
        self.withdraw();
        let mut random = [0u8; 10];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        Ok(self.offer_from(random, now))
    }

    fn offer_from(&mut self, random: [u8; 10], now: Instant) -> PairCode {
        let code = code_from(random);
        self.number += 1;
        self.ended = PairState::None;
        self.offer = Some(Offer {
            psk: psk_from_code(&code),
            since: now,
            tries: 0,
        });
        let groups: Vec<String> = code
            .chunks(4)
            .map(|group| group.iter().copied().map(char::from).collect())
            .collect();
        PairCode(groups.join("-"))
    }

    /// Counts an attempt and gives the key to check it with; `None` if there is no code that
    /// still works. An attempt that is never finished has been counted all the same.
    pub fn begin(&mut self, now: Instant) -> Option<[u8; 32]> {
        let tries = self.limits.code_tries;
        let offer = self.alive(now)?;
        if offer.tries >= tries {
            return None;
        }
        offer.tries += 1;
        Some(offer.psk)
    }

    /// An attempt that started with `psk` was completed. `true` once per code: the browser may
    /// be stored. `false` if the code was used, replaced, withdrawn or too old by now.
    pub fn done(&mut self, psk: &[u8; 32], now: Instant) -> bool {
        let current = self.alive(now).is_some_and(|offer| offer.psk == *psk);
        if current {
            self.offer = None;
        }
        current
    }

    /// The code on offer no longer works.
    pub fn withdraw(&mut self) {
        if self.offer.take().is_some() {
            self.ended = PairState::Withdrawn;
        }
    }

    fn alive(&mut self, now: Instant) -> Option<&mut Offer> {
        let life = self.limits.code_life;
        let old = |offer: &mut Offer| now.saturating_duration_since(offer.since) >= life;
        if self.offer.take_if(old).is_some() {
            self.ended = PairState::Expired;
        }
        self.offer.as_mut()
    }
}

/// 80 bits as 16 characters of 5 bits each.
fn code_from(random: [u8; 10]) -> [u8; 16] {
    let bits = random
        .iter()
        .fold(0u128, |bits, byte| bits << 8 | u128::from(*byte));
    std::array::from_fn(|i| ALPHABET[(bits >> (75 - 5 * i) & 31) as usize])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use weavr_protocol::remote::{Purpose, parse_pair_code};

    use super::super::noise::{Accepted, DeviceKey, Responder, Step};
    use super::super::testing::{Browser, example_key, hex, prologue, text, vectors};
    use super::*;

    fn slot() -> PairSlot {
        PairSlot::new(RemoteLimits::default())
    }

    /// What the browser makes of a shown code.
    fn typed(shown: &str) -> [u8; 32] {
        psk_from_code(&parse_pair_code(shown).unwrap())
    }

    const MINUTE: Duration = Duration::from_secs(60);
    const MOMENT: Duration = Duration::from_millis(1);

    #[test]
    fn ac_5_a_code_dies_at_five_minutes_and_after_five_tries() {
        let start = Instant::now();
        // (after, works): just before the limit, exactly at it, and after it.
        for (after, works) in [
            (MINUTE * 5 - MOMENT, true),
            (MINUTE * 5, false),
            (MINUTE * 5 + MOMENT, false),
        ] {
            let mut slot = slot();
            let code = slot.offer(start).unwrap().0;
            let psk = slot.begin(start + after);
            assert_eq!(psk, works.then(|| typed(&code)), "{after:?}");
        }

        let mut slot = slot();
        let code = slot.offer(start).unwrap().0;
        for attempt in 1..=5 {
            assert_eq!(slot.begin(start), Some(typed(&code)), "attempt {attempt}");
        }
        assert_eq!(slot.begin(start), None, "a sixth attempt");
        assert!(
            slot.done(&typed(&code), start),
            "the fifth was the right one"
        );
    }

    #[test]
    fn ac_5_a_code_works_once() {
        let start = Instant::now();
        let mut slot = slot();
        slot.offer(start).unwrap();
        // Two browsers that both know the code, at the same time.
        let first = slot.begin(start).unwrap();
        let second = slot.begin(start).unwrap();
        assert!(slot.done(&first, start));
        assert!(!slot.done(&second, start), "the code was used meanwhile");
        assert_eq!(slot.begin(start), None);
    }

    #[test]
    fn ac_5_a_pairing_that_ends_too_late_does_not_count() {
        let start = Instant::now();
        for (after, counts) in [(MINUTE * 5 - MOMENT, true), (MINUTE * 5, false)] {
            let mut slot = slot();
            slot.offer(start).unwrap();
            let psk = slot.begin(start).unwrap();
            assert_eq!(slot.done(&psk, start + after), counts, "{after:?}");
        }
    }

    #[test]
    fn a_new_code_or_a_withdrawal_ends_the_one_before() {
        let start = Instant::now();
        let mut slot = slot();
        assert_eq!(slot.begin(start), None, "no code yet");
        let old = slot.offer(start).unwrap().0;
        let began = slot.begin(start).unwrap();
        let new = slot.offer(start).unwrap().0;
        assert_ne!(old, new);
        assert!(!slot.done(&began, start), "begun with the old code");
        assert_eq!(
            slot.begin(start),
            Some(typed(&new)),
            "the new one still works"
        );
        slot.withdraw();
        assert_eq!(slot.begin(start), None);
        assert!(!slot.done(&typed(&new), start));
    }

    #[test]
    fn a_code_is_shown_in_four_groups_of_an_unmistakable_alphabet() {
        let start = Instant::now();
        let mut slot = slot();
        assert_eq!(slot.offer_from([0; 10], start).0, "0000-0000-0000-0000");
        assert_eq!(slot.offer_from([0xff; 10], start).0, "ZZZZ-ZZZZ-ZZZZ-ZZZZ");
        assert_eq!(
            slot.offer_from([0, 0, 0, 0, 1, 0x80, 0, 0, 0, 0], start).0,
            "0000-0001-G000-0000"
        );
        // The code of the published example, and its key.
        let v = vectors();
        let bytes = [0x3c, 0xc7, 0x4b, 0x8b, 0xbb, 0x4e, 0x96, 0xd8, 0x92, 0xae];
        assert_eq!(slot.offer_from(bytes, start).0, text(&v["pair_code"]));
        assert_eq!(hex(&slot.begin(start).unwrap()), text(&v["psk_hex"]));
        for letter in "ILOU".bytes() {
            assert!(!ALPHABET.contains(&letter));
        }
    }

    /// Both sides read every code alike, also as a person may type it.
    #[test]
    fn every_offered_code_can_be_typed() {
        let start = Instant::now();
        let mut slot = slot();
        for _ in 0..200 {
            let code = slot.offer(start).unwrap().0;
            let psk = slot.begin(start).unwrap();
            assert_eq!(typed(&code), psk);
            assert_eq!(typed(&code.to_lowercase().replace('-', " ")), psk);
        }
    }

    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A whole pairing, right and wrong, with everything logged that can be.
    #[test]
    fn wr_sec_07_neither_code_nor_keys_reach_the_log() {
        let lines = Lines::default();
        let sink = lines.clone();
        let logger = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || sink.clone())
            .finish();
        let start = Instant::now();
        let mut slot = slot();
        let key = DeviceKey::generate().unwrap();
        let own = example_key("browser_static");
        let browser_key = DeviceKey::from_private(own).unwrap().public();
        let about = prologue(Purpose::Pair, "dev_1112131415161718191a1b1c");
        let code = tracing::subscriber::with_default(logger, || {
            tracing::info!("the log works");
            let code = slot.offer(start).unwrap().0;
            let psk = slot.begin(start).unwrap();
            let mut wrong = Browser::pair(&own, &[7; 32], &about);
            let refused = Responder::pair(&key, &about, &psk)
                .unwrap()
                .step(&wrong.write(b""), &|_| false);
            if let Err(e) = refused {
                tracing::warn!(error = %e, detail = ?e, "refused");
            }
            let psk = slot.begin(start).unwrap();
            let mut browser = Browser::pair(&own, &typed(&code), &about);
            let step = Responder::pair(&key, &about, &psk)
                .unwrap()
                .step(&browser.write(b""), &|_| false);
            let Ok(Step::More { reply, next }) = step else {
                panic!("the right code is accepted");
            };
            browser.read(&reply).unwrap();
            let third = browser.write(br#"{"label":"Chrome"}"#);
            let Ok(Step::Done { who, .. }) = next.step(&third, &|_| false) else {
                panic!("the pairing ends");
            };
            assert!(slot.done(&psk, start));
            let Accepted::Paired { label, .. } = who else {
                panic!("a new browser");
            };
            tracing::info!(label, device = ?key, "paired");
            code
        });
        let log = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("the log works") && log.contains("refused"));
        for hidden in [
            code.clone(),
            code.replace('-', ""),
            hex(&typed(&code)),
            hex(key.private()),
            hex(&key.public()),
            hex(&browser_key),
            format!("{browser_key:?}"),
            format!("{:?}", typed(&code)),
            format!("{:?}", key.private()),
        ] {
            assert!(!log.contains(&hidden));
        }
    }
}
