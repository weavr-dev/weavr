//! A stand-in for the relay that the test plays itself, and the paired browser at the other end
//! of the streams to which it calls the service.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::support::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use weavr_core::remote_access::noise::DeviceKey;
use weavr_protocol::RELAY_ACCOUNT;
use weavr_protocol::remote::{
    ControlReader, FrameKind, MAX_CONTROL_DOWN, Purpose, Record, SUBPROTOCOL, prologue,
};

pub const ACCOUNT: &str = "acc_0102030405060708090a0b0c";
pub const DEVICE: &str = "dev_1112131415161718191a1b1c";
pub const STREAM: &str = "rst_3132333435363738393a3b3c";
/// A stream the relay does not know, or no longer.
pub const USED: &str = "rst_ffffffffffffffffffffffff";
pub const SOON: Duration = Duration::from_secs(20);
/// Private keys of nobody.
pub const COMPUTER: [u8; 32] = [7; 32];
pub const BROWSER: [u8; 32] = [9; 32];

pub type Socket = WebSocketStream<TcpStream>;

/// A connection the service opened: its path, credential and subprotocol, and the socket.
pub struct Joined {
    pub path: String,
    pub bearer: String,
    pub subprotocol: Option<String>,
    pub socket: Socket,
}

pub struct Relay {
    pub server: String,
    pub joined: mpsc::UnboundedReceiver<Joined>,
    /// How often [`USED`] was tried.
    pub refused: Arc<AtomicUsize>,
    /// The ids of the grants that stand, for whoever asks `/api/grants`.
    pub grants: Arc<Mutex<Vec<String>>>,
}

impl Relay {
    pub async fn start() -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let (tx, joined) = mpsc::unbounded_channel();
        let refused = Arc::new(AtomicUsize::new(0));
        let times = Arc::clone(&refused);
        let grants = Arc::new(Mutex::new(Vec::new()));
        let given = Arc::clone(&grants);
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = listener.accept().await {
                let mut start = [0u8; 256];
                let n = tcp.peek(&mut start).await.unwrap_or_default();
                let start = String::from_utf8_lossy(&start[..n]);
                let path = start.split(' ').nth(1).unwrap_or_default().to_owned();
                let member = |login: &str| {
                    json!({"account_id": format!("acc_{login}"),
                    "login": login, "role": "member"})
                };
                let answer = match &*path {
                    "/api/teams" => {
                        Some(json!([{"id": "team_1", "name": "Shop", "role": "owner"}]))
                    }
                    "/api/teams/team_1/members" => Some(json!([
                        {"account_id": ACCOUNT, "login": "can", "role": "owner"},
                        member("elif"), member("deniz")])),
                    path if path.starts_with("/api/grants") => {
                        let given: Vec<String> = given.lock().unwrap().clone();
                        let given: Vec<_> = given.iter().map(|id| json!({"id": id})).collect();
                        Some(json!({ "given": given }))
                    }
                    _ => None,
                };
                if let Some(body) = answer {
                    let body = body.to_string();
                    let head =
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
                    let answer = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                    let mut asked = vec![0u8; 8192];
                    let _ = tcp.read(&mut asked).await;
                    let _ = tcp.write_all(answer.as_bytes()).await;
                    continue;
                }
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
            grants,
        }
    }

    pub async fn next(&mut self) -> Joined {
        let next = tokio::time::timeout(SOON, self.joined.recv()).await;
        next.expect("the service connects").unwrap()
    }

    /// Accepts the service's link; its greeting and the open link.
    pub async fn link(&mut self) -> (Value, Socket) {
        let mut joined = self.next().await;
        assert_eq!(joined.path, "/link");
        assert_eq!(joined.bearer, "Bearer kimlik");
        let hello = text_of(&mut joined.socket).await;
        say(&mut joined.socket, "welcome", RELAY_ACCOUNT, json!({})).await;
        (hello, joined.socket)
    }

    /// The same as a relay that can do `features`.
    pub async fn link_with(&mut self, features: &[&str]) -> Socket {
        let mut socket = self.next().await.socket;
        assert_eq!(text_of(&mut socket).await["type"], "hello");
        let body = json!({"version": 1, "server_time": "2026-12-28T10:00:00Z",
            "account_id": ACCOUNT, "device_id": DEVICE, "features": features});
        say(&mut socket, "welcome", RELAY_ACCOUNT, body).await;
        socket
    }
}

