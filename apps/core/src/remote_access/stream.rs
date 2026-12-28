//! One stream between a browser and this computer (`remote-1` §3.3, §3.8): handshake, `hello`,
//! marker, `welcome`, and then terminals and requests until one of them ends it. Knows neither
//! the network nor the service; it gets both.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until, timeout};
use weavr_policy::Operation;
use weavr_protocol::remote::{
    ByeReason, CloseCode, ControlReader, FrameKind, FromBrowser, MAX_CONTROL_UP, OwnerDecision,
    QUESTIONS_FEATURE, QuestionsBody, Record, RemoteError, SizeOwner, StateBody, ToBrowser,
    control_records, from_browser, prologue,
};
use weavr_session::{Change, Owner};
use weavr_types::shown_text;

use super::RemoteLimits;
use super::access::{Approval, Gate, PairError, Ticket};
use super::noise::{Accepted, Channel, DeviceKey, NoiseError, Responder, Step};
use super::ops::{self, Local, No, Op, Press, approves};
use super::questions;
use super::state;
use super::timers::{Due, Timers};
use super::typist::Typist;
use super::view::{ForTeammate, Gauge, Shown, show};
use super::work;
use crate::conversation::Choice;
use crate::sizes::Seat;

/// How often the state is looked at, and whether everything the stream rests on still holds.
const LOOK: Duration = Duration::from_secs(1);
/// How long a new view waits for the threads of closed ones to end.
const THREAD_LOOK: Duration = Duration::from_millis(10);
const THREAD_LOOKS: u32 = 20;
/// What a browser may call its version, in characters.
const MAX_CLIENT: usize = 64;
/// Requests that may wait while another is carried out.
const MAX_WAITING: usize = 16;
/// Pieces of output that may wait for the network, all views together.
const QUEUE: usize = 4;

/// What carries the frames: a WebSocket, or a test's memory.
pub trait Frames: Send {
    /// The next frame; `None` once the other side is gone. Loses nothing when dropped early.
    fn recv(&mut self) -> impl Future<Output = Option<Vec<u8>>> + Send;
    fn send(&mut self, frame: Vec<u8>) -> impl Future<Output = io::Result<()>> + Send;
    /// Ends it, with one of our codes or an ordinary close, and waits a moment for the other
    /// side: a socket dropped at once can lose what was sent last.
    fn close(&mut self, code: Option<CloseCode>) -> impl Future<Output = ()> + Send;
}

/// What a stream's tasks have for the browser.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Record(Record),
    /// A view's process ended; nothing of the view follows.
    Ended {
        view: u16,
        code: Option<i32>,
    },
    Sized {
        view: u16,
        change: Change,
    },
    Done {
        id: u32,
        result: Result<Option<String>, No>,
    },
    /// What was read for a request.
    Read {
        what: Reading,
        id: u32,
        result: Result<ToBrowser, No>,
    },
    State(StateBody),
    /// How the questions of teammates stand.
    Questions(QuestionsBody),
}

/// What a browser can have read, beside the requests that change something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reading {
    Work,
    Icon,
    Question,
}

/// Why a stream ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The other side is gone.
    Gone,
    /// The browser said goodbye.
    Left,
    /// Only the code tells: there is no channel yet, or it broke.
    Code(CloseCode),
    /// Said inside the encryption where there is one, and by the code.
    Bye(ByeReason),
}

fn code_of(reason: ByeReason) -> CloseCode {
    match reason {
        ByeReason::EndedByOwner => CloseCode::EndedByOwner,
        ByeReason::Renew => CloseCode::Renew,
        ByeReason::NoSign => CloseCode::NoSign,
        ByeReason::Invalid => CloseCode::Invalid,
        ByeReason::NotPaired => CloseCode::NotPaired,
        ByeReason::Internal => CloseCode::Internal,
    }
}

const INVALID: End = End::Bye(ByeReason::Invalid);

/// Talks to the browser until the stream ends.
pub async fn run(frames: impl Frames, key: DeviceKey, ticket: Ticket, local: Arc<dyn Local>) {
    let mut wire = Wire {
        frames,
        limits: *ticket.access().limits(),
        cut: ticket.cut(),
        channel: None,
    };
    let mut guard = JoinSet::new();
    if let Some(over) = ticket.over() {
        guard.spawn(over);
    }
    let end = match greet(&mut wire, &key, &ticket).await {
        Ok(hello) => talk(&mut wire, &ticket, &local, hello).await,
        Err(end) => end,
    };
    // From here on it is over for whatever still runs: no key is typed, no request begun.
    drop(ticket);
    tracing::info!(?end, "remote stream closed");
    wire.finish(end).await;
}

