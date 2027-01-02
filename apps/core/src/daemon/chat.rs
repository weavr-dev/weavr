//! An agent that goes on as a chat, and in a terminal again (`session-16`). The process belongs to
//! the service. What is said is in memory only and in no log (WR-SEC-07).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use weavr_adapter::{
    Asking, Heard, Input, Open, Seen, Speaks, Stage, conversations, on_screen, speaks,
};
use weavr_client::{ChatBegins, ChatOffers};
use weavr_session::{CommandSpec, OpenTool, PipedProcess, SessionInfo, SessionState, TermSize};
use weavr_types::{
    ChatCommand, ChatItem, ChatMode, ChatModel, ChatPiece, ChatQuestion, ChatState, Provider,
    SessionId, StepState, UsageLimit, tool_in,
};

use weavr_protocol::remote::{self, ChatBody, ChatWay, MAX_PIECES, RemoteError};

use super::{DaemonHandler, SeenAgent, nothing};
use crate::ipc::{AgentView, ChatView, Response, refusal};
use crate::remote_access::chat::{self, ChatDoes, ChatLook, MOST_OF_PIECES, Offers};
use crate::remote_access::ops::No;

/// C-4: a chat that has not answered by then is given up.
const ANSWERS_WITHIN: Duration = Duration::from_secs(15);
/// How long a surface may wait for news.
const MOST_WAIT: Duration = Duration::from_secs(20);
/// So many pieces are kept, the newest ones; the tool's own record has all.
const MOST_PIECES: usize = 2000;
/// A longer text is cut for the surfaces, never for the agent.
const MOST_TEXT: usize = 100_000;
/// So much of the pieces goes into one answer; the rest comes with the next. A question and the
/// answer around both have to fit one frame, too.
const MOST_AT_ONCE: usize = 300_000;
/// What a person may say at once.
const MOST_SAID: usize = 200_000;

#[derive(Default)]
struct Now {
    ready: bool,
    over: bool,
    conversation: String,
    works: bool,
    /// What the tool itself holds to.
    mode: ChatMode,
    /// It asks, and Weavr says yes for its person (`session-22`, S-3).
    all: bool,
    /// The turn that runs, where the tool names it.
    turn: Option<String>,
    /// Its person stopped it, and it has not ended yet.
    stops: bool,
    commands: Vec<ChatCommand>,
    models: Vec<ChatModel>,
    /// The one that its person chose here.
    model: Option<String>,
    /// Goes up with every change.
    revision: u64,
    /// Each with the revision of its last change, in their order.
    items: VecDeque<(u64, ChatItem)>,
    next: u64,
    /// The steps that run, by the tool's id for them.
    steps: HashMap<String, u64>,
    /// What they are going to do, where a question only names them.
    will: HashMap<String, Seen>,
    questions: VecDeque<Asking>,
}

