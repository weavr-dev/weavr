//! Input that nobody meant to send. What it looks for: a panic, and anything that opens although
//! it was changed.

use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use weavr_protocol::LONGEST_TALK;
use weavr_protocol::sealed::SealedTalkRead;

use super::super::lock::seal_content;
use super::*;

/// The same numbers on every run, so that what it finds can be found again.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 16).unwrap() % below
    }

    fn bytes(&mut self, most: usize) -> Vec<u8> {
        let n = self.next(most + 1);
        (0..n).map(|_| self.next(256).to_le_bytes()[0]).collect()
    }

    /// `good` with some of its bytes changed, left out or added.
    fn spoilt(&mut self, good: &[u8]) -> Vec<u8> {
        let mut bad = good.to_vec();
        for _ in 0..=self.next(3) {
            let at = self.next(bad.len().max(1));
            match self.next(4) {
                0 if at < bad.len() => drop(bad.remove(at)),
                1 => bad.insert(at.min(bad.len()), self.next(256).to_le_bytes()[0]),
                2 => bad.truncate(at),
                _ if at < bad.len() => bad[at] ^= 1 << self.next(8),
                _ => {}
            }
        }
        bad
    }
}

/// 40 rounds, or as many seconds as `WEAVR_RANDOM_SECONDS` says.
#[test]
fn random_input_opens_nothing_and_breaks_nothing() {
    let seconds = std::env::var("WEAVR_RANDOM_SECONDS").ok();
    let until = seconds.map(|s| Instant::now() + Duration::from_secs(s.parse().unwrap()));
    let mut numbers = Numbers(0x5eed_0029_1226_2029);
    let (elif, deniz) = (here("elif"), here("deniz"));
    let (e, d) = (there("elif"), there("deniz"));
    let about = about(Some("team_shop"), "msg_b001");
    let line =
        r#"{"to_all":true,"written_at":"2026-12-29T09:15:00Z","locked_at":"2026-12-29T09:16:30Z"}"#;
    let kept = r#"{"type":"kept","message_id":"msg_b001"}"#;
    let known =
        r#"{"type":"known","people":[{"account":"acc_mert","login":"mert","computers":[]}]}"#;
    let code = Code::read("7K3M-Q2XV-9TBD-H4NE").unwrap();
    let locked = elif
        .lock_talk(&about, std::slice::from_ref(&d), &talks::to_everyone("hi"))
        .unwrap();
    let [good_box, good_content] =
        [&locked.boxes[0].r#box, &locked.content].map(|t| unhex(t).unwrap());
    let (first, _) = Typing::begin(&elif, &d, &code).unwrap();
    let mut rounds = 0;
    while until.map_or(rounds < 40, |until| Instant::now() < until) {
        rounds += 1;
        // Bytes of any kind, and good ones that were spoilt.
        let any = [numbers.bytes(300), numbers.bytes(300)];
        let spoilt = [numbers.spoilt(&good_box), numbers.spoilt(&good_content)];
        for [r#box, content] in [any, spoilt] {
            let same = r#box == good_box && content == good_content;
            let read = SealedTalkRead {
                held_left: None,
                content: hex(&content),
                r#box: hex(&r#box),
            };
            let opened = deniz.open_talk(&about, &e, &read);
            assert_eq!(opened.is_ok(), same, "round {rounds}");
            assert!(deniz.open_note(&about, &e, &read.r#box).is_err());
            assert!(Showing::answer(&deniz, &e, &code, &read.r#box).is_err());
        }
        let bad = numbers.spoilt(&unhex(&first).unwrap());
        let answer = Showing::answer(&deniz, &e, &code, &hex(&bad));
        assert_eq!(answer.is_ok(), hex(&bad) == first, "round {rounds}");
        let (_, typing) = Typing::begin(&elif, &d, &code).unwrap();
        assert!(typing.finish(&hex(&numbers.bytes(300))).is_err());
        // Text of digits and others, as no program would write it.
        let odd = String::from_utf8_lossy(&numbers.bytes(300)).into_owned();
        let read = SealedTalkRead {
            held_left: None,
            content: odd.clone(),
            r#box: odd.clone(),
        };
        assert!(deniz.open_talk(&about, &e, &read).is_err());
        assert!(deniz.open_note(&about, &e, &odd).is_err());
        assert!(PublicKey::read(&odd).is_err() && Code::read(&odd).is_err());
        // Locked by the right computer, with something else inside than it should have.
        let talk = numbers.spoilt(format!("{line}\nhi").as_bytes());
        let body = if numbers.next(4) == 0 {
            numbers.bytes(9000)
        } else {
            talk
        };
        let content = seal_content(&[9; 32], &body).unwrap();
        let within = [&[9; 32][..], &Sha256::digest(&content)].concat();
        let lock = |purpose, inside: &[u8]| {
            let named = prologue(purpose, &about, &elif.computer, &deniz.computer);
            hex(&lock_box(&elif.key, &d.key, &named, inside, (&Chance::System, 0)).unwrap())
        };
        let read = SealedTalkRead {
            held_left: None,
            content: hex(&content),
            r#box: lock(Purpose::Talk, &within),
        };
        if let Ok(talk) = deniz.open_talk(&about, &e, &read) {
            assert!(talk.text.len() <= LONGEST_TALK && body.ends_with(talk.text.as_bytes()));
        }
        let which = numbers.next(2);
        let note = numbers.spoilt([kept, known][which].as_bytes());
        let _ = deniz.open_note(&about, &e, &lock(Purpose::Note, &note));
    }
    println!("{rounds} rounds");
}