/// The frames, and the channel over them once there is one. Sealing a record and sending it
/// are one step here: a sealed record that is not sent breaks the channel for the browser.
struct Wire<F> {
    frames: F,
    limits: RemoteLimits,
    cut: watch::Receiver<Option<ByeReason>>,
    channel: Option<Channel>,
}

async fn cut_off(cut: &mut watch::Receiver<Option<ByeReason>>) -> End {
    let reason = cut.wait_for(Option::is_some).await;
    End::Bye(reason.ok().and_then(|r| *r).unwrap_or(ByeReason::Internal))
}

impl<F: Frames> Wire<F> {
    /// The next frame of the handshake or the `hello`.
    async fn step(&mut self) -> Result<Vec<u8>, End> {
        tokio::select! {
            end = cut_off(&mut self.cut) => Err(end),
            frame = timeout(self.limits.hello_wait, self.frames.recv()) => match frame {
                Ok(frame) => frame.ok_or(End::Gone),
                Err(_) => Err(End::Code(CloseCode::Timeout)),
            },
        }
    }

    async fn send(&mut self, frame: Vec<u8>) -> Result<(), End> {
        let mut sending = std::pin::pin!(self.frames.send(frame));
        let end = tokio::select! {
            sent = timeout(self.limits.dead_after, &mut sending) => {
                return match sent {
                    Ok(sent) => sent.map_err(|_| End::Gone),
                    Err(_) => Err(End::Code(CloseCode::Timeout)),
                };
            }
            end = cut_off(&mut self.cut) => end,
        };
        // The frame gets a moment to go out, so that the browser can read why it ends.
        match timeout(self.limits.last_words, sending).await {
            Ok(Ok(())) => Err(end),
            _ => Err(match end {
                End::Bye(reason) => End::Code(code_of(reason)),
                other => other,
            }),
        }
    }

    async fn put(&mut self, record: &Record) -> Result<(), End> {
        let channel = self.channel.as_mut();
        let channel = channel.ok_or(End::Code(CloseCode::Internal))?;
        let sealed = channel.seal(&record.encode());
        self.send(sealed.map_err(|_| End::Code(CloseCode::Internal))?)
            .await
    }

    async fn tell(&mut self, message: &ToBrowser) -> Result<(), End> {
        let json = serde_json::to_vec(message).map_err(|_| End::Bye(ByeReason::Internal))?;
        for record in control_records(&json) {
            self.put(&record).await?;
        }
        Ok(())
    }

    /// The record in the browser's next frame.
    fn open(&mut self, frame: &[u8]) -> Result<Record, End> {
        let channel = self.channel.as_mut();
        let channel = channel.ok_or(End::Code(CloseCode::Internal))?;
        let raw = channel.open(frame).map_err(|_| INVALID)?;
        Record::decode(&raw).map_err(|_| INVALID)
    }

    /// Whether either direction used up its records (`remote-1` §3.3).
    fn worn(&self) -> bool {
        let most = self.limits.max_records;
        self.channel
            .as_ref()
            .is_some_and(|c| c.sealed() >= most || c.opened() >= most)
    }

    async fn finish(mut self, end: End) {
        let code = match end {
            End::Gone | End::Left => None,
            End::Code(code) => Some(code),
            End::Bye(reason) => {
                let bye = serde_json::to_vec(&ToBrowser::Bye { reason }).unwrap_or_default();
                // Not possible after a record that did not open, and not needed.
                let sealed = self
                    .channel
                    .as_mut()
                    .and_then(|c| c.seal(&Record::Control(bye).encode()).ok());
                if let Some(frame) = sealed {
                    let _ = timeout(self.limits.last_words, self.frames.send(frame)).await;
                }
                Some(code_of(reason))
            }
        };
        self.frames.close(code).await;
    }
}

/// The browser's `hello`, if this is one: its number.
fn hello_in(record: &[u8]) -> Option<u32> {
    // A `hello` is short: it never comes in parts.
    let Ok(Record::Control(json)) = Record::decode(record) else {
        return None;
    };
    match from_browser(&json) {
        Ok(Some(FromBrowser::Hello { id, client }))
            if json.len() <= MAX_CONTROL_UP && client.chars().count() <= MAX_CLIENT =>
        {
            Some(id)
        }
        _ => None,
    }
}

