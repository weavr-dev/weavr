//! Remote access through the real local service (`remote-1`), against a stand-in for the relay
//! that this test plays itself: it calls the service to streams and is the browser at their
//! other end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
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
use weavr_cli::remote_access::noise::{DeviceKey, psk_from_code};
use weavr_protocol::RELAY_ACCOUNT;
use weavr_protocol::remote::{
    ControlReader, FrameKind, MAX_CONTROL_DOWN, Purpose, Record, SUBPROTOCOL, parse_pair_code,
    prologue,
};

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

/// A computer that is logged in at `server`, as it is right after `weavr login`.
fn new_computer(server: &str) -> TestHome {
    let home = TestHome::new();
    let write = |name: &str, text: String| std::fs::write(home.path().join(name), text).unwrap();
    let account = json!({"server": server, "account_id": ACCOUNT, "login": "elif",
        "device_id": DEVICE, "device_name": "Masaustu"});
    write("account.json", account.to_string());
    write("credential.test", "kimlik".into());
    home
}

/// A computer that is logged in at `server`, with one paired browser.
fn computer(server: &str, on: bool) -> TestHome {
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
    let status = weavr(&home, &["status"]);
    assert!(status.status.success(), "{}", text(&status.stderr));
    home
}

/// The whole way from the relay's call to the computer's answer. Nothing shows the marker, so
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
    let stream = relay.next().await;
    assert_eq!(stream.path, format!("/link/remote/{STREAM}"));
    assert_eq!(stream.bearer, "Bearer kimlik");
    assert_eq!(stream.subprotocol.as_deref(), Some(SUBPROTOCOL));

    let mut page = Page::open(stream).await;
    assert_eq!(
        page.next().await,
        json!({"type": "bye", "reason": "no_sign"})
    );
    let closed = tokio::time::timeout(SOON, page.socket.next()).await;
    let Ok(Some(Ok(Message::Close(Some(frame))))) = closed else {
        panic!("closed with a code");
    };
    assert_eq!(u16::from(frame.code), 4005);
    assert!(relay.joined.try_recv().is_err(), "one call, one stream");
    assert_eq!(relay.refused.load(Ordering::SeqCst), 1, "not tried again");
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(!log.contains("kimlik") && !log.contains("0707070707"));
    assert!(
        log.contains(STREAM) && !log.contains("api/devices"),
        "{log}"
    );
}

/// The paired browser on a stream.
struct Page {
    socket: Socket,
    noise: snow::TransportState,
    reader: ControlReader,
    id: u32,
}