impl Now {
    fn change(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    fn push(&mut self, piece: ChatPiece) -> u64 {
        let (revision, number) = (self.change(), self.next);
        self.next += 1;
        self.items.push_back((revision, ChatItem { number, piece }));
        while self.items.len() > MOST_PIECES {
            self.items.pop_front();
        }
        number
    }

    /// The answer that is being written, which is always the last piece.
    fn writes(&mut self) -> Option<&mut (u64, ChatItem)> {
        let last = self.items.back_mut();
        last.filter(|(_, i)| matches!(i.piece, ChatPiece::Answer { whole: false, .. }))
    }

    /// A step that runs already is told again once more is known of it.
    fn step_again(&mut self, id: &str, new: &str) -> bool {
        let Some(number) = self.steps.get(id).copied() else {
            return false;
        };
        let revision = self.change();
        let mut items = self.items.iter_mut().rev();
        if let Some((changed, item)) = items.find(|(_, i)| i.number == number)
            && let ChatPiece::Step { about, .. } = &mut item.piece
        {
            (*changed, *about) = (revision, new.to_owned());
        }
        true
    }

    fn step(&mut self, id: &str, to: StepState) {
        self.will.remove(id);
        let Some(number) = self.steps.remove(id) else {
            return;
        };
        let revision = self.change();
        let item = self
            .items
            .iter_mut()
            .rev()
            .find(|(_, i)| i.number == number);
        if let Some((changed, item)) = item
            && let ChatPiece::Step { state, .. } = &mut item.piece
        {
            (*changed, *state) = (revision, to);
        }
    }

    fn close_answer(&mut self) {
        let revision = self.revision + 1;
        if let Some((changed, item)) = self.writes()
            && let ChatPiece::Answer { whole, .. } = &mut item.piece
        {
            (*changed, *whole) = (revision, true);
            self.revision = revision;
        }
    }

    fn may(&self) -> ChatMode {
        if self.all { ChatMode::All } else { self.mode }
    }

    fn state(&self) -> ChatState {
        match (self.questions.is_empty(), self.works) {
            (false, _) => ChatState::Asks,
            (true, true) => ChatState::Working,
            (true, false) => ChatState::Idle,
        }
    }

    /// Nothing goes on any more: a question that nobody answered is a no.
    fn rest(&mut self) {
        self.close_answer();
        (self.works, self.stops, self.turn) = (false, false, None);
        self.questions.clear();
        let left: Vec<String> = self.steps.keys().cloned().collect();
        for id in left {
            self.step(&id, StepState::Failed);
        }
        self.change();
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(MOST_TEXT) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// What the chat has to do for what it heard.
#[derive(Debug, PartialEq)]
enum Does {
    Nothing,
    Tell(String),
    /// It may do things unasked, or nobody knows what it may do (C-6).
    End,
    Limits(Vec<UsageLimit>),
}

/// A tool that somebody typed in a shell: what the shell itself was started with says nothing of it.
#[derive(Debug, Clone)]
pub(super) struct Typed {
    tool: Provider,
    /// The very one that ran there, where its line says where it is.
    pub(super) program: String,
    pub(super) args: Vec<String>,
    pub(super) folder: PathBuf,
}

pub(super) struct Chat {
    speaks: &'static dyn Speaks,
    open: Open,
    /// The tool's stable name, and the one for people.
    tool: String,
    name: String,
    /// How its person started it, if that was by typing in a shell.
    typed: Option<Typed>,
    process: OnceLock<Arc<PipedProcess>>,
    now: Mutex<Now>,
    news: Condvar,
}

impl Chat {
    fn new(
        speaks: &'static dyn Speaks,
        (tool, name): (&str, &str),
        open: Open,
        typed: Option<Typed>,
        earlier: Vec<Heard>,
    ) -> Chat {
        let chat = Chat {
            speaks,
            tool: tool.to_owned(),
            name: name.to_owned(),
            typed,
            process: OnceLock::new(),
            now: Mutex::new(Now {
                conversation: open.conversation.clone(),
                ..Now::default()
            }),
            news: Condvar::new(),
            open,
        };
        for heard in earlier {
            chat.hear(heard);
        }
        chat.now().rest();
        chat
    }

    /// Goes up with everything that happens in it.
    pub(super) fn revision(&self) -> u64 {
        self.now().revision
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hear(&self, heard: Heard) -> Does {
        let mut now = self.now();
        let mut does = Does::Nothing;
        match heard {
            Heard::Ready => now.ready = true,
            Heard::Begins { conversation, mode } => {
                if !conversation.is_empty() {
                    now.conversation = conversation;
                }
                match mode {
                    Some(mode) => now.mode = mode,
                    None => does = Does::End,
                }
                now.change();
            }
            Heard::Mode(mode) => {
                now.mode = mode;
                now.change();
            }
            // Its person's words stand there already, once it listens.
            Heard::Said(_) if now.ready => {}
            Heard::Tell(words) => does = Does::Tell(words),
            Heard::Will { id, seen } => {
                now.will.insert(id, seen);
            }
            Heard::Said(text) => {
                now.close_answer();
                now.push(ChatPiece::Said { text: cut(&text) });
            }
            Heard::More(more) => {
                now.works = true;
                let revision = now.revision + 1;
                if let Some((changed, item)) = now.writes()
                    && let ChatPiece::Answer { text, .. } = &mut item.piece
                {
                    if text.len() < MOST_TEXT {
                        text.push_str(&more);
                    }
                    *changed = revision;
                    now.revision = revision;
                } else {
                    let text = more;
                    now.push(ChatPiece::Answer { text, whole: false });
                }
            }
            Heard::Answer(whole) => {
                let piece = ChatPiece::Answer {
                    text: cut(&whole),
                    whole: true,
                };
                let revision = now.revision + 1;
                match now.writes() {
                    Some((changed, item)) => {
                        (*changed, item.piece) = (revision, piece);
                        now.revision = revision;
                    }
                    None => {
                        now.push(piece);
                    }
                }
            }
            Heard::Step { id, about, .. } if now.step_again(&id, &about) => {}
            Heard::Step { id, name, about } => {
                now.close_answer();
                let state = StepState::Runs;
                let number = now.push(ChatPiece::Step { name, about, state });
                now.steps.insert(id, number);
            }
            Heard::StepDone { id, failed } => {
                now.step(
                    &id,
                    if failed {
                        StepState::Failed
                    } else {
                        StepState::Done
                    },
                );
            }
            Heard::Asks(mut asked) => {
                if let Some(of) = &asked.of {
                    let will = now.will.get(of).cloned();
                    asked.whole &= will
                        .as_ref()
                        .is_some_and(|w| w.whole && !w.fields.is_empty());
                    asked.fields.extend(will.into_iter().flat_map(|w| w.fields));
                }
                // Once it was stopped nobody says yes any more.
                if now.stops || (now.all && !asked.personal) {
                    does = Does::Tell(self.speaks.answers(&asked, !now.stops));
                } else {
                    now.questions.push_back(asked);
                    now.change();
                }
            }
            Heard::Turn(turn) => {
                if now.stops {
                    let words = self.speaks.stops(&self.open, Some(&turn));
                    does = words.map_or(Does::Nothing, Does::Tell);
                }
                now.turn = Some(turn);
            }
            Heard::Commands(commands) => now.commands = commands,
            Heard::Models(models) => now.models = models,
            Heard::Withdrawn(id) => {
                now.questions.retain(|q| q.id != id);
                now.change();
            }
            Heard::Unknown(id) => does = Does::Tell(self.speaks.cannot(&id)),
            Heard::Over(trouble) => {
                // That it was stopped is no trouble: its person knows.
                let trouble = trouble.filter(|_| !now.stops);
                now.rest();
                if let Some(text) = trouble {
                    now.push(ChatPiece::Trouble { text: cut(&text) });
                }
            }
            Heard::Limits(limits) => does = Does::Limits(limits),
        }
        drop(now);
        self.news.notify_all();
        does
    }

    /// One line of the process, or its end.
    fn hears(&self, line: Option<&[u8]>, limits: impl Fn(Vec<UsageLimit>)) {
        let Some(line) = line else {
            let mut now = self.now();
            now.rest();
            now.over = true;
            drop(now);
            return self.news.notify_all();
        };
        let Ok(line) = serde_json::from_slice::<serde_json::Value>(line) else {
            return;
        };
        for heard in self.speaks.hears(&self.open, &line) {
            match self.hear(heard) {
                Does::Nothing => {}
                Does::Tell(words) => {
                    let _ = self.tell(&words);
                }
                Does::Limits(told) => limits(told),
                Does::End => {
                    tracing::warn!("a chat was ended: it did not say that it asks");
                    if let Some(process) = self.process.get() {
                        let _ = process.kill();
                    }
                }
            }
        }
    }

    fn tell(&self, words: &str) -> Result<(), &'static str> {
        let process = self.process.get().ok_or("chat_over")?;
        process.say(words).map_err(|_| "chat_over")
    }

    fn wait(&self, for_long: Duration, enough: impl Fn(&Now) -> bool) -> MutexGuard<'_, Now> {
        let until = Instant::now() + for_long;
        let mut now = self.now();
        while !now.over && !enough(&now) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                break;
            };
            let waited = self.news.wait_timeout(now, left);
            now = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        now
    }

    fn is_ready_within(&self, for_long: Duration) -> bool {
        let now = self.wait(for_long, |now| now.ready);
        now.ready && !now.over
    }

    fn say(&self, text: &str) -> Result<(), &'static str> {
        if text.trim().is_empty() || text.len() > MOST_SAID {
            return Err("invalid_text");
        }
        let mut now = self.now();
        may_be_told(&now)?;
        now.works = true;
        now.push(ChatPiece::Said { text: cut(text) });
        let mode = now.may();
        let mut open = self.open.clone();
        open.model = now.model.clone().or(open.model);
        drop(now);
        self.news.notify_all();
        self.tell(&self.speaks.says(&open, text, mode))
    }