/// Everything up to the `hello`, whose number it gives. Only then is the browser there: a
/// first message can be a copy, and gets no further than the handshake's answer.
async fn greet<F: Frames>(
    wire: &mut Wire<F>,
    key: &DeviceKey,
    ticket: &Ticket,
) -> Result<u32, End> {
    let first = wire.step().await?;
    let kind = first.first().copied().and_then(FrameKind::from_byte);
    if !matches!(kind, Some(FrameKind::Connect | FrameKind::Pair)) {
        return Err(End::Code(CloseCode::Invalid));
    }
    if !ticket.may_shake() {
        return Err(End::Code(CloseCode::LimitExceeded));
    }
    let who = ticket.account();
    let about = |purpose| prologue(purpose, &who.account_id, &who.device_id);
    let (browser, hello) = if kind == Some(FrameKind::Pair) {
        let failed = |_: NoiseError| End::Code(CloseCode::PairFailed);
        let psk = ticket
            .pair_begin()
            .ok_or(End::Code(CloseCode::PairFailed))?;
        let responder = Responder::pair(key, &about(ticket.purpose(true)), &psk).map_err(failed)?;
        let Step::More { reply, next } = responder.step(&first, &|_| false).map_err(failed)? else {
            return Err(End::Code(CloseCode::Internal));
        };
        wire.send(reply).await?;
        let last = wire.step().await?;
        let Step::Done {
            who:
                Accepted::Paired {
                    browser,
                    label,
                    channel,
                },
            ..
        } = next.step(&last, &|_| false).map_err(failed)?
        else {
            return Err(End::Code(CloseCode::Internal));
        };
        let browser_id = ticket
            .pair_done(&psk, browser, &label)
            .map_err(|e| match e {
                PairError::CodeOver => End::Code(CloseCode::PairFailed),
                PairError::NotSaved => End::Code(CloseCode::Internal),
            })?;
        wire.channel = Some(channel);
        wire.tell(&ToBrowser::Paired { browser_id }).await?;
        let frame = wire.step().await?;
        let channel = wire.channel.as_mut();
        let record = channel.and_then(|c| c.open(&frame).ok()).ok_or(INVALID)?;
        (browser, hello_in(&record).ok_or(INVALID)?)
    } else {
        let responder = Responder::connect(key, &about(ticket.purpose(false)));
        let step = responder
            .and_then(|r| r.step(&first, &|k| ticket.knows(k)))
            .map_err(|e| match e {
                // A message sealed for another key of this computer: it pairs again.
                NoiseError::NotPaired | NoiseError::Failed => End::Code(CloseCode::NotPaired),
                NoiseError::Setup => End::Code(CloseCode::Internal),
                _ => End::Code(CloseCode::Invalid),
            })?;
        let Step::Done {
            reply: Some(reply),
            who: Accepted::Known(unproven),
        } = step
        else {
            return Err(End::Code(CloseCode::Internal));
        };
        wire.send(reply).await?;
        let browser = unproven.browser();
        let (channel, hello) = unproven
            .prove(&wire.step().await?, hello_in)
            .map_err(|_| End::Code(CloseCode::Invalid))?;
        wire.channel = Some(channel);
        (browser, hello)
    };
    ticket.proved(&browser).map_err(End::Bye)?;
    Ok(hello)
}

/// One terminal shown in the browser. Dropping it ends its tasks and gives the size back.
struct View {
    session: String,
    /// The browser typed in it.
    typed: bool,
    seat: Arc<Seat>,
    gauge: Arc<Gauge>,
    typist: Typist,
    /// The last size the browser was told.
    told: Change,
    _tasks: JoinSet<()>,
}

struct Talk<'a, F> {
    wire: &'a mut Wire<F>,
    ticket: &'a Ticket,
    local: &'a Arc<dyn Local>,
    reader: ControlReader,
    /// The numbers of requests and views already used.
    ids: HashSet<u32>,
    numbers: HashSet<u16>,
    views: HashMap<u16, View>,
    events: mpsc::Sender<Event>,
    ops: mpsc::Sender<(u32, Op)>,
    /// What is being read and not answered yet: one of each kind.
    reading: HashMap<Reading, JoinSet<()>>,
    state: Option<StateBody>,
    /// How the questions of teammates stood when the browser was last told.
    questions: Option<QuestionsBody>,
    /// The questions whose text it got, each by the number it had then.
    opened: HashMap<String, u64>,
    /// Has another owner for every thread that types for this stream.
    typists: Arc<()>,
}

