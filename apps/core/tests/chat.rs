//! An agent goes on as a chat, and in a terminal again (`session-16`), with a fake one: no model runs,
//! and its records are in a folder of the test.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use support::*;
use weavr_client::{
    AttachError, AttachEvent, ChatBegins, ChatView, Connection, Request, Response, SessionView,
    StatePaths, ToolUsage, UsageLook,
};
use weavr_types::{ChatMode, ChatPiece, ChatState, SessionState, StepState};

struct Place {
    home: TestHome,
    tool: String,
    work: PathBuf,
}

impl Place {
    fn new() -> Place {
        let home = TestHome::new();
        let work = home.path().join("iş");
        std::fs::create_dir_all(&work).unwrap();
        let tool = home.path().join("claude.exe");
        std::fs::copy(fake_provider(), &tool).unwrap();
        let mut command = home.command(&["sessions"]);
        command.env("CLAUDE_CONFIG_DIR", home.path().join("claude"));
        command.env("FAKE_PROVIDER_LOG", home.path().join("calls.log"));
        command.env("FAKE_AT_REST", "1");
        // The service finds only this tool, never a real one.
        let system = std::env::var("SystemRoot").unwrap();
        let own = home.path().display();
        command.env("PATH", format!("{own};{system}\\System32;{system}"));
        command.env("WEAVR_ONLY_PATH", "1");
        assert!(command.output().unwrap().status.success());
        let tool = tool.display().to_string();
        Place { home, tool, work }
    }

    fn sign(&self, name: &str) {
        std::fs::write(self.home.path().join(name), "").unwrap();
    }

    async fn connect(&self) -> Connection {
        let paths = StatePaths::at(self.home.path());
        weavr_client::connect(&paths).await.unwrap()
    }

    async fn call(&self, request: Request) -> Response {
        let mut conn = self.connect().await;
        let answer = tokio::time::timeout(Duration::from_secs(40), conn.call(request));
        answer.await.expect("the service hangs").unwrap()
    }

