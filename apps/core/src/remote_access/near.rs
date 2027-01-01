//! The near way (`remote-6`): a paired phone in the same network comes straight to this computer.
//! Everybody in that network can reach the port, so what is read before the handshake is a length and
//! so many bytes, and nobody who is not known gets an answer.
//!
//! Each frame is its length in four bytes, the highest first, and then what a WebSocket message of
//! `remote-1` holds.

use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use weavr_protocol::remote::{CloseCode, MAX_FRAME};

use super::access::RemoteAccess;
use super::noise::DeviceKey;
use super::ops::Local;
use super::stream::{self, Frames};
use crate::account::Account;

/// Whether an independent review allowed it (D-4). Until then it is neither offered nor turned on.
const REVIEWED: bool = false;
/// How often the switch and the address of this computer are looked at.
const LOOK: Duration = Duration::from_secs(1);
/// The first frame is a handshake. Nobody who is not known has more room.
const LARGEST_FIRST: usize = 1024;
const ACCEPT_RETRY: Duration = Duration::from_millis(200);

/// Whether surfaces show the switch. Without the review only in a build of its own, for a trial: no
/// release has the feature `near-trial`, and nothing in the environment opens it.
pub fn is_offered() -> bool {
    REVIEWED || cfg!(feature = "near-trial")
}

/// Whether an address is one of a private network (N-2). This computer's own is one too.
pub fn is_near(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(|v4| v4.is_private()),
    }
}

/// This computer's address in the network that it uses, if that is a private one. Nothing is sent:
/// the system only says from where it would send.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Of a network for examples, which has no computers.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(own) if own.is_private() => Some(own),
        _ => None,
    }
}

/// Where it listens and whom it answers; a test has a network of its own.
#[derive(Clone, Copy)]
pub struct Network {
    pub own: fn() -> Option<Ipv4Addr>,
    pub near: fn(IpAddr) -> bool,
}

impl Network {
    pub const REAL: Network = Network {
        own: own_address,
        near: is_near,
    };
}

type Key = dyn Fn(&RemoteAccess, &Account) -> io::Result<DeviceKey> + Send + Sync;

/// Listens while it is turned on, and where this computer is in a private network.
pub async fn listen(
    access: Arc<RemoteAccess>,
    local: std::sync::Weak<dyn Local>,
    key: Arc<Key>,
    network: Network,
) {
    loop {
        access.near_at(None);
        let here = match access.is_near_on() {
            true => (network.own)(),
            false => None,
        };
        let Some(here) = here else {
            tokio::time::sleep(LOOK).await;
            continue;
        };
        let listener = match TcpListener::bind((here, 0)).await {
            Ok(listener) => listener,
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "listening in the network failed");
                tokio::time::sleep(LOOK * 10).await;
                continue;
            }
        };
        access.near_at(listener.local_addr().ok());
        tracing::info!("listening in the network for paired devices");
        while access.is_near_on() && (network.own)() == Some(here) {
            let Ok(accepted) = tokio::time::timeout(LOOK, listener.accept()).await else {
                continue;
            };
            let Ok((socket, from)) = accepted else {
                tokio::time::sleep(ACCEPT_RETRY).await;
                continue;
            };
            let Some(local) = local.upgrade() else { return };
            if (network.near)(from.ip()) {
                answer(&access, local, Arc::clone(&key), socket);
            }
        }
    }
}

/// Dropping the socket is the whole answer to whoever may not come in.
fn answer(access: &Arc<RemoteAccess>, local: Arc<dyn Local>, key: Arc<Key>, socket: TcpStream) {
    let Ok(ticket) = access.admit_near() else {
        return;
    };
    tokio::spawn(async move {
        let (access, account) = (Arc::clone(ticket.access()), ticket.account().clone());
        let kept = tokio::task::spawn_blocking(move || key(&access, &account)).await;
        let Ok(Ok(key)) = kept else {
            tracing::warn!("the remote access key cannot be read");
            return;
        };
        let _ = socket.set_nodelay(true);
        stream::run(NearFrames::new(socket), key, ticket, local).await;
    });
}

struct NearFrames {
    socket: TcpStream,
    /// What came of the next frame so far: reading may be dropped at any time.
    begun: Vec<u8>,
    largest: usize,
}

impl NearFrames {
    fn new(socket: TcpStream) -> NearFrames {
        NearFrames {
            socket,
            begun: Vec::new(),
            largest: LARGEST_FIRST,
        }
    }

