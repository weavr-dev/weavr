//! The browser's side of the channel, played by `snow`, and the published example.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;
use weavr_protocol::remote::{self, FrameKind, Purpose};

use super::noise::DeviceKey;

const CONNECT: u8 = FrameKind::Connect as u8;
const PAIR: u8 = FrameKind::Pair as u8;
const TRANSPORT: u8 = FrameKind::Transport as u8;
/// The example's account.
pub const ACCOUNT: &str = "acc_0102030405060708090a0b0c";

/// `remote-1` appendix A.
pub fn vectors() -> Value {
    serde_json::from_str(include_str!(
        "../../../../crates/protocol/contract/remote-1/vectors.json"
    ))
    .unwrap()
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

pub fn unhex(value: &Value) -> Vec<u8> {
    let digits = text(value);
    assert_eq!(digits.len() % 2, 0);
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap())
        .collect()
}

/// The same for a terminal that is shared with somebody (`remote-2`).
pub fn sharing_vectors() -> Value {
    serde_json::from_str(include_str!(
        "../../../../crates/protocol/contract/remote-2/vectors.json"
    ))
    .unwrap()
}

/// One of the example's private keys.
pub fn example_key(name: &str) -> [u8; 32] {
    key_in(&vectors(), name)
}

pub fn key_in(example: &Value, name: &str) -> [u8; 32] {
    unhex(&example["keys"][name]["private_hex"])
        .try_into()
        .unwrap()
}

/// What both sides must agree on before the first message.
pub fn prologue(purpose: Purpose, device_id: &str) -> Vec<u8> {
    remote::prologue(purpose, ACCOUNT, device_id)
}

pub enum Browser {
    Shaking(u8, Box<snow::HandshakeState>),
    Open(Box<snow::TransportState>),
}

impl Browser {
    pub fn connect(own: &[u8; 32], device: &DeviceKey, prologue: &[u8]) -> Browser {
        Browser::connect_with(own, device, prologue, None)
    }

    pub fn connect_with(
        own: &[u8; 32],
        device: &DeviceKey,
        prologue: &[u8],
        ephemeral: Option<&[u8; 32]>,
    ) -> Browser {
        let device = device.public();
        let mut builder = snow::Builder::new("Noise_IK_25519_AESGCM_SHA256".parse().unwrap())
            .prologue(prologue)
            .unwrap()
            .local_private_key(own)
            .unwrap()
            .remote_public_key(&device)
            .unwrap();
        if let Some(e) = ephemeral {
            builder = builder.fixed_ephemeral_key_for_testing_only(e);
        }
        Browser::Shaking(CONNECT, Box::new(builder.build_initiator().unwrap()))
    }

    pub fn pair(own: &[u8; 32], psk: &[u8; 32], prologue: &[u8]) -> Browser {
        Browser::pair_with(own, psk, prologue, None)
    }

    pub fn pair_with(
        own: &[u8; 32],
        psk: &[u8; 32],
        prologue: &[u8],
        ephemeral: Option<&[u8; 32]>,
    ) -> Browser {
        let mut builder = snow::Builder::new("Noise_XXpsk0_25519_AESGCM_SHA256".parse().unwrap())
            .prologue(prologue)
            .unwrap()
            .local_private_key(own)
            .unwrap()
            .psk(0, psk)
            .unwrap();
        if let Some(e) = ephemeral {
            builder = builder.fixed_ephemeral_key_for_testing_only(e);
        }
        Browser::Shaking(PAIR, Box::new(builder.build_initiator().unwrap()))
    }

    /// The next frame: a handshake message with `bytes` as payload, or a sealed record.
    pub fn write(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; bytes.len() + 256];
        let (kind, n) = match self {
            Browser::Shaking(kind, state) => (*kind, state.write_message(bytes, &mut out).unwrap()),
            Browser::Open(state) => (TRANSPORT, state.write_message(bytes, &mut out).unwrap()),
        };
        self.advance();
        [&[kind], &out[..n]].concat()
    }

    pub fn read(&mut self, frame: &[u8]) -> Result<Vec<u8>, snow::Error> {
        let mut out = vec![0u8; frame.len()];
        let n = match self {
            Browser::Shaking(kind, state) => {
                assert_eq!(frame[0], *kind);
                state.read_message(&frame[1..], &mut out)?
            }
            Browser::Open(state) => {
                assert_eq!(frame[0], TRANSPORT);
                state.read_message(&frame[1..], &mut out)?
            }
        };
        self.advance();
        out.truncate(n);
        Ok(out)
    }

    fn advance(&mut self) {
        let Browser::Shaking(_, state) = self else {
            return;
        };
        if state.is_handshake_finished() {
            let finished = std::mem::replace(state, idle());
            *self = Browser::Open(Box::new(finished.into_transport_mode().unwrap()));
        }
    }
}

/// A handshake that only fills a place for a moment.
fn idle() -> Box<snow::HandshakeState> {
    let builder = snow::Builder::new("Noise_NN_25519_AESGCM_SHA256".parse().unwrap());
    Box::new(builder.build_initiator().unwrap())
}
