//! The local service's outbound link to the relay (`relay-1` §3.1). Opened only when this
//! computer is logged in (WR-ARC-03); while it is down, local sessions go on untouched. It
//! reconnects with growing, randomised waits, and stops for good when the device is removed.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::frame::coding;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error, Message};
use weavr_client::now_ms;
use weavr_protocol::PHONE_NOTICE;
use weavr_protocol::remote::{CloseCode, MAX_FRAME, SUBPROTOCOL};

use crate::account::{self, Account};
use crate::credentials;
use crate::ipc::LinkState;
use crate::paths::StatePaths;
use crate::remote_access::access::is_stream_id;
use crate::remote_access::stream::Frames;

/// Longest wait between reconnection attempts.
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// How long the relay may take to answer `hello`.
const WELCOME_WAIT: Duration = Duration::from_secs(10);
/// A link silent this long (not even a pong) is taken for dead and reconnected.
/// `WEAVR_LINK_IDLE_SECS` changes it, for tests.
const IDLE: Duration = Duration::from_secs(75);

/// How long the link may be silent, and how often it is asked for a sign of life.
/// `WEAVR_LINK_TICK_SECS` changes the second alone: a test that wants to be quick must not cut
/// the link of a busy computer.
fn limits() -> (Duration, Duration) {
    let secs = |name: &str| std::env::var(name).ok()?.parse().ok();
    let idle = secs("WEAVR_LINK_IDLE_SECS").map_or(IDLE, Duration::from_secs);
    let tick = secs("WEAVR_LINK_TICK_SECS").filter(|s| *s > 0);
    (idle, tick.map_or(idle / 3, Duration::from_secs))
}

/// How often a locked keyring is looked at again.
const LOOKS_AGAIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });

/// What the local service does with the link: envelopes routed to this device, and a regular
/// tick while linked (directory and pending answers, R-7 and R-9). Set once at start.
pub trait LinkHooks: Send + Sync + 'static {
    fn envelope(&self, envelope: weavr_protocol::Envelope);
    fn linked(&self);
    /// A new link stands, to a relay with these features.
    fn welcomed(&self, features: &[String]);
    /// The relay no longer accepts this device; the link does not come back by itself.
    fn removed(&self);
    /// A link of this account is about to begin: the public key that `hello` names for it, if
    /// there is one (`conversation-10`).
    #[cfg(feature = "lock-messages")]
    fn team_key(&self, account: &Account) -> Option<String>;
    /// What time it is, as the relay says in `welcome`.
    #[cfg(feature = "lock-messages")]
    fn server_time(&self, at: &str);
}

/// What this computer can do on the link. The relay calls it to a sharing only if it says so.
fn features() -> Vec<&'static str> {
    use weavr_protocol::{TALK, TALK_COMMANDS, TALK_KEPT, remote};
    let shares = weavr_policy::Capability::View.is_open();
    let shares = shares.then_some(remote::SHARE_FEATURE);
    let seals = [weavr_protocol::SEALED, weavr_protocol::sealed::SEALED_HELD];
    let seals = seals
        .into_iter()
        .filter(|_| cfg!(feature = "lock-messages"));
    let always = [
        remote::FEATURE,
        TALK,
        TALK_KEPT,
        TALK_COMMANDS,
        PHONE_NOTICE,
    ];
    always.into_iter().chain(shares).chain(seals).collect()
}

/// The first word on a link.
fn hello(team_key: Option<String>) -> serde_json::Value {
    let mut hello = serde_json::json!({
        "version": weavr_protocol::VERSION,
        "type": "hello",
        "message_id": format!("msg_{:x}", now_ms()),
        "sent_at": weavr_types::iso8601_utc(now_ms()),
        "body": {"client_version": env!("CARGO_PKG_VERSION"), "versions": weavr_protocol::SUPPORTED,
            "features": features()}
    });
    if let Some(key) = team_key {
        hello["body"]["team_key"] = key.into();
    }
    hello
}