    async fn sessions(&self) -> Vec<SessionView> {
        match self.call(Request::ListSessions).await {
            Response::Sessions { sessions } => {
                let runs = |s: &SessionView| s.state == SessionState::Running;
                sessions.into_iter().filter(runs).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    /// A terminal in which something was said.
    async fn terminal(&self, args: &[&str]) -> SessionView {
        let request = Request::StartSession {
            alias: Some("api".into()),
            program: Some(self.tool.clone()),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            cwd: self.work.clone(),
            cols: 100,
            rows: 30,
        };
        let Response::Session { session } = self.call(request).await else {
            panic!()
        };
        self.says(&session.id, "çilek").await;
        *session
    }

    async fn says(&self, id: &str, text: &str) {
        let mut view = self.connect().await.attach(id, 100, 30).await.unwrap();
        // The tool draws its row first.
        tokio::time::sleep(Duration::from_secs(1)).await;
        view.send_input(text.as_bytes()).await.unwrap();
        view.send_input(b"\r").await.unwrap();
        sees(&mut view, &format!("LIVE ANSWER: {text}")).await;
    }

    async fn open(&self, id: &str, drops_text: bool) -> Response {
        self.open_with(id, drops_text, None).await
    }

    async fn open_with(&self, id: &str, drops_text: bool, begins: Option<ChatBegins>) -> Response {
        let (target, cols, rows) = (id.to_owned(), 100, 30);
        self.call(Request::ChatOpen {
            target,
            drops_text,
            begins,
            cols,
            rows,
        })
        .await
    }

    /// As soon as the screen is at rest.
    async fn opened(&self, id: &str) -> (SessionView, Option<String>) {
        self.opened_with(id, None).await
    }

    async fn opened_with(
        &self,
        id: &str,
        begins: Option<ChatBegins>,
    ) -> (SessionView, Option<String>) {
        let ends = Instant::now() + Duration::from_secs(15);
        loop {
            match self.open_with(id, false, begins).await {
                Response::ChatMoved { session, trouble } => return (*session, trouble),
                refused if Instant::now() > ends => panic!("{refused:?}"),
                _ => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
    }

    async fn read(&self, id: &str) -> ChatView {
        let request = Request::ChatRead {
            target: id.to_owned(),
            after: 0,
            wait_ms: 0,
        };
        match self.call(request).await {
            Response::Chat(view) => *view,
            other => panic!("{other:?}"),
        }
    }

    async fn reaches(&self, id: &str, state: ChatState) -> ChatView {
        let ends = Instant::now() + Duration::from_secs(15);
        loop {
            let view = self.read(id).await;
            if view.state == state {
                return view;
            }
            assert!(Instant::now() < ends, "{view:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn say(&self, id: &str, text: &str) -> Response {
        let (target, text) = (id.to_owned(), text.to_owned());
        self.call(Request::ChatSay { target, text }).await
    }

    fn calls(&self) -> Vec<Vec<String>> {
        let log = std::fs::read_to_string(self.home.path().join("calls.log")).unwrap();
        let calls = log.split('\u{1e}').filter(|call| !call.is_empty());
        calls
            .map(|call| call.split('\u{1f}').map(str::to_owned).collect())
            .collect()
    }
}

async fn sees(view: &mut weavr_client::Attached, wanted: &str) {
    let mut seen = String::new();
    let look = async {
        while !seen.contains(wanted) {
            if let AttachEvent::Snapshot(b) | AttachEvent::Output(b) =
                view.next_event().await.unwrap()
            {
                seen.push_str(&String::from_utf8_lossy(&b));
            }
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(20), look).await;
    assert!(found.is_ok(), "never {wanted}: {seen}");
}

fn refused(reply: &Response) -> &str {
    match reply {
        Response::Error { code } => code,
        other => panic!("{other:?}"),
    }
}

fn answers(view: &ChatView) -> Vec<&str> {
    let said = view.items.iter().filter_map(|item| match &item.piece {
        ChatPiece::Said { text } | ChatPiece::Answer { text, .. } => Some(text.as_str()),
        _ => None,
    });
    said.collect()
}

/// AC-3, AC-7, AC-8, C-4 to C-6 and C-9.
#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_goes_to_the_chat_and_back() {
    let place = Place::new();
    let given = ["--dangerously-skip-permissions", "--model", "opus"];
    let terminal = place.terminal(&given).await;
    let (chat, trouble) = place.opened(&terminal.id).await;
    assert_eq!(trouble, None);
    assert!(chat.chat && chat.id != terminal.id && chat.alias == "api");
    let runs = place.sessions().await;
    assert_eq!(runs.len(), 1, "never two processes: {runs:?}");
    assert!(runs[0].chat && runs[0].pid.is_some());
    let line = place
        .calls()
        .into_iter()
        .find(|c| c.iter().any(|a| a == "--input-format"));
    let line = line.unwrap();
    assert!(
        !line.iter().any(|a| a.contains("skip-permissions")),
        "{line:?}"
    );
    assert!(line.windows(2).any(|w| w == ["--model", "opus"]));

    let before = place.read(&chat.id).await;
    assert_eq!(
        answers(&before),
        ["çilek", "LIVE ANSWER: çilek"],
        "from its record"
    );
    assert_eq!(
        (before.state, before.mode),
        (ChatState::Idle, ChatMode::Ask)
    );
    place.say(&chat.id, "MARKED mavi").await;
    let after = place.reaches(&chat.id, ChatState::Idle).await;
    assert_eq!(
        answers(&after)[2..],
        ["MARKED mavi", "CHAT ANSWER: MARKED mavi"]
    );
    // It is an agent among the others, and its limits are known.
    let agents = place.home.weavr(&["agents"]);
    assert!(
        text(&agents.stdout).contains("api"),
        "{}",
        text(&agents.stderr)
    );
    let look = UsageLook::Known;
    let Response::Usage { tools } = place.call(Request::Usage { look }).await else {
        panic!()
    };
    let used = |t: &ToolUsage| t.limits.first().map(|l| l.used_percent);
    assert_eq!(tools.iter().find_map(used), Some(42));
    // Nobody finds a terminal in it.
    match place.connect().await.attach(&chat.id, 80, 24).await {
        Err(AttachError::Refused(Response::Error { code })) => assert_eq!(code, "open_as_chat"),
        other => panic!("{:?}", other.map(|_| ())),
    }

    let (target, cols, rows) = (chat.id.clone(), 100, 30);
    let back = place.call(Request::ChatClose { target, cols, rows }).await;
    let Response::ChatMoved {
        session,
        trouble: None,
    } = back
    else {
        panic!("{back:?}")
    };
    assert!(!session.chat && session.alias == "api");
    let runs = place.sessions().await;
    assert_eq!((runs.len(), &runs[0].id), (1, &session.id));
    let args = &runs[0].args;
    assert!(
        args.iter().any(|a| a == "--dangerously-skip-permissions"),
        "as its person started it: {args:?}"
    );
    assert!(args.iter().any(|a| a == "--resume"));
    // The same conversation: what was said in the chat is in its record.
    let (again, _) = place.opened(&session.id).await;
    let all = place.read(&again.id).await;
    assert_eq!(answers(&all).len(), 4, "{all:?}");

    // Nothing of it is on the disk, also after the service has written everything.
    let stopped = place.home.weavr(&["daemon", "stop", "--yes"]);
    assert!(stopped.status.success());
    for file in std::fs::read_dir(place.home.path()).unwrap().flatten() {
        if file.file_type().unwrap().is_file() && file.file_name() != "calls.log" {
            let bytes = std::fs::read(file.path()).unwrap();
            let marked = bytes.windows(6).any(|w| w == b"MARKED");
            let program = file.path().extension().is_some_and(|e| e == "exe");
            assert!(program || !marked, "{:?}", file.path());
        }
    }
}

/// An agent that its person typed in a shell goes to the chat, and back into that shell.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_was_typed_in_a_shell_goes_there_and_back() {
    let place = Place::new();
    let request = Request::StartSession {
        alias: Some("api".into()),
        program: Some("cmd.exe".into()),
        args: vec!["/d".into()],
        cwd: place.work.clone(),
        cols: 100,
        rows: 30,
    };
    let Response::Session { session } = place.call(request).await else {
        panic!()
    };
    let id = "11111111-2222-4333-8444-555555555555";
    let typed = format!(
        "\"{}\" --model opus --session-id {id} --remote-control api",
        place.tool
    );
    let mut view = place
        .connect()
        .await
        .attach(&session.id, 100, 30)
        .await
        .unwrap();
    sees(&mut view, ">").await;
    view.send_input(typed.as_bytes()).await.unwrap();
    view.send_input(b"\r").await.unwrap();
    sees(&mut view, "fix lint errors").await;
    drop(view);
    place.says(&session.id, "çilek").await;
    let (chat, trouble) = place.opened(&session.id).await;
    assert!(chat.chat && trouble.is_none());
    let line = place
        .calls()
        .into_iter()
        .find(|c| c.iter().any(|a| a == "--input-format"));
    let line = line.unwrap_or_else(|| panic!("{:?}", place.calls()));
    assert!(
        line.windows(2).any(|w| w == ["--model", "opus"]),
        "{line:?}"
    );
    assert!(!line.iter().any(|a| a == "--remote-control"), "{line:?}");
    assert_eq!(
        answers(&place.read(&chat.id).await),
        ["çilek", "LIVE ANSWER: çilek"]
    );
    place.say(&chat.id, "mavi").await;
    place.reaches(&chat.id, ChatState::Idle).await;
    let (target, cols, rows) = (chat.id.clone(), 100, 30);
    let back = place.call(Request::ChatClose { target, cols, rows }).await;
    let Response::ChatMoved { session, .. } = back else {
        panic!("{back:?}")
    };
    let runs = place.sessions().await;
    assert_eq!(
        (runs.len(), runs[0].program.as_deref()),
        (1, Some("cmd.exe"))
    );
    assert_eq!(runs[0].args, ["/d"], "the shell, as it was");
    place.says(&session.id, "yeşil").await;
    let again = place.calls().pop().unwrap();
    assert!(again.windows(2).any(|w| w == ["--resume", id]), "{again:?}");
    assert!(
        again.iter().any(|a| a == "--remote-control"),
        "as before: {again:?}"
    );
    assert!(
        again.iter().any(|a| a.ends_with("claude-status-line.json")),
        "it tells its limits: {again:?}"
    );
    // And once more, from the shell that Weavr began.
    let (again, _) = place.opened(&session.id).await;
    assert_eq!(answers(&place.read(&again.id).await).len(), 6);
}

/// AC-6, C-7: the agent waits for the person, and does what they said.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_done_before_its_person_says_yes() {
    let place = Place::new();
    let terminal = place.terminal(&[]).await;
    let (chat, _) = place.opened(&terminal.id).await;
    for (yes, wanted, step) in [
        (false, "CHAT ANSWER: refused", StepState::Failed),
        (true, "CHAT ANSWER: did it", StepState::Done),
    ] {
        place.say(&chat.id, "[runs] rm -r build").await;
        let asks = place.reaches(&chat.id, ChatState::Asks).await;
        let question = asks.question.unwrap();
        assert_eq!(
            (question.fields[0].text.as_str(), question.whole),
            ("rm -r build", true)
        );
        assert_eq!(refused(&place.say(&chat.id, "x").await), "agent_asks");
        let (target, cols, rows) = (chat.id.clone(), 80, 24);
        let close = place.call(Request::ChatClose { target, cols, rows }).await;
        assert_eq!(refused(&close), "agent_asks");
        let answer = Request::ChatAnswer {
            target: chat.id.clone(),
            question: question.id.clone(),
            yes,
        };
        place.call(answer.clone()).await;
        let done = place.reaches(&chat.id, ChatState::Idle).await;
        assert_eq!(answers(&done).last(), Some(&wanted));
        let last = done.items.iter().rev().find_map(|i| match i.piece {
            ChatPiece::Step { state, .. } => Some(state),
            _ => None,
        });
        assert_eq!(last, Some(step));
        assert_eq!(refused(&place.call(answer).await), "question_gone");
    }
    let (target, mode) = (chat.id.clone(), ChatMode::Plan);
    place.call(Request::ChatMode { target, mode }).await;
    let ends = Instant::now() + Duration::from_secs(5);
    while place.read(&chat.id).await.mode != ChatMode::Plan {
        assert!(Instant::now() < ends);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Ended in the middle of a turn: the session is over, and so is the chat.
    place.say(&chat.id, "[slow]").await;
    let ended = place
        .call(Request::Terminate {
            target: chat.id.clone(),
        })
        .await;
    assert!(matches!(ended, Response::Session { .. }), "{ended:?}");
    let (target, after, wait_ms) = (chat.id.clone(), 0, 0);
    let read = place
        .call(Request::ChatRead {
            target,
            after,
            wait_ms,
        })
        .await;
    assert!(!matches!(read, Response::Chat(_)), "{read:?}");
    assert!(place.sessions().await.is_empty());
}

/// `session-22`, AC-1 to AC-4: it may do all that it may in its terminal, tells what it knows, and
/// is stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_may_do_what_its_terminal_may_and_is_stopped() {
    let place = Place::new();
    place.sign("may-all");
    let terminal = place.terminal(&[]).await;
    let there = Some(ChatBegins::AsThere);
    let (chat, _) = place.opened_with(&terminal.id, there).await;
    let view = place.read(&chat.id).await;
    assert_eq!(view.mode, ChatMode::All);
    assert!(
        view.all_modes.contains(&ChatMode::Auto) && !view.modes.contains(&ChatMode::Auto),
        "an earlier surface is not told of it"
    );
    place.say(&chat.id, "[runs] rm -r build").await;
    let ends = Instant::now() + Duration::from_secs(15);
    while answers(&place.read(&chat.id).await).last() != Some(&"CHAT ANSWER: did it") {
        let now = place.read(&chat.id).await;
        assert!(now.question.is_none(), "nobody is asked");
        assert!(Instant::now() < ends, "{now:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let target = || chat.id.clone();
    let offers = place.call(Request::ChatOffers { target: target() }).await;
    let Response::ChatOffers(offers) = offers else {
        panic!("{offers:?}");
    };
    let named: Vec<_> = offers.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        (named, offers.models[0].id.as_str()),
        (vec!["özet"], "opus")
    );
    let model = |model: &str| Request::ChatModel {
        target: target(),
        model: model.to_owned(),
    };
    assert_eq!(refused(&place.call(model("other")).await), "no_such_model");
    place.call(model("opus")).await;

    let stop = || Request::ChatStop { target: target() };
    place.reaches(&chat.id, ChatState::Idle).await;
    assert_eq!(refused(&place.call(stop()).await), "agent_rests");
    place.say(&chat.id, "[slow]").await;
    place.reaches(&chat.id, ChatState::Working).await;
    place.call(stop()).await;
    let after = place.reaches(&chat.id, ChatState::Idle).await;
    let last = &after.items.last().unwrap().piece;
    assert!(
        !matches!(last, ChatPiece::Trouble { .. }),
        "that it was stopped is no trouble: {last:?}"
    );
    // The same process goes on.
    place.say(&chat.id, "şimdi").await;
    let after = place.reaches(&chat.id, ChatState::Idle).await;
    assert_eq!(answers(&after).last(), Some(&"CHAT ANSWER: şimdi"));
}

/// AC-4.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_does_not_begin_gives_the_terminal_back() {
    for (sign, slow) in [("dies", false), ("silent", true)] {
        let place = Place::new();
        let terminal = place.terminal(&[]).await;
        place.sign(sign);
        let began = Instant::now();
        let (session, trouble) = place.opened(&terminal.id).await;
        assert_eq!(trouble.as_deref(), Some("chat_silent"), "{sign}");
        assert_eq!(began.elapsed() > Duration::from_secs(14), slow, "{sign}");
        assert!(!session.chat && session.id != terminal.id);
        let runs = place.sessions().await;
        assert_eq!((runs.len(), &runs[0].id), (1, &session.id));
        assert!(
            runs[0].args.iter().any(|a| a == "--resume"),
            "{:?}",
            runs[0].args
        );
        place.says(&session.id, "mavi").await;
    }
}

/// C-3 and C-6: refused while it is not at rest, and one that would not ask is ended.
#[tokio::test(flavor = "multi_thread")]
async fn what_may_not_be_a_chat_stays_as_it_is() {
    let place = Place::new();
    let terminal = place.terminal(&[]).await;
    let mut view = place
        .connect()
        .await
        .attach(&terminal.id, 100, 30)
        .await
        .unwrap();
    view.send_input(b"half a senten").await.unwrap();
    let ends = Instant::now() + Duration::from_secs(10);
    while refused(&place.open(&terminal.id, false).await) != "text_typed" {
        assert!(Instant::now() < ends);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(place.sessions().await[0].id, terminal.id, "nothing ended");
    place.sign("lies");
    let Response::ChatMoved { session, .. } = place.open(&terminal.id, true).await else {
        panic!()
    };
    assert_eq!(refused(&place.open(&session.id, true).await), "is_chat");
    place.say(&session.id, "go on").await;
    let ends = Instant::now() + Duration::from_secs(10);
    while !place.sessions().await.is_empty() {
        assert!(Instant::now() < ends, "it goes on without asking");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
