//! The device's side against a browser played by `snow`, over memory instead of a network.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use weavr_protocol::remote::{
    ChatItem, ChatModel, ChatPiece, ChatStage, ControlReader, INPUT_CHUNK, MAX_CONTROL_DOWN,
    Purpose, RemoteOpenBody, VIEW_WINDOW, WorkBody, control_records, parse_pair_code,
};
use weavr_session::{CommandSpec, ProcessStatus, PtyProcess, TermSize};

use super::super::RemoteLimits;
use super::super::access::Connected;
use super::super::access::tests::{DEVICE, Home, call, home_with};
use super::super::chat::Offers;
use super::super::messages::Person;
use super::super::noise::{DeviceKey, psk_from_code};
use super::super::questions::Asked;
use super::super::testing::{Browser, example_key, prologue};
use super::*;
use crate::conversation::Conversations;
use crate::ipc::SignWindows;

mod messages;
mod questions;
mod shared;

const SESSION: &str = "ses_0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d";
/// Long enough for a busy computer; nothing waits for it to pass.
const SOON: Duration = Duration::from_secs(20);

/// A wire in memory. `stuck` holds back what the computer sends, as a slow relay does.
struct Pipe {
    from_browser: mpsc::UnboundedReceiver<Vec<u8>>,
    to_browser: mpsc::UnboundedSender<Vec<u8>>,
    closed: Arc<Mutex<Option<Option<CloseCode>>>>,
    stuck: Arc<AtomicBool>,
}

impl Frames for Pipe {
    async fn recv(&mut self) -> Option<Vec<u8>> {
        self.from_browser.recv().await
    }

    async fn send(&mut self, frame: Vec<u8>) -> io::Result<()> {
        while self.stuck.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.to_browser.send(frame).map_err(io::Error::other)
    }

    async fn close(&mut self, code: Option<CloseCode>) {
        *self.closed.lock().unwrap() = Some(code);
    }
}

const OTHER: &str = "ses_1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a";

/// The local service: two real terminals at most, and a note of every call.
#[derive(Default)]
struct Service {
    process: Option<Arc<PtyProcess>>,
    other: Option<Arc<PtyProcess>>,
    calls: Mutex<Vec<String>>,
    state: Mutex<StateBody>,
    work: Mutex<Option<WorkBody>>,
    icon: Mutex<Option<Vec<u8>>>,
    questions: Mutex<Vec<Asked>>,
    /// The questions of a real inbox instead, and decisions on them.
    inbox: Option<Arc<Conversations>>,
    /// Whether a window of this computer is open.
    windows: SignWindows,
    /// The next decision waits for this.
    decides: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// The next look, the next icon, or the next list of questions waits for this. So does the
    /// next message that is written, and the next list of people.
    holds: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// The real messages of the team.
    talk: Option<crate::talk::Talk>,
    teams: Mutex<Arc<Teams>>,
    /// What stands in the chat [`CHAT`], by its revision; empty: there is none.
    chat: Mutex<Vec<ChatItem>>,
}

const CHAT: &str = "ses_cccccccccccccccccccccccccccccccc";

fn piece(number: u64, text: &str) -> ChatItem {
    ChatItem {
        number,
        cut: false,
        piece: ChatPiece::Answer {
            text: text.into(),
            whole: true,
        },
    }
}