pub struct Link {
    paths: StatePaths,
    runtime: tokio::runtime::Handle,
    state: Arc<Mutex<LinkState>>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    outbox: Outbox,
    hooks: Arc<std::sync::OnceLock<Arc<dyn LinkHooks>>>,
    /// Numbers the wishes of phones.
    wishes: AtomicU64,
}

/// The link that stands.
struct Standing {
    /// The id of the account that is linked.
    account: String,
    /// What the relay at the other end can do.
    features: Vec<String>,
    /// The connection's queue of outgoing envelopes.
    out: tokio::sync::mpsc::UnboundedSender<String>,
    /// A phone of this account wants notices, as the relay said on this link; the number of that
    /// wish. A new link begins without.
    wanted: Option<u64>,
}

/// `None` while not linked.
type Outbox = Arc<Mutex<Option<Standing>>>;

fn set(state: &Mutex<LinkState>, value: LinkState) {
    if let Ok(mut guard) = state.lock() {
        *guard = value;
    }
}

impl Link {
    /// Starts linking if this computer is logged in.
    pub fn start(paths: StatePaths, runtime: tokio::runtime::Handle) -> Link {
        Link {
            paths,
            runtime,
            state: Arc::new(Mutex::new(LinkState::Local)),
            task: Mutex::new(None),
            outbox: Arc::new(Mutex::new(None)),
            hooks: Arc::new(std::sync::OnceLock::new()),
            wishes: AtomicU64::default(),
        }
    }

    /// Sets what handles routed envelopes, then links if logged in.
    pub fn begin(&self, hooks: Arc<dyn LinkHooks>) {
        let _ = self.hooks.set(hooks);
        self.reload();
    }

    /// Sends an envelope of `account` if that one is linked; `false` otherwise (the caller keeps
    /// its state).
    pub fn send(&self, account: &str, envelope: &weavr_protocol::Envelope) -> bool {
        let Ok(text) = serde_json::to_string(envelope) else {
            return false;
        };
        let outbox = self.outbox.lock();
        outbox.is_ok_and(|o| {
            let its = o.as_ref().filter(|link| link.account == account);
            its.is_some_and(|link| link.out.send(text).is_ok())
        })
    }

    /// Sends what `word` says of the account that is linked, if the relay can do `feature`. No two
    /// of these overlap: whichever looked last is also sent last.
    pub fn tell(&self, feature: &str, word: impl FnOnce(&str) -> Option<weavr_protocol::Envelope>) {
        let Ok(outbox) = self.outbox.lock() else {
            return;
        };
        if let Some(link) = &*outbox
            && link.features.iter().any(|f| f == feature)
            && let Some(envelope) = word(&link.account)
            && let Ok(text) = serde_json::to_string(&envelope)
        {
            let _ = link.out.send(text);
        }
    }

    /// The relay said whether a phone wants notices (`notify-1`). From one that did not name the
    /// feature that means nothing.
    pub fn phones_want(&self, wanted: bool) {
        let Ok(mut outbox) = self.outbox.lock() else {
            return;
        };
        let Some(link) = outbox.as_mut() else {
            return;
        };
        let can = link.features.iter().any(|f| f == PHONE_NOTICE);
        link.wanted = (wanted && can).then(|| {
            let next = || self.wishes.fetch_add(1, Ordering::Relaxed);
            link.wanted.unwrap_or_else(next)
        });
    }

    /// The wish of a phone of the account that is linked now; another number is another wish,
    /// also after another link.
    pub fn wish(&self) -> Option<u64> {
        let outbox = self.outbox.lock().ok()?;
        let link = outbox.as_ref().filter(|link| !link.out.is_closed())?;
        link.wanted
    }

    /// Sends what was found for this wish, if it still stands.
    pub fn notify(&self, wish: u64, envelope: &weavr_protocol::Envelope) {
        if let Ok(outbox) = self.outbox.lock()
            && let Some(link) = outbox.as_ref().filter(|link| link.wanted == Some(wish))
            && let Ok(text) = serde_json::to_string(envelope)
        {
            let _ = link.out.send(text);
        }
    }

