//! `weavr count` (`count-1`). The local service keeps the answer and sends; this surface shows
//! exactly what goes. It never asks by itself (Q-6).

use weavr_client::COUNT_QUESTION;

use crate::commands::{
    EXIT_REFUSED, EXIT_UNEXPECTED, Failure, Outcome, call, failure, print_json, unexpected,
};
use crate::ipc::{Connection, CountView, Request, Response};
use crate::messages::Messages;

/// From this contract on the service counts.
pub(crate) const COUNTS: u32 = 19;

/// `answer`: what a person says to the question, if they say something.
pub(crate) async fn run(
    conn: &mut Connection,
    m: &Messages,
    answer: Option<bool>,
    json: bool,
) -> Outcome {
    if conn.contract < COUNTS {
        return Err(failure(EXIT_UNEXPECTED, m.get("error.older_service")));
    }
    let mut view = ask(conn, m, Request::CountStatus).await?;
    if let Some(yes) = answer {
        if yes {
            // A yes is about what was shown (Q-7), so the text here has to be the service's.
            if view.question != COUNT_QUESTION {
                return Err(why_not(m, "count_other_question"));
            }
            let about = about(m, &view);
            match json {
                true => eprintln!("{about}\n"),
                false => println!("{about}\n"),
            }
        }
        let question = COUNT_QUESTION;
        view = ask(conn, m, Request::CountAnswer { question, yes }).await?;
    }
    if json {
        return print_json(&as_json(&view), m);
    }
    println!("{}", said(m, answer, &view));
    Ok(())
}

async fn ask(conn: &mut Connection, m: &Messages, request: Request) -> Result<CountView, Failure> {
    match call(conn, m, request).await? {
        Response::Count(view) => Ok(*view),
        Response::Error { code } => Err(why_not(m, &code)),
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

pub(crate) fn why_not(m: &Messages, code: &str) -> Failure {
    let exit = match code {
        "refused_from_session" | "caller_unverified" | "count_other_question" => EXIT_REFUSED,
        "count_not_saved" => EXIT_UNEXPECTED,
        _ => return unexpected(m, code),
    };
    failure(exit, m.get(&format!("error.{code}")))
}

fn as_json(view: &CountView) -> serde_json::Value {
    serde_json::json!({
        "on": view.on,
        "off_because": view.off_because,
        "question": view.question,
        "messages": view.messages,
        "last_day": view.last_day,
    })
}

/// The question with what it is about.
fn about(m: &Messages, view: &CountView) -> String {
    let question = ["count.title", "count.question"].map(|key| m.get(key));
    format!(
        "{}\n\n{}",
        question.join("\n"),
        messages(m, view).join("\n")
    )
}

/// The messages of today, each in a line, and what becomes of them.
pub(crate) fn messages(m: &Messages, view: &CountView) -> Vec<String> {
    let head = if view.on {
        "count.today"
    } else {
        "count.would"
    };
    let mut lines = vec![m.get(head)];
    lines.extend(view.messages.iter().map(|text| format!("  {text}")));
    lines.extend([String::new(), m.get("count.sent")]);
    lines
}

/// Whether it is on, or why not, and when something was last sent.
pub(crate) fn state(m: &Messages, view: &CountView) -> String {
    let state = match &view.off_because {
        Some(why) => m.get(&format!("count.off.{why}")),
        None => m.get("count.on"),
    };
    let last = match &view.last_day {
        Some(day) => m.fmt("count.last", &[("day", day)]),
        None => m.get("count.never"),
    };
    format!("{state} {last}")
}

fn said(m: &Messages, answer: Option<bool>, view: &CountView) -> String {
    match (answer, &view.off_because) {
        (Some(true), None) => m.get("count.yes"),
        (Some(true), Some(why)) => {
            format!(
                "{} {}",
                m.get("count.kept"),
                m.get(&format!("count.off.{why}"))
            )
        }
        (Some(false), _) => m.get("count.no"),
        (None, _) => {
            let state = format!("{}: {}", m.get("count.switch"), state(m, view));
            let messages = messages(m, view).join("\n");
            [state, m.get("count.command"), String::new(), messages].join("\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_and_every_code_has_words_in_both_languages() {
        for language in ["en", "tr"] {
            let m = Messages::for_language(language);
            for why in [
                "not_a_release",
                "other_folder",
                "environment",
                "said_no",
                "not_answered",
            ] {
                let view = CountView {
                    off_because: Some(why.into()),
                    ..CountView::default()
                };
                let text = said(&m, None, &view);
                assert!(!text.contains("count."), "{language}: {text}");
            }
            for code in ["count_other_question", "count_not_saved"] {
                let text = why_not(&m, code).message;
                assert!(!text.contains(code), "{language}: {text}");
            }
        }
    }
}