impl Page {
    /// Up to its `hello`.
    async fn open(mut stream: Joined) -> Page {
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

    async fn record(&mut self, record: Record) {
        let mut out = vec![0u8; 40_000];
        let n = self.noise.write_message(&record.encode(), &mut out);
        let frame = [&[FrameKind::Transport as u8], &out[..n.unwrap()]].concat();
        self.socket.send(Message::binary(frame)).await.unwrap();
    }

    async fn ask(&mut self, mut message: Value) {
        self.id += 1;
        message["id"] = json!(self.id);
        self.record(Record::Control(message.to_string().into_bytes()))
            .await;
    }

    /// The next message; what terminals show is passed over.
    async fn next(&mut self) -> Value {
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

    async fn until(&mut self, kind: &str) -> Value {
        loop {
            let message = self.next().await;
            if message["type"] == kind {
                return message;
            }
            assert_ne!(message["type"], "bye", "{message}");
        }
    }

    /// Types in the session, which then shows it.
    async fn types(&mut self, session: &str) {
        self.ask(json!({"type": "attach", "view": 1, "session_id": session}))
            .await;
        self.until("attached").await;
        let bytes = b"echo uzaktan\r".to_vec();
        self.record(Record::Input { view: 1, bytes }).await;
    }
}

/// Calls the computer to a new stream, on which the paired browser connects.
async fn browser(relay: &mut Relay, link: &mut Socket, number: u32) -> Page {
    call(link, RELAY_ACCOUNT, &format!("rst_{number:024x}")).await;
    Page::open(relay.next().await).await
}

/// How many bells are in `output` so far; those that end a window's title do not count.
fn bells(output: &mut tokio::sync::broadcast::Receiver<Arc<[u8]>>, seen: &mut Vec<u8>) -> usize {
    while let Ok(bytes) = output.try_recv() {
        seen.extend_from_slice(&bytes);
    }
    let text = String::from_utf8_lossy(seen);
    let mut parts = text.split("\x1b]");
    let first = parts.next().unwrap_or_default().matches('\x07').count();
    let after = |part: &str| part.matches('\x07').count().saturating_sub(1);
    first + parts.map(after).sum::<usize>()
}

/// Until the service knows of no connected browser.
fn nobody_connected(home: &TestHome) {
    let left = || json(home, &["remote", "--json"])["connected"] == json!([]);
    assert!(wait_until(SOON, left));
}

/// The list of what may go on belongs to the browser and not to its connection.
#[tokio::test(flavor = "multi_thread")]
async fn off_names_the_terminals_the_browser_typed_in() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let _surface = Surface::new(&home).await;
    let said = ok(&home, &["remote", "off"]);
    assert!(!said.contains("compromised"), "nobody was here: {said}");
    ok(&home, &["remote", "on"]);

    let session = home.start_shell("derleme", None);
    home.start_shell("dokunulmadi", None);
    let mut page = browser(&mut relay, &mut link, 1).await;
    page.until("state").await;
    page.types(&session).await;
    // Requests are answered in order: what was typed was taken by now.
    page.ask(json!({"type": "rename", "session_id": session, "name": "testler"}))
        .await;
    page.until("ok").await;
    drop(page);
    let mut again = browser(&mut relay, &mut link, 2).await;
    again.until("state").await;
    // The second time as after a cut that nobody read.
    for _ in 0..2 {
        let said = ok(&home, &["remote", "off"]);
        assert!(said.contains("may still be running"), "{said}");
        assert!(said.contains("treat this computer as compromised"));
        assert!(
            said.contains("testler") && !said.contains("dokunulmadi"),
            "{said}"
        );
    }
    ok(&home, &["remote", "on"]);
    let said = ok(&home, &["remote", "off"]);
    assert!(!said.contains("running"), "nobody was here since: {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn forget_names_the_running_terminals_of_a_browser_that_left() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let _surface = Surface::new(&home).await;
    let running = home.start_shell("derleme", None);
    let ended = home.start_shell("bitti", None);
    for (number, session) in [(1, &running), (2, &ended)] {
        let mut page = browser(&mut relay, &mut link, number).await;
        page.until("state").await;
        page.types(session).await;
        page.ask(json!({"type": "detach", "view": 1})).await;
        let name = json!({"type": "rename", "session_id": session, "name": format!("is-{number}")});
        page.ask(name).await;
        page.until("ok").await;
    }
    ok(&home, &["session", "terminate", &ended, "--yes"]);
    nobody_connected(&home);
    let said = ok(&home, &["remote", "forget", "brw_1"]);
    assert!(said.contains("may still be running"), "{said}");
    assert!(said.contains("is-1") && !said.contains("is-2"), "{said}");
    assert!(said.contains("treat this computer as compromised"));
    assert!(!said.contains("code"), "no promise about coming back");
}

/// A warning, so also with the sounds turned off; a bad line does not ring again.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_interface_rings_once_when_a_browser_comes() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    std::fs::write(home.path().join("settings.json"), r#"{"quiet":true}"#).unwrap();
    let work = home.path().join("proje");
    std::fs::create_dir_all(&work).unwrap();
    let open = ["workspace", "open", &work.display().to_string()];
    let view = screen::run_in_terminal(&home, home.path(), &open, &[]);
    let mut output = view.subscribe();
    let mut seen = Vec::new();
    let shows = |text: &str| {
        let seen = wait_until(SOON, || view.screen_text().contains(text));
        assert!(seen, "{text}:\n{}", view.screen_text());
    };
    shows("1 running");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(bells(&mut output, &mut seen), 0);
    for number in 1..=2 {
        let mut page = browser(&mut relay, &mut link, number).await;
        page.until("state").await;
        shows("● Browser connected");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(bells(&mut output, &mut seen), 1, "connection {number}");
        drop(page);
        nobody_connected(&home);
    }
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(SOON).is_some());
}