    /// The agent leaves what it is at (S-6). What it asked is a no.
    fn stop(&self) -> Result<(), &'static str> {
        let mut now = self.now();
        match (now.over, now.state()) {
            (true, _) => return Err("chat_over"),
            (_, ChatState::Idle) => return Err("agent_rests"),
            _ => now.stops = true,
        }
        let asked: Vec<Asking> = now.questions.drain(..).collect();
        let words = self.speaks.stops(&self.open, now.turn.as_deref());
        now.change();
        drop(now);
        self.news.notify_all();
        for asked in asked {
            self.tell(&self.speaks.answers(&asked, false))?;
        }
        // Without it the turn has not begun yet: it is told once that is heard.
        words.map_or(Ok(()), |words| self.tell(&words))
    }

    fn set_model(&self, model: &str) -> Result<(), &'static str> {
        let mut now = self.now();
        if now.over {
            return Err("chat_over");
        }
        if !now.models.iter().any(|one| one.id == model) {
            return Err("no_such_model");
        }
        now.model = Some(model.to_owned());
        now.change();
        drop(now);
        self.news.notify_all();
        let words = self.speaks.model(&self.open, model);
        words.map_or(Ok(()), |words| self.tell(&words))
    }

    fn offers(&self) -> ChatOffers {
        let now = self.now();
        ChatOffers {
            commands: now.commands.clone(),
            models: now.models.clone(),
            model: now.model.clone().or_else(|| self.open.model.clone()),
        }
    }

    /// C-7. A yes only to what was shown whole.
    fn answer(&self, question: &str, yes: bool) -> Result<(), &'static str> {
        let mut now = self.now();
        let at = now.questions.iter().position(|q| q.id == question);
        let at = at.ok_or("question_gone")?;
        if yes && !now.questions[at].whole {
            return Err("question_not_whole");
        }
        let asked = now.questions.remove(at).ok_or("question_gone")?;
        now.change();
        drop(now);
        self.news.notify_all();
        self.tell(&self.speaks.answers(&asked, yes))
    }

    fn set_mode(&self, mode: ChatMode) -> Result<(), &'static str> {
        let mut now = self.now();
        if now.over {
            return Err("chat_over");
        }
        let all = mode == ChatMode::All;
        // With all of it the tool goes on asking, and is told yes.
        let mode = if all { ChatMode::Ask } else { mode };
        if !self.speaks.modes().contains(&mode) {
            return Err("no_such_mode");
        }
        now.all = all;
        let waits = std::mem::take(&mut now.questions);
        let (said, left) = waits.into_iter().partition(|q| all && !q.personal);
        let said: VecDeque<Asking> = said;
        now.questions = left;
        let words = self.speaks.mode(&self.open, mode);
        if words.is_none() {
            now.mode = mode;
        }
        now.change();
        drop(now);
        self.news.notify_all();
        for asked in said {
            self.tell(&self.speaks.answers(&asked, true))?;
        }
        words.map_or(Ok(()), |words| self.tell(&words))
    }

    /// What it may do from the beginning (S-1); one that the tool does not have is "ask".
    fn begins_with(&self, mode: ChatMode) {
        let has = mode == ChatMode::All || self.speaks.modes().contains(&mode);
        let mode = if has { mode } else { ChatMode::Ask };
        if mode != ChatMode::Ask
            && let Err(code) = self.set_mode(mode)
        {
            tracing::warn!(code, "a chat asks, and was to begin otherwise");
        }
    }

    /// What changed after the revision `after`.
    fn view(&self, session: &SessionId, after: u64, for_long: Duration) -> Option<ChatView> {
        // One that knows more than there is was shown another chat.
        let after = Some(after)
            .filter(|a| *a <= self.now().revision)
            .unwrap_or(0);
        let now = self.wait(for_long.min(MOST_WAIT), |now| now.revision > after);
        if now.over {
            return None;
        }
        let mut news: Vec<&(u64, ChatItem)> =
            now.items.iter().filter(|(r, _)| *r > after).collect();
        news.sort_by_key(|(revision, _)| *revision);
        let (mut size, mut revision) = (0, now.revision);
        let mut items = Vec::new();
        for (changed, item) in news {
            size += match &item.piece {
                ChatPiece::Said { text }
                | ChatPiece::Answer { text, .. }
                | ChatPiece::Trouble { text } => text.len(),
                ChatPiece::Step { name, about, .. } => name.len() + about.len(),
            } + 64;
            if size > MOST_AT_ONCE && !items.is_empty() {
                break;
            }
            revision = *changed;
            items.push(item.clone());
        }
        let all = now.items.iter().filter(|(r, _)| *r > after).count() == items.len();
        items.sort_by_key(|item| item.number);
        let question = now.questions.front().map(|asked| ChatQuestion {
            id: asked.id.clone(),
            step: asked.step.clone(),
            fields: asked.fields.clone(),
            whole: asked.whole,
        });
        Some(ChatView {
            session_id: session.to_string(),
            name: self.name.clone(),
            state: now.state(),
            mode: now.may(),
            modes: {
                let all = self.speaks.modes().iter().copied();
                all.filter(|mode| *mode != ChatMode::Auto).collect()
            },
            all_modes: [self.speaks.modes(), &[ChatMode::All]].concat(),
            stops: now.stops,
            question,
            first: now.items.front().map_or(now.next, |(_, item)| item.number),
            items,
            revision: if all { now.revision } else { revision },
            more: !all,
        })
    }

    /// A part of it for a phone or a browser of its owner (`remote-7`), and the revision that it
    /// shows. `None`: it is over.
    fn part(&self, session: &SessionId, look: ChatLook) -> Option<(ChatBody, u64)> {
        let now = match look {
            ChatLook::After(after, wait) => self.wait(wait, |now| now.revision > after),
            _ => self.now(),
        };
        if now.over {
            return None;
        }
        let (mut size, mut revision, mut items) = (0, now.revision, Vec::new());
        // Whether there is room for one more, which then is in it.
        let mut takes = |one: &ChatItem| {
            let (item, long) = chat::item(one);
            size += long;
            let fits = items.is_empty() || (size <= MOST_OF_PIECES && items.len() < MAX_PIECES);
            if fits {
                items.push(item);
            }
            fits
        };
        let mut more = false;
        match look {
            ChatLook::After(after, _) => {
                let mut news: Vec<_> = now.items.iter().filter(|(r, _)| *r > after).collect();
                news.sort_by_key(|(changed, _)| *changed);
                let mut told = after;
                for (changed, item) in news {
                    if !takes(item) {
                        // The rest comes with the next look.
                        revision = told;
                        break;
                    }
                    told = *changed;
                }
            }
            ChatLook::Newest | ChatLook::Before(_) => {
                let end = match look {
                    ChatLook::Before(number) => number,
                    _ => u64::MAX,
                };
                let older = now.items.iter().rev().filter(|(_, i)| i.number < end);
                for (_, item) in older {
                    if !takes(item) {
                        more = true;
                        break;
                    }
                }
            }
        }
        items.sort_by_key(|item| item.number);
        let question = now.questions.front().map(|asked| {
            chat::question(&ChatQuestion {
                id: asked.id.clone(),
                step: asked.step.clone(),
                fields: asked.fields.clone(),
                whole: asked.whole,
            })
        });
        let modes = self.speaks.modes().iter().copied().map(chat::way);
        let body = ChatBody {
            session_id: session.to_string(),
            fresh: look == ChatLook::Newest,
            more,
            name: self.name.clone(),
            stage: chat::stage(now.state()),
            stops: now.stops,
            mode: chat::way(now.may()),
            modes: modes.collect(),
            question,
            items,
        };
        Some((body, revision))
    }

    pub fn is_over(&self) -> bool {
        self.now().over
    }

    /// As a screen would show it.
    pub fn stage(&self) -> Stage {
        match self.now().state() {
            ChatState::Idle => Stage::Idle,
            ChatState::Working => Stage::Working,
            ChatState::Asks => Stage::Waiting,
        }
    }

    pub fn tool(&self) -> (&str, &str) {
        (&self.tool, &self.name)
    }

    /// What goes on in its session when the service ended, and where.
    pub fn open_tool(&self) -> Option<OpenTool> {
        let provider = Provider::ALL.into_iter().find(|p| p.id() == self.tool)?;
        Some(OpenTool {
            provider,
            conversation: Some(self.now().conversation.clone()),
            folder: self.typed.as_ref().map(|typed| typed.folder.clone()),
        })
    }
}