async fn talk<F: Frames>(
    wire: &mut Wire<F>,
    ticket: &Ticket,
    local: &Arc<dyn Local>,
    hello: u32,
) -> End {
    let (events, mut happens) = mpsc::channel(QUEUE);
    let (ops, waiting) = mpsc::channel(MAX_WAITING);
    let mut tasks = JoinSet::new();
    let mut talk = Talk {
        wire,
        ticket,
        local,
        reader: ControlReader::new(MAX_CONTROL_UP),
        ids: HashSet::from([hello]),
        numbers: HashSet::new(),
        views: HashMap::new(),
        events: events.clone(),
        ops,
        reading: HashMap::new(),
        state: None,
        questions: None,
        opened: HashMap::new(),
        typists: Arc::default(),
    };
    if let Err(end) = talk.welcome(hello).await {
        return end;
    }
    tasks.spawn(carry_out(
        waiting,
        ticket.gate(),
        Arc::clone(local),
        events.clone(),
    ));
    let asked = asked_here(ticket);
    tasks.spawn(watch_state(Arc::clone(local), asked, events));
    let mut timers = Timers::new(talk.wire.limits, Instant::now());
    let mut look = tokio::time::interval(LOOK);
    loop {
        let went = tokio::select! {
            end = cut_off(&mut talk.wire.cut) => return end,
            frame = talk.wire.frames.recv() => match frame {
                Some(frame) => {
                    let took = talk.take(&frame).await;
                    timers.heard(Instant::now());
                    took
                }
                None => Err(End::Gone),
            },
            Some(event) = happens.recv() => talk.pass_on(event).await,
            () = sleep_until(timers.next()) => match timers.due(Instant::now()) {
                Some(Due::Ping) => talk.wire.tell(&ToBrowser::Ping).await,
                Some(Due::Dead) => Err(End::Code(CloseCode::Timeout)),
                Some(Due::Renew) => Err(End::Bye(ByeReason::Renew)),
                None => Ok(()),
            },
            _ = look.tick() => {
                talk.may(Operation::Watch)
            }
        };
        if let Err(end) = went {
            return end;
        }
        if talk.wire.worn() || talk.ids.len() > talk.wire.limits.max_requests {
            return End::Bye(ByeReason::Renew);
        }
    }
}

/// Requests one after another, each asked about again right before it is carried out.
async fn carry_out(
    mut waiting: mpsc::Receiver<(u32, Op)>,
    gate: Gate,
    local: Arc<dyn Local>,
    events: mpsc::Sender<Event>,
) {
    while let Some((id, op)) = waiting.recv().await {
        if !gate.allows(Operation::Other) {
            return;
        }
        let (gate, local) = (gate.clone(), Arc::clone(&local));
        let work = move || {
            // Again: waiting for a thread can take a while.
            let allowed = gate.allows(Operation::Other);
            allowed.then(|| op.run(&*local, &gate))
        };
        let result = match tokio::task::spawn_blocking(work).await {
            Ok(Some(result)) => result,
            Ok(None) => return,
            Err(_) => Err(RemoteError::Internal.into()),
        };
        if events.send(Event::Done { id, result }).await.is_err() {
            return;
        }
    }
}

/// Whose questions a stream is about: `None` where it has to do with none at all.
fn asked_here(ticket: &Ticket) -> Option<(Gate, String)> {
    let gate = ticket.gate();
    let any = gate.approval() != Approval::Never;
    any.then(|| (gate, ticket.account().account_id.clone()))
}

/// The questions of teammates for a browser. While it may not decide they are not even looked at.
fn questions(gate: &Gate, account: &str, local: &dyn Local) -> QuestionsBody {
    match gate.approval() {
        Approval::Allowed => questions::listed(local.questions(account)),
        _ => QuestionsBody::default(),
    }
}

/// `asked`: whose questions are looked at too.
async fn watch_state(
    local: Arc<dyn Local>,
    asked: Option<(Gate, String)>,
    events: mpsc::Sender<Event>,
) {
    loop {
        tokio::time::sleep(LOOK).await;
        let (local, asked) = (Arc::clone(&local), asked.clone());
        let look = move || {
            let asked = asked.map(|(gate, account)| questions(&gate, &account, &*local));
            let asked = asked.map(Event::Questions);
            [Some(Event::State(local.state())), asked]
        };
        let seen = tokio::task::spawn_blocking(look).await;
        for event in seen.into_iter().flatten().flatten() {
            if events.send(event).await.is_err() {
                return;
            }
        }
    }
}

