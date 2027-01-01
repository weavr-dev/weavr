//! `remote-6`: the same stream over a socket in the network, here the computer's own.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::*;
use crate::account::Account;
use crate::remote_access::access::RemoteAccess;
use crate::remote_access::near::{Network, listen};

const HERE: Network = Network {
    own: || Some(Ipv4Addr::LOCALHOST),
    near: |from: IpAddr| from.is_loopback(),
};
const NOBODY: Network = Network {
    near: |_| false,
    ..HERE
};

fn listens(home: &Home, service: &Arc<Service>, network: Network) {
    home.access.set_near(true).unwrap();
    let local: Arc<dyn Local> = Arc::clone(service) as _;
    let key = Arc::new(|_: &RemoteAccess, _: &Account| Ok(key()));
    tokio::spawn(listen(
        home.access.clone(),
        Arc::downgrade(&local),
        key,
        network,
    ));
}

async fn place(home: &Home) -> SocketAddr {
    let start = std::time::Instant::now();
    loop {
        if let Some(at) = home.access.near() {
            return at;
        }
        assert!(start.elapsed() < SOON, "it does not listen");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn phone(purpose: Purpose<'_>, own: [u8; 32]) -> Browser {
    Browser::connect(&own, &key(), &prologue(purpose, DEVICE))
}

fn paired() -> Browser {
    phone(Purpose::ConnectNear, example_key("browser_static"))
}

async fn send(socket: &mut TcpStream, frame: &[u8]) {
    let length = u32::try_from(frame.len()).unwrap().to_be_bytes();
    socket
        .write_all(&[&length[..], frame].concat())
        .await
        .unwrap();
}

/// `None`: it was closed without a word.
async fn hear(socket: &mut TcpStream) -> Option<Vec<u8>> {
    let read = async {
        let length = socket.read_u32().await.ok()?;
        let mut frame = vec![0; length as usize];
        socket.read_exact(&mut frame).await.ok()?;
        Some(frame)
    };
    tokio::time::timeout(SOON, read)
        .await
        .expect("something happens")
}

async fn message(socket: &mut TcpStream, noise: &mut Browser) -> Option<Value> {
    let mut reader = ControlReader::new(MAX_CONTROL_DOWN);
    loop {
        let record = noise.read(&hear(socket).await?).unwrap();
        let record = Record::decode(&record).unwrap();
        if let Some(json) = reader.push(&record).unwrap() {
            return Some(serde_json::from_slice(&json).unwrap());
        }
    }
}

async fn comes_in(at: SocketAddr) -> (TcpStream, Browser) {
    let (mut socket, mut noise) = (TcpStream::connect(at).await.unwrap(), paired());
    send(&mut socket, &noise.write(b"")).await;
    noise
        .read(&hear(&mut socket).await.expect("an answer"))
        .unwrap();
    let hello = json!({"type": "hello", "id": 1, "client": "0.1.0"}).to_string();
    for record in control_records(hello.as_bytes()) {
        send(&mut socket, &noise.write(&record.encode())).await;
    }
    assert_eq!(
        message(&mut socket, &mut noise).await.unwrap()["type"],
        "welcome"
    );
    assert_eq!(
        message(&mut socket, &mut noise).await.unwrap()["type"],
        "state"
    );
    (socket, noise)
}

/// N-1, N-3, N-6, AC-1, AC-4.
#[tokio::test]
async fn a_paired_phone_is_told_of_it_comes_straight_and_is_cut_off() {
    let (home, service) = (home(), Arc::new(Service::default()));
    assert!(home.access.near().is_none());
    listens(&home, &service, HERE);
    let at = place(&home).await;
    // Over the server it hears where; and there it need not hear it again.
    let mut far = join(&home, &service, known());
    let first = far.noise.write(b"");
    far.raw(first);
    let reply = far.frame().await.unwrap();
    far.noise.read(&reply).unwrap();
    far.say(&json!({"type": "hello", "id": 1, "client": "0.1.0"}));
    let told = far.next().await;
    assert_eq!(
        told["near"],
        json!({"address": "127.0.0.1", "port": at.port()})
    );

    let (mut socket, mut noise) = comes_in(at).await;
    assert!(home.access.connected().iter().any(|one| one.near));
    home.access.set_near(false).unwrap();
    assert_eq!(
        message(&mut socket, &mut noise).await.unwrap()["type"],
        "bye"
    );
    assert!(hear(&mut socket).await.is_none());
    assert!(home.access.near().is_none());

    home.access.set_near(true).unwrap();
    let (mut socket, mut noise) = comes_in(place(&home).await).await;
    let id = home.access.browsers()[0].id.clone();
    home.access.forget(&id).1.unwrap();
    assert_eq!(
        message(&mut socket, &mut noise).await.unwrap()["type"],
        "bye"
    );
    // Remote access takes it along, and does not bring it back.
    home.access.set_on(false).unwrap();
    home.access.set_on(true).unwrap();
    assert!(!home.access.is_near_on());
}

/// N-4, AC-2: whoever may not come in hears nothing at all.
#[tokio::test]
async fn nobody_else_gets_a_word() {
    let (home, service) = (home(), Arc::new(Service::default()));
    listens(&home, &service, HERE);
    let at = place(&home).await;
    let own = example_key("browser_static");
    let psk = [7; 32];
    let pairs = Browser::pair(&own, &psk, &prologue(Purpose::Pair, DEVICE));
    for (what, mut noise) in [
        (
            "a key that is not paired",
            phone(Purpose::ConnectNear, [9; 32]),
        ),
        ("a handshake of the other way", phone(Purpose::Connect, own)),
        ("a pairing", pairs),
    ] {
        let mut socket = TcpStream::connect(at).await.unwrap();
        send(&mut socket, &noise.write(b"")).await;
        assert!(hear(&mut socket).await.is_none(), "{what}");
    }
    let mut socket = TcpStream::connect(at).await.unwrap();
    socket.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
    assert!(hear(&mut socket).await.is_none());

    // A handshake that was heard and is sent again leads to an answer, and to nothing else.
    let mut noise = paired();
    let first = noise.write(b"");
    for _ in 0..2 {
        let mut socket = TcpStream::connect(at).await.unwrap();
        send(&mut socket, &first).await;
        assert!(hear(&mut socket).await.is_some());
        send(&mut socket, &[3; 40]).await;
        assert!(hear(&mut socket).await.is_none());
    }
    assert!(home.access.connected().is_empty() && service.calls().is_empty());
}

/// §4, AC-6: who finds the port takes nothing from the way over the server.
#[tokio::test]
async fn the_limits_hold_and_are_its_own() {
    let (home, service) = (home(), Arc::new(Service::default()));
    listens(&home, &service, HERE);
    let at = place(&home).await;
    let mut waiting = Vec::new();
    for _ in 0..2 {
        waiting.push(TcpStream::connect(at).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut third = TcpStream::connect(at).await.unwrap();
    assert!(hear(&mut third).await.is_none(), "two are unknown already");
    drop(waiting);
    tokio::time::sleep(Duration::from_millis(200)).await;
    for _ in 0..40 {
        let mut socket = TcpStream::connect(at).await.unwrap();
        let _ = socket.write_all(&[0; 4]).await;
        assert!(hear(&mut socket).await.is_none());
    }
    let mut noise = paired();
    let mut socket = TcpStream::connect(at).await.unwrap();
    send(&mut socket, &noise.write(b"")).await;
    assert!(
        hear(&mut socket).await.is_none(),
        "too many within a minute"
    );
    join(&home, &service, known()).connect().await;
}

/// N-2.
#[tokio::test]
async fn an_address_from_elsewhere_is_closed_unheard() {
    let (home, service) = (home(), Arc::new(Service::default()));
    listens(&home, &service, NOBODY);
    let mut socket = TcpStream::connect(place(&home).await).await.unwrap();
    let mut noise = paired();
    let frame = noise.write(b"");
    let length = u32::try_from(frame.len()).unwrap().to_be_bytes();
    let _ = socket.write_all(&[&length[..], &frame].concat()).await;
    assert!(hear(&mut socket).await.is_none());
}
