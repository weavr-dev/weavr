//! Comparing two keys by a code.

use std::sync::atomic::{AtomicBool, Ordering};

use snow::params::{CipherChoice, DHChoice, HashChoice};
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::types::{Cipher, Dh, Hash, Random};

use super::super::check::prologue as check_prologue;
use super::*;

const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";

fn code() -> Code {
    Code::read(CODE).unwrap()
}

/// elif types the code that deniz's computer shows. Gives what each side finds; `None`: it did
/// not get that far. `meddle` changes what goes over, by its step.
fn compared(
    (elif, at_elif): (&Here, &There),
    (deniz, at_deniz): (&Here, &There),
    meddle: impl Fn(usize, String) -> String,
) -> [Option<Result<(), NotCompared>>; 2] {
    let (first, typing) = Typing::begin(elif, at_elif, &code()).unwrap();
    let (second, showing) = match Showing::answer(deniz, at_deniz, &code(), &meddle(1, first)) {
        Ok(it) => it,
        Err(e) => return [None, Some(Err(e))],
    };
    let third = match typing.finish(&meddle(2, second)) {
        Ok(it) => it,
        Err(e) => return [Some(Err(e)), None],
    };
    [Some(Ok(())), Some(showing.finish(&meddle(3, third)))]
}

fn as_sent(_: usize, data: String) -> String {
    data
}

#[test]
fn ac_2_the_example_of_a_check_comes_out_byte_for_byte() {
    let vectors = vectors();
    let case = &vectors["check"];
    let (typed, shown) = (text(&case["typed_at"]), text(&case["shown_at"]));
    let code = Code::read(text(&case["code"])).unwrap();
    assert_eq!(hex(code.key().bytes()), text(&case["psk_hex"]));
    let said = check_prologue(&here(typed).computer, &here(shown).computer);
    assert_eq!(said, text(&case["prologue"]).as_bytes());
    let chance = |name: &str| fixed([0; 32], vec![key(&case[name])]);
    let messages: Vec<&str> = list(&case["messages_hex"]).iter().map(text).collect();
    let by = chance("typed_one_time_private_hex");
    let (first, typing) = Typing::begin_by(&here(typed), &there(shown), &code, &by).unwrap();
    assert_eq!(first, messages[0]);
    let by = chance("shown_one_time_private_hex");
    let answer = Showing::answer_by(&here(shown), &there(typed), &code, &first, &by);
    let (second, showing) = answer.unwrap();
    assert_eq!(second, messages[1]);
    let third = typing.finish(&second).unwrap();
    assert_eq!(third, messages[2]);
    assert_eq!(showing.finish(&third), Ok(()));
}

#[test]
fn a_code_reads_as_people_type_it() {
    let typed = Code::read(" 7k3m q2xv 9tbd h4ne").unwrap();
    assert_eq!(typed.key().bytes(), code().key().bytes());
    for bad in [
        "",
        "7K3M-Q2XV-9TBD-H4N",
        "7K3M-Q2XV-9TBD-H4NEE",
        "7K3M-Q2XV-9TBD-H4N!",
    ] {
        assert!(Code::read(bad).is_err(), "{bad}");
    }
    // The same sixteen characters for a browser stand for another key.
    let browser = crate::remote_access::noise::psk_from_code(b"7K3MQ2XV9TBDH4NE");
    assert_ne!(*code().key().bytes(), browser);
}

/// AC-15: with the right code, a key that the server made up is found out at the side that has it
/// in its list, and nothing leaves that side afterwards.
#[test]
fn ac_15_a_false_key_in_a_list_is_found_out() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let false_key = |name: &str| There {
        key: there("mert").key,
        ..there(name)
    };
    let other = Some(Err(NotCompared::OtherKey));
    let (e, d) = (there("elif"), there("deniz"));
    let found = compared((&elif, &d), (&deniz, &e), as_sent);
    assert_eq!(found, [Some(Ok(())), Some(Ok(()))]);
    let found = compared((&elif, &false_key("deniz")), (&deniz, &e), as_sent);
    assert_eq!(found, [other, None]);
    let found = compared((&elif, &d), (&deniz, &false_key("elif")), as_sent);
    assert_eq!(found, [Some(Ok(())), other]);
}