    /// Whether the relay of the link that stands named this feature.
    #[cfg(feature = "lock-messages")]
    pub fn knows(&self, feature: &str) -> bool {
        let outbox = self.outbox.lock();
        outbox.is_ok_and(|o| {
            let mut named = o.iter().flat_map(|link| &link.features);
            named.any(|f| f == feature)
        })
    }

    /// Whether an envelope of `account` could leave now.
    pub fn stands(&self, account: &str) -> bool {
        let outbox = self.outbox.lock();
        outbox.is_ok_and(|o| {
            let its = o.as_ref().filter(|link| link.account == account);
            its.is_some_and(|link| !link.out.is_closed())
        })
    }

    pub fn state(&self) -> LinkState {
        self.state.lock().map_or(LinkState::Local, |s| s.clone())
    }

    /// Ends the link, and waits until nothing that came over it is being worked on.
    pub async fn close(&self) {
        let task = self.task.lock().ok().and_then(|mut task| task.take());
        if let Some(task) = task {
            task.abort();
            let _ = task.await;
        }
    }

    /// Re-reads the account after `weavr login` or `logout` and links (or stops) accordingly.
    pub fn reload(&self) {
        if let Ok(mut task) = self.task.lock()
            && let Some(old) = task.take()
        {
            old.abort();
        }
        let Some(account) = account::load(&self.paths) else {
            set(&self.state, LinkState::Local);
            return;
        };
        // The service answers nobody before this returns, so nothing is waited for here.
        let credential = match credentials::credential_at_hand(&account) {
            Ok(Some(credential)) => Some(credential),
            Err(e) if credentials::is_out_of_reach(&e) => None,
            Ok(None) | Err(_) => {
                set(&self.state, LinkState::CredentialMissing);
                return;
            }
        };
        let wiring = Wiring {
            state: Arc::clone(&self.state),
            outbox: Arc::clone(&self.outbox),
            hooks: Arc::clone(&self.hooks),
        };
        let handle = self.runtime.spawn(async move {
            let credential = match credential {
                Some(credential) => credential,
                None => within_reach(&account, &wiring.state).await,
            };
            run(account, credential, wiring).await;
        });
        if let Ok(mut task) = self.task.lock() {
            *task = Some(handle);
        }
    }
}

/// The credential, once it can be read: a desktop unlocks its keyring when somebody logs in there,
/// which can be after the service has started. Nobody is asked to do so.
async fn within_reach(account: &Account, state: &Mutex<LinkState>) -> String {
    set(state, LinkState::Connecting);
    loop {
        let of = account.clone();
        let read = tokio::task::spawn_blocking(move || credentials::credential(&of));
        if let Ok(Some(credential)) = read.await {
            return credential;
        }
        set(state, LinkState::CredentialMissing);
        tokio::time::sleep(LOOKS_AGAIN).await;
    }
}

/// How one connection ended.
enum Ended {
    /// The device was removed or its credential no longer works: do not retry.
    Removed,
    /// Connected for a while, then lost: retry soon.
    Lost(String),
    /// Could not connect: retry with a growing wait.
    Failed(String),
}

fn jitter(base: Duration) -> Duration {
    let mut byte = [0u8; 1];
    let _ = getrandom::fill(&mut byte);
    base + base.mul_f64(f64::from(byte[0]) / 512.0)
}

/// What a connection shares with the service.
struct Wiring {
    state: Arc<Mutex<LinkState>>,
    outbox: Outbox,
    hooks: Arc<std::sync::OnceLock<Arc<dyn LinkHooks>>>,
}

