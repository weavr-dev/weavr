//! The encrypted channel between a browser and this computer (`remote-1` §3.3): the Noise
//! Protocol Framework, revision 34, with this computer as the responder. Knows neither the
//! network nor the disk; it is given one frame at a time.

use std::fmt;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::types::Dh;

use weavr_protocol::remote::{FrameKind, MAX_FRAME, MAX_RECORD};
use weavr_session::is_shown;

const CONNECT_PROTOCOL: &str = "Noise_IK_25519_AESGCM_SHA256";
const PAIR_PROTOCOL: &str = "Noise_XXpsk0_25519_AESGCM_SHA256";
/// Bytes AES-GCM adds to a message.
const TAG: usize = 16;
/// What a browser may call itself, in characters.
const MAX_LABEL: usize = 64;

/// Why a frame was not accepted. Carries no key, code or content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoiseError {
    #[error("the frame does not follow the protocol")]
    Malformed,
    #[error("the frame does not authenticate")]
    Failed,
    #[error("the browser is not paired with this computer")]
    NotPaired,
    #[error("the channel broke earlier")]
    Broken,
    #[error("the record is empty or too large")]
    Size,
    #[error("the encryption could not be set up")]
    Setup,
}

/// This computer's lasting key.
#[derive(Clone)]
pub struct DeviceKey {
    private: [u8; 32],
    public: [u8; 32],
}

impl fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DeviceKey(..)")
    }
}

impl DeviceKey {
    /// A new key from the operating system's random source.
    pub fn generate() -> Result<Self, NoiseError> {
        let mut private = [0u8; 32];
        getrandom::fill(&mut private).map_err(|_| NoiseError::Setup)?;
        DeviceKey::from_private(private)
    }

    /// The key kept in the secure store.
    pub fn from_private(private: [u8; 32]) -> Result<Self, NoiseError> {
        let mut dh = x25519()?;
        dh.set(&private);
        let public = dh.pubkey().try_into().map_err(|_| NoiseError::Setup)?;
        Ok(DeviceKey { private, public })
    }

    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    /// For the secure store only.
    pub(crate) fn private(&self) -> &[u8; 32] {
        &self.private
    }
}

fn x25519() -> Result<Box<dyn Dh>, NoiseError> {
    DefaultResolver
        .resolve_dh(&DHChoice::Curve25519)
        .ok_or(NoiseError::Setup)
}

/// Whether every Diffie-Hellman with this public key gives zero. `snow` goes on with such a
/// result; the browser's side refuses it, and so does this one. Any clamped private key is a
/// multiple of 8, so one fixed key finds them all.
fn weak(key: &[u8; 32]) -> bool {
    let mut shared = [0u8; 32];
    let computed = x25519().and_then(|mut dh| {
        dh.set(&[0u8; 32]);
        dh.dh(key, &mut shared).map_err(|_| NoiseError::Setup)
    });
    computed.is_err() || shared == [0u8; 32]
}

/// The pre-shared key a pairing code stands for: 16 upper-case characters, no dashes.
pub fn psk_from_code(code: &[u8; 16]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"weavr-remote/1 pair-code\n");
    hash.update(code);
    hash.finalize().into()
}

/// Who completed a handshake.
pub enum Accepted {
    /// A browser paired earlier, if it is there at all.
    Known(Unproven),
    /// A browser that knew the pairing code. Its last message answered this computer's one-time
    /// key, so it is no replay.
    Paired {
        browser: [u8; 32],
        label: String,
        channel: Channel,
    },
}

/// The channel of a connecting browser whose first message may be a replay (`remote-1` §3.3).
/// Nothing can be sealed with it. A replayer holds neither key, so the first record that opens
/// shows that the browser is there; only that turns this into a [`Channel`].
pub struct Unproven {
    browser: [u8; 32],
    channel: Channel,
}

impl Unproven {
    /// Whose key the first message carried.
    pub fn browser(&self) -> [u8; 32] {
        self.browser
    }

