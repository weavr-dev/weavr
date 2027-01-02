//! A tool that speaks JSON through pipes instead of drawing a terminal (`session-16`): the command
//! line for it, what is told it and what it says. A surface and the service know only these words.

use std::path::{Path, PathBuf};

use serde_json::Value;
use weavr_types::{ChatCommand, ChatField, ChatMode, ChatModel, UsageLimit, shown_text};

/// So much of the end of a record is read to know a conversation by.
pub(crate) const END_BYTES: u64 = 512 * 1024;

/// How much of a question is shown; more is not answered with yes.
const MOST_ASKED: usize = 100_000;

/// How a conversation goes on as a chat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChatLine {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// What is set for this one process.
    pub sets: Vec<(String, String)>,
    /// The model that its terminal was started with, for a tool that is told it later.
    pub model: Option<String>,
}

/// What a chat is about, as its tool has to be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub conversation: String,
    pub folder: PathBuf,
    pub model: Option<String>,
}

/// What a tool said in one line. What Weavr does not know is passed over.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// It listens.
    Ready,
    /// Before it goes on it has to be told this.
    Tell(String),
    /// The conversation it has open, and what it may do. `None`: something Weavr knows nothing of,
    /// so perhaps everything.
    Begins {
        conversation: String,
        mode: Option<ChatMode>,
    },
    /// It may do this from now on.
    Mode(ChatMode),
    /// The person said this, in a turn from before.
    Said(String),
    /// More of its answer.
    More(String),
    /// A whole piece of its answer, in the place of what came of it before.
    Answer(String),
    Step {
        id: String,
        name: String,
        about: String,
    },
    /// What the step `id` is going to do, for a question that only names it.
    Will {
        id: String,
        seen: Seen,
    },
    StepDone {
        id: String,
        failed: bool,
    },
    Asks(Asking),
    /// It does not wait for the answer to this any more.
    Withdrawn(String),
    /// It asks something that nobody here can answer; it has to be told so.
    Unknown(String),
    /// The turn ended; why, if it did not end well.
    Over(Option<String>),
    Limits(Vec<UsageLimit>),
    /// The turn that runs, for a tool that has to be told which one to stop.
    Turn(String),
    /// What its person can write after a `/`, and the models there are; each is the whole list.
    Commands(Vec<ChatCommand>),
    Models(Vec<ChatModel>),
}

/// So much of what a command is about is kept.
const MOST_OF_COMMAND: usize = 200;
const MOST_OFFERED: usize = 500;

/// Commands as a tool tells them: each with its name, what it is about and what stands behind it.
pub(crate) fn commands<'a>(
    all: impl IntoIterator<Item = (&'a Value, &'a Value, &'a Value)>,
) -> Vec<ChatCommand> {
    let row = |text: &Value| -> String {
        let text = shown_text(text.as_str().unwrap_or_default());
        let row = text.lines().next().unwrap_or_default();
        row.chars().take(MOST_OF_COMMAND).collect()
    };
    let named = |name: &str| !name.is_empty() && !name.contains(char::is_whitespace);
    let all = all.into_iter().map(|(name, about, hint)| ChatCommand {
        name: row(name).trim_start_matches('/').to_owned(),
        about: row(about),
        hint: row(hint),
    });
    all.filter(|one| named(&one.name))
        .take(MOST_OFFERED)
        .collect()
}

/// Models as a tool tells them: each with the id that it takes and a name.
pub(crate) fn models<'a>(all: impl IntoIterator<Item = (&'a Value, &'a Value)>) -> Vec<ChatModel> {
    let all = all.into_iter().filter_map(|(id, name)| {
        let id = id.as_str().filter(|id| !id.is_empty())?;
        let name = shown_text(name.as_str().unwrap_or(id));
        let id = id.to_owned();
        Some(ChatModel { id, name })
    });
    all.take(MOST_OFFERED).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asking {
    pub id: String,
    pub step: String,
    pub fields: Vec<ChatField>,
    pub whole: bool,
    /// The step that says the rest, in [`Heard::Will`].
    pub of: Option<String>,
    /// What it wants to do, as it is told back with a yes.
    pub input: Value,
    /// It is no permission but something that only its person knows: nobody says yes for them.
    pub personal: bool,
}

/// Something as a person sees it, and whether that is all of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub fields: Vec<ChatField>,
    pub whole: bool,
}

impl Seen {
    pub(crate) fn of<'a>(values: impl IntoIterator<Item = (&'a str, &'a Value)>) -> Seen {
        let (mut left, mut whole) = (MOST_ASKED, true);
        let mut seen = |text: &str| {
            let shown = shown_text(text);
            whole &= shown == text.replace("\r\n", "\n").replace('\r', "\n");
            let cut: String = shown.chars().take(left).collect();
            left -= cut.chars().count();
            whole &= cut.len() == shown.len();
            cut
        };
        let fields = values.into_iter().map(|(name, value)| {
            let text = match value.as_str() {
                Some(text) => text.to_owned(),
                None => serde_json::to_string_pretty(value).unwrap_or_default(),
            };
            ChatField {
                name: seen(name),
                text: seen(&text),
            }
        });
        let fields = fields.collect();
        Seen { fields, whole }
    }
}