async fn run(account: Account, credential: String, wiring: Wiring) {
    let state = &wiring.state;
    let mut backoff = Duration::from_secs(1);
    loop {
        set(state, LinkState::Connecting);
        let ended = connect_once(&account, &credential, &wiring).await;
        if let Ok(mut outbox) = wiring.outbox.lock() {
            *outbox = None;
        }
        let detail = match ended {
            Ended::Removed => {
                tracing::info!("the relay no longer accepts this device");
                if let Some(hooks) = wiring.hooks.get() {
                    hooks.removed();
                }
                set(state, LinkState::Removed);
                return;
            }
            Ended::Lost(detail) => {
                backoff = Duration::from_secs(1);
                detail
            }
            Ended::Failed(detail) => detail,
        };
        let wait = jitter(backoff);
        tracing::info!(%detail, wait_s = wait.as_secs(), "link down; retrying");
        set(
            state,
            LinkState::Disconnected {
                retry_in_secs: wait.as_secs(),
                detail,
            },
        );
        tokio::time::sleep(wait).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

/// The relay's address for WebSockets, without a slash at the end.
fn ws_base(server: &str) -> String {
    let base = server.trim_end_matches('/');
    let ws = base
        .strip_prefix("https://")
        .map(|r| format!("wss://{r}"))
        .or_else(|| base.strip_prefix("http://").map(|r| format!("ws://{r}")));
    ws.unwrap_or_else(|| base.to_owned())
}

async fn connect_once(account: &Account, credential: &str, wiring: &Wiring) -> Ended {
    let state = &wiring.state;
    let Ok(mut request) = format!("{}/link", ws_base(&account.server)).into_client_request() else {
        return Ended::Failed("invalid server address".into());
    };
    let Ok(value) = format!("Bearer {credential}").parse() else {
        return Ended::Removed;
    };
    request.headers_mut().insert("authorization", value);
    let mut ws = match tokio_tungstenite::connect_async(request).await {
        Ok((ws, _)) => ws,
        Err(tokio_tungstenite::tungstenite::Error::Http(reply))
            if reply.status().as_u16() == 401 =>
        {
            return Ended::Removed;
        }
        Err(e) => return Ended::Failed(e.to_string()),
    };
    #[cfg(feature = "lock-messages")]
    let team_key = wiring.hooks.get().and_then(|hooks| hooks.team_key(account));
    #[cfg(not(feature = "lock-messages"))]
    let team_key = None;
    if ws
        .send(Message::text(hello(team_key).to_string()))
        .await
        .is_err()
    {
        return Ended::Failed("the relay closed the link".into());
    }
    let welcomed = tokio::time::timeout(WELCOME_WAIT, async {
        while let Some(Ok(message)) = ws.next().await {
            if let Message::Text(text) = message {
                return weavr_protocol::parse(text.as_str()).ok();
            }
        }
        None
    })
    .await;
    let features = match welcomed {
        Ok(Some(e)) if e.kind == weavr_protocol::Kind::Welcome => {
            let body = serde_json::from_value::<weavr_protocol::WelcomeBody>(e.body);
            #[cfg(feature = "lock-messages")]
            if let (Some(hooks), Ok(body)) = (wiring.hooks.get(), &body) {
                hooks.server_time(&body.server_time);
            }
            body.map(|body| body.features).unwrap_or_default()
        }
        Ok(Some(e)) if is_removal(&e) => return Ended::Removed,
        Ok(Some(_)) => return Ended::Failed("the relay refused this version".into()),
        _ => return Ended::Failed("no welcome from the relay".into()),
    };
    set(state, LinkState::Connected { since_ms: now_ms() });
    tracing::info!(server = %account.server, "linked to the relay");
    let (out, mut outgoing) = tokio::sync::mpsc::unbounded_channel::<String>();
    if let Ok(mut outbox) = wiring.outbox.lock() {
        *outbox = Some(Standing {
            account: account.account_id.clone(),
            features: features.clone(),
            out,
            wanted: None,
        });
    }
    let hooks = wiring.hooks.get().cloned();
    if let Some(h) = &hooks {
        h.linked();
        h.welcomed(&features);
    }
    let (idle, tick) = limits();
    let mut ping = tokio::time::interval(tick);
    ping.tick().await;
    let mut last_heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            message = ws.next() => {
                last_heard = tokio::time::Instant::now();
                match message {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(e) = weavr_protocol::parse(text.as_str()) {
                            if is_removal(&e) {
                                return Ended::Removed;
                            }
                            if is_from_relay(&e, "superseded") {
                                return Ended::Failed("another link of this computer took over".into());
                            }
                            if let Some(h) = &hooks {
                                h.envelope(e);
                            }
                        }
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Ended::Lost("the link was closed".into()),
                    Some(Ok(_)) => {}
                }
            }
            Some(text) = outgoing.recv() => {
                if ws.send(Message::text(text)).await.is_err() {
                    return Ended::Lost("the link was closed".into());
                }
            }
            _ = ping.tick() => {
                if let Some(h) = &hooks {
                    h.linked();
                }
                if last_heard.elapsed() > idle {
                    return Ended::Lost("the relay stopped answering".into());
                }
                if ws.send(Message::Ping(Vec::new().into())).await.is_err() {
                    return Ended::Lost("the link was closed".into());
                }
            }
        }
    }
}