    /// Opens the browser's first record. `greeting` reads it; if that says no, the channel is
    /// gone like after a record that does not open.
    pub fn prove<T>(
        mut self,
        frame: &[u8],
        greeting: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Result<(Channel, T), NoiseError> {
        let record = self.channel.open(frame)?;
        let said = greeting(&record).ok_or(NoiseError::Malformed)?;
        Ok((self.channel, said))
    }
}

/// What one frame of a handshake leads to.
pub enum Step {
    /// Send `reply` and give the browser's next frame to `next`.
    More { reply: Vec<u8>, next: Responder },
    /// Send `reply`, if any; the handshake is over.
    Done {
        reply: Option<Vec<u8>>,
        who: Accepted,
    },
}

/// This computer's side of one handshake. A refused frame ends it: `step` takes it by value.
pub struct Responder {
    kind: FrameKind,
    /// Whether the browser's first message was read.
    begun: bool,
    state: Box<snow::HandshakeState>,
}

impl Responder {
    /// For a browser paired earlier (`IK`).
    pub fn connect(key: &DeviceKey, prologue: &[u8]) -> Result<Self, NoiseError> {
        Responder::build(key, prologue, None, |b| b)
    }

    /// For a browser that has the pairing code (`XXpsk0`).
    pub fn pair(key: &DeviceKey, prologue: &[u8], psk: &[u8; 32]) -> Result<Self, NoiseError> {
        Responder::build(key, prologue, Some(psk), |b| b)
    }

    /// `tune` lets a test fix what is random otherwise.
    fn build<'a>(
        key: &'a DeviceKey,
        prologue: &'a [u8],
        psk: Option<&'a [u8; 32]>,
        tune: impl FnOnce(snow::Builder<'a>) -> snow::Builder<'a>,
    ) -> Result<Self, NoiseError> {
        let (kind, protocol) = match psk {
            None => (FrameKind::Connect, CONNECT_PROTOCOL),
            Some(_) => (FrameKind::Pair, PAIR_PROTOCOL),
        };
        let start = || {
            let mut builder = snow::Builder::new(protocol.parse()?)
                .prologue(prologue)?
                .local_private_key(&key.private)?;
            if let Some(psk) = psk {
                builder = builder.psk(0, psk)?;
            }
            tune(builder).build_responder()
        };
        let state = start().map_err(|_: snow::Error| NoiseError::Setup)?;
        Ok(Responder {
            kind,
            begun: false,
            state: Box::new(state),
        })
    }

    /// Takes the browser's next frame. `known` is asked for the key inside a connecting
    /// browser's first message; if it says no, nothing is answered.
    pub fn step(
        mut self,
        frame: &[u8],
        known: &dyn Fn(&[u8; 32]) -> bool,
    ) -> Result<Step, NoiseError> {
        let message = body(frame, self.kind)?;
        // The first message starts with the browser's one-time public key.
        if !self.begun && message.first_chunk().is_none_or(weak) {
            return Err(NoiseError::Malformed);
        }
        self.begun = true;
        let mut payload = vec![0u8; message.len()];
        let n = self
            .state
            .read_message(message, &mut payload)
            .map_err(|_| NoiseError::Failed)?;
        payload.truncate(n);
        if self.kind == FrameKind::Pair && !self.state.is_handshake_finished() {
            nothing_in(&payload)?;
            let reply = self.reply()?;
            return Ok(Step::More { reply, next: self });
        }
        let browser = self.browser().ok_or(NoiseError::Failed)?;
        if weak(&browser) {
            return Err(NoiseError::Malformed);
        }
        if self.kind == FrameKind::Pair {
            let label = label_in(&payload)?;
            let who = Accepted::Paired {
                browser,
                label,
                channel: self.channel()?,
            };
            return Ok(Step::Done { reply: None, who });
        }
        nothing_in(&payload)?;
        if !known(&browser) {
            return Err(NoiseError::NotPaired);
        }
        let reply = Some(self.reply()?);
        let channel = self.channel()?;
        let who = Accepted::Known(Unproven { browser, channel });
        Ok(Step::Done { reply, who })
    }

