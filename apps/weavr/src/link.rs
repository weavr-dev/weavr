//! The local service's outbound link to the relay (`relay-1` §3.1). Opened only when this
//! computer is logged in (WR-ARC-03); while it is down, local sessions go on untouched. It
//! reconnects with growing, randomised waits, and stops for good when the device is removed.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::account::{self, Account};
use crate::ipc::LinkState;
use crate::paths::StatePaths;

/// Longest wait between reconnection attempts.
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// How long the relay may take to answer `hello`.
const WELCOME_WAIT: Duration = Duration::from_secs(10);
/// A link silent this long (not even a pong) is taken for dead and reconnected (B3 review).
/// `WEAVR_LINK_IDLE_SECS` changes it, for tests.
const IDLE: Duration = Duration::from_secs(75);

fn idle_limit() -> Duration {
    std::env::var("WEAVR_LINK_IDLE_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(IDLE, Duration::from_secs)
}

/// What the local service does with the link: envelopes routed to this device, and a regular
/// tick while linked (directory and pending answers, R-7 and R-9). Set once at start.
pub trait LinkHooks: Send + Sync + 'static {
    fn envelope(&self, envelope: weavr_protocol::Envelope);
    fn linked(&self);
}

pub struct Link {
    paths: StatePaths,
    runtime: tokio::runtime::Handle,
    state: Arc<Mutex<LinkState>>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The open connection's queue of outgoing envelopes; `None` while not linked.
    outbox: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>>,
    hooks: Arc<std::sync::OnceLock<Arc<dyn LinkHooks>>>,
}

fn set(state: &Arc<Mutex<LinkState>>, value: LinkState) {
    if let Ok(mut guard) = state.lock() {
        *guard = value;
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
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
        }
    }

    /// Sets what handles routed envelopes, then links if logged in.
    pub fn begin(&self, hooks: Arc<dyn LinkHooks>) {
        let _ = self.hooks.set(hooks);
        self.reload();
    }

    /// Sends an envelope if linked; `false` otherwise (the caller keeps its state).
    pub fn send(&self, envelope: &weavr_protocol::Envelope) -> bool {
        let Ok(text) = serde_json::to_string(envelope) else {
            return false;
        };
        self.outbox
            .lock()
            .ok()
            .and_then(|o| o.as_ref().map(|tx| tx.send(text).is_ok()))
            .unwrap_or(false)
    }

    pub fn state(&self) -> LinkState {
        self.state.lock().map_or(LinkState::Local, |s| s.clone())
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
        let Some(credential) = account::credential(&account) else {
            set(&self.state, LinkState::CredentialMissing);
            return;
        };
        let wiring = Wiring {
            state: Arc::clone(&self.state),
            outbox: Arc::clone(&self.outbox),
            hooks: Arc::clone(&self.hooks),
        };
        let handle = self.runtime.spawn(run(account, credential, wiring));
        if let Ok(mut task) = self.task.lock() {
            *task = Some(handle);
        }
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
    outbox: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>>,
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

fn link_url(server: &str) -> String {
    let base = server.trim_end_matches('/');
    let ws = base
        .strip_prefix("https://")
        .map(|r| format!("wss://{r}"))
        .or_else(|| base.strip_prefix("http://").map(|r| format!("ws://{r}")));
    format!("{}/link", ws.unwrap_or_else(|| base.to_owned()))
}

async fn connect_once(account: &Account, credential: &str, wiring: &Wiring) -> Ended {
    let state = &wiring.state;
    let Ok(mut request) = link_url(&account.server).into_client_request() else {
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
    let hello = serde_json::json!({
        "version": weavr_protocol::VERSION,
        "type": "hello",
        "message_id": format!("msg_{:x}", now_ms()),
        "sent_at": crate::output::iso8601_utc(now_ms()),
        "body": {"client_version": env!("CARGO_PKG_VERSION"), "versions": weavr_protocol::SUPPORTED}
    });
    if ws.send(Message::text(hello.to_string())).await.is_err() {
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
    match welcomed {
        Ok(Some(e)) if e.kind == weavr_protocol::Kind::Welcome => {}
        Ok(Some(e)) if is_removal(&e) => return Ended::Removed,
        Ok(Some(_)) => return Ended::Failed("the relay refused this version".into()),
        _ => return Ended::Failed("no welcome from the relay".into()),
    }
    set(state, LinkState::Connected { since_ms: now_ms() });
    tracing::info!(server = %account.server, "linked to the relay");
    let (tx, mut outgoing) = tokio::sync::mpsc::unbounded_channel::<String>();
    if let Ok(mut outbox) = wiring.outbox.lock() {
        *outbox = Some(tx);
    }
    let hooks = wiring.hooks.get().cloned();
    if let Some(h) = &hooks {
        h.linked();
    }
    let idle = idle_limit();
    let mut ping = tokio::time::interval(idle / 3);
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