/// An error envelope with `code` sent by the relay itself (not by a peer it routed).
fn is_from_relay(envelope: &weavr_protocol::Envelope, code: &str) -> bool {
    envelope.kind == weavr_protocol::Kind::Error
        && envelope.sender_account_id.as_deref() == Some(weavr_protocol::RELAY_ACCOUNT)
        && envelope.body.get("code").and_then(|c| c.as_str()) == Some(code)
}

/// The relay's word that this device's credential is no longer valid.
fn is_removal(envelope: &weavr_protocol::Envelope) -> bool {
    is_from_relay(envelope, "unauthenticated")
}

/// How long the relay may take to take note of a stream's end. A socket dropped earlier can
/// lose the last frame and the code.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

/// The address of a remote stream (`remote-1` §3.9); `None` unless `stream` has the shape of a
/// stream's id, as it becomes part of the address.
pub fn remote_url(server: &str, stream: &str) -> Option<String> {
    is_stream_id(stream).then(|| format!("{}/link/remote/{stream}", ws_base(server)))
}

/// Joins the remote stream at `address` with this device's credential. The relay takes each id
/// once, so nothing is tried twice.
pub async fn join_stream(
    address: &str,
    credential: &str,
) -> Result<impl Frames + 'static + use<>, Error> {
    // Says nothing of the value: it is a credential.
    let not_a_header = |_| Error::Io(io::Error::from(io::ErrorKind::InvalidInput));
    let mut request = address.into_client_request()?;
    let bearer = format!("Bearer {credential}").parse();
    let headers = request.headers_mut();
    headers.insert("authorization", bearer.map_err(not_a_header)?);
    let protocol = SUBPROTOCOL.parse().map_err(not_a_header)?;
    headers.insert("sec-websocket-protocol", protocol);
    // Keys are small and must not wait for one another.
    let without_delay = true;
    let config = Some(stream_config());
    let (socket, _) =
        tokio_tungstenite::connect_async_with_config(request, config, without_delay).await?;
    Ok(StreamSocket(socket))
}

fn stream_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME))
}

struct StreamSocket<S>(WebSocketStream<S>);

impl<S: AsyncRead + AsyncWrite + Unpin + Send> Frames for StreamSocket<S> {
    async fn recv(&mut self) -> Option<Vec<u8>> {
        loop {
            match self.0.next().await? {
                Ok(Message::Binary(frame)) => return Some(frame.into()),
                Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
                // Nothing of ours is text or longer than a frame: an empty frame is refused
                // like any other that is no record.
                Ok(Message::Text(_)) | Err(Error::Capacity(_)) => return Some(Vec::new()),
                Ok(Message::Close(_)) | Err(_) => return None,
            }
        }
    }

    async fn send(&mut self, frame: Vec<u8>) -> io::Result<()> {
        let sent = self.0.send(Message::binary(frame)).await;
        sent.map_err(io::Error::other)
    }