/// The end of a conversation in a tool's records.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Latest {
    pub conversation: String,
    /// When it was last written to, in milliseconds since 1970.
    pub written_ms: i64,
    /// What its person said last, and what the agent did.
    pub said: String,
    pub answer: String,
}

/// A tool's way to speak so. Every text it is told is one line without its end.
pub trait Speaks: Sync {
    /// The command line that takes up `conversation`, made from that of its terminal. `None` where
    /// not everything on that is known, or it is not started directly.
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine>;

    /// Whether the installed `program` keeps to what it is told with [`Speaks::line`]. It may take a
    /// few seconds.
    fn keeps_to_it(&self, _program: &Path) -> bool {
        true
    }

    /// The arguments with which a terminal takes it up again.
    fn back(
        &self,
        program: Option<&str>,
        args: &[String],
        conversation: &str,
    ) -> Option<Vec<String>>;

    /// What a person may choose from; the first one holds at the beginning.
    fn modes(&self) -> &'static [ChatMode];

    /// The first thing it is told; in the end it answers with [`Heard::Ready`].
    fn greets(&self) -> String;
    fn says(&self, open: &Open, text: &str, mode: ChatMode) -> String;
    fn answers(&self, asked: &Asking, yes: bool) -> String;
    fn cannot(&self, id: &str) -> String;
    /// `None` for a tool that is told it with the next message.
    fn mode(&self, open: &Open, mode: ChatMode) -> Option<String>;
    /// The same for the model; with the next message it is that of `open`.
    fn model(&self, _open: &Open, _model: &str) -> Option<String> {
        None
    }
    /// It leaves what it is at. `None` where it has to be known first which `turn` runs.
    fn stops(&self, open: &Open, turn: Option<&str>) -> Option<String>;

    /// What the agent may do in its terminal, as far as its line or its record says so
    /// (`session-22`, S-2).
    fn may_there(
        &self,
        _home: &Path,
        _line: (Option<&str>, &[String]),
        _folder: &Path,
        _conversation: &str,
    ) -> Option<ChatMode> {
        None
    }

    fn hears(&self, open: &Open, line: &Value) -> Vec<Heard>;

    /// What was said in `conversation` before, from the tool's own record (C-5). Nothing for one
    /// that repeats it by itself.
    fn earlier(&self, _home: &Path, _folder: &Path, _conversation: &str) -> Vec<Heard> {
        Vec::new()
    }

    /// As [`Speaks::earlier`], for a terminal that was started with `line`: its tool may keep its
    /// records somewhere else.
    fn earlier_with(
        &self,
        home: &Path,
        _line: (Option<&str>, &[String]),
        folder: &Path,
        conversation: &str,
    ) -> Vec<Heard> {
        self.earlier(home, folder, conversation)
    }

    /// The conversation that a command line of its terminal names.
    fn named(&self, _program: Option<&str>, _args: &[String]) -> Option<String> {
        None
    }

    /// The ends of the conversations that may be open in a terminal in `folder`, for a tool that
    /// does not say which one is.
    fn latest(&self, _home: &Path, _folder: &Path) -> Vec<Latest> {
        Vec::new()
    }

    /// Whether `conversation` is still in the tool's records, for one that has [`Speaks::latest`].
    fn has(&self, _home: &Path, _conversation: &str) -> bool {
        false
    }

    /// The arguments without a conversation and a task, for one that has [`Speaks::latest`].
    /// `None` where not everything on them is known.
    fn afresh(&self, _program: Option<&str>, _args: &[String]) -> Option<Vec<String>> {
        None
    }
}

/// How the tool with this stable name speaks; `None` for one that only has a terminal.
pub fn speaks(tool: &str) -> Option<&'static dyn Speaks> {
    crate::tools::by_id(tool)?.speaks()
}

/// So many words of the end are looked for on the screen, this many at a time.
const WORDS: usize = 36;
const TOGETHER: usize = 3;
/// Fewer signs than this stand on many a screen.
const LEAST: usize = 8;

