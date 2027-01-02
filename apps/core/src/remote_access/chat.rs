//! An agent that is a chat, as its owner's phone and browser get it (`remote-7`): what of it is
//! looked at, how much goes into one message, and what can be done there.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use weavr_protocol::remote::{
    ChatAsk, ChatCommand, ChatField, ChatItem, ChatModel, ChatPiece, ChatStage, ChatStep, ChatWay,
    MAX_PIECE,
};
use weavr_types as here;

use super::ops::Local;
use super::stream::Event;

/// So much of the pieces, and of a question, goes into one message. Escaped both may be twice as
/// long, and have to fit `MAX_CONTROL_DOWN`.
pub const MOST_OF_PIECES: usize = 80_000;
const MOST_OF_QUESTION: usize = 40_000;
/// How long a look waits for something new.
const WAIT: Duration = Duration::from_secs(5);
/// While the agent writes, so long passes between two messages.
const BREATH: Duration = Duration::from_millis(350);

/// Which part of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatLook {
    Newest,
    /// The pieces before this number.
    Before(u64),
    /// What changed after this revision. Waits for that.
    After(u64, Duration),
}

/// Its commands, its models, and the one that was chosen.
pub type Offers = (Vec<ChatCommand>, Vec<ChatModel>, Option<String>);

#[derive(Clone, PartialEq, Eq)]
pub enum ChatDoes {
    Say(String),
    Answer { question: String, yes: bool },
    Stop,
    Mode(ChatWay),
    Model(String),
    ToTerminal,
}

/// Without what was said (WR-SEC-07).
impl fmt::Debug for ChatDoes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ChatDoes::Say(_) => "Say(..)",
            ChatDoes::Answer { .. } => "Answer(..)",
            ChatDoes::Stop => "Stop",
            ChatDoes::Mode(_) => "Mode(..)",
            ChatDoes::Model(_) => "Model(..)",
            ChatDoes::ToTerminal => "ToTerminal",
        })
    }
}

/// Tells of every change in the chat `session` after `revision`, until it is over.
pub async fn watch(
    local: Arc<dyn Local>,
    session: String,
    mut revision: u64,
    events: mpsc::Sender<Event>,
) {
    loop {
        let (asked, of) = (Arc::clone(&local), session.clone());
        let look = move || asked.chat(&of, ChatLook::After(revision, WAIT));
        let Ok(seen) = tokio::task::spawn_blocking(look).await else {
            return;
        };
        let news = match seen {
            Ok((_, now)) if now == revision => continue,
            Ok((body, now)) => {
                revision = now;
                Some(body)
            }
            Err(_) => None,
        };
        let over = news.is_none();
        let session = session.clone();
        if events.send(Event::Chat { session, news }).await.is_err() || over {
            return;
        }
        tokio::time::sleep(BREATH).await;
    }
}

pub fn way(mode: here::ChatMode) -> ChatWay {
    match mode {
        here::ChatMode::Ask => ChatWay::Ask,
        here::ChatMode::Edits => ChatWay::Edits,
        here::ChatMode::Plan => ChatWay::Plan,
        here::ChatMode::Auto => ChatWay::Auto,
        here::ChatMode::All => ChatWay::All,
    }
}

pub fn mode(way: ChatWay) -> here::ChatMode {
    match way {
        ChatWay::Ask => here::ChatMode::Ask,
        ChatWay::Edits => here::ChatMode::Edits,
        ChatWay::Plan => here::ChatMode::Plan,
        ChatWay::Auto => here::ChatMode::Auto,
        ChatWay::All => here::ChatMode::All,
    }
}

pub fn stage(state: here::ChatState) -> ChatStage {
    match state {
        here::ChatState::Idle => ChatStage::Idle,
        here::ChatState::Working => ChatStage::Working,
        here::ChatState::Asks => ChatStage::Asks,
    }
}

/// A piece as it goes out, and how long that is.
pub fn item(item: &here::ChatItem) -> (ChatItem, usize) {
    let mut left_out = false;
    let mut text = |text: &str| match text.char_indices().nth(MAX_PIECE) {
        Some((at, _)) => {
            left_out = true;
            text[..at].to_owned()
        }
        None => text.to_owned(),
    };
    let (piece, long) = match &item.piece {
        here::ChatPiece::Said { text: said } => {
            let text = text(said);
            let long = text.len();
            (ChatPiece::Said { text }, long)
        }
        here::ChatPiece::Answer { text: said, whole } => {
            let (text, whole) = (text(said), *whole);
            let long = text.len();
            (ChatPiece::Answer { text, whole }, long)
        }
        here::ChatPiece::Trouble { text: said } => {
            let text = text(said);
            let long = text.len();
            (ChatPiece::Trouble { text }, long)
        }
        here::ChatPiece::Step { name, about, state } => {
            let (name, about) = (text(name), text(about));
            let state = match state {
                here::StepState::Runs => ChatStep::Runs,
                here::StepState::Done => ChatStep::Done,
                here::StepState::Failed => ChatStep::Failed,
            };
            let long = name.len() + about.len();
            (ChatPiece::Step { name, about, state }, long)
        }
    };
    let item = ChatItem {
        number: item.number,
        cut: left_out,
        piece,
    };
    (item, long + 64)
}

/// A question as far as it fits; what is cut takes no yes (R-3).
pub fn question(asked: &here::ChatQuestion) -> ChatAsk {
    let (mut left, mut whole) = (MOST_OF_QUESTION, asked.whole);
    let mut fits = |text: &str| {
        let mut end = text.len().min(left);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        whole &= end == text.len();
        left -= end;
        text[..end].to_owned()
    };
    let fields = asked.fields.iter().map(|field| ChatField {
        name: fits(&field.name),
        text: fits(&field.text),
    });
    let fields = fields.collect();
    ChatAsk {
        id: asked.id.clone(),
        step: asked.step.clone(),
        fields,
        whole,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-2: nobody says yes to what was not sent.
    #[test]
    fn a_question_that_is_cut_takes_no_yes() {
        let asked = |text: String| here::ChatQuestion {
            id: "q".into(),
            step: "Bash".into(),
            fields: vec![here::ChatField {
                name: "command".into(),
                text,
            }],
            whole: true,
        };
        assert!(question(&asked("rm -r yapı".into())).whole);
        let long = question(&asked("ş".repeat(MOST_OF_QUESTION)));
        assert!(!long.whole && long.fields[0].text.len() <= MOST_OF_QUESTION);
    }

    #[test]
    fn a_long_piece_is_cut_and_says_so() {
        let piece = |text: String| here::ChatItem {
            number: 3,
            piece: here::ChatPiece::Said { text },
        };
        assert!(!item(&piece("ş".repeat(MAX_PIECE))).0.cut);
        let (long, size) = item(&piece("ş".repeat(MAX_PIECE + 1)));
        assert!(long.cut && size == 2 * MAX_PIECE + 64);
    }
}