    async fn close(&mut self, code: Option<CloseCode>) {
        let frame = CloseFrame {
            code: code.map_or(coding::CloseCode::Normal, |c| c.as_u16().into()),
            reason: "".into(),
        };
        let _ = tokio::time::timeout(CLOSE_WAIT, async {
            if self.0.close(Some(frame)).await.is_ok() {
                while let Some(Ok(_)) = self.0.next().await {}
            }
        })
        .await;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use tokio::io::DuplexStream;
    use tokio_tungstenite::tungstenite::protocol::Role;
    use weavr_protocol::{TALK, TALK_COMMANDS, TALK_KEPT};

    use super::*;

    impl Link {
        /// Stands in for a connection of `account`: what leaves arrives here, until this is
        /// dropped.
        pub(crate) fn stand_in(
            &self,
            account: &str,
        ) -> tokio::sync::mpsc::UnboundedReceiver<String> {
            self.stand_in_with(account, &[])
        }

        /// The same to a relay that can do `features`.
        pub(crate) fn stand_in_with(
            &self,
            account: &str,
            features: &[&str],
        ) -> tokio::sync::mpsc::UnboundedReceiver<String> {
            let (out, rx) = tokio::sync::mpsc::unbounded_channel();
            *self.outbox.lock().unwrap() = Some(Standing {
                account: account.to_owned(),
                features: features.iter().map(|f| (*f).to_owned()).collect(),
                out,
                wanted: None,
            });
            rx
        }

        /// The same for something that came over it and is being worked on.
        pub(crate) fn works_on(&self, work: impl FnOnce() + Send + 'static) {
            let task = self.runtime.spawn(async move { work() });
            *self.task.lock().unwrap() = Some(task);
        }
    }

    /// Both ends of a joined stream, over memory.
    async fn both() -> (StreamSocket<DuplexStream>, WebSocketStream<DuplexStream>) {
        let (device, relay) = tokio::io::duplex(1 << 20);
        let config = Some(stream_config());
        let device = WebSocketStream::from_raw_socket(device, Role::Client, config).await;
        let relay = WebSocketStream::from_raw_socket(relay, Role::Server, None).await;
        (StreamSocket(device), relay)
    }

    /// `remote-2`: the relay calls it to a sharing only when it says so. Whether it opens typing
    /// the relay does not learn from it.
    #[test]
    fn a_computer_says_that_it_shares_terminals() {
        let remote = ["remote.1", weavr_protocol::remote::SHARE_FEATURE];
        let talks = [TALK, TALK_KEPT, TALK_COMMANDS];
        for always in talks.into_iter().chain(remote).chain(["phone.notice.1"]) {
            assert!(features().contains(&always), "{always}");
        }
        // Nothing else about terminals, whatever this build opens.
        let named = features().into_iter().filter(|f| f.starts_with("remote."));
        assert_eq!(named.collect::<Vec<_>>(), remote);
    }

    /// `conversation-10`: a release says nothing of keys, and no other build says that there is one
    /// where there is none.
    #[test]
    fn hello_names_a_key_only_where_there_is_one() {
        let body = |key: Option<&str>| {
            let hello = weavr_protocol::parse(&hello(key.map(str::to_owned)).to_string());
            serde_json::from_value::<weavr_protocol::HelloBody>(hello.unwrap().body).unwrap()
        };
        let named = |features: &[String]| features.iter().any(|f| f == weavr_protocol::SEALED);
        let without = hello(None);
        assert!(without["body"].get("team_key").is_none());
        let locks = cfg!(feature = "lock-messages");
        assert_eq!(named(&body(None).features), locks);
        assert_eq!(body(Some("0a")).team_key.as_deref(), Some("0a"));
    }

    /// `identity-3`: whatever was begun for an account that left ends with it.
    #[tokio::test]
    async fn ac_8_nothing_leaves_over_the_link_of_another_account() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let link = Link::start(paths, tokio::runtime::Handle::current());
        let bye = |id: &str| {
            let (kind, body) = (weavr_protocol::Kind::Cancel, serde_json::Value::Null);
            weavr_protocol::from_relay(kind, id.into(), "x".into(), body)
        };
        assert!(!link.send("acc_elif", &bye("msg_1")), "nobody is linked");
        let mut left = link.stand_in("acc_deniz");
        assert!(!link.send("acc_elif", &bye("msg_2")));
        assert!(link.send("acc_deniz", &bye("msg_3")));
        assert!(left.try_recv().unwrap().contains("msg_3"));
        assert!(left.try_recv().is_err());
    }