    fn channel(self) -> Result<Channel, NoiseError> {
        let state = self
            .state
            .into_transport_mode()
            .map_err(|_| NoiseError::Setup)?;
        Ok(Channel {
            state: Box::new(state),
            broken: false,
        })
    }

    /// The browser's lasting public key, once it has sent it.
    fn browser(&self) -> Option<[u8; 32]> {
        self.state.get_remote_static()?.try_into().ok()
    }

    /// This computer's handshake message; none of them carries anything.
    fn reply(&mut self) -> Result<Vec<u8>, NoiseError> {
        // Two keys and two tags at most.
        let mut frame = vec![0u8; 1 + 2 * (32 + TAG)];
        frame[0] = self.kind as u8;
        let n = self
            .state
            .write_message(&[], &mut frame[1..])
            .map_err(|_| NoiseError::Setup)?;
        frame.truncate(1 + n);
        Ok(frame)
    }
}

/// What follows the kind byte, if this is a frame of `kind` and not too large.
fn body(frame: &[u8], kind: FrameKind) -> Result<&[u8], NoiseError> {
    match frame.split_first() {
        Some((first, rest)) if *first == kind as u8 && frame.len() <= MAX_FRAME => Ok(rest),
        _ => Err(NoiseError::Malformed),
    }
}

fn nothing_in(payload: &[u8]) -> Result<(), NoiseError> {
    if payload.is_empty() {
        Ok(())
    } else {
        Err(NoiseError::Malformed)
    }
}

/// The browser's name for itself, made safe to show in a terminal.
fn label_in(payload: &[u8]) -> Result<String, NoiseError> {
    #[derive(Deserialize)]
    struct Payload {
        label: String,
    }
    let payload: Payload = serde_json::from_slice(payload).map_err(|_| NoiseError::Malformed)?;
    Ok(payload
        .label
        .chars()
        .filter(|c| is_shown(*c))
        .take(MAX_LABEL)
        .collect())
}

/// The encrypted channel after a handshake. Each direction has its own key and a counter that
/// is never sent, so a changed, repeated, missing or reordered frame does not open. The first
/// one that does not closes the channel for good: `snow` itself would still open the next.
pub struct Channel {
    state: Box<snow::TransportState>,
    broken: bool,
}

impl Channel {
    /// The frame that carries `record` (1 to `MAX_RECORD` bytes) to the browser.
    pub fn seal(&mut self, record: &[u8]) -> Result<Vec<u8>, NoiseError> {
        if self.broken {
            return Err(NoiseError::Broken);
        }
        if record.is_empty() || record.len() > MAX_RECORD {
            return Err(NoiseError::Size);
        }
        let mut frame = vec![0u8; 1 + record.len() + TAG];
        frame[0] = FrameKind::Transport as u8;
        self.state
            .write_message(record, &mut frame[1..])
            .map_err(|_| self.break_off(NoiseError::Setup))?;
        Ok(frame)
    }

    /// The record inside the browser's next frame.
    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, NoiseError> {
        if self.broken {
            return Err(NoiseError::Broken);
        }
        let message = body(frame, FrameKind::Transport).map_err(|e| self.break_off(e))?;
        let mut record = vec![0u8; message.len()];
        let n = self
            .state
            .read_message(message, &mut record)
            .map_err(|_| self.break_off(NoiseError::Failed))?;
        record.truncate(n);
        Ok(record)
    }

    fn break_off(&mut self, why: NoiseError) -> NoiseError {
        self.broken = true;
        why
    }

    /// Records sealed so far; the stream renews its keys at a limit (`remote-1` §3.3).
    pub fn sealed(&self) -> u64 {
        self.state.sending_nonce()
    }