/// What a browser must be allowed to do for a message to be carried out: the table "What the
/// computer accepts" of `remote-2`, whose other row, input, is no message. `None`: it only keeps
/// the stream going.
fn needs(message: &FromBrowser) -> Option<Operation> {
    match message {
        FromBrowser::Hello { .. } | FromBrowser::Pong | FromBrowser::Bye => None,
        FromBrowser::Ack { .. } | FromBrowser::Attach { .. } | FromBrowser::Detach { .. } => {
            Some(Operation::Watch)
        }
        FromBrowser::Resize { .. } | FromBrowser::Release { .. } => Some(Operation::Type),
        FromBrowser::Start { .. }
        | FromBrowser::Rename { .. }
        | FromBrowser::Terminate { .. }
        | FromBrowser::Look { .. }
        | FromBrowser::Icon { .. }
        | FromBrowser::Open { .. }
        | FromBrowser::Decide { .. } => Some(Operation::Other),
    }
}

fn owner(owner: Owner, view: u64) -> SizeOwner {
    match owner {
        Owner::Computer => SizeOwner::Computer,
        Owner::Remote(v) if v == view => SizeOwner::Browser,
        Owner::Remote(_) => SizeOwner::OtherBrowser,
        Owner::None => SizeOwner::None,
    }
}