/// Says that it shows the marker, as an open interface does, until it is dropped.
struct Surface(tokio::task::JoinHandle<()>);

impl Surface {
    async fn new(home: &TestHome) -> Surface {
        let paths = weavr_cli::paths::StatePaths::at(home.path());
        let mut conn = weavr_cli::ipc::connect(&paths).await.unwrap();
        Surface(tokio::spawn(async move {
            loop {
                let request = weavr_cli::ipc::Request::RemoteStatus {
                    shows_sign: true,
                    window: false,
                };
                let reply = conn.call(request).await.unwrap();
                assert!(matches!(reply, weavr_cli::ipc::Response::Remote(_)));
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }))
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// AC-10, D-5: a browser is let in while a surface shows it, and goes when none does.
#[tokio::test(flavor = "multi_thread")]
async fn ac_10_a_browser_stays_only_while_a_surface_shows_the_marker() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let surface = Surface::new(&home).await;
    let mut page = browser(&mut relay, &mut link, 1).await;
    assert_eq!(page.next().await["type"], "welcome");
    page.until("state").await;
    let connected = json(&home, &["remote", "--json"])["connected"].clone();
    assert_eq!(connected[0]["label"], "Chrome");
    let start = std::time::Instant::now();
    drop(surface);
    loop {
        let message = page.next().await;
        if message["type"] == "bye" {
            assert_eq!(message["reason"], "no_sign");
            break;
        }
    }
    let took = start.elapsed().as_secs_f32();
    assert!((3.0..9.0).contains(&took), "{took} s");
}

/// OQ-19: what runs in a session is no surface, whatever it says. It cannot call the marker's
/// window either.
#[tokio::test(flavor = "multi_thread")]
async fn ac_10_a_program_in_a_session_cannot_stand_for_the_marker() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let exe = env!("CARGO_BIN_EXE_weavr");
    let again = format!("for /l %i in (1,1,50) do @{exe} remote sign");
    let start = [
        "session", "start", "--json", "--", "cmd.exe", "/d", "/c", &again,
    ];
    json(&home, &start);
    let asked = || {
        let log = std::fs::read_to_string(home.path().join("daemon.log"));
        log.unwrap_or_default().contains("refused_from_session")
    };
    assert!(wait_until(SOON, asked), "the window was tried");
    for number in 1..=3 {
        let mut page = browser(&mut relay, &mut link, number).await;
        assert_eq!(
            page.next().await,
            json!({"type": "bye", "reason": "no_sign"})
        );
    }
}

/// §3.1 items 4 to 7: the window shows who is connected, and its key cuts.
#[tokio::test(flavor = "multi_thread")]
async fn ac_10_the_window_shows_the_browser_and_its_key_cuts() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let session = home.start_shell("derleme", None);
    let window = screen::run_in_terminal(&home, home.path(), &["remote", "sign"], &[]);
    let (mut output, mut seen) = (window.subscribe(), Vec::new());
    let shows = |text: &str| {
        let words = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let seen = wait_until(SOON, || words(window.screen_text()).contains(text));
        assert!(seen, "{text}:\n{}", window.screen_text());
    };
    shows("No browser is connected");
    assert_eq!(bells(&mut output, &mut seen), 1, "it rings when it opens");
    let mut page = browser(&mut relay, &mut link, 1).await;
    assert_eq!(page.next().await["type"], "welcome");
    shows("● Browser connected Chrome · for less than a minute");
    page.types(&session).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    window.write_input(b"k").unwrap();
    shows("may still be running. To stop it, end these terminals: derleme");
    loop {
        let message = page.next().await;
        if message["type"] == "bye" {
            assert_eq!(message["reason"], "ended_by_owner");
            break;
        }
    }
    assert_eq!(json(&home, &["remote", "--json"])["on"], false);
    // Turned on again, the window leaves: closing it later must not turn that off.
    ok(&home, &["remote", "on"]);
    let ended = window.wait_exit(SOON);
    let planned = weavr_session::ProcessStatus::Exited { code: Some(0) };
    assert_eq!(ended, Some(planned));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_window_leaves_when_an_interface_opens() {
    let relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let window = screen::run_in_terminal(&home, home.path(), &["remote", "sign"], &[]);
    let shown = || window.screen_text().contains("No browser is connected");
    assert!(wait_until(SOON, shown), "{}", window.screen_text());
    let _surface = Surface::new(&home).await;
    let planned = weavr_session::ProcessStatus::Exited { code: Some(0) };
    assert_eq!(window.wait_exit(SOON), Some(planned));
    assert_eq!(
        json(&home, &["remote", "--json"])["on"],
        true,
        "nothing cut"
    );
}

/// The interface itself: it counts as the marker, shows it, and its key cuts.
#[tokio::test(flavor = "multi_thread")]
async fn ac_10_the_open_interface_shows_the_browser_and_its_key_cuts() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let work = home.path().join("proje");
    std::fs::create_dir_all(&work).unwrap();
    let open = ["workspace", "open", &work.display().to_string()];
    let credential = home.path().join("credential.test").display().to_string();
    let env = [("WEAVR_CREDENTIAL_FILE", credential.as_str())];
    let view = screen::run_in_terminal(&home, home.path(), &open, &env);
    let shows = |text: &str| {
        let seen = wait_until(SOON, || view.screen_text().contains(text));
        assert!(seen, "{text}:\n{}", view.screen_text());
    };
    shows("1 running");
    // It says so once a second.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mut page = browser(&mut relay, &mut link, 1).await;
    assert_eq!(page.next().await["type"], "welcome");
    shows("● Browser connected  Chrome");
    let session = home.sessions_json()[0]["id"].as_str().unwrap().to_owned();
    page.types(&session).await;
    page.ask(json!({"type": "resize", "view": 1, "cols": 45, "rows": 20}))
        .await;
    shows("size from the browser");
    view.write_input(b"\x02k").unwrap();
    shows("may still be running");
    loop {
        let message = page.next().await;
        if message["type"] == "bye" {
            assert_eq!(message["reason"], "ended_by_owner");
            break;
        }
    }
    assert!(!view.screen_text().contains("size from the browser"));
    assert_eq!(json(&home, &["remote", "--json"])["on"], false);
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(SOON).is_some());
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