    /// Records opened so far.
    pub fn opened(&self) -> u64 {
        self.state.receiving_nonce()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::Value;
    use weavr_protocol::remote::{Purpose, parse_pair_code};

    use super::super::store::hex;
    use super::super::testing::{
        Browser, example_key, key_in, prologue, sharing_vectors, text, unhex, vectors,
    };
    use super::*;

    const DEVICE: &str = "dev_1112131415161718191a1b1c";

    fn code() -> [u8; 16] {
        parse_pair_code("7K3M-Q2XV-9TBD-H4NE").unwrap()
    }

    fn device() -> DeviceKey {
        DeviceKey::from_private(example_key("device_static")).unwrap()
    }

    fn nobody(_: &[u8; 32]) -> bool {
        false
    }

    fn anybody(_: &[u8; 32]) -> bool {
        true
    }

    /// The step's error; `Step` itself has no `Debug`, as it holds keys.
    fn refused(step: Result<Step, NoiseError>) -> NoiseError {
        match step {
            Ok(_) => panic!("the frame was accepted"),
            Err(e) => e,
        }
    }

    fn connected() -> (Browser, Channel) {
        let key = device();
        let about = prologue(Purpose::Connect, DEVICE);
        let mut browser = Browser::connect(&example_key("browser_static"), &key, &about);
        let first = browser.write(b"");
        let responder = Responder::connect(&key, &about).unwrap();
        let Ok(Step::Done {
            reply: Some(reply),
            who: Accepted::Known(unproven),
        }) = responder.step(&first, &anybody)
        else {
            panic!("connecting takes one message each way");
        };
        browser.read(&reply).unwrap();
        (browser, unproven.channel)
    }

    /// Runs a pairing whose third message carries `payload`.
    fn paired_with(payload: &[u8]) -> Result<Step, NoiseError> {
        let key = device();
        let about = prologue(Purpose::Pair, DEVICE);
        let psk = psk_from_code(&code());
        let mut browser = Browser::pair(&example_key("browser_static"), &psk, &about);
        let first = browser.write(b"");
        let responder = Responder::pair(&key, &about, &psk).unwrap();
        let Ok(Step::More { reply, next }) = responder.step(&first, &nobody) else {
            panic!("pairing takes three messages");
        };
        browser.read(&reply).unwrap();
        next.step(&browser.write(payload), &nobody)
    }

    /// Both sides against the published frames: this computer's code answers a browser played
    /// by `snow`, and every frame of either side is byte for byte the example.
    fn snow_produces(v: &Value, purposes: [Purpose<'_>; 2], label: &str) {
        let psk = psk_from_code(&parse_pair_code(text(&v["pair_code"])).unwrap());
        assert_eq!(hex(&psk), text(&v["psk_hex"]));
        let key = DeviceKey::from_private(key_in(v, "device_static")).unwrap();
        assert_eq!(
            hex(&key.public()),
            text(&v["keys"]["device_static"]["public_hex"])
        );
        let browser: [u8; 32] = unhex(&v["keys"]["browser_static"]["public_hex"])
            .try_into()
            .unwrap();
        let ephemeral = key_in(v, "device_ephemeral");
        for (purpose, meant) in ["connect", "pair"].into_iter().zip(purposes) {
            let case = &v[purpose];
            let about = unhex(&case["prologue_hex"]);
            assert_eq!(about, prologue(meant, DEVICE));
            let own = key_in(v, "browser_static");
            let first = Some(key_in(v, "browser_ephemeral"));
            let mut played = if purpose == "pair" {
                Browser::pair_with(&own, &psk, &about, first.as_ref())
            } else {
                Browser::connect_with(&own, &key, &about, first.as_ref())
            };
            let psk = (purpose == "pair").then_some(&psk);
            let mut responder = Some(
                Responder::build(&key, &about, psk, |b| {
                    b.fixed_ephemeral_key_for_testing_only(&ephemeral)
                })
                .unwrap(),
            );
            let mut done = None;
            let mut sent = None;
            for message in case["handshake"].as_array().unwrap() {
                let frame = unhex(&message["frame_hex"]);
                if message["from"] == "device" {
                    assert_eq!(sent.take().as_ref(), Some(&frame), "{purpose}");
                    assert_eq!(played.read(&frame).unwrap(), b"");
                    continue;
                }
                let payload = text(&message["payload"]);
                assert_eq!(played.write(payload.as_bytes()), frame, "{purpose}");
                match responder
                    .take()
                    .unwrap()
                    .step(&frame, &|k| *k == browser)
                    .unwrap_or_else(|e| panic!("{purpose}: {e}"))
                {
                    Step::More { reply, next } => {
                        sent = Some(reply);
                        responder = Some(next);
                    }
                    Step::Done { reply, who } => {
                        sent = reply;
                        done = Some(who);
                    }
                }
            }
            assert_eq!(sent, None);
            let (key, mut channel) = match done.unwrap() {
                Accepted::Known(it) => (it.browser, it.channel),
                Accepted::Paired {
                    browser,
                    label: said,
                    channel,
                } => {
                    assert_eq!(said, label);
                    (browser, channel)
                }
            };
            assert_eq!((key, psk.is_some()), (browser, purpose == "pair"));
            for message in case["transport"].as_array().unwrap() {
                let (record, frame) = (unhex(&message["record_hex"]), unhex(&message["frame_hex"]));
                if message["from"] == "device" {
                    assert_eq!(channel.sealed(), message["nonce"].as_u64().unwrap());
                    assert_eq!(channel.seal(&record).unwrap(), frame);
                    assert_eq!(played.read(&frame).unwrap(), record);
                } else {
                    assert_eq!(played.write(&record), frame);
                    assert_eq!(channel.opened(), message["nonce"].as_u64().unwrap());
                    assert_eq!(channel.open(&frame).unwrap(), record);
                }
            }
        }
    }

    #[test]
    fn ac_1_snow_produces_the_published_example() {
        let own = [Purpose::Connect, Purpose::Pair];
        snow_produces(&vectors(), own, "Chrome · Windows");
    }

    /// `remote-2`, AC-3: the channel of one sharing, the first time and when the browser is back.
    #[test]
    fn ac_3_snow_produces_the_published_example_of_a_sharing() {
        let v = sharing_vectors();
        let grant_id = text(&v["grant_id"]);
        snow_produces(&v, [Purpose::Share { grant_id }; 2], "Firefox · Linux");
    }

    /// `remote-2`, AC-11: neither side opens the other's first message when one of them means
    /// another sharing or the owner's own access.
    #[test]
    fn ac_11_the_channel_of_a_sharing_opens_for_nothing_else() {
        let v = sharing_vectors();
        let key = DeviceKey::from_private(key_in(&v, "device_static")).unwrap();
        let own = key_in(&v, "browser_static");
        let psk: [u8; 32] = unhex(&v["psk_hex"]).try_into().unwrap();
        let here = unhex(&v["connect"]["prologue_hex"]);
        let others = v["refused_prologues"].as_array().unwrap();
        assert_eq!(others.len(), 3);
        for other in others.iter().map(|o| unhex(&o["prologue_hex"])) {
            for (meant, said) in [(&here, &other), (&other, &here)] {
                let first = Browser::connect(&own, &key, said).write(b"");
                let responder = Responder::connect(&key, meant).unwrap();
                let step = responder.step(&first, &anybody);
                assert_eq!(refused(step), NoiseError::Failed);
                let first = Browser::pair(&own, &psk, said).write(b"");
                let responder = Responder::pair(&key, meant, &psk).unwrap();
                assert_eq!(refused(responder.step(&first, &nobody)), NoiseError::Failed);
            }
            // The computer's answer, to a browser that began with the other one.
            for kind in ["connect", "pair"] {
                let ephemeral = Some(key_in(&v, "browser_ephemeral"));
                let mut browser = match kind {
                    "pair" => Browser::pair_with(&own, &psk, &other, ephemeral.as_ref()),
                    _ => Browser::connect_with(&own, &key, &other, ephemeral.as_ref()),
                };
                browser.write(b"");
                let answer = unhex(&v[kind]["handshake"][1]["frame_hex"]);
                assert!(browser.read(&answer).is_err(), "{kind}");
            }
        }
    }

    #[test]
    fn ac_2_a_changed_record_breaks_the_channel_for_good() {
        let length = connected().0.write(b"bir").len();
        // Every byte of the frame, its kind byte included.
        for at in 0..length {
            let (mut browser, mut channel) = connected();
            let (good, next) = (browser.write(b"bir"), browser.write(b"iki"));
            let mut bad = good.clone();
            bad[at] ^= 1 << (at % 8);
            assert!(channel.open(&bad).is_err(), "byte {at}");
            // `snow` alone would still open the untouched record here.
            assert_eq!(channel.open(&good), Err(NoiseError::Broken), "byte {at}");
            assert_eq!(channel.open(&next), Err(NoiseError::Broken));
            assert_eq!(channel.seal(b"x"), Err(NoiseError::Broken));
        }
    }

    #[test]
    fn ac_2_a_repeated_skipped_or_swapped_record_breaks_the_channel() {
        let (mut browser, mut channel) = connected();
        let first = browser.write(b"bir");
        assert_eq!(channel.open(&first).unwrap(), b"bir");
        assert_eq!(
            channel.open(&first),
            Err(NoiseError::Failed),
            "the same record twice"
        );
        assert_eq!(
            channel.open(&browser.write(b"iki")),
            Err(NoiseError::Broken)
        );

        let (mut browser, mut channel) = connected();
        let _dropped = browser.write(b"bir");
        assert_eq!(
            channel.open(&browser.write(b"iki")),
            Err(NoiseError::Failed),
            "one record left out"
        );

        let (mut browser, mut channel) = connected();
        let (first, second) = (browser.write(b"bir"), browser.write(b"iki"));
        assert_eq!(
            channel.open(&second),
            Err(NoiseError::Failed),
            "two records in the wrong order"
        );
        assert_eq!(channel.open(&first), Err(NoiseError::Broken));
    }

    #[test]
    fn ac_2_a_record_of_this_computer_sent_back_to_it_does_not_open() {
        let (_, mut channel) = connected();
        let own = channel.seal(b"merhaba").unwrap();
        assert_eq!(channel.open(&own), Err(NoiseError::Failed));
    }

    #[test]
    fn a_changed_handshake_message_is_refused() {
        let key = device();
        let own = example_key("browser_static");
        let about = prologue(Purpose::Connect, DEVICE);
        let good = Browser::connect(&own, &key, &about).write(b"");
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 1;
            let responder = Responder::connect(&key, &about).unwrap();
            assert!(responder.step(&bad, &anybody).is_err(), "byte {at}");
        }
        for frame in [
            &[][..],
            &[FrameKind::Connect as u8][..],
            &good[..good.len() - 1],
        ] {
            let responder = Responder::connect(&key, &about).unwrap();
            assert!(responder.step(frame, &anybody).is_err());
        }
    }

    #[test]
    fn the_browser_of_another_device_or_purpose_is_refused() {
        let key = device();
        let own = example_key("browser_static");
        let psk = psk_from_code(&code());
        let here = prologue(Purpose::Connect, DEVICE);
        for other in [
            prologue(Purpose::Connect, "dev_ffffffffffffffffffffffff"),
            prologue(Purpose::Pair, DEVICE),
        ] {
            let frame = Browser::connect(&own, &key, &other).write(b"");
            let responder = Responder::connect(&key, &here).unwrap();
            assert_eq!(
                refused(responder.step(&frame, &anybody)),
                NoiseError::Failed
            );
        }
        let elsewhere = prologue(Purpose::Pair, "dev_ffffffffffffffffffffffff");
        let frame = Browser::pair(&own, &psk, &elsewhere).write(b"");
        let responder = Responder::pair(&key, &prologue(Purpose::Pair, DEVICE), &psk).unwrap();
        assert_eq!(refused(responder.step(&frame, &nobody)), NoiseError::Failed);
    }

    #[test]
    fn a_wrong_code_is_refused_at_the_first_message() {
        let key = device();
        let about = prologue(Purpose::Pair, DEVICE);
        let wrong = psk_from_code(b"7K3MQ2XV9TBDH4NF");
        let frame = Browser::pair(&example_key("browser_static"), &wrong, &about).write(b"");
        let responder = Responder::pair(&key, &about, &psk_from_code(&code())).unwrap();
        assert_eq!(refused(responder.step(&frame, &nobody)), NoiseError::Failed);
    }

    #[test]
    fn an_unknown_browser_is_not_paired_and_gets_no_reply() {
        let key = device();
        let about = prologue(Purpose::Connect, DEVICE);
        let stranger = DeviceKey::generate().unwrap();
        let frame = Browser::connect(&stranger.private, &key, &about).write(b"");
        let asked = std::cell::Cell::new(None);
        let known = |k: &[u8; 32]| {
            asked.set(Some(*k));
            false
        };
        let responder = Responder::connect(&key, &about).unwrap();
        assert_eq!(
            refused(responder.step(&frame, &known)),
            NoiseError::NotPaired
        );
        assert_eq!(asked.get(), Some(stranger.public()));
    }

    /// The first message of a connection can be copied and sent again; the copy even gets a
    /// reply. Whoever sent it cannot open that reply or seal a record.
    #[test]
    fn ac_6_a_replayed_first_message_gets_a_reply_but_no_usable_channel() {
        let key = device();
        let about = prologue(Purpose::Connect, DEVICE);
        let mut browser = Browser::connect(&example_key("browser_static"), &key, &about);
        let first = browser.write(b"");
        let answer = || {
            let responder = Responder::connect(&key, &about).unwrap();
            match responder.step(&first, &anybody) {
                Ok(Step::Done {
                    reply: Some(reply),
                    who: Accepted::Known(unproven),
                }) => (reply, unproven),
                _ => panic!("a first message is answered"),
            }
        };
        let (reply, live) = answer();
        let (again, replayed) = answer();
        assert_ne!(reply, again);
        browser.read(&reply).unwrap();
        let hello = browser.write(b"hello");
        let greeting = |record: &[u8]| (record == b"hello").then_some(7);
        assert_eq!(
            replayed.prove(&hello, greeting).err(),
            Some(NoiseError::Failed)
        );
        let (mut channel, said) = live.prove(&hello, greeting).unwrap();
        assert_eq!(said, 7);
        let welcome = channel.seal(b"welcome").unwrap();
        assert_eq!(browser.read(&welcome).unwrap(), b"welcome");
    }

    #[test]
    fn a_first_record_that_is_no_greeting_gives_no_channel() {
        let (mut browser, channel) = connected();
        let unproven = Unproven {
            browser: [1; 32],
            channel,
        };
        let refused = unproven.prove::<()>(&browser.write(b"attach"), |_| None);
        assert_eq!(refused.err(), Some(NoiseError::Malformed));
    }

    #[test]
    fn a_label_is_shortened_and_loses_what_is_not_shown() {
        let label = |payload: &[u8]| match paired_with(payload) {
            Ok(Step::Done {
                reply: None,
                who: Accepted::Paired { label, .. },
                ..
            }) => Ok(label),
            Ok(_) => panic!("the third message ends the pairing"),
            Err(e) => Err(e),
        };
        assert_eq!(
            label(r#"{"label":"\u001b[31mChrome\n\u009b"}"#.as_bytes()).unwrap(),
            "[31mChrome"
        );
        // What turns, joins or hides letters could make one browser look like another.
        for odd in [
            '\u{202e}',
            '\u{202a}',
            '\u{2066}',
            '\u{2069}',
            '\u{200b}',
            '\u{200d}',
            '\u{200f}',
            '\u{2028}',
            '\u{2060}',
            '\u{61c}',
            '\u{ad}',
            '\u{feff}',
            '\u{e0041}',
        ] {
            let payload = format!(r#"{{"label":"Chr{odd}ome · İş"}}"#);
            let shown = label(payload.as_bytes()).unwrap();
            assert_eq!(shown, "Chrome · İş", "{:x}", u32::from(odd));
        }
        for (given, kept) in [(63, 63), (64, 64), (65, 64)] {
            let payload = format!(r#"{{"label":"{}"}}"#, "ş".repeat(given));
            assert_eq!(label(payload.as_bytes()).unwrap().chars().count(), kept);
        }
        for bad in [&b""[..], b"Chrome", b"{}", br#"{"label":7}"#] {
            assert_eq!(label(bad), Err(NoiseError::Malformed));
        }
    }

    #[test]
    fn a_payload_where_none_belongs_is_refused() {
        let key = device();
        let own = example_key("browser_static");
        let about = prologue(Purpose::Connect, DEVICE);
        let frame = Browser::connect(&own, &key, &about).write(b"x");
        let responder = Responder::connect(&key, &about).unwrap();
        assert_eq!(
            refused(responder.step(&frame, &anybody)),
            NoiseError::Malformed
        );
        let psk = psk_from_code(&code());
        let about = prologue(Purpose::Pair, DEVICE);
        let frame = Browser::pair(&own, &psk, &about).write(b"x");
        let responder = Responder::pair(&key, &about, &psk).unwrap();
        assert_eq!(
            refused(responder.step(&frame, &nobody)),
            NoiseError::Malformed
        );
    }

    /// Keys of low order make every Diffie-Hellman result zero, whoever computes it.
    #[test]
    fn a_browser_key_of_low_order_is_refused() {
        let mut one = [0u8; 32];
        one[0] = 1;
        let mut p_minus_one = [0xff; 32];
        p_minus_one[0] = 0xec;
        p_minus_one[31] = 0x7f;
        let order_8 = unhex(&serde_json::json!(
            "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800"
        ));
        for bad in [[0u8; 32], one, p_minus_one, order_8.try_into().unwrap()] {
            assert!(weak(&bad), "{}", hex(&bad));
            let key = device();
            let responder = Responder::connect(&key, &prologue(Purpose::Connect, DEVICE)).unwrap();
            let frame = [&[FrameKind::Connect as u8][..], &bad, &[0u8; 64]].concat();
            assert_eq!(
                refused(responder.step(&frame, &anybody)),
                NoiseError::Malformed
            );
        }
        assert!(!weak(&device().public()));
    }

    #[test]
    fn records_fit_exactly_into_the_largest_frame() {
        let (mut browser, mut channel) = connected();
        let frame = channel.seal(&vec![7u8; MAX_RECORD]).unwrap();
        assert_eq!(frame.len(), MAX_FRAME);
        assert_eq!(browser.read(&frame).unwrap().len(), MAX_RECORD);
        assert_eq!(
            channel.seal(&vec![7u8; MAX_RECORD + 1]),
            Err(NoiseError::Size)
        );
        assert_eq!(channel.seal(b""), Err(NoiseError::Size));
        assert_eq!(channel.sealed(), 1, "nothing was sealed");
        let largest = browser.write(&vec![7u8; MAX_RECORD]);
        assert_eq!(channel.open(&largest).unwrap().len(), MAX_RECORD);
        let larger = browser.write(&vec![7u8; MAX_RECORD + 1]);
        assert_eq!(channel.open(&larger), Err(NoiseError::Malformed));
        assert_eq!(channel.open(&browser.write(b"x")), Err(NoiseError::Broken));
    }

    #[test]
    fn wr_sec_07_the_key_is_not_in_debug_output() {
        let shown = format!("{:?}", device());
        assert_eq!(shown, "DeviceKey(..)");
    }
}