fn may_be_told(now: &Now) -> Result<(), &'static str> {
    match (now.over, now.state()) {
        (true, _) => Err("chat_over"),
        (_, ChatState::Working) => Err("agent_works"),
        (_, ChatState::Asks) => Err("agent_asks"),
        _ => Ok(()),
    }
}

/// C-3, C-8: when a terminal may become a chat. Whoever has not said yet whether the folder is
/// trusted is asked that on the screen, and nothing was said before it.
fn may_move(
    stage: Option<Stage>,
    left: Option<usize>,
    input: Input,
    drops_text: bool,
    said_something: bool,
) -> Result<(), &'static str> {
    match (stage, left, input) {
        (Some(Stage::Waiting), ..) => Err("agent_asks"),
        (Some(Stage::Working | Stage::Thinking | Stage::Tool), ..) => Err("agent_works"),
        (None, ..) | (_, None, _) | (.., Input::Unseen) => Err("agent_unclear"),
        (_, Some(1..), _) => Err("agent_left_work"),
        _ if !said_something => Err("nothing_said"),
        (.., Input::Typed) if !drops_text => Err("text_typed"),
        _ => Ok(()),
    }
}

#[derive(Default)]
pub(super) struct Chats {
    all: Mutex<HashMap<String, Arc<Chat>>>,
    /// Sessions that change now.
    moving: Mutex<HashSet<String>>,
}