#[test]
fn a_wrong_code_fails_at_the_first_message() {
    let wrong = Code::read("7K3M-Q2XV-9TBD-H4NF").unwrap();
    let (first, _) = Typing::begin(&here("elif"), &there("deniz"), &wrong).unwrap();
    let answer = Showing::answer(&here("deniz"), &there("elif"), &code(), &first);
    assert_eq!(answer.err(), Some(NotCompared::Failed));
}

#[test]
fn a_changed_message_of_a_check_fails() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let (e, d) = (there("elif"), there("deniz"));
    for (step, length) in [(1, 48), (2, 96), (3, 64)] {
        let run = |change: &dyn Fn(String) -> String| {
            compared((&elif, &d), (&deniz, &e), |at, data| {
                assert_eq!(data.len(), 2 * [48, 96, 64][at - 1]);
                if at == step { change(data) } else { data }
            })
        };
        for at in 0..length {
            let found = run(&|data| talks::changed(&data, at));
            let failed = found.contains(&Some(Err(NotCompared::Failed)));
            assert!(failed, "message {step}, byte {at}: {found:?}");
        }
        let short = run(&|data| data[2..].to_owned());
        assert!(short.contains(&Some(Err(NotCompared::Failed))), "{step}");
        let long = run(&|data| data + "00");
        assert!(long.contains(&Some(Err(NotCompared::Failed))), "{step}");
    }
}

/// Each name in the prologue, and which of the two types.
#[test]
fn a_check_is_for_these_two_computers_and_this_way_round() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let first = |own: &Here, other: &There| Typing::begin(own, other, &code()).unwrap().0;
    let (e, d) = (there("elif"), there("deniz"));
    let taken = |data: &str| Showing::answer(&deniz, &e, &code(), data).is_ok();
    assert!(taken(&first(&elif, &d)));
    let named = |account: &str, device: &str| computer(account, device);
    let own = |computer: Computer| Here {
        computer,
        ..here("elif")
    };
    let other = |computer: Computer| There {
        computer,
        ..there("deniz")
    };
    assert!(!taken(&first(&own(named("acc_mert", "dev_e")), &d)));
    assert!(!taken(&first(&own(named("acc_elif", "dev_e2")), &d)));
    assert!(!taken(&first(&elif, &other(named("acc_mert", "dev_d")))));
    assert!(!taken(&first(&elif, &other(named("acc_deniz", "dev_d2")))));
    // What deniz's computer would send as the one that types is no first message for it.
    assert!(!taken(&first(&deniz, &e)));
    // Nor does the second message of its own come back as the first.
    let (second, _) = Showing::answer(&deniz, &e, &code(), &first(&elif, &d)).unwrap();
    assert!(!taken(&second));
}

/// None of the three carries anything, so there is nothing a side could be made to believe.
#[test]
fn a_check_with_something_inside_is_refused() {
    let (elif, deniz) = (here("elif"), here("deniz"));
    let (e, d) = (there("elif"), there("deniz"));
    let (named, psk) = (
        check_prologue(&elif.computer, &deniz.computer),
        code().key(),
    );
    let builder = |own: &Here| {
        let protocol = "Noise_XXpsk0_25519_AESGCM_SHA256".parse().unwrap();
        let builder = snow::Builder::new(protocol).prologue(&named).unwrap();
        let private = own.key.private().to_vec();
        (builder.psk(0, psk.bytes()).unwrap(), private)
    };
    let (mut out, mut none) = ([0; 128], [0; 128]);
    for inside in [&b""[..], b"x"] {
        let right = inside.is_empty();
        let (played, private) = builder(&elif);
        let played = played.local_private_key(&private).unwrap();
        let mut played = played.build_initiator().unwrap();
        let n = played.write_message(inside, &mut out).unwrap();
        let answer = Showing::answer(&deniz, &e, &code(), &hex(&out[..n]));
        assert_eq!(answer.is_ok(), right);
        if let Ok((second, showing)) = answer {
            played
                .read_message(&unhex(&second).unwrap(), &mut none)
                .unwrap();
            let n = played.write_message(b"x", &mut out).unwrap();
            let end = showing.finish(&hex(&out[..n]));
            assert_eq!(end, Err(NotCompared::Failed));
        }
        let (first, typing) = Typing::begin(&elif, &d, &code()).unwrap();
        let (played, private) = builder(&deniz);
        let played = played.local_private_key(&private).unwrap();
        let mut played = played.build_responder().unwrap();
        played
            .read_message(&unhex(&first).unwrap(), &mut none)
            .unwrap();
        let n = played.write_message(inside, &mut out).unwrap();
        assert_eq!(typing.finish(&hex(&out[..n])).is_ok(), right);
    }
}

