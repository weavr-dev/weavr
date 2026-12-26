//! The daily count (`count-1`, ADR-0024): keeps the answer and what went today, and sends what
//! `weavr-count` says may go. It does so for every surface, so that a computer counts once.
//!
//! What is sent has nothing in common with the link of an account (M-6). Nothing waits for it,
//! and what goes wrong is only noted in the log, without saying what was to be sent.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use weavr_client::{BUILD, CountView, StatePaths, now_ms};
use weavr_count::{Here, Message, QUESTION, State};
use weavr_types::iso8601_utc;

use crate::ipc::transport::write_private_file;
use crate::ipc::{Response, refusal};

/// How often it is asked whether the time of a message has come.
pub(crate) const TURN: Duration = Duration::from_secs(60);
/// For a request with its answer (T-6).
const LONGEST: Duration = Duration::from_secs(10);
/// Less than that, so that a network which swallows everything counts as no connection.
const CONNECT: Duration = Duration::from_secs(5);

/// Where it goes, wherever an account is logged in. `None`: nothing goes there yet, for this
/// address does not answer so far. Until it does, nobody is asked and no yes is taken; a server
/// on this computer has all of it, for tests.
const SERVER: Option<&str> = None;

pub(crate) struct Count {
    file: PathBuf,
    /// Held also while the file is written, so that both say the same.
    state: Mutex<State>,
    here: Here,
    to: Option<String>,
}