struct Moving<'a>(&'a Chats, String);

impl Drop for Moving<'_> {
    fn drop(&mut self) {
        let moving = self.0.moving.lock();
        moving
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.1);
    }
}

impl Chats {
    pub fn of(&self, id: &str) -> Option<Arc<Chat>> {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|_, chat| !chat.is_over());
        all.get(id).cloned()
    }

    fn keep(&self, id: &SessionId, chat: Arc<Chat>) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(id.to_string(), chat);
    }

    fn moves(&self, id: &SessionId) -> Result<Moving<'_>, Response> {
        let mut moving = self.moving.lock().unwrap_or_else(PoisonError::into_inner);
        let first = moving.insert(id.to_string());
        first
            .then(|| Moving(self, id.to_string()))
            .ok_or_else(|| refusal("moves_already"))
    }
}

/// Where a terminal goes on as a chat, or the other way around.
struct Place {
    info: SessionInfo,
    /// What a terminal is started with for this conversation.
    back: CommandSpec,
    /// What its shell runs first, where the tool was typed in one.
    run: Option<CommandSpec>,
    size: TermSize,
}

impl DaemonHandler {
    fn chat_of(&self, target: &str) -> Result<(SessionInfo, Arc<Chat>), Response> {
        let info = self.target(target)?;
        let chat = self.chats.of(info.id.as_str());
        chat.map(|chat| (info, chat))
            .ok_or_else(|| refusal("no_chat"))
    }

    pub(super) fn chat_told(
        &self,
        target: &str,
        tell: impl FnOnce(&Chat) -> Result<(), &'static str>,
    ) -> Response {
        match self.chat_of(target) {
            Ok((_, chat)) => tell(&chat).map_or_else(refusal, |()| nothing()),
            Err(refused) => refused,
        }
    }

    pub(super) fn chat_say(&self, target: &str, text: &str) -> Response {
        self.chat_told(target, |chat| chat.say(text))
    }

    pub(super) fn chat_answer(&self, target: &str, question: &str, yes: bool) -> Response {
        self.chat_told(target, |chat| chat.answer(question, yes))
    }

    pub(super) fn chat_mode(&self, target: &str, mode: ChatMode) -> Response {
        self.chat_told(target, |chat| chat.set_mode(mode))
    }

    pub(super) fn chat_stop(&self, target: &str) -> Response {
        self.chat_told(target, Chat::stop)
    }

    pub(super) fn chat_model(&self, target: &str, model: &str) -> Response {
        self.chat_told(target, |chat| chat.set_model(model))
    }

    fn remote_chat(&self, session_id: &str) -> Result<(SessionInfo, Arc<Chat>), RemoteError> {
        // By its id alone, never by a name.
        let id = SessionId::parse(session_id).map_err(|_| RemoteError::NotFound)?;
        let found = self.chat_of(id.as_str());
        found.map_err(|_| RemoteError::NotFound)
    }