/// Runs `weavr` with `args` as a program in a Weavr session would; its exit code.
fn from_a_session(home: &TestHome, args: &[&str]) -> i64 {
    let exe = env!("CARGO_BIN_EXE_weavr");
    let start = ["session", "start", "--json", "--", exe];
    let id = json(home, &[&start, args].concat())["id"].clone();
    let state = || {
        let sessions = home.sessions_json();
        sessions.into_iter().find(|s| s["id"] == id).unwrap()
    };
    assert!(wait_until(SOON, || state()["state"] != "running"));
    state()["exit_code"].as_i64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_remote_access_is_off_and_a_session_cannot_turn_it_on() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    let nothing = json!({"on": false, "connected": [], "browsers": []});
    assert_eq!(json(&home, &["remote", "--json"]), nothing);
    assert!(ok(&home, &["remote"]).contains("Remote access is off"));

    assert_eq!(from_a_session(&home, &["remote", "on"]), 3);
    assert_eq!(json(&home, &["remote", "--json"]), nothing);
    // Refused before anything else, also before the question whether to turn it on.
    assert_eq!(from_a_session(&home, &["remote", "pair"]), 3);

    assert!(ok(&home, &["remote", "on"]).contains("can do on this computer what you can do"));
    assert_eq!(json(&home, &["remote", "--json"])["on"], true);
    assert_eq!(from_a_session(&home, &["remote", "pair"]), 3);
    // Taking away is free to everyone (`remote-1` §3.1 item 2); this browser does not exist.
    assert_eq!(from_a_session(&home, &["remote", "forget", "Chrome"]), 4);
    assert_eq!(from_a_session(&home, &["remote", "off"]), 0);
    assert_eq!(json(&home, &["remote", "--json"]), nothing);
}

