//! Remote access through the real local service (`remote-1`), against a stand-in for the relay
//! that this test plays itself: it calls the service to streams and is the browser at their
//! other end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use support::*;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use weavr_cli::remote_access::noise::DeviceKey;
use weavr_protocol::RELAY_ACCOUNT;
use weavr_protocol::remote::{FrameKind, Purpose, Record, SUBPROTOCOL, prologue};

const ACCOUNT: &str = "acc_0102030405060708090a0b0c";
const DEVICE: &str = "dev_1112131415161718191a1b1c";
const STREAM: &str = "rst_3132333435363738393a3b3c";
/// A stream the relay does not know, or no longer.
const USED: &str = "rst_ffffffffffffffffffffffff";
const SOON: Duration = Duration::from_secs(20);
/// Private keys of nobody.
const COMPUTER: [u8; 32] = [7; 32];
const BROWSER: [u8; 32] = [9; 32];

type Socket = WebSocketStream<TcpStream>;

/// A connection the service opened: its path, credential and subprotocol, and the socket.
struct Joined {
    path: String,
    bearer: String,
    subprotocol: Option<String>,
    socket: Socket,
}

struct Relay {
    server: String,
    joined: mpsc::UnboundedReceiver<Joined>,
    /// How often [`USED`] was tried.
    refused: Arc<AtomicUsize>,
}

impl Relay {
    async fn start() -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let (tx, joined) = mpsc::unbounded_channel();
        let refused = Arc::new(AtomicUsize::new(0));
        let times = Arc::clone(&refused);
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let mut asked = (String::new(), String::new(), None);
                #[allow(clippy::result_large_err)] // The library's own type.
                let answer = |request: &Request, mut response: Response| {
                    let header = |name: &str| {
                        let value = request.headers().get(name)?;
                        value.to_str().ok().map(str::to_owned)
                    };
                    let subprotocol = header("sec-websocket-protocol");
                    if subprotocol.is_some() {
                        response
                            .headers_mut()
                            .insert("sec-websocket-protocol", SUBPROTOCOL.parse().unwrap());
                    }
                    if request.uri().path().ends_with(USED) {
                        let mut refusal = ErrorResponse::new(None);
                        *refusal.status_mut() = StatusCode::NOT_FOUND;
                        refused.fetch_add(1, Ordering::SeqCst);
                        return Err(refusal);
                    }
                    asked = (
                        request.uri().path().to_owned(),
                        header("authorization").unwrap_or_default(),
                        subprotocol,
                    );
                    Ok::<_, ErrorResponse>(response)
                };
                let Ok(socket) = tokio_tungstenite::accept_hdr_async(tcp, answer).await else {
                    continue;
                };
                let (path, bearer, subprotocol) = asked;
                let _ = tx.send(Joined {
                    path,
                    bearer,
                    subprotocol,
                    socket,
                });
            }
        });
        Relay {
            server,
            joined,
            refused: times,
        }
    }

    async fn next(&mut self) -> Joined {
        let next = tokio::time::timeout(SOON, self.joined.recv()).await;
        next.expect("the service connects").unwrap()
    }

    /// Accepts the service's link; its greeting and the open link.
    async fn link(&mut self) -> (Value, Socket) {
        let mut joined = self.next().await;
        assert_eq!(joined.path, "/link");
        assert_eq!(joined.bearer, "Bearer kimlik");
        let hello = text_of(&mut joined.socket).await;
        say(&mut joined.socket, "welcome", RELAY_ACCOUNT, json!({})).await;
        (hello, joined.socket)
    }
}

/// The next envelope on the link that is not a listing of shared sessions.
async fn text_of(socket: &mut Socket) -> Value {
    loop {
        let next = tokio::time::timeout(SOON, socket.next()).await;
        if let Message::Text(text) = next.expect("the service answers").unwrap().unwrap() {
            let envelope: Value = serde_json::from_str(text.as_str()).unwrap();
            if envelope["type"] != "sessions" {
                return envelope;
            }
        }
    }
}

async fn say(socket: &mut Socket, kind: &str, from: &str, body: Value) {
    let envelope = json!({"version": 1, "type": kind, "message_id": "msg_1",
        "sent_at": "2026-12-22T10:00:00Z", "sender_account_id": from, "body": body});
    let text = Message::text(envelope.to_string());
    socket.send(text).await.unwrap();
}

async fn call(link: &mut Socket, from: &str, stream: &str) {
    let body = json!({"stream_id": stream, "expires_in_secs": 15});
    say(link, "remote_open", from, body).await;
}

/// A computer that is logged in at `server`, with one paired browser.
fn computer(server: &str, on: bool) -> TestHome {
    let home = TestHome::new();
    let write = |name: &str, text: String| std::fs::write(home.path().join(name), text).unwrap();
    let account = json!({"server": server, "account_id": ACCOUNT, "login": "elif",
        "device_id": DEVICE, "device_name": "Masaustu"});
    write("account.json", account.to_string());
    write("credential.test", "kimlik".into());
    let hex = |key: [u8; 32]| key.map(|b| format!("{b:02x}")).concat();
    write("credential.test.remote", hex(COMPUTER));
    let browser = DeviceKey::from_private(BROWSER).unwrap().public();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let paired = json!({"on": on, "owner": {"server": server, "account_id": ACCOUNT,
        "device_id": DEVICE}, "browsers": [{"id": "brw_1", "public_key": hex(browser),
        "label": "Chrome", "paired_at": now, "last_used_at": now}]});
    write("remote.json", paired.to_string());
    let status = weavr(&home, &["status"]);
    assert!(status.status.success(), "{}", text(&status.stderr));
    home
}