    #[tokio::test]
    async fn only_binary_messages_up_to_a_frame_are_taken() {
        let (mut device, mut relay) = both().await;
        relay.send(Message::Ping(vec![1].into())).await.unwrap();
        let largest = vec![3; MAX_FRAME];
        relay.send(Message::binary(largest.clone())).await.unwrap();
        assert_eq!(device.recv().await, Some(largest));
        relay.send(Message::text("merhaba")).await.unwrap();
        assert_eq!(device.recv().await, Some(vec![]), "refused as no frame");
        let longer = Message::binary(vec![3; MAX_FRAME + 1]);
        relay.send(longer).await.unwrap();
        assert_eq!(device.recv().await, Some(vec![]), "and so is a longer one");
    }

    /// The browser types while the computer ends the stream: the last frame and the code must
    /// arrive all the same.
    #[tokio::test]
    async fn the_last_frame_and_the_code_arrive_while_the_other_side_still_sends() {
        let (mut device, mut relay) = both().await;
        for _ in 0..200 {
            relay.send(Message::binary(vec![3; 100])).await.unwrap();
        }
        device.send(vec![3, 9, 9]).await.unwrap();
        let closing = async { device.close(Some(CloseCode::EndedByOwner)).await };
        let reading = async {
            let mut got = Vec::new();
            while let Some(Ok(message)) = relay.next().await {
                got.push(message);
            }
            drop(relay);
            got
        };
        let ((), got) = tokio::join!(closing, reading);
        assert_eq!(got[0], Message::binary(vec![3, 9, 9]));
        let Message::Close(Some(frame)) = &got[1] else {
            panic!("{got:?}");
        };
        assert_eq!(u16::from(frame.code), 4007);
    }