impl Service {
    fn note(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    /// Something that is only read, and may take as long as a test wants.
    fn read(&self, call: String) {
        self.note(call);
        let holds = self.holds.lock().unwrap().take();
        holds.map(|until| until.recv());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Local for Service {
    fn state(&self) -> StateBody {
        self.state.lock().unwrap().clone()
    }
    fn process(&self, session_id: &str) -> Result<Arc<PtyProcess>, RemoteError> {
        let known = match session_id {
            SESSION => &self.process,
            OTHER => &self.other,
            _ => &None,
        };
        known.clone().ok_or(RemoteError::NotFound)
    }
    fn start(&self, workspace: &str, size: TermSize) -> Result<String, RemoteError> {
        self.note(format!("start {workspace} {}x{}", size.cols, size.rows));
        if workspace == "/is" {
            Ok(SESSION.into())
        } else {
            Err(RemoteError::NotFound)
        }
    }
    /// The revision is the number of its pieces.
    fn chat(&self, session: &str, look: ChatLook) -> Result<(ChatBody, u64), RemoteError> {
        if let ChatLook::After(after, _) = look {
            let same = || self.chat.lock().unwrap().len() as u64 == after;
            for _ in 0..20 {
                if !same() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let all = self.chat.lock().unwrap().clone();
        if session != CHAT || all.is_empty() {
            return Err(RemoteError::NotFound);
        }
        let revision = all.len() as u64;
        let items = match look {
            ChatLook::Newest => all[all.len() - 1..].to_vec(),
            ChatLook::Before(n) => all.into_iter().filter(|i| i.number < n).collect(),
            ChatLook::After(after, _) => all[usize::try_from(after).unwrap()..].to_vec(),
        };
        let body = ChatBody {
            session_id: CHAT.into(),
            fresh: look == ChatLook::Newest,
            more: revision > 1,
            name: "Claude Code".into(),
            stage: ChatStage::Idle,
            stops: false,
            mode: ChatWay::Ask,
            modes: vec![ChatWay::Ask],
            question: None,
            items,
        };
        Ok((body, revision))
    }
    fn chat_offers(&self, _: &str) -> Result<Offers, RemoteError> {
        let (id, name) = ("opus".into(), "Opus".into());
        Ok((Vec::new(), vec![ChatModel { id, name }], None))
    }
    fn chat_does(&self, session: &str, does: ChatDoes) -> Result<Option<String>, No> {
        self.note(format!("chat {session} {does:?}"));
        match does {
            ChatDoes::ToTerminal => Ok(Some(SESSION.into())),
            ChatDoes::Stop => Err(No::refused("agent_rests")),
            _ => Ok(None),
        }
    }
    fn show_server(&self, server: &str, id: &str, _: TermSize) -> Result<String, RemoteError> {
        self.note(format!("show {server} {id}"));
        Ok(SESSION.into())
    }
    fn rename(&self, session_id: &str, name: &str) -> Result<(), RemoteError> {
        self.note(format!("rename {session_id} {name}"));
        Ok(())
    }
    fn terminate(&self, session_id: &str) -> Result<(), RemoteError> {
        self.note(format!("terminate {session_id}"));
        Ok(())
    }
    fn look(&self, work_id: &str) -> Result<WorkBody, RemoteError> {
        self.read(format!("look {work_id}"));
        let work = self.work.lock().unwrap();
        work.clone().ok_or(RemoteError::NotFound)
    }
    fn icon(&self, key: &str) -> Result<Vec<u8>, RemoteError> {
        self.read(format!("icon {key}"));
        let icon = self.icon.lock().unwrap();
        icon.clone().ok_or(RemoteError::NotFound)
    }
    fn questions(&self, account: &str) -> Vec<Asked> {
        self.read(format!("questions {account}"));
        let Some(inbox) = &self.inbox else {
            return self.questions.lock().unwrap().clone();
        };
        let views = inbox.questions_of(account).into_iter();
        let asked = views.map(|view| Asked {
            agent: None,
            ends_ms: view.expires_ms,
            view,
        });
        asked.collect()
    }
    fn decide(&self, press: &Press, owner: crate::conversation::Owner<'_>) -> Result<(), No> {
        self.note(format!("decides {}", press.request_id));
        let holds = self.decides.lock().unwrap().take();
        holds.map(|until| until.recv());
        let owner = crate::conversation::Owner {
            unseen: self.windows.count() == 0,
            ..owner
        };
        let inbox = self.inbox.as_ref().expect("a real inbox");
        let (account, id) = (&press.account, &press.request_id);
        let decided = inbox.decide_in_browser(account, id, &press.choice, owner);
        self.note(format!("decided {id}"));
        decided.map_err(|code| code.map_or(RemoteError::NotFound.into(), No::refused))
    }
    fn messages(&self, account: &str, known: Option<u64>) -> Option<Look> {
        self.note(format!("messages {account}"));
        let list = self.talk.as_ref()?.list_of(account, known)?;
        let teams = Arc::clone(&self.teams.lock().unwrap());
        Some(Look { list, teams })
    }
    fn people(&self, account: &str, team: &str) -> Result<Vec<Person>, No> {
        self.read(format!("people {account} {team}"));
        let teams = self.teams.lock().unwrap();
        match teams.teams.iter().any(|(id, _)| id == team) {
            true => Ok(teams.people.clone()),
            false => Err(No::refused("server_unreachable")),
        }
    }
    fn own_commands(&self, account: &str) -> Vec<String> {
        self.note(format!("own commands {account}"));
        let talk = self.talk.as_ref().expect("real messages");
        talk.own_commands(account)
    }
    fn write(&self, letter: &Letter, device: &str, may: &dyn Fn() -> bool) -> Result<(), No> {
        self.read(format!("write {}", letter.message_id));
        let phone = crate::talk::FromPhone {
            id: &letter.message_id,
            device,
            may,
        };
        let to = Some(&*letter.room).filter(|room| *room != letter.team);
        let talk = self.talk.as_ref().expect("real messages");
        let written = talk.send_from(&letter.account, &letter.team, to, &letter.text, &phone);
        written.map_err(crate::daemon::streams::not_written)
    }
    fn read_these(&self, account: &str, room: &str, messages: &[(String, String)]) {
        self.note(format!("read {room}"));
        let talk = self.talk.as_ref().expect("real messages");
        talk.read_these(account, room, messages);
    }
}

/// The piece of work in the example of `remote-3`, and the service that has it.
fn working() -> (Arc<Service>, Value) {
    let examples = include_str!("../../../../../crates/protocol/contract/remote-3/messages.json");
    let examples: Value = serde_json::from_str(examples).unwrap();
    let work = examples["to_browser"][1].clone();
    let ToBrowser::Work { work: body, .. } = serde_json::from_value(work.clone()).unwrap() else {
        panic!("{work}");
    };
    let service = Service::default();
    *service.work.lock().unwrap() = Some(body);
    (Arc::new(service), work)
}

/// The browser's end of one stream.
struct Page {
    noise: Browser,
    tx: Option<mpsc::UnboundedSender<Vec<u8>>>,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    closed: Arc<Mutex<Option<Option<CloseCode>>>>,
    stuck: Arc<AtomicBool>,
    reader: ControlReader,
    /// Everything that was read, as text.
    heard: String,
    /// The same as it came, sealed.
    wire: Vec<u8>,
    /// How the questions of teammates stood when it connected, if that was said.
    questions: Value,
    task: tokio::task::JoinHandle<()>,
}

fn key() -> DeviceKey {
    DeviceKey::from_private(example_key("device_static")).unwrap()
}

/// Lets the computer join a stream whose other end is played by `noise`.
fn join(home: &Home, local: &Arc<Service>, noise: Browser) -> Page {
    join_for(home, local, noise, &call())
}

fn join_for(home: &Home, local: &Arc<Service>, noise: Browser, call: &RemoteOpenBody) -> Page {
    let ticket = home.access.admit(call).unwrap();
    let (tx, from_browser) = mpsc::unbounded_channel();
    let (to_browser, rx) = mpsc::unbounded_channel();
    let closed = Arc::new(Mutex::new(None));
    let stuck = Arc::new(AtomicBool::new(false));
    let pipe = Pipe {
        from_browser,
        to_browser,
        closed: Arc::clone(&closed),
        stuck: Arc::clone(&stuck),
    };
    Page {
        noise,
        tx: Some(tx),
        rx,
        closed,
        stuck,
        reader: ControlReader::new(MAX_CONTROL_DOWN),
        heard: String::new(),
        wire: Vec::new(),
        questions: Value::Null,
        task: tokio::spawn(run(pipe, key(), ticket, Arc::clone(local) as _)),
    }
}

fn known() -> Browser {
    let about = prologue(Purpose::Connect, DEVICE);
    Browser::connect(&example_key("browser_static"), &key(), &about)
}

/// A computer that knows the browser of [`known`].
fn home() -> Home {
    home_of(RemoteLimits::default())
}

fn home_of(limits: RemoteLimits) -> Home {
    let home = home_with(limits);
    pairs_own(&home);
    home
}

/// The computer learns the browser of [`known`].
fn pairs_own(home: &Home) {
    let ticket = home.access.admit(&call()).unwrap();
    home.access.offer_code().unwrap();
    let psk = ticket.pair_begin().unwrap();
    let own = DeviceKey::from_private(example_key("browser_static")).unwrap();
    ticket.pair_done(&psk, own.public(), "Chrome").unwrap();
}

impl Page {
    fn raw(&self, frame: Vec<u8>) {
        let _ = self.tx.as_ref().unwrap().send(frame);
    }

    fn record(&mut self, record: &Record) {
        let frame = self.noise.write(&record.encode());
        self.raw(frame);
    }

    fn say(&mut self, message: &Value) {
        for record in control_records(message.to_string().as_bytes()) {
            self.record(&record);
        }
    }

    fn typed(&mut self, view: u16, text: &[u8]) {
        self.record(&Record::Input {
            view,
            bytes: keys(text),
        });
    }

    async fn frame(&mut self) -> Option<Vec<u8>> {
        let next = tokio::time::timeout(SOON, self.rx.recv());
        let next = next.await.expect("the computer says something");
        self.wire.extend(next.iter().flatten());
        next
    }

    /// The next message or record; terminal bytes as `{"output": …}`.
    async fn next(&mut self) -> Value {
        loop {
            let frame = self.frame().await.expect("the stream is open");
            let raw = self.noise.read(&frame).unwrap();
            self.heard += &String::from_utf8_lossy(&raw);
            let record = Record::decode(&raw).unwrap();
            if let Some(json) = self.reader.push(&record).unwrap() {
                return serde_json::from_slice(&json).unwrap();
            }
            let lossy = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
            match record {
                Record::Output { view, bytes } => {
                    return json!({"output": lossy(&bytes), "view": view, "length": bytes.len()});
                }
                Record::Snapshot { view, bytes, last } => {
                    return json!({"image": lossy(&bytes), "view": view, "last": last,
                        "length": bytes.len()});
                }
                _ => {}
            }
        }
    }

    /// The next message of this type; others are passed over.
    async fn until(&mut self, kind: &str) -> Value {
        loop {
            let next = self.next().await;
            if next["type"] == kind {
                return next;
            }
        }
    }

    /// The next message of another type.
    #[cfg(feature = "answer-in-browser")]
    async fn next_beside(&mut self, kind: &str) -> Value {
        loop {
            let next = self.next().await;
            if next["type"] != kind {
                return next;
            }
        }
    }

    /// Everything a view shows until `text` is in it.
    async fn until_shown(&mut self, view: u16, text: &str) -> String {
        let mut shown = String::new();
        while !shown.contains(text) {
            let next = self.next().await;
            if next["view"] == view {
                shown += next["output"].as_str().unwrap_or_default();
                shown += next["image"].as_str().unwrap_or_default();
            }
        }
        shown
    }

    /// The rest of a connecting handshake, up to the first state.
    async fn connect(mut self) -> Page {
        let first = self.noise.write(b"");
        self.raw(first);
        let reply = self.frame().await.unwrap();
        self.noise.read(&reply).unwrap();
        self.say(&json!({"type": "hello", "id": 1, "client": "0.1.0"}));
        let welcome = self.next().await;
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        assert_eq!(
            (&welcome["id"], &welcome["device_name"]),
            (&json!(1), &json!("İş bilgisayarı"))
        );
        assert_eq!(self.next().await["type"], "state");
        let features = welcome["features"].as_array().cloned();
        let named = |feature: &str| features.iter().flatten().any(|f| f == feature);
        if named("questions.1") {
            self.questions = self.next().await;
            assert_eq!(self.questions["type"], "questions");
        }
        self
    }

    /// The code the computer closed with, after everything it still sent.
    async fn end(&mut self) -> (Vec<Value>, Option<CloseCode>) {
        tokio::time::timeout(SOON, &mut self.task)
            .await
            .expect("the stream ends")
            .unwrap();
        let mut last = Vec::new();
        while let Ok(frame) = self.rx.try_recv() {
            let Ok(record) = self.noise.read(&frame) else {
                continue;
            };
            self.heard += &String::from_utf8_lossy(&record);
            if let Ok(Some(json)) = self.reader.push(&Record::decode(&record).unwrap()) {
                last.push(serde_json::from_slice(&json).unwrap());
            }
        }
        (last, self.closed.lock().unwrap().expect("it was closed"))
    }
}

async fn wait_for(what: &str, mut holds: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !holds() {
        assert!(start.elapsed() < SOON, "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

const START: TermSize = TermSize { cols: 80, rows: 24 };

/// What a test types. `^` is the sign the shell takes away, so that a word like `wo^rd` is on
/// the screen as `word` only once the shell has run the line, not when it is typed.
fn keys(text: &[u8]) -> Vec<u8> {
    let sign = if cfg!(windows) { b'^' } else { b'\\' };
    let key = |k: &u8| if *k == b'^' { sign } else { *k };
    text.iter().map(key).collect()
}

/// A shell that waits for input.
fn terminal() -> (Arc<Service>, Arc<PtyProcess>) {
    let spec = CommandSpec {
        program: None,
        args: Vec::new(),
        cwd: std::env::temp_dir(),
    };
    let process = Arc::new(PtyProcess::spawn(&spec, START).unwrap());
    let service = Service {
        process: Some(Arc::clone(&process)),
        ..Service::default()
    };
    (Arc::new(service), process)
}

/// Whoever copies a first message gets an answer, and nothing else happens: no marker, no
/// connection, no use of the pairing, no look at the terminals.
#[tokio::test]
async fn ac_6_a_replayed_first_message_never_counts_as_connected() {
    let home = home_of(RemoteLimits {
        hello_wait: Duration::from_millis(300),
        ..RemoteLimits::default()
    });
    let service = Arc::new(Service::default());
    let mut real = join(&home, &service, known());
    let first = real.noise.write(b"");
    real.raw(first.clone());
    real.frame().await.unwrap();
    drop(real.tx.take());
    real.end().await;
    let used = home.access.browsers()[0].last_used_at;
    tokio::time::sleep(Duration::from_millis(5)).await;

    for guess in [None, Some([vec![3], vec![7; 60]].concat())] {
        let guessed = guess.is_some();
        let mut copy = join(&home, &service, known());
        copy.raw(first.clone());
        let reply = copy.frame().await.unwrap();
        assert_eq!(reply[0], 1, "a copy is answered like the first");
        if let Some(frame) = guess {
            copy.raw(frame);
        }
        assert_eq!(home.access.connected(), []);
        let (said, code) = copy.end().await;
        assert!(said.is_empty());
        let expected = if guessed {
            CloseCode::Invalid
        } else {
            CloseCode::Timeout
        };
        assert_eq!(code, Some(expected));
    }
    assert_eq!(home.access.browsers()[0].last_used_at, used);
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn a_known_browser_is_connected_after_its_hello() {
    let home = home();
    let service = Arc::new(Service::default());
    let mut page = join(&home, &service, known()).connect().await;
    let connected = home.access.connected();
    assert!(matches!(&connected[..], [Connected { label, .. }] if label == "Chrome"));
    page.say(&json!({"type": "bye"}));
    assert_eq!(page.end().await, (vec![], None), "an ordinary close");
    assert!(home.access.connected().is_empty());
}

#[tokio::test]
async fn a_browser_pairs_with_the_code_and_goes_on_in_the_same_stream() {
    let home = home_with(RemoteLimits::default());
    let service = Arc::new(Service::default());
    let psk = |code: &str| psk_from_code(&parse_pair_code(code).unwrap());
    let own = example_key("browser_static");
    let about = prologue(Purpose::Pair, DEVICE);
    let code = home.access.offer_code().unwrap().code.0;

    // A wrong code, and one after there is none any more: the same answer.
    let mut wrong = join(&home, &service, Browser::pair(&own, &[7; 32], &about));
    let first = wrong.noise.write(b"");
    wrong.raw(first);
    assert_eq!(wrong.end().await.1, Some(CloseCode::PairFailed));

    let mut page = join(&home, &service, Browser::pair(&own, &psk(&code), &about));
    let first = page.noise.write(b"");
    page.raw(first);
    let reply = page.frame().await.unwrap();
    page.noise.read(&reply).unwrap();
    let third = page.noise.write(br#"{"label":"Chrome \u00b7 Android"}"#);
    page.raw(third);
    let paired = page.next().await;
    assert_eq!(paired["type"], "paired");
    let browsers = home.access.browsers();
    assert_eq!(
        (&browsers[0].label[..], browsers.len()),
        ("Chrome · Android", 1)
    );
    assert_eq!(paired["browser_id"], browsers[0].id.as_str());
    assert!(home.access.connected().is_empty(), "not before its hello");
    page.say(&json!({"type": "hello", "id": 1, "client": "0.1.0"}));
    assert_eq!(page.next().await["type"], "welcome");
    assert_eq!(home.access.connected().len(), 1);

    let mut late = join(&home, &service, Browser::pair(&own, &psk(&code), &about));
    let first = late.noise.write(b"");
    late.raw(first);
    assert_eq!(late.end().await.1, Some(CloseCode::PairFailed));
}

#[tokio::test]
async fn an_unknown_browser_is_told_to_pair() {
    let home = home_with(RemoteLimits::default());
    let service = Arc::new(Service::default());
    let mut page = join(&home, &service, known());
    let first = page.noise.write(b"");
    page.raw(first);
    assert_eq!(page.end().await, (vec![], Some(CloseCode::NotPaired)));
    // This computer has another key than the browser remembers.
    let home = self::home();
    let other = DeviceKey::generate().unwrap();
    let about = prologue(Purpose::Connect, DEVICE);
    let noise = Browser::connect(&example_key("browser_static"), &other, &about);
    let mut page = join(&home, &service, noise);
    let first = page.noise.write(b"");
    page.raw(first);
    assert_eq!(page.end().await.1, Some(CloseCode::NotPaired));
    for odd in [vec![], vec![9, 1, 2], vec![3; 40], vec![1; 5]] {
        let mut page = join(&home, &service, known());
        page.raw(odd);
        assert_eq!(page.end().await.1, Some(CloseCode::Invalid));
    }
}

#[tokio::test]
async fn the_longest_client_name_is_still_taken() {
    let home = home();
    let mut page = join(&home, &Arc::new(Service::default()), known());
    let first = page.noise.write(b"");
    page.raw(first);
    let reply = page.frame().await.unwrap();
    page.noise.read(&reply).unwrap();
    page.say(&json!({"type": "hello", "id": 1, "client": "ş".repeat(64)}));
    assert_eq!(page.next().await["type"], "welcome");
}

#[tokio::test]
async fn a_first_record_that_is_no_hello_ends_the_stream() {
    let long = "x".repeat(65);
    for odd in [
        json!({"type": "attach", "id": 1, "view": 1, "session_id": SESSION}),
        json!({"type": "hello", "id": 1, "client": long}),
        json!({"type": "later", "id": 1}),
    ] {
        let home = home();
        let mut page = join(&home, &Arc::new(Service::default()), known());
        let first = page.noise.write(b"");
        page.raw(first);
        let reply = page.frame().await.unwrap();
        page.noise.read(&reply).unwrap();
        page.say(&odd);
        assert_eq!(
            page.end().await,
            (vec![], Some(CloseCode::Invalid)),
            "{odd}"
        );
    }
}

#[tokio::test]
async fn ac_13_a_browser_shows_a_terminal_and_types_in_it() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
    let attached = page.until("attached").await;
    assert_eq!(
        attached,
        json!({"type": "attached", "id": 2, "view": 1, "session_id": SESSION,
            "cols": 80, "rows": 24, "owner": "none"})
    );
    assert!(page.next().await.get("image").is_some());
    page.typed(1, b"echo mer^haba\r");
    page.until_shown(1, "merhaba").await;

    // The size: asked for, given back, and taken by the computer.
    page.say(&json!({"type": "resize", "view": 1, "cols": 100, "rows": 30}));
    let size = page.until("size").await;
    assert_eq!(
        size,
        json!({"type": "size", "view": 1, "cols": 100, "rows": 30, "owner": "browser"})
    );
    assert_eq!(
        process.size(),
        TermSize {
            cols: 100,
            rows: 30
        }
    );
    page.say(&json!({"type": "resize", "view": 1, "cols": 100, "rows": 30}));
    assert_eq!(
        page.until("size").await,
        size,
        "answered also when nothing changes"
    );
    let desk = home.access.sizes().local(SESSION, &process);
    desk.resize(START);
    desk.typed(b"x");
    let size = page.until("size").await;
    assert_eq!(
        (&size["cols"], &size["owner"]),
        (&json!(80), &json!("computer"))
    );
    page.say(&json!({"type": "resize", "view": 1, "cols": 60, "rows": 20}));
    page.until("size").await;
    page.say(&json!({"type": "release", "view": 1}));
    assert_eq!(page.until("size").await["owner"], "computer");
    page.say(&json!({"type": "resize", "view": 1, "cols": 60, "rows": 20}));
    page.until("size").await;
    page.say(&json!({"type": "detach", "view": 1}));
    wait_for("the size returns", || process.size() == START).await;

    // The process ends: the last output, then the end of the view.
    page.say(&json!({"type": "attach", "id": 3, "view": 2, "session_id": SESSION}));
    page.until("attached").await;
    page.typed(2, b"exit 7\r");
    let ended = page.until("ended").await;
    assert_eq!(
        (&ended["view"], &ended["exit_code"]),
        (&json!(2), &json!(7))
    );
    drop(page);
    assert_ne!(process.status(), ProcessStatus::Running);
}

#[tokio::test]
async fn ac_13_requests_are_carried_out_once_each_and_checked() {
    let home = home();
    let service = Arc::new(Service::default());
    let mut page = join(&home, &service, known()).connect().await;
    let mut answer = async |message: Value| {
        page.say(&message);
        loop {
            let next = page.next().await;
            if next["type"] == "ok" || next["type"] == "error" {
                return next;
            }
        }
    };
    let error = |code: &str, id: u32| json!({"type": "error", "code": code, "id": id});
    let start = |id: u32, folder: &str, cols: u16| json!({"type": "start", "id": id, "workspace": folder, "cols": cols, "rows": 30});
    assert_eq!(
        answer(start(2, "/is", 100)).await,
        json!({"type": "ok", "id": 2, "session_id": SESSION})
    );
    assert_eq!(answer(start(3, "/baska", 100)).await, error("not_found", 3));
    assert_eq!(
        answer(start(4, "/is", 19)).await,
        error("invalid_request", 4)
    );
    let rename = |id: u32, name: &str| json!({"type": "rename", "id": id, "session_id": SESSION, "name": name});
    assert_eq!(
        answer(rename(5, "testler")).await,
        json!({"type": "ok", "id": 5})
    );
    let terminate = json!({"type": "terminate", "id": 6, "session_id": SESSION});
    assert_eq!(answer(terminate).await, json!({"type": "ok", "id": 6}));
    // A number used twice; a request of the local channel; a second hello.
    assert_eq!(answer(rename(5, "yeni")).await, error("invalid_request", 5));
    for unknown in ["inbox_accept", "Grant", "remote_set"] {
        let message = json!({"type": unknown, "id": 7, "on": true});
        assert_eq!(answer(message).await, error("unsupported", 7));
    }
    let hello = json!({"type": "hello", "id": 8, "client": "x"});
    assert_eq!(answer(hello).await, error("invalid_request", 8));
    let attach = json!({"type": "attach", "id": 9, "view": 4, "session_id": "ses_yok"});
    let mut refused = error("not_found", 9);
    refused["view"] = json!(4);
    assert_eq!(answer(attach).await, refused);
    let show = json!({"type": "server_show", "id": 10, "server": "web", "session_id": OTHER, "cols": 80, "rows": 30});
    assert_eq!(
        answer(show).await,
        json!({"type": "ok", "id": 10, "session_id": SESSION})
    );
    // An unknown message without a number is passed over.
    page.say(&json!({"type": "later"}));
    page.say(&json!({"type": "bye"}));
    page.end().await;
    let calls = service.calls();
    let session = SESSION;
    assert_eq!(
        calls,
        [
            "start /is 100x30".to_owned(),
            "start /baska 100x30".into(),
            format!("rename {session} testler"),
            format!("terminate {session}"),
            format!("show web {OTHER}"),
        ]
    );
}

/// `remote-3` AC-4, AC-10.
#[tokio::test]
async fn ac_4_a_browser_looks_into_a_piece_of_work() {
    let home = home();
    let (service, work) = working();
    let mut page = join(&home, &service, known()).connect().await;
    let look = |id: u32, work_id: &str| json!({"type": "look", "id": id, "work_id": work_id});
    page.say(&look(7, "conv-1/task_2"));
    assert_eq!(page.next().await, work);
    let error = |code: &str, id: u32| json!({"type": "error", "code": code, "id": id});
    page.say(&look(7, "b1"));
    assert_eq!(page.next().await, error("invalid_request", 7));
    // What cannot be an id is not even looked for.
    let long = "x".repeat(129);
    for (id, wrong) in [(8, ""), (9, "../b1"), (10, "b 1"), (11, &*long)] {
        page.say(&look(id, wrong));
        assert_eq!(page.next().await, error("not_found", id));
    }
    *service.work.lock().unwrap() = None;
    page.say(&look(12, "gone"));
    assert_eq!(page.next().await, error("not_found", 12));
    assert_eq!(service.calls(), ["look conv-1/task_2", "look gone"]);
}

/// `remote-3` AC-10: one at a time, and nothing else waits for it.
#[tokio::test]
async fn ac_10_a_second_look_is_refused_until_the_first_is_answered() {
    let home = home();
    let (service, work) = working();
    let (release, held) = std::sync::mpsc::channel();
    *service.holds.lock().unwrap() = Some(held);
    let mut page = join(&home, &service, known()).connect().await;
    let look = |id: u32| json!({"type": "look", "id": id, "work_id": "b1"});
    page.say(&look(7));
    page.say(&look(8));
    let refused = json!({"type": "error", "code": "limit_exceeded", "id": 8});
    assert_eq!(page.next().await, refused);
    page.say(&json!({"type": "rename", "id": 9, "session_id": SESSION, "name": "x"}));
    assert_eq!(page.next().await, json!({"type": "ok", "id": 9}));
    release.send(()).unwrap();
    assert_eq!(page.next().await, work);
    page.say(&look(10));
    assert_eq!(page.next().await["id"], 10);
}

/// `remote-3` AC-14: the picture of the contract's example, asked for as its browser does.
#[tokio::test]
async fn ac_14_a_browser_gets_the_icon_that_the_list_names() {
    let home = home();
    let (service, _) = working();
    let examples = include_str!("../../../../../crates/protocol/contract/remote-3/messages.json");
    let examples: Value = serde_json::from_str(examples).unwrap();
    let ask = &examples["from_browser"][1];
    let answers = examples["to_browser"].as_array().unwrap();
    let answer = answers.iter().find(|m| m["type"] == "picture").unwrap();
    // A bitmap of one point, as the example has it.
    let mut file = vec![
        0, 0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 0, 32, 0, 48, 0, 0, 0, 22, 0, 0, 0,
    ];
    file.extend([
        40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 8,
    ]);
    file.resize(62, 0);
    file.extend([200, 120, 40, 255, 0, 0, 0, 0]);
    *service.icon.lock().unwrap() = Some(file);
    let mut page = join(&home, &service, known()).connect().await;
    page.say(ask);
    assert_eq!(page.next().await, *answer);
    page.say(ask);
    let used = json!({"type": "error", "code": "invalid_request", "id": 8});
    assert_eq!(page.next().await, used);
    *service.icon.lock().unwrap() = None;
    page.say(&json!({"type": "icon", "id": 9, "key": "0c"}));
    let none = json!({"type": "error", "code": "not_found", "id": 9});
    assert_eq!(page.next().await, none);
    let key = ask["key"].as_str().unwrap();
    assert_eq!(service.calls(), [format!("icon {key}"), "icon 0c".into()]);
}

/// `remote-3` AC-17: one icon at a time, and a look beside it.
#[tokio::test]
async fn ac_17_a_second_icon_is_refused_and_a_look_does_not_wait_for_the_first() {
    let home = home();
    let (service, work) = working();
    *service.icon.lock().unwrap() = Some(vec![0; weavr_protocol::remote::MAX_PICTURE]);
    let (release, held) = std::sync::mpsc::channel();
    *service.holds.lock().unwrap() = Some(held);
    let mut page = join(&home, &service, known()).connect().await;
    let icon = |id: u32| json!({"type": "icon", "id": id, "key": "0c"});
    page.say(&icon(5));
    wait_for("the icon", || !service.calls().is_empty()).await;
    page.say(&icon(6));
    let refused = json!({"type": "error", "code": "limit_exceeded", "id": 6});
    assert_eq!(page.next().await, refused);
    page.say(&json!({"type": "look", "id": 7, "work_id": "b1"}));
    assert_eq!(page.next().await, work);
    release.send(()).unwrap();
    let whole = page.next().await;
    assert_eq!(whole["id"], 5);
    let data = whole["data"].as_str().unwrap();
    assert_eq!(data.len(), 43_692, "the largest one arrives whole");
    page.say(&icon(8));
    assert_eq!(page.next().await["id"], 8);
}

/// `remote-3` AC-6 and AC-16: what was being read when access ended stays here.
#[tokio::test]
async fn ac_6_nothing_that_was_read_is_told_once_the_browser_may_not_ask() {
    let look = json!({"type": "look", "id": 7, "work_id": "b1"});
    let icon = json!({"type": "icon", "id": 7, "key": "0c"});
    let all = [(false, &look), (true, &look), (false, &icon), (true, &icon)];
    for (forgets, asks) in all {
        let home = home();
        let (service, _) = working();
        let (release, held) = std::sync::mpsc::channel();
        *service.holds.lock().unwrap() = Some(held);
        *service.icon.lock().unwrap() = Some(b"some picture".to_vec());
        let mut page = join(&home, &service, known()).connect().await;
        page.say(asks);
        wait_for("the request", || !service.calls().is_empty()).await;
        if forgets {
            let browser = home.access.browsers().remove(0).id;
            home.access.forget(&browser).1.unwrap();
        } else {
            home.access.set_on(false).unwrap();
        }
        release.send(()).unwrap();
        page.end().await;
        for hidden in ["cart.rs", "picture"] {
            assert!(!page.heard.contains(hidden), "{}", page.heard);
        }
    }
}

/// `remote-3` AC-7: with everything logged that can be.
#[tokio::test]
async fn ac_7_no_log_has_a_piece_of_work_or_an_icon() {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&lines);
    let logger = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || Lines(Arc::clone(&sink)))
        .finish();
    let logs = tracing::subscriber::set_default(logger);
    let home = home();
    let (service, _) = working();
    let mut page = join(&home, &service, known()).connect().await;
    for id in [7, 7, 8] {
        page.say(&json!({"type": "look", "id": id, "work_id": "conv-1/task_2"}));
        page.next().await;
        *service.work.lock().unwrap() = None;
    }
    *service.icon.lock().unwrap() = Some(b"some picture".to_vec());
    for id in [9, 9, 10] {
        page.say(&json!({"type": "icon", "id": id, "key": "0c0ffee0"}));
        page.next().await;
        *service.icon.lock().unwrap() = None;
    }
    page.say(&json!({"type": "bye"}));
    page.end().await;
    drop(logs);
    let log = String::from_utf8(lines.lock().unwrap().clone()).unwrap();
    assert!(log.contains("remote stream closed"), "the log works: {log}");
    for hidden in [
        "cart",
        "conv-1",
        "wrong",
        "0c0ffee0",
        "picture",
        "c29tZSBwaWN0dXJl",
    ] {
        assert!(!log.contains(hidden), "{log}");
    }
}

struct Lines(Arc<Mutex<Vec<u8>>>);

impl io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_ninth_view_is_refused_and_a_views_number_is_used_once() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    let attach = |id: u32, view: u16| json!({"type": "attach", "id": id, "view": view, "session_id": SESSION});
    for n in 1..=8 {
        page.say(&attach(n + 1, u16::try_from(n).unwrap()));
        page.until("attached").await;
    }
    page.say(&attach(10, 9));
    let error = page.until("error").await;
    assert_eq!(
        error,
        json!({"type": "error", "code": "limit_exceeded", "id": 10, "view": 9})
    );
    page.say(&json!({"type": "detach", "view": 3}));
    page.say(&attach(11, 10));
    page.until("attached").await;
    page.say(&json!({"type": "detach", "view": 10}));
    // Without `view`: an error that names a view ends it, and view 4 is still shown.
    page.say(&attach(12, 4));
    let error = page.until("error").await;
    assert_eq!(
        error,
        json!({"type": "error", "code": "invalid_request", "id": 12})
    );
    page.typed(4, b"echo yasi^yor\r");
    page.until_shown(4, "yasi").await;
    process.kill().unwrap();
}

/// §3.8: what is on its way when a view closes is ordinary.
#[tokio::test]
async fn ac_2_records_for_a_closed_or_unknown_view_are_passed_over() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
    page.until("attached").await;
    page.say(&json!({"type": "detach", "view": 1}));
    for view in [1, 77] {
        page.typed(view, b"echo olma^mali\r");
        page.say(&json!({"type": "ack", "view": view, "bytes": 9_000_000}));
        page.say(&json!({"type": "resize", "view": view, "cols": 1, "rows": 1}));
        page.say(&json!({"type": "release", "view": view}));
        page.say(&json!({"type": "detach", "view": view}));
    }
    page.say(&json!({"type": "rename", "id": 3, "session_id": SESSION, "name": "x"}));
    assert_eq!(page.until("ok").await["id"], 3, "the stream goes on");
    assert!(!process.screen_text().contains("olma"));
    assert_eq!(process.size(), START);
    process.kill().unwrap();
}

#[tokio::test]
async fn what_breaks_the_contract_ends_the_stream() {
    type Break = fn(&mut Page);
    let breaks: [(&str, Break); 7] = [
        ("not JSON", |p| p.record(&Record::Control(b"{".to_vec()))),
        ("a record of the other direction", |p| {
            p.record(&Record::Output {
                view: 1,
                bytes: b"x".to_vec(),
            });
        }),
        ("an unknown kind", |p| {
            let frame = p.noise.write(&[0x77, 1, 2]);
            p.raw(frame);
        }),
        ("too long", |p| {
            let long = "x".repeat(9_000);
            p.say(&json!({"type": "rename", "id": 2, "session_id": SESSION, "name": long}));
        }),
        ("input between the parts of a message", |p| {
            p.record(&Record::ControlPart(b"{".to_vec()));
            p.typed(1, b"x");
        }),
        ("number 0", |p| p.say(&json!({"type": "detach", "view": 0}))),
        ("more acknowledged than sent", |p| {
            p.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
            p.say(&json!({"type": "ack", "view": 1, "bytes": 900_000_000}));
        }),
    ];
    let (service, process) = terminal();
    for (what, broken) in breaks {
        let home = home();
        let mut page = join(&home, &service, known()).connect().await;
        broken(&mut page);
        let (said, code) = page.end().await;
        assert_eq!(code, Some(CloseCode::Invalid), "{what}");
        let bye = json!({"type": "bye", "reason": "invalid"});
        assert_eq!(said.last(), Some(&bye), "{what}");
    }
    // A record that does not open: this side cannot say anything any more either.
    let home = home();
    let mut page = join(&home, &service, known()).connect().await;
    let mut frame = page
        .noise
        .write(&Record::Control(br#"{"type":"pong"}"#.to_vec()).encode());
    *frame.last_mut().unwrap() ^= 1;
    page.raw(frame);
    page.typed(1, b"x");
    assert_eq!(page.end().await, (vec![], Some(CloseCode::Invalid)));
    process.kill().unwrap();
}

/// WR-SEC-05: the key after the cut does not arrive, also when it is on its way already and
/// also when the wire is stuck.
#[tokio::test]
async fn ac_9_no_key_reaches_the_terminal_after_forgetting_or_turning_off() {
    for (forget, stuck) in [(true, false), (false, false), (false, true)] {
        let home = home();
        let (service, process) = terminal();
        let mut page = join(&home, &service, known()).connect().await;
        page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
        page.until("attached").await;
        page.typed(1, b"echo on^ce\r");
        page.until_shown(1, "on").await;
        if stuck {
            // Whatever comes next hangs in the wire.
            page.stuck.store(true, Ordering::SeqCst);
            page.typed(1, b"echo dolu\r");
            wait_for("output", || process.screen_text().contains("dolu")).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let start = std::time::Instant::now();
        if forget {
            let id = home.access.browsers()[0].id.clone();
            home.access.forget(&id).1.unwrap().unwrap();
        } else {
            home.access.set_on(false).unwrap();
        }
        page.typed(1, b"echo son^ra\r");
        let (said, code) = page.end().await;
        assert!(start.elapsed() < Duration::from_secs(2), "AC-9");
        let (reason, expected) = if forget {
            ("not_paired", CloseCode::NotPaired)
        } else {
            ("ended_by_owner", CloseCode::EndedByOwner)
        };
        assert_eq!(code, Some(expected));
        if !stuck {
            assert_eq!(said.last().unwrap()["reason"], reason);
        }
        // Nothing is on its way to the terminal any more, and what came before is on its screen.
        wait_for("the last key", || home.access.typing(false) == 0).await;
        process.write_input(&keys(b"echo bi^tti\r")).unwrap();
        wait_for("the last word", || process.screen_text().contains("bitti")).await;
        assert!(!process.screen_text().contains("son"), "forget: {forget}");
        process.kill().unwrap();
    }
}

/// Holds the terminal's writer, as a long paste at the computer does, until the sender goes.
fn hold_writer(process: &Arc<PtyProcess>) -> std::sync::mpsc::Sender<()> {
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (holds, held) = std::sync::mpsc::channel();
    let process = Arc::clone(process);
    std::thread::spawn(move || {
        process.write_input_if(b"", || {
            holds.send(()).unwrap();
            let _ = released.recv();
            false
        })
    });
    held.recv().unwrap();
    release
}

/// WR-SEC-05: what waits for its turn at the terminal when the owner cuts is not typed when
/// the turn comes. Closing and opening the terminal in the browser gets no more of it in.
#[tokio::test(flavor = "multi_thread")]
async fn ac_9_what_waits_for_the_terminals_writer_is_not_typed_after_the_cut() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    let turn = hold_writer(&process);
    for n in 1..=4u16 {
        page.say(&json!({"type": "attach", "id": n + 1, "view": n, "session_id": SESSION}));
        page.typed(n, format!("echo K^{n}_\r").as_bytes());
        page.say(&json!({"type": "detach", "view": n}));
    }
    // Requests are taken in order: with this answer everything above was, too.
    let last = json!({"type": "rename", "id": 90, "session_id": SESSION, "name": "x"});
    page.say(&last);
    page.until("ok").await;
    home.access.set_on(false).unwrap();
    page.end().await;
    drop(turn);
    wait_for("the last key", || home.access.typing(false) == 0).await;
    process.write_input(&keys(b"echo so^n\r")).unwrap();
    wait_for("the last word", || process.screen_text().contains("son")).await;
    let screen = process.screen_text();
    assert!(!screen.contains("echo K"), "{screen}");
    process.kill().unwrap();
}

/// Closed terminals whose input still waits count: their threads and queues are there.
#[tokio::test(flavor = "multi_thread")]
async fn views_closed_while_their_input_waits_count_towards_the_limit() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    let turn = hold_writer(&process);
    for n in 1..=9u16 {
        page.say(&json!({"type": "attach", "id": n + 1, "view": n, "session_id": SESSION}));
        page.typed(n, b" ");
        page.say(&json!({"type": "detach", "view": n}));
    }
    let refused = page.until("error").await;
    assert_eq!(
        (&refused["id"], &refused["code"]),
        (&json!(10), &json!("limit_exceeded"))
    );
    drop(turn);
    wait_for("their threads to end", || home.access.typing(false) == 0).await;
    page.say(&json!({"type": "attach", "id": 20, "view": 20, "session_id": SESSION}));
    page.until("attached").await;
    process.kill().unwrap();
}

/// WR-SEC-05: a request that was allowed and then waited for a thread is asked about again.
#[test]
fn ac_9_a_request_that_waited_is_not_carried_out_after_the_cut() {
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    let runtime = runtime.enable_all().max_blocking_threads(1).build();
    runtime.unwrap().block_on(async {
        let home = home();
        let service = Arc::new(Service::default());
        let mut page = join(&home, &service, known()).connect().await;
        let (release, released) = std::sync::mpsc::channel::<()>();
        let (holds, held) = std::sync::mpsc::channel();
        let busy = tokio::task::spawn_blocking(move || {
            holds.send(()).unwrap();
            let _ = released.recv();
        });
        held.recv().unwrap();
        page.say(&json!({"type": "terminate", "id": 2, "session_id": SESSION}));
        page.say(&json!({"type": "look", "id": 4, "work_id": "b1"}));
        page.say(&json!({"type": "icon", "id": 5, "key": "0c"}));
        // Answered without a thread, so the requests before it are waiting for one now.
        page.say(&json!({"type": "attach", "id": 3, "view": 1, "session_id": "ses_none"}));
        assert_eq!(page.until("error").await["id"], json!(3));
        home.access.set_on(false).unwrap();
        page.end().await;
        drop(release);
        busy.await.unwrap();
        tokio::task::spawn_blocking(|| ()).await.unwrap();
        assert_eq!(service.calls(), Vec::<String>::new());
    });
}

/// A program that does not read its input must not stop the stream, nor fill the memory.
#[tokio::test]
async fn input_that_nobody_reads_ends_the_view_and_not_the_stream() {
    let home = home();
    let (_, process) = terminal();
    let full = Arc::new(Service {
        process: Some(Arc::clone(&process)),
        ..Service::default()
    });
    let mut page = join(&home, &full, known()).connect().await;
    page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
    page.until("attached").await;
    for _ in 0..4 * 1024 * 1024 / INPUT_CHUNK {
        page.typed(1, &[b'x'; INPUT_CHUNK]);
    }
    let error = page.until("error").await;
    assert_eq!(
        error,
        json!({"type": "error", "code": "limit_exceeded", "view": 1})
    );
    page.say(&json!({"type": "rename", "id": 3, "session_id": SESSION, "name": "x"}));
    assert_eq!(page.until("ok").await["id"], 3);
    process.kill().unwrap();
}

#[tokio::test]
async fn the_state_is_sent_when_it_changes() {
    let home = home();
    let service = Arc::new(Service::default());
    let mut page = join(&home, &service, known()).connect().await;
    let quiet = tokio::time::timeout(Duration::from_millis(2500), page.next()).await;
    assert!(quiet.is_err(), "the same again is not sent");
    service.state.lock().unwrap().truncated = true;
    let start = std::time::Instant::now();
    assert_eq!(page.until("state").await["truncated"], true);
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn ac_21_a_stream_pings_and_ends_when_nothing_comes_or_its_time_is_over() {
    let limits = RemoteLimits {
        ping_every: Duration::from_millis(100),
        dead_after: Duration::from_millis(350),
        ..RemoteLimits::default()
    };
    let service = Arc::new(Service::default());
    let home = home_of(limits);
    let mut page = join(&home, &service, known()).connect().await;
    for _ in 0..6 {
        page.until("ping").await;
        page.say(&json!({"type": "pong"}));
    }
    let (_, code) = page.end().await;
    assert_eq!(code, Some(CloseCode::Timeout));

    for limits in [
        RemoteLimits {
            stream_life: Duration::from_millis(100),
            ..RemoteLimits::default()
        },
        // hello, and four more
        RemoteLimits {
            max_records: 5,
            ..RemoteLimits::default()
        },
        RemoteLimits {
            max_requests: 2,
            ..RemoteLimits::default()
        },
    ] {
        let home = home_of(limits);
        let mut page = join(&home, &service, known()).connect().await;
        for id in 2..6 {
            page.say(&json!({"type": "rename", "id": id, "session_id": SESSION, "name": "x"}));
        }
        let (said, code) = page.end().await;
        let bye = json!({"type": "bye", "reason": "renew"});
        assert_eq!((said.last(), code), (Some(&bye), Some(CloseCode::Renew)));
    }
}

#[tokio::test]
async fn ac_11_a_real_terminal_goes_on_while_the_browser_does_not_read() {
    let home = home();
    let (service, process) = terminal();
    let mut page = join(&home, &service, known()).connect().await;
    page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
    page.until("attached").await;
    let many = if cfg!(windows) {
        "for /L %i in (1,1,6000) do @echo %i xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\r"
    } else {
        "i=0; while [ $i -lt 6000 ]; do i=$((i+1)); echo $i xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; done\r"
    };
    page.typed(1, many.as_bytes());
    wait_for("all is printed", || {
        process.screen_text().contains("6000 xxx")
    })
    .await;
    let (mut got, mut image) = (0, 0);
    while let Ok(next) = tokio::time::timeout(Duration::from_millis(500), page.next()).await {
        let length = next["length"].as_u64().unwrap_or(0);
        got += length;
        if next.get("image").is_some() {
            image = image.max(length);
        }
    }
    assert!(got > 0, "the browser got nothing at all");
    assert!(got <= VIEW_WINDOW as u64 + image, "{got}");
    page.say(&json!({"type": "ack", "view": 1, "bytes": got}));
    page.typed(1, b"echo son^uc\r");
    page.until_shown(1, "son").await;
    process.kill().unwrap();
}

/// A browser that never acknowledges anything holds back only its own view: the program goes
/// on, and so does everything else in the stream, until the stream's own end.
#[tokio::test]
async fn ac_11_a_view_that_is_never_acknowledged_stops_alone() {
    let home = home();
    let (first, noisy) = terminal();
    let (_, quiet) = terminal();
    let service = Arc::new(Service {
        process: first.process.clone(),
        other: Some(Arc::clone(&quiet)),
        ..Service::default()
    });
    let mut page = join(&home, &service, known()).connect().await;
    for (view, session) in [(1, SESSION), (2, OTHER)] {
        page.say(&json!({"type": "attach", "id": view + 1, "view": view, "session_id": session}));
        page.until("attached").await;
    }
    let endless: &[u8] = if cfg!(windows) {
        b"for /L %i in (0,0,1) do @echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\r"
    } else {
        b"while :; do echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; done\r"
    };
    page.typed(1, endless);
    let mut got = 0;
    loop {
        match tokio::time::timeout(Duration::from_secs(2), page.next()).await {
            Ok(next) if next["view"] == 1 => got += next["length"].as_u64().unwrap_or(0),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    assert!(got > 0 && got <= 2 * VIEW_WINDOW as u64, "{got}");
    page.typed(2, b"echo can^li\r");
    let shown = page.until_shown(2, "canli").await;
    assert!(!shown.contains("xxxx"));
    page.say(&json!({"type": "rename", "id": 9, "session_id": SESSION, "name": "x"}));
    assert_eq!(page.until("ok").await["id"], 9);
    noisy.kill().unwrap();
    quiet.kill().unwrap();
}

/// A program can end its own session whenever it likes, for example just before a key it is
/// waiting for. What is typed then goes nowhere, and never to the terminal beside it.
#[tokio::test]
async fn keys_for_an_ended_terminal_reach_no_other() {
    let home = home();
    let (first, _ends) = terminal();
    let (_, stays) = terminal();
    let service = Arc::new(Service {
        process: first.process.clone(),
        other: Some(Arc::clone(&stays)),
        ..Service::default()
    });
    let mut page = join(&home, &service, known()).connect().await;
    for (view, session) in [(1, SESSION), (2, OTHER)] {
        page.say(&json!({"type": "attach", "id": view + 1, "view": view, "session_id": session}));
        page.until("attached").await;
    }
    page.typed(1, b"exit\r");
    page.typed(1, b"echo ka^cak\r");
    assert_eq!(page.until("ended").await["view"], 1);
    page.typed(1, b"echo ka^cak\r");
    // Nor can the number stand for another terminal later.
    page.say(&json!({"type": "attach", "id": 8, "view": 1, "session_id": OTHER}));
    let error = page.until("error").await;
    assert_eq!(
        error,
        json!({"type": "error", "code": "invalid_request", "id": 8})
    );
    page.typed(1, b"echo ka^cak\r");
    page.typed(2, b"echo dog^ru\r");
    let shown = page.until_shown(2, "dogru").await;
    let typed = String::from_utf8(keys(b"ka^cak")).unwrap();
    assert!(!shown.contains("kacak") && !shown.contains(&typed));
    assert!(!stays.screen_text().contains("kacak"));
    stays.kill().unwrap();
}

/// Nothing, or nothing more, comes: at every step of both handshakes and before `hello`.
#[tokio::test]
async fn a_browser_that_goes_silent_is_not_waited_for() {
    let limits = RemoteLimits {
        hello_wait: Duration::from_millis(300),
        ..RemoteLimits::default()
    };
    // How many of the browser's messages arrive before it goes silent.
    for (pairing, sent) in [(false, 0), (false, 1), (true, 1), (true, 2)] {
        let home = home_of(limits);
        let service = Arc::new(Service::default());
        let noise = if pairing {
            let code = home.access.offer_code().unwrap().code.0;
            let psk = psk_from_code(&parse_pair_code(&code).unwrap());
            let about = prologue(Purpose::Pair, DEVICE);
            Browser::pair(&example_key("browser_static"), &psk, &about)
        } else {
            known()
        };
        let mut page = join(&home, &service, noise);
        let mut start = std::time::Instant::now();
        for step in 0..sent {
            let payload: &[u8] = if step == 1 { br#"{"label":"x"}"# } else { b"" };
            let message = page.noise.write(payload);
            start = std::time::Instant::now();
            page.raw(message);
            let reply = page.frame().await.unwrap();
            page.noise.read(&reply).unwrap();
        }
        let (_, code) = page.end().await;
        assert_eq!(code, Some(CloseCode::Timeout), "{pairing} {sent}");
        let took = start.elapsed();
        assert!(took >= limits.hello_wait, "{took:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
        assert!(home.access.connected().is_empty());
        let all: Vec<_> = (0..4).map(|_| home.access.admit(&call()).ok()).collect();
        assert!(all.iter().all(Option::is_some), "its place is free again");
    }
}

/// `remote-7`, AC-1, AC-3.
#[tokio::test]
async fn a_chat_is_followed_until_it_is_over() {
    let (home, service) = (home(), Arc::new(Service::default()));
    *service.chat.lock().unwrap() = vec![piece(0, "eski"), piece(1, "çilek")];
    let mut page = join(&home, &service, known()).connect().await;
    page.say(&json!({"type": "chat_open", "id": 2, "session_id": SESSION}));
    assert_eq!(page.until("error").await["code"], "not_found");
    page.say(&json!({"type": "chat_open", "id": 3, "session_id": CHAT}));
    let first = page.until("chat").await;
    assert_eq!(
        (&first["fresh"], &first["more"], &first["items"][0]["text"]),
        (&json!(true), &json!(true), &json!("çilek"))
    );
    page.say(&json!({"type": "chat_before", "id": 4, "session_id": CHAT, "number": 1}));
    let older = page.until("chat_page").await;
    assert_eq!(older["items"][0]["text"], "eski");
    service.chat.lock().unwrap().push(piece(2, "yeni"));
    let news = page.until("chat").await;
    assert_eq!(
        (&news["fresh"], &news["items"][0]["text"]),
        (&json!(false), &json!("yeni"))
    );

    page.say(&json!({"type": "chat_say", "id": 5, "session_id": CHAT, "text": "gizli söz"}));
    assert_eq!(page.until("ok").await["id"], 5);
    page.say(&json!({"type": "chat_stop", "id": 6, "session_id": CHAT}));
    assert_eq!(page.until("error").await["reason"], "agent_rests");
    page.say(&json!({"type": "chat_mode", "id": 7, "session_id": CHAT, "mode": "all"}));
    assert_eq!(page.until("error").await["reason"], "only_at_computer");
    page.say(&json!({"type": "chat_offers", "id": 8, "session_id": CHAT}));
    assert_eq!(page.until("chat_offers").await["models"][0]["id"], "opus");
    page.say(&json!({"type": "chat_to_terminal", "id": 9, "session_id": CHAT}));
    assert_eq!(page.until("ok").await["session_id"], SESSION);
    let calls = service.calls().join("\n");
    assert!(calls.contains("Say(..)") && !calls.contains("gizli") && !calls.contains("Mode"));

    service.chat.lock().unwrap().clear();
    assert_eq!(page.until("chat_gone").await["session_id"], CHAT);
}
