//! `weavr awake` (`session-17`): whether the computer stays awake while an agent works.

use serde_json::json;

use crate::commands::{
    EXIT_REFUSED, EXIT_UNEXPECTED, Failure, Outcome, call, failure, print_json, unexpected,
};
use crate::ipc::{Connection, Request, Response};
use crate::messages::Messages;

/// From this contract on the service knows it.
const KNOWS: u32 = 32;

/// `turn`: on or off, if a person says so.
pub(crate) async fn run(
    conn: &mut Connection,
    m: &Messages,
    turn: Option<bool>,
    json: bool,
) -> Outcome {
    if conn.contract < KNOWS {
        return Err(failure(EXIT_UNEXPECTED, m.get("error.older_service")));
    }
    let request = turn.map_or(Request::Awake, |on| Request::AwakeSet { on });
    let (on, now, possible) = match call(conn, m, request).await? {
        Response::Awake { on, now, possible } => (on, now, possible),
        Response::Error { code } => return Err(why_not(m, &code)),
        other => return Err(unexpected(m, format!("{other:?}"))),
    };
    if json {
        return print_json(&json!({"on": on, "now": now, "possible": possible}), m);
    }
    let key = match (on, possible, now) {
        (false, ..) => "awake.off",
        (true, false, _) => "awake.not_possible",
        (true, _, true) => "awake.now",
        (true, _, false) => "awake.on",
    };
    println!("{}", m.get(key));
    Ok(())
}

fn why_not(m: &Messages, code: &str) -> Failure {
    let exit = match code {
        "refused_from_session" | "caller_unverified" => EXIT_REFUSED,
        "awake_not_saved" => EXIT_UNEXPECTED,
        _ => return unexpected(m, code),
    };
    failure(exit, m.get(&format!("error.{code}")))
}