    pub(super) fn chat_part(
        &self,
        session_id: &str,
        look: ChatLook,
    ) -> Result<(ChatBody, u64), RemoteError> {
        let (info, chat) = self.remote_chat(session_id)?;
        chat.part(&info.id, look).ok_or(RemoteError::NotFound)
    }

    pub(super) fn chat_offers_there(&self, session_id: &str) -> Result<Offers, RemoteError> {
        let (_, chat) = self.remote_chat(session_id)?;
        let all = chat.offers();
        let commands = all.commands.into_iter().map(|one| remote::ChatCommand {
            name: one.name,
            about: one.about,
            hint: one.hint,
        });
        let models = all.models.into_iter().map(|one| remote::ChatModel {
            id: one.id,
            name: one.name,
        });
        Ok((commands.collect(), models.collect(), all.model))
    }

    pub(super) fn chat_does_there(
        &self,
        session_id: &str,
        does: ChatDoes,
    ) -> Result<Option<String>, No> {
        let (info, chat) = self.remote_chat(session_id)?;
        let done = match does {
            ChatDoes::Say(text) => chat.say(&text),
            // R-3: it may be whole here and more than goes out.
            ChatDoes::Answer { question, yes } => {
                let seen = chat.part(&info.id, ChatLook::Newest);
                let asked = seen.and_then(|(body, _)| body.question);
                match asked.is_some_and(|q| q.id == question && !q.whole) {
                    true if yes => Err("question_not_whole"),
                    _ => chat.answer(&question, yes),
                }
            }
            ChatDoes::Stop => chat.stop(),
            // R-6, also for whoever finds another way here.
            ChatDoes::Mode(ChatWay::All) => Err("only_at_computer"),
            ChatDoes::Mode(way) => chat.set_mode(chat::mode(way)),
            ChatDoes::Model(model) => chat.set_model(&model),
            ChatDoes::ToTerminal => {
                let size = TermSize { cols: 80, rows: 24 };
                return match self.chat_close(info.id.as_str(), size) {
                    Response::ChatMoved { session, .. } => Ok(Some(session.id)),
                    Response::Error { code } => Err(No::refused(code)),
                    _ => Err(RemoteError::StartFailed.into()),
                };
            }
        };
        done.map(|()| None).map_err(No::refused)
    }

    pub(super) fn chat_offers(&self, target: &str) -> Response {
        let chat = self.chat_of(target);
        chat.map_or_else(
            |refused| refused,
            |(_, chat)| Response::ChatOffers(Box::new(chat.offers())),
        )
    }

    pub(super) fn chat_read(&self, target: &str, after: u64, wait: Duration) -> Response {
        let read = self.chat_of(target).and_then(|(info, chat)| {
            let view = chat.view(&info.id, after, wait);
            view.ok_or_else(|| refusal("chat_over"))
        });
        read.map_or_else(|refused| refused, |view| Response::Chat(Box::new(view)))
    }

    /// What is typed in the row of an agent's terminal.
    fn typed_in(&self, info: &SessionInfo, agent: &SeenAgent) -> Input {
        let templates = weavr_adapter::Templates::load(Some(&self.paths.agents_dir()));
        let process = self.registry.process(&info.id);
        let Some((template, process)) = templates.by_id(&agent.agent).zip(process) else {
            return Input::Unseen;
        };
        let (before, after) = process.cursor_line();
        let after = after.iter().map(|(t, s)| (t.as_str(), s.as_str()));
        template.input_row(&before, after)
    }

    pub(super) fn chat_open(
        &self,
        target: &str,
        drops_text: bool,
        begins: Option<ChatBegins>,
        size: TermSize,
    ) -> Response {
        self.open_chat(target, drops_text, begins, size)
            .unwrap_or_else(|refused| refused)
    }