#[test]
fn ac_4_without_an_account_every_remote_command_names_the_login() {
    let home = TestHome::new();
    for args in [
        &["remote"][..],
        &["remote", "--json"],
        &["remote", "on"],
        &["remote", "off"],
        &["remote", "pair"],
        &["remote", "forget", "Chrome"],
    ] {
        let out = weavr(&home, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(text(&out.stderr).contains("weavr login"), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

/// Without a terminal nothing is asked, and no code is made.
#[tokio::test(flavor = "multi_thread")]
async fn pairing_while_off_and_without_a_terminal_says_what_to_do() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    let out = weavr(&home, &["remote", "pair"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("weavr remote on"));
    assert!(out.stdout.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_browsers_are_listed_and_forgotten_by_name_or_id() {
    let relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let file = home.path().join("remote.json");
    let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let now = kept["browsers"][0]["paired_at"].clone();
    let more = |id: &str, label: &str, key: &str| {
        json!({"id": id, "label": label, "public_key": key.repeat(64),
            "paired_at": now, "last_used_at": now})
    };
    ok(&home, &["daemon", "stop", "--yes"]);
    let all = kept["browsers"].as_array_mut().unwrap();
    all.push(more("brw_2", "Firefox · Android", "2"));
    all.push(more("brw_3", "chrome", "3"));
    all.push(more("brw_4", "", "4"));
    std::fs::write(&file, kept.to_string()).unwrap();

    let list = json(&home, &["remote", "--json"]);
    assert_eq!(list["on"], true);
    let first = &list["browsers"][0];
    assert_eq!(first["id"], "brw_1");
    assert_eq!(first["label"], "Chrome");
    assert!(first["paired_at"].as_str().unwrap().ends_with('Z'));
    assert!(first["last_used_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(first.as_object().unwrap().len(), 4, "and no key");
    let shown = ok(&home, &["remote"]);
    assert!(shown.contains("Firefox · Android"), "{shown}");
    // One without a name is shown by its id.
    assert_eq!(shown.matches("brw_4").count(), 2, "{shown}");

    let out = weavr(&home, &["remote", "forget", "CHROME"]);
    assert_eq!(out.status.code(), Some(2), "two have this name");
    let said = text(&out.stderr);
    assert!(said.contains("brw_1") && said.contains("brw_3"), "{said}");
    let out = weavr(&home, &["remote", "forget", "Safari"]);
    assert_eq!(out.status.code(), Some(4));
    let said = ok(&home, &["remote", "forget", "firefox · android"]);
    assert!(said.contains("Firefox · Android"), "{said}");
    ok(&home, &["remote", "forget", "brw_1"]);
    ok(&home, &["remote", "forget", "chrome"]);
    assert!(ok(&home, &["remote", "forget", "brw_4"]).contains("brw_4"));
    assert_eq!(json(&home, &["remote", "--json"])["browsers"], json!([]));
    assert!(ok(&home, &["remote"]).contains("weavr remote pair"));
}

/// WR-SEC-05: the change holds now, and the person hears that it may not last.
#[tokio::test(flavor = "multi_thread")]
async fn off_and_forget_say_when_they_could_not_be_saved() {
    let relay = Relay::start().await;
    let home = computer(&relay.server, true);
    assert_eq!(json(&home, &["remote", "--json"])["on"], true);
    // A folder in the file's place: it cannot be replaced.
    let file = home.path().join("remote.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("x")).unwrap();
    for args in [&["remote", "forget", "brw_1"][..], &["remote", "off"]] {
        let out = weavr(&home, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let said = text(&out.stderr);
        for part in ["remote.json", "restart", "cut"] {
            assert!(said.contains(part), "{args:?}: {said}");
        }
    }
    let left = json(&home, &["remote", "--json"]);
    assert_eq!(left, json!({"on": false, "connected": [], "browsers": []}));
    let out = weavr(&home, &["remote", "on"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&home, &["remote", "--json"])["on"], false);
}

/// `weavr remote pair` as a script runs it: the code comes at once, the command waits.
struct Pairing {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    said: String,
}

impl Pairing {
    fn start(home: &TestHome) -> Pairing {
        let mut command = home.command(&["remote", "pair"]);
        command.env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"));
        let mut child = command.spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(out).map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        Pairing {
            child,
            lines,
            said: String::new(),
        }
    }

    /// The next line that holds a code.
    fn code(&mut self) -> String {
        loop {
            let line = self.lines.recv_timeout(SOON).expect("a code");
            self.said += &line;
            let mut words = line.split_whitespace();
            if let Some(code) = words.find(|w| w.len() == 19 && w.matches('-').count() == 3) {
                return code.to_owned();
            }
        }
    }

    /// Its exit code, everything it wrote and what went wrong.
    fn end(mut self) -> (Option<i32>, String, String) {
        let status = self.child.wait().unwrap();
        self.said.extend(self.lines.iter());
        let mut wrong = String::new();
        let mut stderr = self.child.stderr.take().unwrap();
        std::io::Read::read_to_string(&mut stderr, &mut wrong).unwrap();
        (status.code(), self.said, wrong)
    }
}

/// The browser's side of a pairing with `code`, up to its last word.
async fn pair_with(code: &str, label: &str, stream: &mut Socket) {
    let about = prologue(Purpose::Pair, ACCOUNT, DEVICE);
    let psk = psk_from_code(&parse_pair_code(code).unwrap());
    let mut noise = snow::Builder::new("Noise_XXpsk0_25519_AESGCM_SHA256".parse().unwrap())
        .prologue(&about)
        .unwrap()
        .local_private_key(&BROWSER)
        .unwrap()
        .psk(0, &psk)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut out = [0u8; 1024];
    let n = noise.write_message(&[], &mut out).unwrap();
    let first = [&[FrameKind::Pair as u8], &out[..n]].concat();
    stream.send(Message::binary(first)).await.unwrap();
    let reply = binary(stream).await;
    noise.read_message(&reply[1..], &mut out).unwrap();
    let label = json!({"label": label}).to_string();
    let n = noise.write_message(label.as_bytes(), &mut out).unwrap();
    let last = [&[FrameKind::Pair as u8], &out[..n]].concat();
    stream.send(Message::binary(last)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_shows_what_it_allows_and_a_code_and_waits_for_the_browser() {
    let mut relay = Relay::start().await;
    let home = new_computer(&relay.server);
    ok(&home, &["remote", "on"]);
    let (_, mut link) = relay.link().await;
    let mut pairing = Pairing::start(&home);
    let code = pairing.code();
    assert!(
        pairing
            .said
            .contains("can do on this computer what you can do"),
        "before the code"
    );
    assert!(pairing.said.contains(&relay.server), "where to type it");

    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let mut stream = relay.next().await;
    pair_with(&code, "Chrome · Windows", &mut stream.socket).await;
    let (exit, said, wrong) = pairing.end();
    assert_eq!(exit, Some(0), "{wrong}");
    assert!(said.ends_with("Paired: Chrome · Windows"), "{said}");
    let list = json(&home, &["remote", "--json"]);
    assert_eq!(list["browsers"][0]["label"], "Chrome · Windows");
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(!log.contains(&code) && !log.contains(&code.replace('-', "")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_ends_when_its_code_does() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    ok(&home, &["remote", "on"]);
    let mut first = Pairing::start(&home);
    let old = first.code();
    let mut second = Pairing::start(&home);
    assert_ne!(second.code(), old);
    let (exit, _, wrong) = first.end();
    assert_eq!(exit, Some(1), "{wrong}");
    assert!(wrong.contains("newer code"), "{wrong}");
    ok(&home, &["remote", "off"]);
    let (exit, _, wrong) = second.end();
    assert_eq!(exit, Some(1), "{wrong}");
    assert!(wrong.contains("turned off"), "{wrong}");
}