/// The next envelope on the link that is not a listing of shared sessions.
pub async fn text_of(socket: &mut Socket) -> Value {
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

pub async fn say(socket: &mut Socket, kind: &str, from: &str, body: Value) {
    let envelope = json!({"version": 1, "type": kind, "message_id": "msg_1",
        "sent_at": "2026-12-22T10:00:00Z", "sender_account_id": from, "body": body});
    let text = Message::text(envelope.to_string());
    socket.send(text).await.unwrap();
}

pub async fn call(link: &mut Socket, from: &str, stream: &str) {
    let body = json!({"stream_id": stream, "expires_in_secs": 15});
    say(link, "remote_open", from, body).await;
}

/// A computer that is logged in at `server`, as it is right after `weavr login`.
pub fn new_computer(server: &str) -> TestHome {
    let home = TestHome::new();
    let write = |name: &str, text: String| std::fs::write(home.path().join(name), text).unwrap();
    let account = json!({"server": server, "account_id": ACCOUNT, "login": "elif",
        "device_id": DEVICE, "device_name": "Masaustu"});
    write("account.json", account.to_string());
    write("credential.test", "kimlik".into());
    home
}

/// The same, with its service running.
pub fn computer(server: &str, on: bool) -> TestHome {
    let home = paired_computer(server, on);
    let status = weavr(&home, &["status"]);
    assert!(status.status.success(), "{}", text(&status.stderr));
    home
}

/// A computer that is logged in at `server`, with one paired browser.
pub fn paired_computer(server: &str, on: bool) -> TestHome {
    let home = new_computer(server);
    let write = |name: &str, text: String| std::fs::write(home.path().join(name), text).unwrap();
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
    home
}

/// The paired browser on a stream.
pub struct Page {
    pub socket: Socket,
    pub noise: snow::TransportState,
    pub reader: ControlReader,
    pub id: u32,
}

impl Page {
    /// Up to its `hello`.
    pub async fn open(mut stream: Joined) -> Page {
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
        let mut page = Page {
            socket: stream.socket,
            noise: noise.into_transport_mode().unwrap(),
            reader: ControlReader::new(MAX_CONTROL_DOWN),
            id: 0,
        };
        page.ask(json!({"type": "hello", "client": "test"})).await;
        page
    }

    pub async fn record(&mut self, record: Record) {
        let mut out = vec![0u8; 40_000];
        let n = self.noise.write_message(&record.encode(), &mut out);
        let frame = [&[FrameKind::Transport as u8], &out[..n.unwrap()]].concat();
        self.socket.send(Message::binary(frame)).await.unwrap();
    }

    pub async fn ask(&mut self, mut message: Value) {
        self.id += 1;
        message["id"] = json!(self.id);
        self.record(Record::Control(message.to_string().into_bytes()))
            .await;
    }

    /// The next message; what terminals show is passed over.
    pub async fn next(&mut self) -> Value {
        loop {
            let frame = binary(&mut self.socket).await;
            let mut out = vec![0u8; 40_000];
            let n = self.noise.read_message(&frame[1..], &mut out).unwrap();
            let record = Record::decode(&out[..n]).unwrap();
            if let Some(json) = self.reader.push(&record).unwrap() {
                return serde_json::from_slice(&json).unwrap();
            }
        }
    }

    pub async fn until(&mut self, kind: &str) -> Value {
        loop {
            let message = self.next().await;
            if message["type"] == kind {
                return message;
            }
            assert_ne!(message["type"], "bye", "{message}");
        }
    }

    /// Types in the session, which then shows it.
    pub async fn types(&mut self, session: &str) {
        self.ask(json!({"type": "attach", "view": 1, "session_id": session}))
            .await;
        self.until("attached").await;
        let bytes = b"echo uzaktan\r".to_vec();
        self.record(Record::Input { view: 1, bytes }).await;
    }
}

/// Calls the computer to a new stream, on which the paired browser connects.
pub async fn browser(relay: &mut Relay, link: &mut Socket, number: u32) -> Page {
    call(link, RELAY_ACCOUNT, &format!("rst_{number:024x}")).await;
    Page::open(relay.next().await).await
}

pub async fn binary(socket: &mut Socket) -> Vec<u8> {
    let next = tokio::time::timeout(SOON, socket.next()).await;
    match next.expect("the service answers").unwrap().unwrap() {
        Message::Binary(frame) => frame.into(),
        other => panic!("{other:?}"),
    }
}