impl Count {
    pub(crate) fn new(paths: &StatePaths) -> Count {
        let file = paths.root.join("count.json");
        let on_this_computer = weavr_update::on_this_computer();
        let usual = StatePaths::usual().is_ok_and(|usual| usual.root == paths.root);
        let here = Here {
            build: BUILD.to_owned(),
            system: std::env::consts::OS.to_owned(),
            other_folder: !usual,
            environment: std::env::var_os("WEAVR_NO_COUNT").is_some_and(|v| v == "1"),
            trial: on_this_computer.is_some(),
            updates_off: false,
        };
        Count {
            state: Mutex::new(read(&file)),
            file,
            here,
            to: on_this_computer
                .map(|base| format!("{base}/count"))
                .or(SERVER.map(str::to_owned)),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn status(&self) -> Response {
        self.view(&self.state(), false)
    }

    /// That it was shown is written down first. If that fails nobody is asked, or it could come
    /// again (Q-4).
    pub(crate) fn ask(&self, updates_off: bool) -> Response {
        let here = Here {
            updates_off,
            ..self.here.clone()
        };
        let mut state = self.state();
        let mut new = state.clone();
        let mut ask = self.to.is_some() && new.ask(&here);
        if ask {
            match self.save(&new) {
                Ok(()) => *state = new,
                Err(_) => ask = false,
            }
        }
        self.view(&state, ask)
    }

    pub(crate) fn answer(&self, question: u32, yes: bool) -> Response {
        if yes && self.to.is_none() {
            return refusal("count_closed");
        }
        let mut state = self.state();
        let mut new = state.clone();
        if let Err(e) = new.answer(question, yes) {
            return refusal(e.code());
        }
        let saved = self.save(&new);
        // A no holds from now on, whatever the disk says of it.
        if saved.is_ok() || !yes {
            *state = new;
        }
        match saved {
            Ok(()) => self.view(&state, false),
            Err(_) => refusal("count_not_saved"),
        }
    }

    /// Without a yes nothing of it is written down ([`State::kept`]). It is known as long as the
    /// service runs, so that it can be shown what would be sent.
    pub(crate) fn app_open(&self, version: &str, mods: &[String]) -> Response {
        let mut state = self.state();
        let mut new = state.clone();
        if let Err(e) = new.app_open(&self.here, version, mods, now_ms()) {
            return refusal(e.code());
        }
        if new.off(&self.here).is_none() && self.keep(&state, &new).is_err() {
            return refusal("count_not_saved");
        }
        *state = new;
        self.view(&state, false)
    }

    /// Sends the message whose time has come, if there is one.
    pub(crate) async fn turn(&self) {
        let Some(to) = &self.to else { return };
        let Some(message) = self.due(now_ms()) else {
            return;
        };
        if send(to, message.text()).await == Sent::NoConnection {
            let mut state = self.state();
            let mut new = state.clone();
            new.not_connected(&message, now_ms());
            // Otherwise it stays as sent and is over for the day.
            if self.save(&new).is_ok() {
                *state = new;
            }
        }
    }

    /// The message whose time has come, written down as sent (T-3).
    fn due(&self, now_ms: i64) -> Option<Message> {
        self.to.as_ref()?;
        let mut state = self.state();
        let mut new = state.clone();
        let message = new.turn(&self.here, now_ms, chance);
        self.keep(&state, &new).ok()?;
        *state = new;
        message
    }

    /// Writes `new` down if it says anything else than `old`.
    fn keep(&self, old: &State, new: &State) -> io::Result<()> {
        if old == new {
            return Ok(());
        }
        self.save(new)
    }

    fn save(&self, state: &State) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(&state.kept(&self.here)).map_err(io::Error::other);
        let saved = text.and_then(|text| write_private_file(&self.file, &text));
        saved.inspect_err(|e| {
            tracing::warn!(kind = ?e.kind(), "the state of the daily count could not be written");
        })
    }

    fn view(&self, state: &State, ask: bool) -> Response {
        let messages = state.messages(&self.here, now_ms());
        let off = state.off(&self.here);
        let day = |ms| iso8601_utc(ms).chars().take(DAY).collect();
        Response::Count(Box::new(CountView {
            on: off.is_none(),
            off_because: off.map(|why| why.name().to_owned()),
            question: QUESTION,
            ask,
            messages: messages.iter().map(Message::text).collect(),
            last_day: state.last_day_ms().map(day),
        }))
    }
}

/// `YYYY-MM-DD`, the beginning of a time in ISO 8601.
const DAY: usize = 10;

/// What cannot be read counts as damaged, not as missing: `weavr-count` then neither sends nor
/// asks.
fn read(file: &Path) -> State {
    match std::fs::read(file) {
        Ok(text) => State::read(Some(&text), now_ms()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => State::read(None, now_ms()),
        Err(_) => State::read(Some(b""), now_ms()),
    }
}

/// Without chance it waits for the shortest time; `State::turn` lets none go together anyway.
fn chance() -> u32 {
    getrandom::u32().unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
enum Sent {
    /// It may have arrived.
    Perhaps,
    NoConnection,
}

/// One request over a connection of its own, which ends with it: no cookie, no login, no name of
/// a program, and no forwarding is followed (M-6). The answer is not read.
async fn send(to: &str, body: String) -> Sent {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .connect_timeout(CONNECT)
        .timeout(LONGEST)
        .build();
    let Ok(client) = client else {
        tracing::warn!("the daily count did not go: no connection could be prepared");
        return Sent::NoConnection;
    };
    match client.post(to).body(body).send().await {
        Ok(answer) if answer.status().is_success() => Sent::Perhaps,
        Ok(answer) => {
            let status = answer.status().as_u16();
            tracing::info!(status, "the daily count was not taken");
            Sent::Perhaps
        }
        Err(e) if e.is_connect() => {
            tracing::info!("the daily count did not go: no connection");
            Sent::NoConnection
        }
        Err(_) => {
            tracing::info!("the daily count got no answer");
            Sent::Perhaps
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    /// A copy with a server on this computer, where nothing answers.
    fn trial(folder: &Path) -> Count {
        let file = folder.join("count.json");
        Count {
            state: Mutex::new(read(&file)),
            file,
            here: Here {
                build: "1.0.52".into(),
                system: "linux".into(),
                other_folder: true,
                environment: false,
                trial: true,
                updates_off: false,
            },
            to: Some("http://127.0.0.1:9/count".into()),
        }
    }

    fn view(reply: Response) -> CountView {
        match reply {
            Response::Count(view) => *view,
            other => panic!("{other:?}"),
        }
    }

    fn code(reply: Response) -> String {
        match reply {
            Response::Error { code } => code,
            other => panic!("{other:?}"),
        }
    }

    const WEAVR: &str = r#"{"format":1,"of":"weavr","version":"1.0.52","system":"linux"}"#;
    const HOUR: i64 = 60 * 60 * 1000;

    /// The state as a service that starts now finds it.
    fn off_because(folder: &Path) -> Option<String> {
        view(trial(folder).status()).off_because
    }

    #[test]
    fn ac_5_the_question_comes_once_also_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let count = trial(dir.path());
        assert!(!view(count.ask(true)).ask, "updates by themselves are off");
        assert!(!dir.path().join("count.json").exists());
        assert!(view(count.ask(false)).ask);
        assert!(!view(count.ask(false)).ask, "the second window");
        assert!(!view(trial(dir.path()).ask(false)).ask);
    }

    #[test]
    fn ac_10_an_answer_is_kept_and_can_be_changed() {
        let dir = tempfile::tempdir().unwrap();
        let count = trial(dir.path());
        let never = view(count.status());
        assert_eq!((never.on, never.question), (false, QUESTION));
        assert_eq!(never.off_because.as_deref(), Some("not_answered"));
        assert_eq!(never.messages, [WEAVR], "what would be sent");
        assert_eq!(never.last_day, None);
        let yes = view(count.answer(QUESTION, true));
        assert_eq!((yes.on, yes.off_because), (true, None));
        assert_eq!(off_because(dir.path()), None);
        view(count.answer(QUESTION, false));
        assert_eq!(off_because(dir.path()).as_deref(), Some("said_no"));
    }

    #[test]
    fn ac_8_a_yes_to_another_question_is_refused_and_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let refused = trial(dir.path()).answer(QUESTION + 1, true);
        assert_eq!(code(refused), "count_other_question");
        assert_eq!(off_because(dir.path()).as_deref(), Some("not_answered"));
    }

    /// Whoever manages many computers wins, but the answer is kept for when they let go of it.
    #[test]
    fn a_yes_beside_the_variable_is_kept_and_stays_off() {
        let dir = tempfile::tempdir().unwrap();
        let mut count = trial(dir.path());
        count.here.environment = true;
        let said = view(count.answer(QUESTION, true));
        assert_eq!(said.off_because.as_deref(), Some("environment"));
        assert_eq!(count.due(now_ms() + HOUR), None);
        assert_eq!(off_because(dir.path()), None);
    }

    #[test]
    fn ac_2_the_app_is_told_of_and_nothing_is_written_without_a_yes() {
        let dir = tempfile::tempdir().unwrap();
        let count = trial(dir.path());
        let mods = ["weavr-dev/mod-to-do".to_owned()];
        let told = view(count.app_open("1.0.24", &mods));
        assert_eq!(told.messages.len(), 3);
        assert!(!dir.path().join("count.json").exists());
        assert!(view(count.ask(false)).ask);
        let written = std::fs::read_to_string(dir.path().join("count.json")).unwrap();
        assert!(!written.contains("mod-to-do"), "{written}");
        view(count.answer(QUESTION, true));
        assert_eq!(view(trial(dir.path()).status()).messages, told.messages);
        let path = ["C:/shop/board".to_owned()];
        assert_eq!(code(count.app_open("1.0.24", &path)), "invalid_request");
    }

    #[test]
    fn t_3_what_cannot_be_written_down_does_not_go() {
        let dir = tempfile::tempdir().unwrap();
        let count = trial(dir.path());
        view(count.answer(QUESTION, true));
        let now = now_ms();
        assert_eq!(count.due(now), None, "it waits first");
        // A folder where the file belongs: it cannot be replaced any more.
        std::fs::remove_file(&count.file).unwrap();
        std::fs::create_dir(&count.file).unwrap();
        std::fs::write(count.file.join("x"), "").unwrap();
        assert_eq!(count.due(now + HOUR), None);
        assert_eq!(code(count.answer(QUESTION, true)), "count_not_saved");
        // A no holds from now on all the same.
        assert_eq!(code(count.answer(QUESTION, false)), "count_not_saved");
        let said = view(count.status());
        assert_eq!(said.off_because.as_deref(), Some("said_no"));
        // Nor is anybody asked whose answer could come to nothing.
        let dir = tempfile::tempdir().unwrap();
        let count = trial(&dir.path().join("missing"));
        assert!(!view(count.ask(false)).ask);
    }

    /// Q-4: only a file that is not there means that nobody was asked.
    #[test]
    fn a_file_that_cannot_be_read_brings_no_question() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("count.json")).unwrap();
        assert!(!view(trial(dir.path()).ask(false)).ask);
    }

    #[test]
    fn the_last_day_is_named_as_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let count = trial(dir.path());
        view(count.answer(QUESTION, true));
        let day = 1_798_243_200_000;
        assert_eq!(count.due(day), None);
        assert!(count.due(day + HOUR).is_some());
        let said = view(count.status());
        assert_eq!(said.last_day.as_deref(), Some("2026-12-26"));
    }

    /// As long as [`SERVER`] is closed.
    #[tokio::test]
    async fn where_it_can_go_nowhere_nobody_is_asked_and_no_yes_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        view(trial(dir.path()).answer(QUESTION, true));
        let mut count = trial(dir.path());
        count.to = SERVER.map(str::to_owned);
        assert_eq!(count.to, None);
        assert_eq!(code(count.answer(QUESTION, true)), "count_closed");
        assert_eq!(count.due(now_ms()), None);
        assert_eq!(count.due(now_ms() + HOUR), None, "not even after a yes");
        view(count.answer(QUESTION, false));
        assert_eq!(off_because(dir.path()).as_deref(), Some("said_no"));
        let other = tempfile::tempdir().unwrap();
        let mut count = trial(other.path());
        count.to = None;
        assert!(!view(count.ask(false)).ask);
        assert!(!other.path().join("count.json").exists());
    }
}