impl<F: Frames> Talk<'_, F> {
    async fn welcome(&mut self, id: u32) -> Result<(), End> {
        self.may(Operation::Watch)?;
        let asked = asked_here(self.ticket);
        let features = asked.iter().map(|_| QUESTIONS_FEATURE.to_owned());
        self.wire
            .tell(&ToBrowser::Welcome {
                id,
                device_name: self.ticket.account().device_name.clone(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                features: features.collect(),
            })
            .await?;
        let local = Arc::clone(self.local);
        let look = move || {
            let asked = asked.map(|(gate, account)| questions(&gate, &account, &*local));
            (local.state(), asked)
        };
        let seen = tokio::task::spawn_blocking(look).await;
        let (state, asked) = seen.map_err(|_| End::Bye(ByeReason::Internal))?;
        self.state(state).await?;
        match asked {
            Some(asked) => self.questions(asked).await,
            None => Ok(()),
        }
    }

    /// The one decision (WR-ARC-02), before everything a browser asks for, types and is sent.
    fn may(&self, operation: Operation) -> Result<(), End> {
        self.ticket.gate().may(operation, None).map_err(End::Bye)
    }

    /// `all`: what the owner sees. A teammate does not even hear that there is more than the one
    /// terminal (`remote-2` AC-7).
    async fn state(&mut self, all: StateBody) -> Result<(), End> {
        let state = match self.ticket.shared() {
            Some(session) => state::alone(all, session),
            None => all,
        };
        if self.state.as_ref() == Some(&state) {
            return Ok(());
        }
        self.may(Operation::Watch)?;
        self.wire.tell(&ToBrowser::State(state.clone())).await?;
        self.state = Some(state);
        Ok(())
    }

    /// The switch is asked for once more: it may have gone off since they were looked at.
    async fn questions(&mut self, seen: QuestionsBody) -> Result<(), End> {
        let now = match approves(&self.ticket.gate()) {
            Ok(()) => seen,
            Err(_) => QuestionsBody::default(),
        };
        if self.questions.as_ref() == Some(&now) {
            return Ok(());
        }
        self.may(Operation::Watch)?;
        self.wire.tell(&ToBrowser::Questions(now.clone())).await?;
        self.questions = Some(now);
        Ok(())
    }

    async fn pass_on(&mut self, event: Event) -> Result<(), End> {
        self.may(Operation::Watch)?;
        match event {
            Event::Record(record) => {
                let (Record::Output { view, .. } | Record::Snapshot { view, .. }) = &record else {
                    return Ok(());
                };
                // Of a view closed meanwhile nothing more is sent.
                if self.views.contains_key(view) {
                    self.wire.put(&record).await?;
                }
                Ok(())
            }
            Event::Ended { view, code } => match self.views.remove(&view) {
                Some(_) => {
                    let exit_code = code.map(i64::from);
                    self.wire.tell(&ToBrowser::Ended { view, exit_code }).await
                }
                None => Ok(()),
            },
            Event::Sized { view, change } => match self.views.get(&view) {
                Some(v) if v.told != change => self.tell_size(view, change).await,
                _ => Ok(()),
            },
            Event::Done { id, result } => match result {
                Ok(session_id) => self.wire.tell(&ToBrowser::Ok { id, session_id }).await,
                Err(code) => self.refuse(code, Some(id), None).await,
            },
            Event::Read { what, id, result } => {
                self.reading.remove(&what);
                let result = match what {
                    Reading::Question => approves(&self.ticket.gate()).and(result),
                    Reading::Work | Reading::Icon => result,
                };
                match result {
                    Ok(answer) => {
                        self.wire.tell(&answer).await?;
                        if let ToBrowser::Question {
                            request_id, rev, ..
                        } = answer
                        {
                            self.opened.insert(request_id, rev);
                        }
                        Ok(())
                    }
                    Err(code) => self.refuse(code, Some(id), None).await,
                }
            }
            Event::State(state) => self.state(state).await,
            Event::Questions(seen) => self.questions(seen).await,
        }
    }

    async fn tell_size(&mut self, view: u16, change: Change) -> Result<(), End> {
        let Some(shown) = self.views.get_mut(&view) else {
            return Ok(());
        };
        shown.told = change;
        let owner = owner(change.owner, shown.seat.view());
        let size = ToBrowser::Size {
            view,
            cols: change.size.cols,
            rows: change.size.rows,
            owner,
        };
        self.wire.tell(&size).await
    }

    /// An error that names a view ends that view, here as in the browser.
    async fn refuse(
        &mut self,
        no: impl Into<No>,
        id: Option<u32>,
        view: Option<u16>,
    ) -> Result<(), End> {
        if let Some(view) = view {
            self.views.remove(&view);
        }
        let No { code, reason } = no.into();
        let error = ToBrowser::Error {
            code,
            reason,
            id,
            view,
        };
        self.wire.tell(&error).await
    }

    async fn take(&mut self, frame: &[u8]) -> Result<(), End> {
        let record = self.wire.open(frame)?;
        let json = self.reader.push(&record).map_err(|_| INVALID)?;
        match record {
            Record::Control(_) | Record::ControlPart(_) => {}
            Record::Input { view, bytes } => return self.input(view, bytes).await,
            // Only this computer sends these.
            Record::Output { .. } | Record::Snapshot { .. } => return Err(INVALID),
        }
        let Some(json) = json else {
            return Ok(());
        };
        match from_browser(&json).map_err(|_| INVALID)? {
            Some(message) => self.message(message).await,
            None => self.unknown(&json).await,
        }
    }

    async fn input(&mut self, view: u16, bytes: Vec<u8>) -> Result<(), End> {
        self.may(Operation::Type)?;
        let Some(shown) = self.views.get_mut(&view) else {
            return Ok(());
        };
        if !std::mem::replace(&mut shown.typed, true) {
            self.ticket.types_in(&shown.session);
        }
        if shown.typist.put(bytes) {
            return Ok(());
        }
        self.refuse(RemoteError::LimitExceeded, None, Some(view))
            .await
    }

    /// A message of a later version (WR-CODE-18); one that wants an answer gets one.
    async fn unknown(&mut self, json: &[u8]) -> Result<(), End> {
        let message: Value = serde_json::from_slice(json).unwrap_or_default();
        let id = message.get("id").and_then(Value::as_u64);
        match id.and_then(|id| u32::try_from(id).ok()) {
            Some(id) if id > 0 => self.refuse(RemoteError::Unsupported, Some(id), None).await,
            _ => Ok(()),
        }
    }

    async fn message(&mut self, message: FromBrowser) -> Result<(), End> {
        if let Some(operation) = needs(&message) {
            self.may(operation)?;
        }
        match message {
            FromBrowser::Bye => Err(End::Left),
            FromBrowser::Pong => Ok(()),
            FromBrowser::Ack { view, bytes } => {
                let shown = self.views.get(&view);
                shown.map_or(Ok(()), |v| v.gauge.ack(bytes).map_err(|_| INVALID))
            }
            FromBrowser::Detach { view } => {
                self.views.remove(&view);
                Ok(())
            }
            FromBrowser::Resize { view, cols, rows } => {
                let Some(shown) = self.views.get(&view) else {
                    return Ok(());
                };
                match ops::size(cols, rows) {
                    Ok(size) => shown.seat.resize(size),
                    Err(code) => return self.refuse(code, None, Some(view)).await,
                }
                let now = shown.seat.current();
                self.tell_size(view, now).await
            }
            FromBrowser::Release { view } => {
                let Some(shown) = self.views.get(&view) else {
                    return Ok(());
                };
                shown.seat.release();
                let now = shown.seat.current();
                self.tell_size(view, now).await
            }
            FromBrowser::Hello { id, .. } => {
                self.refuse(RemoteError::InvalidRequest, Some(id), None)
                    .await
            }
            FromBrowser::Attach {
                id,
                view,
                session_id,
            } => {
                if !self.ids.insert(id) || !self.numbers.insert(view) {
                    // Without the view's number: it may belong to one that is shown.
                    return self
                        .refuse(RemoteError::InvalidRequest, Some(id), None)
                        .await;
                }
                match self.attach(view, &session_id).await {
                    Ok(now) => {
                        self.wire
                            .tell(&ToBrowser::Attached {
                                id,
                                view,
                                session_id,
                                cols: now.0.size.cols,
                                rows: now.0.size.rows,
                                owner: now.1,
                            })
                            .await
                    }
                    Err(code) => self.refuse(code, Some(id), Some(view)).await,
                }
            }
            FromBrowser::Start {
                id,
                workspace,
                cols,
                rows,
            } => {
                let op = ops::size(cols, rows).map(|size| Op::Start { workspace, size });
                self.request(id, op).await
            }
            FromBrowser::Rename {
                id,
                session_id,
                name,
            } => {
                let op: Result<_, No> = Ok(Op::Rename { session_id, name });
                self.request(id, op).await
            }
            FromBrowser::Terminate { id, session_id } => {
                let op: Result<_, No> = Ok(Op::Terminate { session_id });
                self.request(id, op).await
            }
            FromBrowser::Look { id, work_id } => {
                let valid = work::is_id(&work_id);
                let read = move |local: &dyn Local| {
                    let work = local.look(&work_id)?;
                    Ok(ToBrowser::Work { id, work })
                };
                self.read(Reading::Work, id, valid, read).await
            }
            FromBrowser::Icon { id, key } => {
                let read = move |local: &dyn Local| {
                    let data = weavr_types::base64(&local.icon(&key)?);
                    Ok(ToBrowser::Picture { id, data })
                };
                self.read(Reading::Icon, id, true, read).await
            }
            FromBrowser::Open { id, request_id } => {
                let gate = self.ticket.gate();
                if let Err(no) = approves(&gate) {
                    return self.refuse(no, Some(id), None).await;
                }
                let account = self.ticket.account().account_id.clone();
                let read = move |local: &dyn Local| {
                    approves(&gate)?;
                    let asked = local.questions(&account);
                    Ok(questions::opened(id, &request_id, asked)?)
                };
                self.read(Reading::Question, id, true, read).await
            }
            FromBrowser::Decide {
                id,
                request_id,
                rev,
                decision,
                text,
            } => {
                let op = self.press(request_id, rev, decision, text);
                self.request(id, op).await
            }
        }
    }

    /// A decision on a question, if the page may make this one.
    fn press(
        &self,
        request_id: String,
        rev: u64,
        decision: OwnerDecision,
        text: Option<String>,
    ) -> Result<Op, No> {
        approves(&self.ticket.gate())?;
        let choice = match (decision, text) {
            (OwnerDecision::Accept, None) => Choice::Accept,
            (OwnerDecision::Decline, None) => Choice::Decline,
            (OwnerDecision::Discard, None) => Choice::Discard,
            (OwnerDecision::Send, None) => Choice::Send(None),
            (OwnerDecision::Send, Some(text)) if !shown_text(&text).trim().is_empty() => {
                Choice::Send(Some(text))
            }
            _ => return Err(RemoteError::InvalidRequest.into()),
        };
        // Nobody says yes to a text that this page did not get (AC-7).
        if choice.says_yes() && self.opened.get(&request_id) != Some(&rev) {
            return Err(No::refused("changed"));
        }
        Ok(Op::Decide(Press {
            account: self.ticket.account().account_id.clone(),
            request_id,
            rev,
            choice,
        }))
    }

    /// Reads something beside the other requests: neither waits for the other. One of each kind at
    /// a time (`remote-3` C-2, C-6). `valid`: what was asked for can be there.
    async fn read(
        &mut self,
        what: Reading,
        id: u32,
        valid: bool,
        read: impl FnOnce(&dyn Local) -> Result<ToBrowser, No> + Send + 'static,
    ) -> Result<(), End> {
        let refused = if !self.ids.insert(id) {
            Some(RemoteError::InvalidRequest)
        } else if self.reading.contains_key(&what) {
            Some(RemoteError::LimitExceeded)
        } else {
            (!valid).then_some(RemoteError::NotFound)
        };
        if let Some(code) = refused {
            return self.refuse(code, Some(id), None).await;
        }
        let (gate, local) = (self.ticket.gate(), Arc::clone(self.local));
        let events = self.events.clone();
        let read = move || {
            // Again: waiting for a thread can take a while.
            let asked = gate.allows(Operation::Other);
            asked.then(|| read(&*local))
        };
        self.reading.entry(what).or_default().spawn(async move {
            let result = match tokio::task::spawn_blocking(read).await {
                Ok(Some(result)) => result,
                // The stream ends for the same reason.
                Ok(None) => return,
                Err(_) => Err(RemoteError::Internal.into()),
            };
            let _ = events.send(Event::Read { what, id, result }).await;
        });
        Ok(())
    }

    async fn request(&mut self, id: u32, op: Result<Op, impl Into<No>>) -> Result<(), End> {
        let op = if self.ids.insert(id) {
            op.map_err(Into::into)
        } else {
            Err(RemoteError::InvalidRequest.into())
        };
        let queued = op.and_then(|op| {
            let queued = self.ops.try_send((id, op));
            queued.map_err(|_| No::from(RemoteError::LimitExceeded))
        });
        match queued {
            Ok(()) => Ok(()),
            Err(code) => self.refuse(code, Some(id), None).await,
        }
    }

    /// Shows a terminal; what it shows waits in the queue until `attached` was said.
    async fn attach(
        &mut self,
        view: u16,
        session: &str,
    ) -> Result<(Change, SizeOwner), RemoteError> {
        let max = self.wire.limits.max_views;
        if self.views.len() >= max {
            return Err(RemoteError::LimitExceeded);
        }
        // Each view has a thread that types. One of a closed view goes at once, unless its
        // terminal takes no input; it counts until then.
        let everywhere = max * self.wire.limits.max_streams;
        let mut looks = 0;
        let (access, shared) = (self.ticket.access(), self.ticket.is_shared());
        while Arc::strong_count(&self.typists) > max || access.typing(shared) >= everywhere {
            if looks == THREAD_LOOKS {
                return Err(RemoteError::LimitExceeded);
            }
            looks += 1;
            tokio::time::sleep(THREAD_LOOK).await;
        }
        let gate = self.ticket.gate();
        // A teammate hears of another terminal what is said of one that does not exist.
        let named = gate.may(Operation::Watch, Some(session));
        let process = named.map_err(|_| RemoteError::NotFound);
        let process = process.and_then(|()| self.local.process(session))?;
        let target = Arc::clone(&process);
        let write = move |piece: &[u8]| {
            // Asked when it is this piece's turn at the terminal, not when it starts to wait.
            let written = target.write_input_if(piece, || gate.allows(Operation::Type));
            written.map_err(io::Error::other)
        };
        let alive = vec![Arc::clone(&self.typists), access.typist(shared)];
        let typist = Typist::start(write, alive).map_err(|_| RemoteError::Internal)?;
        let sizes = self.ticket.access().sizes();
        let seat = Arc::new(match shared {
            true => sizes.teammate(session, &process),
            false => sizes.remote(session, &process),
        });
        let mut changes = seat.changes();
        let told = *changes.borrow_and_update();
        let gauge = Arc::new(Gauge::default());
        let mut tasks = JoinSet::new();
        let shown: Arc<dyn Shown> = if self.ticket.is_shared() {
            Arc::new(ForTeammate(process))
        } else {
            process
        };
        tasks.spawn(show(view, shown, Arc::clone(&gauge), self.events.clone()));
        let events = self.events.clone();
        tasks.spawn(async move {
            while changes.changed().await.is_ok() {
                let change = *changes.borrow_and_update();
                if events.send(Event::Sized { view, change }).await.is_err() {
                    return;
                }
            }
        });
        let owner = owner(told.owner, seat.view());
        let shown = View {
            session: session.to_owned(),
            typed: false,
            seat,
            gauge,
            typist,
            told,
            _tasks: tasks,
        };
        self.views.insert(view, shown);
        Ok((told, owner))
    }
}

#[cfg(test)]
mod tests;