/// The one conversation whose end stands on the screen (`adapter-17`, M-2). `None` where none or
/// more than one does: a wrong conversation is worse than none. Those of earlier terminals may end
/// with the same words, so one counts first that was written to since this one started, or that it
/// was started with: `named`.
pub fn on_screen<'a>(
    rows: &[String],
    all: &'a [Latest],
    started_ms: i64,
    named: Option<&str>,
) -> Option<&'a Latest> {
    let plain = |text: &str| -> String {
        let signs = text.chars().filter(|c| c.is_alphanumeric());
        signs.flat_map(char::to_lowercase).collect()
    };
    let screen = plain(&rows.concat());
    // `None`: too short to tell.
    let stands = |text: &str| {
        let words: Vec<&str> = text.split_whitespace().collect();
        let end = &words[words.len().saturating_sub(WORDS)..];
        let mut parts: Vec<String> = end.chunks(TOGETHER).map(|w| plain(&w.concat())).collect();
        parts.retain(|part| part.chars().count() >= LEAST);
        let seen = parts.iter().filter(|part| screen.contains(*part)).count();
        // A link or a table is not drawn as it was written.
        (!parts.is_empty()).then(|| seen * 2 >= parts.len())
    };
    let fits = |latest: &&Latest| match stands(&latest.answer) {
        Some(stands) => stands,
        None => screen.contains(&plain(&latest.answer)) && stands(&latest.said) == Some(true),
    };
    // One that owes an answer may look at rest before it begins: it is not disturbed.
    let answered = all.iter().filter(|latest| !latest.answer.trim().is_empty());
    let fit: Vec<&Latest> = answered.filter(fits).collect();
    let since = fit.iter().filter(|latest| latest.written_ms >= started_ms);
    let here: Vec<&Latest> = since.copied().collect();
    let own = fit.iter().find(|l| named == Some(l.conversation.as_str()));
    match (own, here.as_slice(), fit.as_slice()) {
        (Some(own), here, _) => here.iter().all(|l| l == own).then_some(*own),
        (None, [one], _) | (None, [], [one]) => Some(one),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latest(conversation: &str, said: &str, answer: &str) -> Latest {
        Latest {
            conversation: conversation.into(),
            written_ms: 5,
            said: said.into(),
            answer: answer.into(),
        }
    }

    /// `adapter-17`, AC-2.
    #[test]
    fn a_conversation_is_found_only_when_one_alone_stands_on_the_screen() {
        let rows = [
            "> Selam                         │ Context",
            "",
            "  Selam! Nasıl yardımcı olabili  │ 12,140",
            "  rim? Şu an çalışma klasöründe  │ tokens",
            "> ",
        ];
        let rows = rows.map(str::to_owned);
        let one = latest(
            "a",
            "Selam",
            "Selam! Nasıl **yardımcı** olabilirim? Şu an `çalışma` klasöründe",
        );
        let other = latest(
            "b",
            "Selam",
            "Merhaba, bugün hangi dosyaya bakalım istersin?",
        );
        let found = |all: &[Latest]| on_screen(&rows, all, 0, None).map(|l| l.conversation.clone());
        assert_eq!(found(&[other.clone(), one.clone()]), Some("a".into()));
        assert_eq!(found(std::slice::from_ref(&other)), None);
        assert_eq!(
            found(&[one.clone(), latest("c", "x", &one.answer)]),
            None,
            "two fit"
        );
        assert_eq!(
            found(&[latest("d", "Selam", "ok")]),
            None,
            "too short to tell"
        );
        assert_eq!(found(&[latest("e", "", "")]), None);
        let owes = latest("h", "Şu an çalışma klasöründe", "");
        assert_eq!(found(&[owes]), None, "its answer has not begun");
        // The same words in the terminal of yesterday.
        let mut old = latest("c", "x", &one.answer);
        old.written_ms = 1;
        let both = [old.clone(), one.clone()];
        let since =
            |at, all: &[Latest]| on_screen(&rows, all, at, None).map(|l| l.conversation.clone());
        assert_eq!(since(3, &both), Some("a".into()));
        assert_eq!(since(0, &both), None);
        assert_eq!(since(9, &both), None, "neither since then");
        assert_eq!(
            since(9, &[old]),
            Some("c".into()),
            "taken up again, nothing said yet"
        );
        let named =
            |at, name| on_screen(&rows, &both, at, Some(name)).map(|l| l.conversation.clone());
        assert_eq!(
            named(9, "c"),
            Some("c".into()),
            "it was started with that one"
        );
        assert_eq!(named(3, "c"), None, "but another was written to since");
        assert_eq!(named(3, "x"), Some("a".into()));
        // After a short answer the question before it tells.
        let rows = [
            "> çilek kelimesini aklında tut".to_owned(),
            "  Tamam.".to_owned(),
        ];
        let short = latest("f", "çilek kelimesini aklında tut", "Tamam.");
        let wrong = latest("g", "çilek kelimesini aklında tut", "Olmaz.");
        let all = [wrong, short];
        assert_eq!(
            on_screen(&rows, &all, 0, None).map(|l| l.conversation.as_str()),
            Some("f")
        );
        assert_eq!(on_screen(&[], &[one], 0, None), None);
    }
}