/// Whoever has the code cannot leave the exchange out by a key that gives zero, on either side.
#[test]
fn ac_4_a_one_time_key_that_protects_nothing_is_refused_in_a_check() {
    let weak = contract("refused")["weak_keys"].clone();
    let (elif, deniz) = (here("elif"), here("deniz"));
    let (e, d) = (there("elif"), there("deniz"));
    let named = check_prologue(&elif.computer, &deniz.computer);
    let psk = code().key();
    for one_time in list(&weak).iter().map(key) {
        let played = |own| played(own, &named, psk.bytes(), one_time);
        let mut out = [0; 128];
        let mut played_elif = played(&elif).build_initiator().unwrap();
        let n = played_elif.write_message(&[], &mut out).unwrap();
        let answer = Showing::answer(&deniz, &e, &code(), &hex(&out[..n]));
        assert_eq!(answer.err(), Some(NotCompared::Failed));

        let (first, typing) = Typing::begin(&elif, &d, &code()).unwrap();
        let mut played_deniz = played(&deniz).build_responder().unwrap();
        played_deniz
            .read_message(&unhex(&first).unwrap(), &mut [0; 128])
            .unwrap();
        let n = played_deniz.write_message(&[], &mut out).unwrap();
        assert_eq!(typing.finish(&hex(&out[..n])), Err(NotCompared::Failed));
    }
}

/// Whoever knows all that `own` does, but for its one-time key.
fn played<'a>(
    own: &'a Here,
    named: &'a [u8],
    psk: &'a [u8; 32],
    one_time: [u8; 32],
) -> snow::Builder<'a> {
    let given = AtomicBool::new(false);
    let resolver = Box::new(Weak { one_time, given });
    let protocol = "Noise_XXpsk0_25519_AESGCM_SHA256".parse().unwrap();
    let builder = snow::Builder::with_resolver(protocol, resolver);
    let builder = builder.prologue(named).unwrap().psk(0, psk).unwrap();
    builder.local_private_key(own.key.private()).unwrap()
}

/// `snow` with a one-time key with which every exchange gives zero, at both ends.
struct Weak {
    one_time: [u8; 32],
    /// The lasting key is asked for first, then the one-time one.
    given: AtomicBool,
}

impl CryptoResolver for Weak {
    fn resolve_rng(&self) -> Option<Box<dyn Random>> {
        DefaultResolver.resolve_rng()
    }

    fn resolve_dh(&self, choice: &DHChoice) -> Option<Box<dyn Dh>> {
        if self.given.swap(true, Ordering::Relaxed) {
            return Some(Box::new(Zero(self.one_time)));
        }
        DefaultResolver.resolve_dh(choice)
    }

    fn resolve_hash(&self, choice: &HashChoice) -> Option<Box<dyn Hash>> {
        DefaultResolver.resolve_hash(choice)
    }

    fn resolve_cipher(&self, choice: &CipherChoice) -> Option<Box<dyn Cipher>> {
        DefaultResolver.resolve_cipher(choice)
    }
}

struct Zero([u8; 32]);

impl Dh for Zero {
    fn name(&self) -> &'static str {
        "25519"
    }

    fn pub_len(&self) -> usize {
        32
    }

    fn priv_len(&self) -> usize {
        32
    }

    fn set(&mut self, _: &[u8]) {}

    fn generate(&mut self, _: &mut dyn Random) -> Result<(), snow::Error> {
        Ok(())
    }

    fn pubkey(&self) -> &[u8] {
        &self.0
    }

    fn privkey(&self) -> &[u8] {
        &self.0
    }

    fn dh(&self, _: &[u8], out: &mut [u8]) -> Result<(), snow::Error> {
        out[..32].fill(0);
        Ok(())
    }
}
