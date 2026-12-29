//! The key exchange (X25519) that everything encrypted here uses, and the check for keys with
//! which it protects nothing: one place for the terminals in a browser (`remote-1`) and for what
//! teammates write to each other (`conversation-10`).

use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::types::Dh;

fn x25519() -> Option<Box<dyn Dh>> {
    DefaultResolver.resolve_dh(&DHChoice::Curve25519)
}

/// The public key that belongs to a private one.
pub(crate) fn public_of(private: &[u8; 32]) -> Option<[u8; 32]> {
    let mut dh = x25519()?;
    dh.set(private);
    dh.pubkey().try_into().ok()
}

/// Whether every Diffie-Hellman with this public key gives zero. `snow` goes on with such a
/// result; the browser's side refuses it, and so does this one. Any clamped private key is a
/// multiple of 8, so one fixed key finds them all.
pub(crate) fn weak(key: &[u8; 32]) -> bool {
    let mut shared = [0u8; 32];
    let computed = x25519().and_then(|mut dh| {
        dh.set(&[0u8; 32]);
        dh.dh(key, &mut shared).ok()
    });
    computed.is_none() || shared == [0u8; 32]
}