    fn open_chat(
        &self,
        target: &str,
        drops: bool,
        begins: Option<ChatBegins>,
        size: TermSize,
    ) -> Result<Response, Response> {
        let no = |code: &str| refusal(code);
        let info = self.target(target)?;
        if info.state != SessionState::Running {
            return Err(Response::NotFound);
        }
        if self.registry.piped(&info.id).is_some() {
            return Err(no("is_chat"));
        }
        let _moving = self.chats.moves(&info.id)?;
        let seen = self.agents_seen().map_err(|_| no("processes_unreadable"))?;
        let agent = seen.iter().find(|a| a.session.id == info.id.as_str());
        let agent = agent.ok_or_else(|| no("no_agent"))?;
        let speaks = speaks(&agent.agent).ok_or_else(|| no("no_chat"))?;
        let home = weavr_client::user_home().ok_or_else(|| no("agent_unclear"))?;
        let kept = agent.provider().and_then(conversations);
        let spec = self.registry.spec(&info.id).ok_or(Response::NotFound)?;
        let typed = typed(&spec, agent.provider(), agent.pid, &info, |line| {
            let open = kept?.open_since(&home, line, agent.pid, info.started_at_ms)?;
            open.folder
        });
        let typed = typed.map_err(no)?;
        let folder = typed.as_ref().map_or(&info.workspace, |t| &t.folder);
        let folder = folder.clone();
        let started = match &typed {
            Some(typed) => (Some(typed.program.as_str()), typed.args.as_slice()),
            None => (spec.program.as_deref(), spec.args.as_slice()),
        };
        let (conversation, said) = match kept {
            Some(kept) => {
                let open = kept.open_with(&home, started, agent.pid);
                let written =
                    |id: &String| kept.written_with(&home, started, &folder, id).is_some();
                let said = open.as_ref().is_some_and(written);
                (open, said)
            }
            // It does not say so: its screen does (`adapter-17`, M-2).
            None => {
                let all = speaks.latest(&home, &folder);
                let process = self.registry.process(&info.id);
                let rows = process.map(|p| p.screen_rows()).unwrap_or_default();
                let named = speaks.named(started.0, started.1);
                let open = on_screen(&rows, &all, info.started_at_ms, named.as_deref());
                let open = open.map(|l| l.conversation.clone());
                (open, !all.is_empty())
            }
        };
        let left = agent.background.as_ref().map(|b| b.children.len());
        let input = self.typed_in(&info, agent);
        may_move(agent.stage, left, input, drops, said).map_err(no)?;
        let conversation = conversation.ok_or_else(|| no("conversation_unclear"))?;
        if super::continuing::is_open_elsewhere(&home, started, &conversation, agent.pid) {
            return Err(no("open_elsewhere"));
        }
        let line = speaks.line(started.0.unwrap_or_default(), started.1, &conversation);
        let line = line.ok_or_else(|| no("line_unknown"))?;
        if !speaks.keeps_to_it(&line.program) {
            return Err(no("version_untried"));
        }
        let back = back_in_a_terminal(speaks, &spec, typed.as_ref(), &conversation);
        let (back, run) = back.ok_or_else(|| no("line_unknown"))?;
        let place = Place {
            info,
            back,
            run,
            size,
        };
        let mode = match begins {
            Some(ChatBegins::With(mode)) => mode,
            Some(ChatBegins::AsThere) => speaks
                .may_there(&home, started, &folder, &conversation)
                .unwrap_or_default(),
            None => ChatMode::Ask,
        };
        let earlier = speaks.earlier_with(&home, started, &folder, &conversation);
        let names = (agent.agent.as_str(), agent.name.as_str());
        let open = Open {
            conversation,
            folder: folder.clone(),
            model: line.model,
        };
        let chat = Arc::new(Chat::new(speaks, names, open, typed, earlier));
        // Never two processes with one conversation (AC-3).
        self.registry
            .stop(&place.info.id)
            .map_err(|_| no("did_not_stop"))?;
        let mut run = std::process::Command::new(&line.program);
        run.args(&line.args).envs(line.sets).current_dir(&folder);
        // Without the shell nobody else says where the tool and what it needs are: an app that was
        // started from its icon knows few folders. On Windows the session sees to that.
        if cfg!(unix) {
            run.env("PATH", weavr_client::search_path());
        }
        match self.chat_begun(&place, &chat, run) {
            Ok(new) => {
                chat.begins_with(mode);
                self.chats.keep(&new.id, chat);
                self.takes_the_place(&place.info.id, &new.id);
                let session = Box::new(super::view_with_program(&self.registry, &new));
                let trouble = None;
                Ok(Response::ChatMoved { session, trouble })
            }
            Err(why) => {
                tracing::warn!(code = why, "a chat did not begin; its terminal comes back");
                self.terminal_again(&place, Some(why))
            }
        }
    }

