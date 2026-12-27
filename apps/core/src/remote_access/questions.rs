//! What the owner's own browser is told of teammates' questions (`conversation-6` §5), made from
//! what this computer's windows are told. Field by field: a text goes out only when its question
//! was opened.

use weavr_client::{Decided, QuestionView, QuestionWay};
use weavr_protocol::remote::{
    AnswerWay, DecidedBy, MAX_CONTROL_DOWN, MAX_QUESTIONS, QuestionItem, QuestionsBody,
    RemoteError, ToBrowser,
};
use weavr_types::{iso8601_utc, shown_text};

/// A question as this computer's own windows get it, and what they know beside it.
#[derive(Debug, Clone)]
pub struct Asked {
    pub view: QuestionView,
    /// The agent of its terminal.
    pub agent: Option<String>,
    /// When it can no longer be answered.
    pub ends_ms: i64,
}

/// The list for a browser that may decide. What does not fit in one message is left out, from
/// the last one on.
pub fn listed(asked: Vec<Asked>) -> QuestionsBody {
    let mut body = QuestionsBody {
        allowed: true,
        items: asked.into_iter().take(MAX_QUESTIONS).map(item).collect(),
    };
    while !fits(&ToBrowser::Questions(body.clone())) {
        body.items.pop();
    }
    body
}

/// The text and the draft of one of them, whole or not at all (B-5).
pub fn opened(id: u32, request_id: &str, asked: Vec<Asked>) -> Result<ToBrowser, RemoteError> {
    let mut views = asked.into_iter().map(|one| one.view);
    let view = views.find(|view| view.request_id == request_id);
    let view = view.ok_or(RemoteError::NotFound)?;
    let draft = view.draft.filter(|_| view.status == "draft");
    let question = ToBrowser::Question {
        id,
        request_id: view.request_id,
        rev: view.rev.unwrap_or_default(),
        text: view.question,
        from_screen: draft.is_some() && view.detail.as_deref() == Some("from_screen"),
        // As it would leave: what cannot be seen is not there.
        draft: draft.map(|draft| shown_text(&draft)),
    };
    match fits(&question) {
        true => Ok(question),
        false => Err(RemoteError::LimitExceeded),
    }
}

/// Whether all is known that its owner must see before saying yes (WR-UI-03). That its time is
/// up is not asked here: the decision says so itself.
pub fn complete(asked: &Asked) -> bool {
    let view = &asked.view;
    let named = [&view.from, &view.from_device, &view.alias];
    asked.ends_ms != 0 && named.iter().all(|name| !shown_text(name).trim().is_empty())
}

fn fits(message: &ToBrowser) -> bool {
    serde_json::to_vec(message).is_ok_and(|json| json.len() <= MAX_CONTROL_DOWN)
}

fn item(asked: Asked) -> QuestionItem {
    let Asked {
        view,
        agent,
        ends_ms,
    } = asked;
    QuestionItem {
        request_id: view.request_id,
        rev: view.rev.unwrap_or_default(),
        session_id: view.session_id,
        name: view.alias,
        from: shown_text(&view.from),
        from_device: shown_text(&view.from_device),
        agent,
        way: view.way.map(|way| match way {
            QuestionWay::Live => AnswerWay::Live,
            QuestionWay::None => AnswerWay::None,
            QuestionWay::Yourself => AnswerWay::Yourself,
        }),
        approve_answer: view.approve_answer,
        status: view.status,
        created_at: iso8601_utc(view.created_ms),
        expires_at: iso8601_utc(ends_ms),
        decided_by: view.decided.into_iter().last().map(decided_by),
    }
}

fn decided_by(decided: Decided) -> DecidedBy {
    DecidedBy {
        at: iso8601_utc(decided.at_ms),
        browser: decided.browser,
    }
}