    /// One byte a second, inside a message that never gets whole: the time runs for the whole
    /// message, so this is the same as silence.
    #[tokio::test(start_paused = true)]
    async fn a_first_message_that_comes_byte_by_byte_is_not_waited_for() {
        use tokio::io::AsyncWriteExt;

        use crate::remote_access::access::tests::{call, home_with};
        use crate::remote_access::messages::{Look, Person};
        use crate::remote_access::noise::DeviceKey;
        use crate::remote_access::ops::{Letter, Local, No, Press};
        use crate::remote_access::questions::Asked;
        use crate::remote_access::{RemoteLimits, stream};

        /// Never asked: the browser gets nowhere.
        struct Nothing;
        impl Local for Nothing {
            fn state(&self) -> weavr_protocol::remote::StateBody {
                panic!("asked")
            }
            fn process(
                &self,
                _: &str,
            ) -> Result<Arc<weavr_session::PtyProcess>, weavr_protocol::remote::RemoteError>
            {
                panic!("asked")
            }
            fn start(
                &self,
                _: &str,
                _: weavr_session::TermSize,
            ) -> Result<String, weavr_protocol::remote::RemoteError> {
                panic!("asked")
            }
            fn chat(
                &self,
                _: &str,
                _: crate::remote_access::chat::ChatLook,
            ) -> Result<(weavr_protocol::remote::ChatBody, u64), weavr_protocol::remote::RemoteError>
            {
                panic!("asked")
            }
            fn chat_offers(
                &self,
                _: &str,
            ) -> Result<crate::remote_access::chat::Offers, weavr_protocol::remote::RemoteError>
            {
                panic!("asked")
            }
            fn chat_does(
                &self,
                _: &str,
                _: crate::remote_access::chat::ChatDoes,
            ) -> Result<Option<String>, crate::remote_access::ops::No> {
                panic!("asked")
            }
            fn show_server(
                &self,
                _: &str,
                _: &str,
                _: weavr_session::TermSize,
            ) -> Result<String, weavr_protocol::remote::RemoteError> {
                panic!("asked")
            }
            fn rename(&self, _: &str, _: &str) -> Result<(), weavr_protocol::remote::RemoteError> {
                panic!("asked")
            }
            fn terminate(&self, _: &str) -> Result<(), weavr_protocol::remote::RemoteError> {
                panic!("asked")
            }
            fn look(
                &self,
                _: &str,
            ) -> Result<weavr_protocol::remote::WorkBody, weavr_protocol::remote::RemoteError>
            {
                panic!("asked")
            }
            fn icon(&self, _: &str) -> Result<Vec<u8>, weavr_protocol::remote::RemoteError> {
                panic!("asked")
            }
            fn questions(&self, _: &str) -> Vec<Asked> {
                panic!("asked")
            }
            fn decide(&self, _: &Press, _: crate::conversation::Owner<'_>) -> Result<(), No> {
                panic!("asked")
            }
            fn messages(&self, _: &str, _: Option<u64>) -> Option<Look> {
                panic!("asked")
            }
            fn people(&self, _: &str, _: &str) -> Result<Vec<Person>, No> {
                panic!("asked")
            }
            fn own_commands(&self, _: &str) -> Vec<String> {
                panic!("asked")
            }
            fn write(&self, _: &Letter, _: &str, _: &dyn Fn() -> bool) -> Result<(), No> {
                panic!("asked")
            }
            fn read_these(&self, _: &str, _: &str, _: &[(String, String)]) {
                panic!("asked")
            }
        }

        let limits = RemoteLimits::default();
        let home = home_with(limits);
        let ticket = home.access.admit(&call()).unwrap();
        let (device, relay) = tokio::io::duplex(1 << 20);
        let socket = WebSocketStream::from_raw_socket(device, Role::Client, None).await;
        let (_unread, mut relay) = tokio::io::split(relay);
        let trickle = tokio::spawn(async move {
            // A binary message of 100 bytes, as its header says.
            relay.write_all(&[0x82, 100]).await.unwrap();
            for _ in 0..100 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if relay.write_all(&[1]).await.is_err() {
                    return;
                }
            }
            panic!("it was read to the end");
        });
        let start = tokio::time::Instant::now();
        let key = DeviceKey::generate().unwrap();
        stream::run(StreamSocket(socket), key, ticket, Arc::new(Nothing)).await;
        let took = start.elapsed();
        assert!(took >= limits.hello_wait, "{took:?}");
        assert!(took <= limits.hello_wait + 2 * CLOSE_WAIT, "{took:?}");
        trickle.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_relay_that_does_not_answer_the_close_is_left() {
        let (mut device, _silent) = both().await;
        let start = tokio::time::Instant::now();
        device.close(None).await;
        assert_eq!(start.elapsed().as_secs(), CLOSE_WAIT.as_secs());
    }

    #[test]
    fn only_a_streams_id_becomes_part_of_an_address() {
        let id = "rst_3132333435363738393a3b3c";
        for (server, ws) in [
            ("https://weavr.example.org/", "wss://weavr.example.org"),
            ("http://127.0.0.1:8080", "ws://127.0.0.1:8080"),
        ] {
            let expected = format!("{ws}/link/remote/{id}");
            assert_eq!(remote_url(server, id), Some(expected));
        }
        for odd in [
            "",
            "rst_",
            "rst_../../api/devices/devices",
            "rst_3132333435363738393a3b3",
            "rst_3132333435363738393A3B3C",
            "rst_3132333435363738393a3b3c/",
            "ses_3132333435363738393a3b3c",
        ] {
            assert_eq!(remote_url("https://weavr.example.org", odd), None, "{odd}");
        }
    }
}