    fn chat_begun(
        &self,
        place: &Place,
        chat: &Arc<Chat>,
        run: std::process::Command,
    ) -> Result<SessionInfo, &'static str> {
        let (hears, me) = (Arc::clone(chat), self.me.clone());
        let started = place.run.as_ref().unwrap_or(&place.back).clone();
        let hear = move |line: Option<&[u8]>| {
            hears.hears(line, |limits| {
                if let Some(service) = me.upgrade() {
                    let account = service.account_of(&started);
                    service.usage.tells(&hears.tool, account, limits);
                }
            });
        };
        let (info, by) = (&place.info, place.info.started_by.as_ref());
        let alias = Some(info.alias.clone());
        let begun = self
            .registry
            .start_piped(alias, &place.back, run, by, Box::new(hear));
        let (new, process) = begun.map_err(|_| "chat_did_not_start")?;
        let _ = chat.process.set(process);
        if chat.tell(&chat.speaks.greets()).is_ok() && chat.is_ready_within(ANSWERS_WITHIN) {
            return Ok(new);
        }
        // Nothing of it is kept, and no other process may have the conversation.
        if let Err(e) = self.registry.terminate(&new.id) {
            tracing::warn!(error = %e, "a chat that did not begin is no session any more");
        }
        Err("chat_silent")
    }

    pub(super) fn chat_close(&self, target: &str, size: TermSize) -> Response {
        self.close_chat(target, size)
            .unwrap_or_else(|refused| refused)
    }

    fn close_chat(&self, target: &str, size: TermSize) -> Result<Response, Response> {
        let (info, chat) = self.chat_of(target)?;
        let _moving = self.chats.moves(&info.id)?;
        let conversation = {
            let now = chat.now();
            may_be_told(&now).map_err(refusal)?;
            now.conversation.clone()
        };
        let spec = self.registry.spec(&info.id).ok_or(Response::NotFound)?;
        let back = back_in_a_terminal(chat.speaks, &spec, chat.typed.as_ref(), &conversation);
        let (back, run) = back.ok_or_else(|| refusal("line_unknown"))?;
        self.registry
            .stop(&info.id)
            .map_err(|_| refusal("did_not_stop"))?;
        let place = Place {
            info,
            back,
            run,
            size,
        };
        self.terminal_again(&place, None)
    }

    fn terminal_again(&self, place: &Place, why: Option<&str>) -> Result<Response, Response> {
        let mut spec = place.back.clone();
        let on = self.history_bar.is_on();
        spec.args = weavr_adapter::from_a_list(spec.program.as_deref(), &spec.args, on);
        let by = place.info.started_by.as_ref();
        let alias = Some(place.info.alias.clone());
        match self.start_session_as(alias, spec, place.run.as_ref(), place.size, by) {
            Response::Session { session } => {
                if let Ok(new) = SessionId::parse(&session.id) {
                    self.takes_the_place(&place.info.id, &new);
                }
                let trouble = why.map(str::to_owned);
                Ok(Response::ChatMoved { session, trouble })
            }
            // What ended is still remembered: its pane offers to go on.
            refused => Err(refused),
        }
    }

    fn takes_the_place(&self, old: &SessionId, new: &SessionId) {
        let moved = self.registry.goes_on_as(old, new);
        if let Err(e) = moved.and_then(|()| self.registry.forget(old)) {
            tracing::warn!(error = %e, "what goes on elsewhere could not be forgotten");
        }
    }

    pub(super) fn chats_as_agents(&self) -> Vec<AgentView> {
        let mut running = self.registry.list();
        running.retain(|info| info.state == SessionState::Running);
        let view = |info: &SessionInfo| {
            let chat = self.chats.of(info.id.as_str())?;
            // One lock after the other: neither may be held for the next.
            let conversation = chat.now().conversation.clone();
            let stage = chat.stage();
            let mut session = crate::ipc::view(info);
            (session.chat, session.pid) = (true, self.registry.pid(&info.id));
            let mut providers = weavr_types::Provider::ALL.into_iter();
            Some(AgentView {
                session,
                provider: providers.find(|p| p.id() == chat.tool)?,
                conversation: Some(conversation),
                ambiguous: false,
                state: stage.into(),
                background: None,
                current: false,
            })
        };
        running.iter().filter_map(view).collect()
    }

    /// The chats among the running sessions, as an agent whose screen tells its stage.
    pub(super) fn chats_seen<'a>(
        &self,
        running: impl Iterator<Item = &'a SessionInfo>,
    ) -> Vec<SeenAgent> {
        let seen = |info: &SessionInfo| {
            let chat = self.chats.of(info.id.as_str())?;
            let (agent, name) = chat.tool();
            Some(SeenAgent {
                session: crate::ipc::view(info),
                agent: agent.to_owned(),
                name: name.to_owned(),
                known: true,
                pid: self.registry.pid(&info.id)?,
                stage: Some(chat.stage()),
                background: Some(weavr_adapter::Background::of_record()),
                covered: false,
            })
        };
        running.filter_map(seen).collect()
    }
}

/// What the terminal is started with, and what its shell runs first.
fn back_in_a_terminal(
    speaks: &dyn Speaks,
    spec: &CommandSpec,
    typed: Option<&Typed>,
    conversation: &str,
) -> Option<(CommandSpec, Option<CommandSpec>)> {
    let goes_on = |program, args| speaks.back(program, args, conversation);
    if let Some(typed) = typed {
        let args = goes_on(Some(typed.tool.program()), &typed.args)?;
        let run = super::typed::in_its_shell(typed.tool, spec, &args, typed.folder.clone())?;
        return Some((spec.clone(), Some(run)));
    }
    let args = goes_on(spec.program.as_deref(), &spec.args)?;
    let back = CommandSpec {
        args,
        ..spec.clone()
    };
    Some((back, None))
}

/// The tool `pid` in the session of `spec`, if its person typed it in a shell there.
pub(super) fn typed(
    spec: &CommandSpec,
    tool: Option<Provider>,
    pid: u32,
    info: &SessionInfo,
    folder: impl Fn((Option<&str>, &[String])) -> Option<PathBuf>,
) -> Result<Option<Typed>, &'static str> {
    if tool_in(spec.program.as_deref(), &spec.args).is_some() {
        return Ok(None);
    }
    let processes = crate::platform::processes().map_err(|_| "processes_unreadable")?;
    let line = processes.iter().find(|p| p.pid == pid);
    let line = line.and_then(crate::platform::line_of);
    let line = line.and_then(|line| weavr_adapter::program_and_args(&line, cfg!(windows)));
    let ((program, args), tool) = line.zip(tool).ok_or("line_unknown")?;
    let folder = folder((Some(&program), &args)).unwrap_or_else(|| info.workspace.clone());
    let whole = std::path::Path::new(&program).is_absolute();
    Ok(Some(Typed {
        program: if whole {
            program
        } else {
            tool.program().to_owned()
        },
        tool,
        args,
        folder,
    }))
}

#[cfg(test)]
mod tests;