    /// The frame that has come as a whole. `Err`: what came is none.
    fn whole(&mut self) -> Result<Option<Vec<u8>>, ()> {
        let Some(length) = self.begun.first_chunk::<4>() else {
            return Ok(None);
        };
        let length = u32::from_be_bytes(*length) as usize;
        if length == 0 || length > self.largest {
            return Err(());
        }
        if self.begun.len() < 4 + length {
            return Ok(None);
        }
        let rest = self.begun.split_off(4 + length);
        let frame = std::mem::replace(&mut self.begun, rest).split_off(4);
        Ok(Some(frame))
    }
}

impl Frames for NearFrames {
    async fn recv(&mut self) -> Option<Vec<u8>> {
        loop {
            if let Some(frame) = self.whole().ok()? {
                return Some(frame);
            }
            // Never more than the frame that is waited for and a little of the next one.
            let mut piece = [0; 4096];
            match self.socket.read(&mut piece).await {
                Ok(read @ 1..) => self.begun.extend_from_slice(&piece[..read]),
                _ => return None,
            }
        }
    }

    async fn send(&mut self, frame: Vec<u8>) -> io::Result<()> {
        // The first thing that is sent goes to somebody whose key is known.
        self.largest = MAX_FRAME;
        let length = u32::try_from(frame.len()).map_err(io::Error::other)?;
        let whole = [&length.to_be_bytes()[..], &frame].concat();
        self.socket.write_all(&whole).await
    }

    async fn close(&mut self, _: Option<CloseCode>) {
        let _ = self.socket.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// D-5: a usual build offers nothing, whatever its environment says.
    #[cfg(not(feature = "near-trial"))]
    #[test]
    fn a_usual_build_does_not_offer_it() {
        assert!(!REVIEWED && !is_offered());
        let source = include_str!("near.rs");
        let environment = ["env::", "var"].concat();
        assert!(!source.contains(&environment), "nothing there is asked");
    }

    /// N-2.
    #[test]
    fn only_addresses_of_private_networks_are_near() {
        for near in [
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.1",
            "192.168.1.7",
            "::ffff:192.168.1.7",
        ] {
            assert!(is_near(near.parse().unwrap()), "{near}");
        }
        for far in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "2001:db8::1",
            "::ffff:8.8.8.8",
            "::1",
        ] {
            assert!(!is_near(far.parse().unwrap()), "{far}");
        }
        assert!(own_address().is_none_or(|own| own.is_private()));
    }

    async fn pair() -> (TcpStream, NearFrames) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let there = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        (there, NearFrames::new(listener.accept().await.unwrap().0))
    }

    #[tokio::test]
    async fn frames_come_whole_however_they_are_cut() {
        let (mut there, mut here) = pair().await;
        let sends = async {
            for byte in [0, 0, 0, 2, b'a', b'b', 0, 0, 0, 1, b'c'] {
                there.write_all(&[byte]).await.unwrap();
                tokio::task::yield_now().await;
            }
        };
        let reads = async {
            let first = loop {
                // As the stream does it: a read that is given up loses nothing.
                let waited = tokio::time::timeout(Duration::from_micros(50), here.recv());
                if let Ok(frame) = waited.await {
                    break frame;
                }
            };
            (first, here.recv().await)
        };
        let ((), read) = tokio::join!(sends, reads);
        assert_eq!(read, (Some(b"ab".to_vec()), Some(b"c".to_vec())));
    }

    /// Nobody who is not known makes this computer keep much.
    #[tokio::test]
    async fn what_is_too_long_or_empty_ends_it() {
        for length in [0u32, LARGEST_FIRST as u32 + 1, u32::MAX] {
            let (mut there, mut here) = pair().await;
            there.write_all(&length.to_be_bytes()).await.unwrap();
            assert_eq!(here.recv().await, None, "{length}");
        }
        let (mut there, mut here) = pair().await;
        here.send(vec![7]).await.unwrap();
        let mut said = [0; 5];
        there.read_exact(&mut said).await.unwrap();
        assert_eq!(said, [0, 0, 0, 1, 7]);
        there.write_all(&2000u32.to_be_bytes()).await.unwrap();
        there.write_all(&[1; 2000]).await.unwrap();
        assert_eq!(here.recv().await.unwrap().len(), 2000);
    }
}