/// The whole way from the relay's call to the computer's answer. No marker can be shown yet, so
/// the browser gets no further than being told that (AC-10).
#[tokio::test(flavor = "multi_thread")]
async fn a_called_computer_joins_and_without_a_marker_shows_nothing() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (hello, mut link) = relay.link().await;
    assert_eq!(hello["body"]["features"], json!(["remote.1"]));
    assert_eq!(connections(&home).len(), 1, "the link and nothing else");

    // Another account cannot call, and what is no stream's id is not made part of an address.
    call(&mut link, "acc_ffffffffffffffffffffffff", STREAM).await;
    call(&mut link, RELAY_ACCOUNT, "rst_../../api/devices").await;
    call(&mut link, RELAY_ACCOUNT, USED).await;
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let mut stream = relay.next().await;
    assert_eq!(stream.path, format!("/link/remote/{STREAM}"));
    assert_eq!(stream.bearer, "Bearer kimlik");
    assert_eq!(stream.subprotocol.as_deref(), Some(SUBPROTOCOL));

    let device = DeviceKey::from_private(COMPUTER).unwrap().public();
    let about = prologue(Purpose::Connect, ACCOUNT, DEVICE);
    let mut noise = snow::Builder::new("Noise_IK_25519_AESGCM_SHA256".parse().unwrap())
        .prologue(&about)
        .unwrap()
        .local_private_key(&BROWSER)
        .unwrap()
        .remote_public_key(&device)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut out = [0u8; 1024];
    let n = noise.write_message(&[], &mut out).unwrap();
    let first = [&[FrameKind::Connect as u8], &out[..n]].concat();
    stream.socket.send(Message::binary(first)).await.unwrap();
    let reply = binary(&mut stream.socket).await;
    noise.read_message(&reply[1..], &mut out).unwrap();
    let mut noise = noise.into_transport_mode().unwrap();
    let greeting = json!({"type": "hello", "id": 1, "client": "test"});
    let greeting = Record::Control(greeting.to_string().into_bytes()).encode();
    let n = noise.write_message(&greeting, &mut out).unwrap();
    let second = [&[FrameKind::Transport as u8], &out[..n]].concat();
    stream.socket.send(Message::binary(second)).await.unwrap();

    let bye = binary(&mut stream.socket).await;
    let n = noise.read_message(&bye[1..], &mut out).unwrap();
    let Ok(Record::Control(json)) = Record::decode(&out[..n]) else {
        panic!("a message");
    };
    let bye: Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(bye, json!({"type": "bye", "reason": "no_sign"}));
    let closed = tokio::time::timeout(SOON, stream.socket.next()).await;
    let Ok(Some(Ok(Message::Close(Some(frame))))) = closed else {
        panic!("closed with a code");
    };
    assert_eq!(u16::from(frame.code), 4005);
    assert!(relay.joined.try_recv().is_err(), "one call, one stream");
    assert_eq!(relay.refused.load(Ordering::SeqCst), 1, "not tried again");
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(!log.contains("kimlik") && !log.contains("0707070707"));
}

async fn binary(socket: &mut Socket) -> Vec<u8> {
    let next = tokio::time::timeout(SOON, socket.next()).await;
    match next.expect("the service answers").unwrap().unwrap() {
        Message::Binary(frame) => frame.into(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_a_computer_with_remote_access_off_refuses_every_call() {
    let mut relay = Relay::start().await;
    let _home = computer(&relay.server, false);
    let (_, mut link) = relay.link().await;
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let refusal = text_of(&mut link).await;
    assert_eq!(refusal["type"], "remote_refuse");
    let expected = json!({"stream_id": STREAM, "reason": "remote_off"});
    assert_eq!(refusal["body"], expected);
    assert!(relay.joined.try_recv().is_err(), "it joined nothing");
}

/// The relay no longer accepts this computer: the pairings and the key go, and the service
/// does not write them again from its own copy (AC-22).
#[tokio::test(flavor = "multi_thread")]
async fn ac_22_a_removed_computer_forgets_its_browsers_and_its_key() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let gone = json!({"code": "unauthenticated"});
    say(&mut link, "error", RELAY_ACCOUNT, gone).await;
    let key = home.path().join("credential.test.remote");
    assert!(wait_until(SOON, || !key.exists()));
    let kept = || std::fs::read_to_string(home.path().join("remote.json")).unwrap_or_default();
    assert!(wait_until(SOON, || !kept().contains("brw_1")));
    let out = weavr(&home, &["logout"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!kept().contains("brw_1") && !key.exists());
}

/// Every connection of the service's process, as the system lists them.
fn connections(home: &TestHome) -> Vec<String> {
    let pid = home.daemon_pid().to_string();
    let table = std::process::Command::new("netstat").arg("-ano").output();
    let own = |line: &&str| line.split_whitespace().last() == Some(pid.as_str());
    let table = text(&table.unwrap().stdout);
    table.lines().filter(own).map(str::to_owned).collect()
}

/// Without an account the service opens no connection at all, whatever `remote.json` says.
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_without_an_account_nothing_connects_out() {
    let home = TestHome::new();
    let on = json!({"on": true, "browsers": []}).to_string();
    std::fs::write(home.path().join("remote.json"), on).unwrap();
    home.start_shell("yerel", None);
    std::thread::sleep(Duration::from_secs(3));
    let open = connections(&home);
    assert!(open.is_empty(), "{open:?}");
}
