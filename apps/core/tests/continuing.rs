//! An AI tool that ended takes up its conversation again, with a fake one: no model runs, and
//! its records are in a folder of the test.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use support::*;
use weavr_client::{
    AttachEvent, Attached, Connection, Request, Response, SessionView, StatePaths, WentOn,
};
use weavr_session::{Layout, SessionId, SessionState};
use weavr_types::{Child, Continues, Stage};

/// A service whose tools keep their records in `claude`, beside a fake `claude.exe`.
struct Place {
    home: TestHome,
    tool: String,
    work: PathBuf,
}

impl Place {
    fn new() -> Place {
        let home = TestHome::new();
        let work = home.path().join("shop-api");
        std::fs::create_dir_all(&work).unwrap();
        let tool = home.path().join("claude.exe");
        std::fs::copy(fake_provider(), &tool).unwrap();
        let tool = tool.display().to_string();
        let place = Place { home, tool, work };
        place.service();
        place
    }

    /// Starts the service, with the folder of the tool's records.
    fn service(&self) {
        let mut command = self.home.command(&["sessions"]);
        command.env("CLAUDE_CONFIG_DIR", self.home.path().join("claude"));
        command.env("CODEX_HOME", self.home.path().join("codex"));
        // The service finds only this tool. A shell in a terminal still has the `PATH` of
        // whoever runs this test, so there the tool is typed with its folder.
        let system = std::env::var("SystemRoot").unwrap();
        let home = self.home.path().display().to_string();
        let shells = format!("{system}\\System32\\WindowsPowerShell\\v1.0");
        command.env(
            "PATH",
            format!("{home};{system}\\System32;{system};{shells}"),
        );
        assert!(command.output().unwrap().status.success());
    }

    fn records(&self) -> Vec<String> {
        let list = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten();
        let folders = list(self.home.path().join("claude/projects"));
        let files = folders.flat_map(|folder| list(folder.path()));
        let names = files.map(|f| f.path().file_stem().unwrap().to_string_lossy().into_owned());
        names.collect()
    }

    async fn connect(&self) -> Connection {
        weavr_client::connect(&StatePaths::at(self.home.path()))
            .await
            .unwrap()
    }

    async fn call(&self, request: Request) -> Response {
        self.connect().await.call(request).await.unwrap()
    }

    async fn start(&self, name: &str, args: &[&str]) -> SessionView {
        self.start_in(&self.work, name, args).await
    }

    async fn start_in(&self, folder: &Path, name: &str, args: &[&str]) -> SessionView {
        let request = Request::StartSession {
            alias: Some(name.to_owned()),
            program: Some(self.tool.clone()),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            cwd: folder.to_owned(),
            cols: 80,
            rows: 24,
        };
        session(self.call(request).await)
    }

    async fn attach(&self, id: &str) -> Attached {
        self.connect().await.attach(id, 80, 24).await.unwrap()
    }

    async fn again(&self, id: &str, going_on: bool) -> Response {
        let request = Request::StartAgain {
            session: id.to_owned(),
            going_on,
            cols: 80,
            rows: 24,
        };
        self.call(request).await
    }

    /// The workspace has one pane, with this terminal or empty.
    async fn shows(&self, id: Option<&str>) {
        let save = Request::SaveLayout {
            path: self.work.clone(),
            layout: Layout::new(id.map(|id| SessionId::parse(id).unwrap())),
            revision: None,
            knows_pins: true,
        };
        assert_eq!(self.call(save).await, Response::Saved);
    }

    fn restart(&self) {
        ok(&self.home, &["daemon", "stop", "--yes"]);
        self.service();
    }

    /// Whether `word` is in one of the files of the session database, in use or not.
    fn on_disk(&self, word: &str) -> bool {
        let files = std::fs::read_dir(self.home.path()).unwrap().flatten();
        let files = files.filter(|f| f.file_name().to_string_lossy().starts_with("weavr.db"));
        files
            .map(|f| std::fs::read(f.path()).unwrap())
            .any(|bytes| bytes.windows(word.len()).any(|w| w == word.as_bytes()))
    }

    async fn open(&self) -> (Layout, Vec<SessionView>) {
        let request = Request::OpenWorkspace {
            path: self.work.clone(),
            cols: 80,
            rows: 24,
            empty: true,
            ended: true,
            go_on: None,
            unseen: false,
        };
        match self.call(request).await {
            Response::Workspace {
                layout, sessions, ..
            } => (*layout, sessions),
            other => panic!("{other:?}"),
        }
    }
}

fn session(reply: Response) -> SessionView {
    match reply {
        Response::Session { session } => *session,
        other => panic!("{other:?}"),
    }
}

/// Waits until the screen or the output shows `wanted`.
async fn sees(view: &mut Attached, wanted: &str) {
    let mut seen = String::new();
    let look = async {
        while !seen.contains(wanted) {
            match view.next_event().await.unwrap() {
                AttachEvent::Snapshot(bytes) | AttachEvent::Output(bytes) => {
                    seen.push_str(&String::from_utf8_lossy(&bytes));
                }
                AttachEvent::Resized { .. } => {}
                AttachEvent::Ended { .. } => break,
            }
        }
    };
    // A busy test machine can take more than 15 seconds to start PowerShell.
    let _ = tokio::time::timeout(Duration::from_secs(60), look).await;
    assert!(seen.contains(wanted), "never {wanted}: {seen}");
}

async fn says(view: &mut Attached, text: &str) {
    view.send_input(text.as_bytes()).await.unwrap();
    view.send_input(b"\r").await.unwrap();
}

async fn how_it_ended(view: &mut Attached) -> Option<Continues> {
    let end = async {
        loop {
            if let AttachEvent::Ended { continues, .. } = view.next_event().await.unwrap() {
                return continues;
            }
        }
    };
    let ended = tokio::time::timeout(Duration::from_secs(15), end);
    ended.await.unwrap()
}

/// The arguments the tool was started with, as whoever is attached to it is told.
async fn whole_args(place: &Place, id: &str) -> Vec<String> {
    place.attach(id).await.session.args
}

/// The same without the status line that every Claude Code gets at its end (`adapter-16`).
async fn args(place: &Place, id: &str) -> Vec<String> {
    let mut args = whole_args(place, id).await;
    if args
        .last()
        .is_some_and(|last| last.ends_with("claude-status-line.json"))
    {
        args.truncate(args.len() - 2);
        assert!(!args.iter().any(|word| word == "--settings"), "once");
    }
    args
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_goes_on_after_the_service_was_gone() {
    let place = Place::new();
    let started = place.start("api", &["--model", "opus"]).await;
    let given = args(&place, &started.id).await;
    assert_eq!(given[..3], ["--model", "opus", "--session-id"]);
    let id = given[3].clone();
    let mut view = place.attach(&started.id).await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    assert_eq!(place.records(), std::slice::from_ref(&id));

    let (mut layout, _) = place.open().await;
    let pane = layout.tabs[0].focus;
    layout.assign(pane, SessionId::parse(&started.id).unwrap());
    let save = Request::SaveLayout {
        path: place.work.clone(),
        layout,
        revision: None,
        knows_pins: true,
    };
    assert_eq!(place.call(save).await, Response::Saved);
    ok(&place.home, &["daemon", "stop", "--yes"]);
    drop(view);
    place.service();

    // Nothing started by itself, and the pane still knows what was in it.
    assert!(place.home.sessions_json().is_empty());
    let (layout, sessions) = place.open().await;
    assert_eq!(layout.sessions()[0].as_str(), started.id);
    let left = &sessions[0];
    assert_eq!((left.alias.as_str(), left.left), ("api", true));
    assert_ne!(left.state, SessionState::Running);
    assert_eq!(left.continues, Some(Continues::Yes));
    let mut view = place.attach(&started.id).await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::Yes));

    let next = session(place.again(&started.id, true).await);
    assert_eq!(next.alias, "api");
    assert_eq!(
        args(&place, &next.id).await,
        ["--model", "opus", "--resume", &id]
    );
    let mut view = place.attach(&next.id).await;
    sees(&mut view, &format!("Resumed {id}")).await;
    says(&mut view, "/exit").await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::Yes));

    // From the beginning: with a name of its own, or the tool would refuse.
    let fresh = session(place.again(&next.id, false).await);
    let given = args(&place, &fresh.id).await;
    assert_eq!(given[..3], ["--model", "opus", "--session-id"]);
    assert_ne!(given[3], id);
    let mut view = place.attach(&fresh.id).await;
    sees(&mut view, "fix lint errors").await;
}

/// A surface that starts it again by sending back what it was told gives the used name too.
#[tokio::test(flavor = "multi_thread")]
async fn a_used_name_that_is_sent_back_becomes_a_new_one() {
    let place = Place::new();
    let started = place.start("api", &["--model", "opus"]).await;
    let given = args(&place, &started.id).await;
    let mut view = place.attach(&started.id).await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;

    let same: Vec<&str> = given.iter().map(String::as_str).collect();
    let next = place.start("api", &same).await;
    let now = args(&place, &next.id).await;
    assert_eq!(now[..3], ["--model", "opus", "--session-id"]);
    assert_ne!(now[3], given[3]);
    let mut view = place.attach(&next.id).await;
    sees(&mut view, "fix lint errors").await;

    // A name that nobody used stays, and so does one to go on with.
    let own = "0a1b2c3d-0000-4000-8000-00000000abcd";
    let named = place.start("own", &["--session-id", own]).await;
    assert_eq!(args(&place, &named.id).await, ["--session-id", own]);
    let resumed = place.start("back", &["--resume", &given[3]]).await;
    assert_eq!(args(&place, &resumed.id).await, ["--resume", &given[3]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_conversation_since_is_chosen_by_the_person() {
    let place = Place::new();
    let started = place.start("api", &[]).await;
    let first = args(&place, &started.id).await[1].clone();
    let mut view = place.attach(&started.id).await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    says(&mut view, "/clear").await;
    says(&mut view, "another").await;
    sees(&mut view, "LIVE ANSWER: another").await;

    // A question to it goes to the conversation that is open now.
    let open = json(&place.home, &["agents", "--json"])[0]["conversation"].clone();
    assert_ne!(open, first.as_str());
    assert!(place.records().contains(&open.as_str().unwrap().to_owned()));

    says(&mut view, "/exit").await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::Choose));
    let next = session(place.again(&started.id, true).await);
    assert_eq!(args(&place, &next.id).await, ["--resume"]);
    let mut view = place.attach(&next.id).await;
    sees(&mut view, "Pick a conversation").await;
}

/// It has no conversation, but its pane says what was there and it starts again.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_no_ai_tool_starts_again_after_the_service_was_gone() {
    let place = Place::new();
    let start = |name: &str, program: Option<&str>, args: &[&str]| Request::StartSession {
        alias: Some(name.to_owned()),
        program: program.map(str::to_owned),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: place.work.clone(),
        cols: 80,
        rows: 24,
    };
    let words = ["/d", "/q", "/k", "echo", "two words"];
    let server = session(place.call(start("server", Some("cmd.exe"), &words)).await);
    let shell = session(place.call(start("shell", None, &[])).await);
    let (mut layout, _) = place.open().await;
    let pane = layout.tabs[0].focus;
    layout.assign(pane, SessionId::parse(&server.id).unwrap());
    let pane = layout.new_tab("2");
    layout.assign(pane, SessionId::parse(&shell.id).unwrap());
    let save = Request::SaveLayout {
        path: place.work.clone(),
        layout,
        revision: None,
        knows_pins: true,
    };
    assert_eq!(place.call(save).await, Response::Saved);
    ok(&place.home, &["daemon", "stop", "--yes"]);
    place.service();

    let (_, sessions) = place.open().await;
    let told: Vec<_> = sessions
        .iter()
        .map(|s| {
            let program = s.program.as_deref();
            (s.alias.as_str(), program, s.left, s.continues)
        })
        .collect();
    let expected = [
        ("server", Some("cmd.exe"), true, None),
        ("shell", None, true, None),
    ];
    assert_eq!(told, expected);
    assert_eq!(sessions[0].args, words);
    let refused = Response::Error {
        code: "nothing_to_continue".into(),
    };
    assert_eq!(place.again(&server.id, true).await, refused);
    let next = session(place.again(&server.id, false).await);
    assert_eq!(
        (next.alias.as_str(), &next.workspace),
        ("server", &place.work)
    );
    assert_eq!(args(&place, &next.id).await, words);
    let next = session(place.again(&shell.id, false).await);
    assert_eq!(next.alias, "shell");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_conversation_there_is_nothing_to_go_on_with() {
    let place = Place::new();
    let started = place.start("api", &[]).await;
    let mut view = place.attach(&started.id).await;
    sees(&mut view, "fix lint errors").await;
    says(&mut view, "/exit").await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::No));
    let refused = Response::Error {
        code: "nothing_to_continue".into(),
    };
    assert_eq!(place.again(&started.id, true).await, refused);
    // A task on the command line stays as it is, and is never given twice.
    let task = place.start("task", &["--fake-exit", "tidy"]).await;
    assert_eq!(args(&place, &task.id).await, ["--fake-exit", "tidy"]);
    assert_eq!(place.again("no-such", false).await, Response::NotFound);
}

/// A conversation of an earlier terminal, taken up inside the tool: the last one that was open
/// goes on, whoever began it, also when nothing was said in the first one.
#[tokio::test(flavor = "multi_thread")]
async fn the_conversation_that_was_open_last_goes_on() {
    let place = Place::new();
    let yesterday = place.start("api", &[]).await;
    let old = args(&place, &yesterday.id).await[1].clone();
    let mut view = place.attach(&yesterday.id).await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;

    for first in [Some("something else"), None] {
        let today = place.start("api", &["--model", "opus"]).await;
        let mut view = place.attach(&today.id).await;
        if let Some(first) = first {
            says(&mut view, first).await;
            sees(&mut view, &format!("LIVE ANSWER: {first}")).await;
        }
        says(&mut view, &format!("/resume {old}")).await;
        sees(&mut view, &format!("Resumed {old}")).await;
        says(&mut view, "work").await;
        sees(&mut view, "LIVE ANSWER: work").await;
        place.shows(Some(&today.id)).await;
        place.restart();

        let (_, sessions) = place.open().await;
        assert_eq!(sessions[0].continues, Some(Continues::Yes), "{first:?}");
        let next = session(place.again(&today.id, true).await);
        let given = args(&place, &next.id).await;
        assert_eq!(given, ["--model", "opus", "--resume", &old], "{first:?}");
        let ended = place.call(Request::Terminate { target: next.id }).await;
        assert_eq!(session(ended).state, SessionState::Exited);
    }
}

/// When the tool ended before it was asked which one is open, an old conversation that was
/// written to meanwhile may be this terminal's: the person chooses.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_conversation_that_was_written_to_since_is_not_passed_over() {
    let place = Place::new();
    let yesterday = place.start("api", &[]).await;
    let old = args(&place, &yesterday.id).await[1].clone();
    let mut view = place.attach(&yesterday.id).await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;
    let today = place.start("api", &[]).await;
    let mut view = place.attach(&today.id).await;
    says(&mut view, "something else").await;
    sees(&mut view, "LIVE ANSWER: something else").await;
    says(&mut view, &format!("/resume {old}")).await;
    says(&mut view, "work").await;
    sees(&mut view, "LIVE ANSWER: work").await;
    says(&mut view, "/exit").await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::Choose));
}

/// A command line may hold what is nobody's business: once no pane can show it, it is in no
/// file any more. That a conversation's name was used stays known.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_line_is_gone_with_its_pane() {
    let place = Place::new();
    let word = "zebra-17";
    let started = place.start("api", &["--append-system-prompt", word]).await;
    let given = args(&place, &started.id).await;
    let mut view = place.attach(&started.id).await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    place.shows(Some(&started.id)).await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;
    assert!(place.on_disk(word), "its pane can start it again");

    // As a surface does that sends back what it was told: first the new one, then the layout
    // without the old one.
    let same: Vec<&str> = given.iter().map(String::as_str).collect();
    let next = place.start("api", &same).await;
    let now = args(&place, &next.id).await;
    assert_eq!(now[..3], given[..3]);
    assert_ne!(now[3], given[3]);
    place.shows(Some(&next.id)).await;
    let ended = place.call(Request::Terminate { target: next.id }).await;
    assert_eq!(session(ended).state, SessionState::Exited);
    assert!(!place.on_disk(word));

    let third = place.start("api", &same).await;
    assert_ne!(args(&place, &third.id).await[3], given[3]);
}

/// What was started again has its new terminal; the old one is not needed twice.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_started_again_is_forgotten_in_the_old_terminal() {
    let place = Place::new();
    let still_running = Response::Error {
        code: "still_running".into(),
    };
    let started = place.start("api", &[]).await;
    for going_on in [true, false] {
        assert_eq!(place.again(&started.id, going_on).await, still_running);
    }
    assert_eq!(place.home.sessions_json().len(), 1, "nothing began");
    place.shows(Some(&started.id)).await;
    let mut view = place.attach(&started.id).await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;
    let next = session(place.again(&started.id, false).await);
    assert_ne!(next.id, started.id);
    place.restart();
    let (layout, sessions) = place.open().await;
    assert!(layout.sessions().is_empty() && sessions.is_empty());
}

impl Place {
    async fn shell(&self, program: Option<&str>, args: &[&str]) -> SessionView {
        let request = Request::StartSession {
            alias: Some("api".to_owned()),
            program: program.map(str::to_owned),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            cwd: self.work.clone(),
            cols: 80,
            rows: 24,
        };
        session(self.call(request).await)
    }

    /// The one terminal of the workspace, after the service was gone.
    async fn left(&self) -> SessionView {
        self.restart();
        let (_, mut sessions) = self.open().await;
        assert_eq!(sessions.len(), 1);
        sessions.remove(0)
    }
}

/// Whoever types the name of the tool in a shell gets its conversation back too, where the tool
/// ran, and the shell behind it.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_typed_in_a_shell_goes_on_in_that_shell() {
    let place = Place::new();
    let deeper = place.work.join("otter-29");
    std::fs::create_dir_all(&deeper).unwrap();
    let tool = format!("\"{}\" --append-system-prompt zebra-17", place.tool);
    for (program, args, tool, asks) in [
        (None, vec![], tool.clone(), "echo heron-%OS%"),
        (
            Some("powershell.exe"),
            vec!["-NoLogo", "-NoProfile"],
            format!("& {tool}"),
            "echo heron-$env:OS",
        ),
    ] {
        let known = place.records();
        let started = place.shell(program, &args).await;
        let mut view = place.attach(&started.id).await;
        says(&mut view, "cd otter-29").await;
        says(&mut view, &tool).await;
        sees(&mut view, "fix lint errors").await;
        says(&mut view, "hello").await;
        sees(&mut view, "LIVE ANSWER: hello").await;
        let mut new = place.records();
        new.retain(|id| !known.contains(id));
        place.shows(Some(&started.id)).await;

        let left = place.left().await;
        assert_eq!(left.continues, Some(Continues::Yes), "{program:?}");
        assert_eq!((left.program.as_deref(), left.left), (program, true));
        assert!(place.on_disk("otter-29") && !place.on_disk("zebra-17"));
        let next = session(place.again(&started.id, true).await);
        assert_eq!((next.alias.as_str(), &next.workspace), ("api", &place.work));
        assert_eq!(self::args(&place, &next.id).await, args, "it is a shell");
        let mut view = place.attach(&next.id).await;
        sees(&mut view, &format!("Resumed {}", new[0])).await;

        // Once more, without a word said since.
        place.shows(Some(&next.id)).await;
        assert_eq!(place.left().await.continues, Some(Continues::Yes));
        let next = session(place.again(&next.id, true).await);
        let mut view = place.attach(&next.id).await;
        sees(&mut view, &format!("Resumed {}", new[0])).await;

        // Leaving the tool leaves the shell, and then only that comes back.
        says(&mut view, "/exit").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        says(&mut view, asks).await;
        sees(&mut view, "heron-Windows_NT").await;
        place.shows(Some(&next.id)).await;
        let left = place.left().await;
        assert_eq!((left.continues, left.left), (None, true));
        let nothing = Response::Error {
            code: "nothing_to_continue".into(),
        };
        assert_eq!(place.again(&next.id, true).await, nothing);
        let plain = session(place.again(&next.id, false).await);
        let mut view = place.attach(&plain.id).await;
        says(&mut view, "echo lemur-43").await;
        sees(&mut view, "lemur-43").await;
        let end = Request::Terminate { target: plain.id };
        assert_eq!(session(place.call(end).await).state, SessionState::Exited);
        assert!(!place.on_disk("otter-29"));
    }
}

/// What the shell itself was started for would be lost or run twice, so it stays as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_shell_that_was_started_with_a_command_is_only_started_again() {
    let place = Place::new();
    let words = ["/d", "/k", "echo", "heron-31"];
    let started = place.shell(Some("cmd.exe"), &words).await;
    let mut view = place.attach(&started.id).await;
    says(&mut view, &format!("\"{}\"", place.tool)).await;
    sees(&mut view, "fix lint errors").await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    place.shows(Some(&started.id)).await;
    let left = place.left().await;
    assert!(place.on_disk(&place.records()[0]), "the tool was seen");
    assert_eq!((left.continues, left.left), (None, true));
}

/// What a surface asks that lets everything go on except `away`, or with `None` nothing.
fn opening(folder: &Path, away: Option<&[&str]>, unseen: bool) -> Request {
    Request::OpenWorkspace {
        path: folder.to_owned(),
        cols: 80,
        rows: 24,
        empty: true,
        ended: true,
        go_on: away.map(|away| away.iter().map(|a| (*a).to_owned()).collect()),
        unseen,
    }
}

impl Place {
    /// Several terminals, each in a tab of its own.
    async fn shows_all(&self, ids: &[&str]) {
        self.shows_in(&self.work, ids).await;
    }

    async fn shows_in(&self, folder: &Path, ids: &[&str]) {
        let mut layout = Layout::new(None);
        for (at, id) in ids.iter().enumerate() {
            let pane = match at {
                0 => layout.tabs[0].focus,
                _ => layout.new_tab(&(at + 1).to_string()),
            };
            layout.assign(pane, SessionId::parse(id).unwrap());
        }
        let save = Request::SaveLayout {
            path: folder.to_owned(),
            layout,
            revision: None,
            knows_pins: true,
        };
        assert_eq!(self.call(save).await, Response::Saved);
    }

    /// Opens the workspace as a surface that lets everything go on except `away`.
    async fn go_on(&self, away: &[&str]) -> (Layout, Vec<SessionView>, Vec<WentOn>) {
        let away = Some(away);
        match self.call(opening(&self.work, away, false)).await {
            Response::Workspace {
                layout,
                sessions,
                went_on,
                ..
            } => (*layout, sessions, went_on),
            other => panic!("{other:?}"),
        }
    }

    /// The same for a workspace that nobody looks at.
    async fn go_on_unseen(&self, folder: &Path, away: &[&str]) -> (Layout, Vec<WentOn>) {
        match self.call(opening(folder, Some(away), true)).await {
            Response::Workspace {
                layout, went_on, ..
            } => (*layout, went_on),
            other => panic!("{other:?}"),
        }
    }

    /// A folder of its own for another workspace.
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.home.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The workspaces, the one that was used last first, and when that was.
    async fn used(&self) -> Vec<(PathBuf, i64)> {
        match self.call(Request::ListWorkspaces).await {
            Response::Workspaces { workspaces } => {
                let used = workspaces.into_iter().map(|w| (w.path, w.updated_at_ms));
                used.collect()
            }
            other => panic!("{other:?}"),
        }
    }

    async fn running(&self) -> Vec<SessionView> {
        match self.call(Request::ListSessions).await {
            Response::Sessions { mut sessions } => {
                sessions.retain(|s| s.state == SessionState::Running);
                sessions
            }
            other => panic!("{other:?}"),
        }
    }

    /// Starts one from inside the shell `from`, as an agent does there.
    async fn helper(&self, from: &str, rest: &str) -> SessionView {
        let mut view = self.attach(from).await;
        let line = format!("\"{}\" session start --name helper {rest}", cli());
        says(&mut view, &line).await;
        for _ in 0..50 {
            let Response::Sessions { sessions } = self.call(Request::ListSessions).await else {
                panic!("no list")
            };
            if let Some(helper) = sessions.into_iter().find(|s| s.alias == "helper") {
                return helper;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("no helper");
    }

    async fn talk(&self, id: &str) {
        let mut view = self.attach(id).await;
        says(&mut view, "hello").await;
        sees(&mut view, "LIVE ANSWER: hello").await;
    }
}

/// `adapter-13`, AC-1, AC-4 and AC-5.
#[tokio::test(flavor = "multi_thread")]
async fn what_stopped_with_the_service_goes_on_when_its_workspace_is_opened() {
    let place = Place::new();
    let agent = place
        .start("api", &["--model", "opus", "--", "fix the login"])
        .await;
    sees(
        &mut place.attach(&agent.id).await,
        "LIVE ANSWER: fix the login",
    )
    .await;
    let away = place.start("docs", &[]).await;
    for one in [&agent, &away] {
        place.talk(&one.id).await;
    }
    let shell = place.shell(None, &[]).await;
    let command = place
        .shell(Some("cmd.exe"), &["/d", "/k", "echo", "heron-31"])
        .await;
    let over = place
        .shell(Some("cmd.exe"), &["/d", "/c", "exit", "3"])
        .await;
    let all = [&agent, &away, &shell, &command, &over].map(|s| s.id.as_str());
    place.shows_all(&all).await;
    how_it_ended(&mut place.attach(&over.id).await).await;
    place.restart();

    let (layout, sessions, went_on) = place.go_on(&[&away.id]).await;
    let went = |old: &str| went_on.iter().find(|w| w.old == old).cloned();
    assert_eq!(went_on.len(), 2, "{went_on:?}");
    let next = [&agent, &shell].map(|s| went(&s.id).unwrap().new.unwrap());
    let ids: Vec<String> = layout.sessions().iter().map(ToString::to_string).collect();
    let now = [&next[0], &away.id, &next[1], &command.id, &over.id];
    assert!(ids.iter().eq(now), "{ids:?}");
    let state = |id: &str| sessions.iter().find(|s| s.id == id).unwrap().state;
    assert!(next.iter().all(|id| state(id) == SessionState::Running));
    let given = args(&place, &next[0]).await;
    assert!(given.contains(&"--resume".to_owned()), "{given:?}");
    assert!(!given.contains(&"fix the login".to_owned()), "{given:?}");
    sees(&mut place.attach(&next[0]).await, "Resumed").await;

    // Opened again, nothing is started twice, and the layout was stored.
    let (again, _, went_on) = place.go_on(&[&away.id]).await;
    assert_eq!((again, went_on), (layout, Vec::new()));
}

/// AC-7: options and a task that are nothing Weavr itself starts an agent with.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_goes_on_whatever_it_was_started_with() {
    let place = Place::new();
    let options = ["--model", "opus", "--remote-control", "review"];
    let mut given = options.to_vec();
    given.push("fix the login");
    let agent = place.start("review", &given).await;
    assert_eq!(args(&place, &agent.id).await, given, "started as written");
    place.talk(&agent.id).await;
    let of_tomorrow = place.start("docs", &["--of-tomorrow", "fix-it"]).await;
    place.talk(&of_tomorrow.id).await;
    // The same line from inside another terminal, which is how an agent starts its helpers.
    let shell = place.shell(Some("cmd.exe"), &["/d"]).await;
    let line = format!(
        "-- \"{}\" {} \"fix the login\"",
        place.tool,
        options.join(" ")
    );
    let helper = place.helper(&shell.id, &line).await;
    assert_eq!(helper.started_by.as_deref(), Some(&*shell.id));
    assert_eq!(args(&place, &helper.id).await, given);
    place.talk(&helper.id).await;
    let all = [&agent, &of_tomorrow, &shell, &helper].map(|s| s.id.as_str());
    place.shows_all(&all).await;
    place.restart();

    let (_, sessions, went_on) = place.go_on(&[]).await;
    for one in [&agent, &helper] {
        let went = went_on.iter().find(|w| w.old == one.id).unwrap();
        let now = args(&place, went.new.as_ref().unwrap()).await;
        assert_eq!(now[..4], options);
        assert_eq!((now[4].as_str(), now.len()), ("--resume", 6));
    }
    assert!(went_on.iter().all(|w| w.old != of_tomorrow.id));
    // Its word may be a value or a task: the person is asked, and it is not lost.
    let asks = sessions.iter().find(|s| s.id == of_tomorrow.id).unwrap();
    assert_eq!(asks.continues, Some(Continues::Choose));
}

/// AC-8: whoever looks while everything is being stopped may see a tool that is ending. It is
/// still there and says no longer which conversation it has.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_ends_a_moment_before_its_shell_goes_on() {
    let place = Place::new();
    let shell = place.shell(None, &[]).await;
    let mut view = place.attach(&shell.id).await;
    says(&mut view, &format!("\"{}\"", place.tool)).await;
    sees(&mut view, "fix lint errors").await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;
    let conversation = place.records().remove(0);
    place.shows(Some(&shell.id)).await;
    place.call(Request::Stages).await;
    std::fs::remove_dir_all(place.home.path().join("claude/sessions")).unwrap();
    place.call(Request::Stages).await;

    assert_eq!(place.left().await.continues, Some(Continues::Yes));
    let (_, _, went_on) = place.go_on(&[]).await;
    let new = went_on[0].new.as_ref().unwrap();
    let resumed = format!("Resumed {conversation}");
    sees(&mut place.attach(new).await, &resumed).await;
}

/// AC-2.
#[tokio::test(flavor = "multi_thread")]
async fn two_surfaces_at_once_start_nothing_twice() {
    let place = Place::new();
    let agent = place.start("api", &[]).await;
    place.talk(&agent.id).await;
    let shell = place.shell(None, &[]).await;
    place.shows_all(&[&agent.id, &shell.id]).await;
    place.restart();
    let (one, other) = tokio::join!(place.go_on(&[]), place.go_on(&[]));
    assert_eq!(one.0, other.0);
    assert_eq!(one.2.len() + other.2.len(), 2);
    let Response::Sessions { sessions } = place.call(Request::ListSessions).await else {
        panic!("no list")
    };
    assert_eq!(sessions.len(), 2);
}

/// The same with the buttons of those that another surface lets go on in this moment.
#[tokio::test(flavor = "multi_thread")]
async fn buttons_and_another_surface_at_once_start_nothing_twice() {
    const MANY: usize = 8;
    let place = Place::new();
    let mut shells = Vec::new();
    for _ in 0..MANY {
        shells.push(place.shell(None, &[]).await.id);
    }
    let ids: Vec<&str> = shells.iter().map(String::as_str).collect();
    place.shows_all(&ids).await;
    place.restart();
    // Connected before, so that they ask in the same moment.
    let mut presses = tokio::task::JoinSet::new();
    let mut other = place.connect().await;
    for session in shells {
        let mut button = place.connect().await;
        let press = Request::StartAgain {
            session,
            going_on: false,
            cols: 80,
            rows: 24,
        };
        presses.spawn(async move { button.call(press).await.unwrap() });
    }
    let unseen = opening(&place.work, Some(&[]), true);
    let (_, pressed) = tokio::join!(other.call(unseen), presses.join_all());
    assert_eq!(place.running().await.len(), MANY, "{pressed:?}");
}

/// AC-3 and AC-6.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_cannot_go_on_keeps_its_pane_and_holds_up_nobody() {
    let place = Place::new();
    let gone = place.work.join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    let request = Request::StartSession {
        alias: Some("web".to_owned()),
        program: None,
        args: Vec::new(),
        cwd: gone.clone(),
        cols: 80,
        rows: 24,
    };
    let lost = session(place.call(request).await);
    let shell = place.shell(None, &[]).await;
    place.shows_all(&[&lost.id, &shell.id]).await;
    place.restart();
    std::fs::remove_dir(&gone).unwrap();
    let (_, sessions) = place.open().await;
    assert!(sessions.iter().all(|s| s.state != SessionState::Running));

    let (layout, _, went_on) = place.go_on(&[]).await;
    assert_eq!(went_on[0].refused.as_deref(), Some("folder_missing"));
    assert!(went_on[1].new.is_some());
    assert_eq!(layout.sessions()[0].as_str(), lost.id);
}

/// A line that the tool writes into its record when a turn is over.
fn turn_over() -> Value {
    json!({"type": "system", "subtype": "turn_duration", "isSidechain": false,
        "timestamp": "2026-12-25T10:00:10.000Z"})
}

/// A command of the tool that runs on in the background.
fn begins(task: &str, name: &str) -> [Value; 2] {
    let input = json!({"command": "sleep 90", "description": name, "run_in_background": true});
    [
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": task, "name": "Bash", "input": input}]}}),
        json!({"type": "user", "timestamp": "2026-12-25T10:00:00.000Z",
            "toolUseResult": {"backgroundTaskId": task}, "message": {"content": [
            {"type": "tool_result", "tool_use_id": task, "content": ""}]}}),
    ]
}

/// The word of the tool that this work ended.
fn ends(task: &str) -> Value {
    json!({"type": "queue-operation", "operation": "enqueue",
        "timestamp": "2026-12-25T10:00:20.000Z", "content": format!(
        "<task-notification>\n<task-id>{task}</task-id>\n<status>completed</status>\n</task-notification>")})
}

/// The details of a background command over the input row.
const DETAILS: &str = "────────|~~Shell~details|~~Status:~running|~~←~to~go~back~·~esc~to~close";

/// What the service says of one agent: the stage, and its work by name.
type Told = (Option<Stage>, Option<Vec<Option<String>>>);

/// A fake tool that only draws, and whose record the test writes.
struct Drawn<'a> {
    place: &'a Place,
    id: String,
    view: Attached,
}

impl<'a> Drawn<'a> {
    /// Shows `screens` one after the other; the last one stays.
    async fn new(place: &'a Place, screens: &[&str]) -> Drawn<'a> {
        Drawn::with(place, "", screens).await
    }

    /// The same with an option of the fake tool.
    async fn with(place: &'a Place, option: &str, screens: &[&str]) -> Drawn<'a> {
        let shell = place.shell(Some("cmd.exe"), &["/d"]).await;
        let mut view = place.attach(&shell.id).await;
        let screens: Vec<String> = screens.iter().map(|s| format!("\"{s}\"")).collect();
        let screens = screens.join(" ");
        let typed = format!(
            "\"{}\" --with-record {option} --fake-stages {screens}",
            place.tool
        );
        sees(&mut view, "shop-api>").await;
        says(&mut view, &typed).await;
        Drawn {
            place,
            id: shell.id,
            view,
        }
    }

    fn only_file(&self, folder: &str) -> PathBuf {
        let folder = self.place.home.path().join("claude").join(folder);
        let mut files = std::fs::read_dir(folder).unwrap();
        files.next().unwrap().unwrap().path()
    }

    fn record(&self) -> PathBuf {
        let folder = self.only_file("projects");
        let record = std::fs::read_dir(folder).unwrap().next();
        record.unwrap().unwrap().path()
    }

    fn writes(&self, lines: &[Value]) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new();
        let mut file = file.append(true).open(self.record()).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    /// What the tool says of itself.
    fn is(&self, status: &str) {
        let file = self.only_file("sessions");
        let mut session: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        session["status"] = status.into();
        std::fs::write(file, session.to_string()).unwrap();
    }

    async fn told(&self) -> Option<Told> {
        let Response::Stages { stages } = self.place.call(Request::Stages).await else {
            panic!("no stages")
        };
        let agent = stages.into_iter().find(|s| s.session_id == self.id)?;
        let names = |work: Vec<Child>| work.into_iter().map(|c| c.name).collect();
        Some((agent.stage, agent.background.map(names)))
    }

    async fn tells(&self, wanted: Told) {
        let mut last = None;
        for _ in 0..75 {
            last = self.told().await;
            if last.as_ref() == Some(&wanted) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("never {wanted:?}: {last:?}")
    }
}

/// `adapter-5` AC-8: the view is open before anybody asks what the agent does, so its record is
/// all there is.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_behind_a_view_is_told_from_its_record() {
    let place = Place::new();
    let mut agent = Drawn::new(&place, &[DETAILS]).await;
    sees(&mut agent.view, "Status: running").await;
    let build = || Some(vec![Some("Wait for the build".to_owned())]);
    agent.writes(&begins("b1", "Wait for the build"));
    agent.writes(&[turn_over()]);
    agent.tells((Some(Stage::Idle), build())).await;
    // A turn that begins behind the view.
    let next = json!({"type": "user", "isMeta": true, "isSidechain": false,
        "timestamp": "2026-12-25T10:00:15.000Z", "message": {"content": "Go on"}});
    agent.is("busy");
    agent.writes(&[next]);
    agent.tells((Some(Stage::Working), build())).await;
    // Interrupted: nothing says so for certain.
    agent.is("idle");
    agent.tells((None, None)).await;
    // The work ended, and as long as it is busy nobody hears "finished".
    agent.is("busy");
    agent.writes(&[turn_over(), ends("b1")]);
    agent.tells((None, None)).await;
    agent.is("idle");
    agent.tells((Some(Stage::Idle), Some(vec![]))).await;
}

/// `adapter-5` AC-9: Claude Code calls itself working while only its background work runs, and a
/// view takes away the screen that would outweigh that.
#[tokio::test(flavor = "multi_thread")]
async fn behind_a_view_the_record_outweighs_what_the_tool_says_of_itself() {
    let place = Place::new();
    let mut agent = Drawn::with(&place, "--says working", &[DETAILS]).await;
    sees(&mut agent.view, "Status: running").await;
    // Its record tells of no turn yet, so its word is all there is.
    agent.tells((Some(Stage::Working), None)).await;
    agent.writes(&begins("b1", "Wait for the build"));
    agent.writes(&[turn_over()]);
    let build = Some(vec![Some("Wait for the build".to_owned())]);
    agent.tells((Some(Stage::Idle), build)).await;
}

/// `adapter-8` AC-9: one place decides, so the command line says what the interface shows.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_agents_says_what_the_interface_does_behind_a_view() {
    let place = Place::new();
    let mut agent = Drawn::new(&place, &[DETAILS]).await;
    sees(&mut agent.view, "Status: running").await;
    agent.writes(&begins("b1", "Wait for the build"));
    agent.writes(&[turn_over()]);
    let build = Some(vec![Some("Wait for the build".to_owned())]);
    agent.tells((Some(Stage::Idle), build)).await;
    let list = json(&place.home, &["agents", "--json"]);
    assert_eq!(list[0]["state"], "idle", "{list}");
    let work = json!([{"kind": "shell", "name": "Wait for the build"}]);
    assert_eq!(list[0]["background"], work, "{list}");
    let table = ok(&place.home, &["agents"]);
    assert!(table.contains("working in the background"), "{table}");
}

/// `adapter-11` AC-6: from the subagent's own record to its owner's surfaces, without the path.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_subagent_does_now_is_told_with_its_title() {
    const AT: &str = "2026-12-25T10:00:00.000Z";
    let place = Place::new();
    let mut agent = Drawn::new(&place, &[DETAILS]).await;
    sees(&mut agent.view, "Status: running").await;
    let used = |id: &str, tool: &str, input: Value| {
        json!({"type": "assistant", "timestamp": AT, "message": {"content": [
            {"type": "tool_use", "id": id, "name": tool, "input": input}]}})
    };
    let task = json!({"description": "Check the cart", "prompt": "Read all of it"});
    let began = json!({"type": "user", "timestamp": AT,
        "toolUseResult": {"isAsync": true, "agentId": "a1"}, "message": {"content": [
        {"type": "tool_result", "tool_use_id": "u1", "content": ""}]}});
    agent.writes(&[used("u1", "Agent", task), began, turn_over()]);
    let own = agent.record().with_extension("").join("subagents");
    std::fs::create_dir_all(&own).unwrap();
    let step = used("u2", "Read", json!({"file_path": "/shop/src/cart.rs"}));
    std::fs::write(own.join("agent-a1.jsonl"), format!("{step}\n")).unwrap();
    let mut told = Vec::new();
    for _ in 0..75 {
        let Response::Stages { stages } = place.call(Request::Stages).await else {
            panic!("no stages")
        };
        assert!(!format!("{stages:?}").contains("shop/src"), "{stages:?}");
        let found = stages.into_iter().find(|s| s.session_id == agent.id);
        told = found.and_then(|s| s.background).unwrap_or_default();
        if told.iter().any(|child| child.doing.is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let told: Vec<_> = told.into_iter().map(|c| (c.name, c.doing)).collect();
    let cart = (
        Some("Check the cart".to_owned()),
        Some("Read: cart.rs".to_owned()),
    );
    assert_eq!(told, [cart]);
}

/// What the screen counted before the view was opened runs on, although no record knows it.
#[tokio::test(flavor = "multi_thread")]
async fn what_only_the_screen_counted_still_runs_behind_a_view() {
    let place = Place::new();
    let rest = "────────|❯~|────────|~~⏵⏵~auto~mode~on~·~1~shell,~1~monitor";
    let mut agent = Drawn::new(&place, &[rest, rest, DETAILS]).await;
    let counted = Some(vec![None, None]);
    agent.tells((Some(Stage::Idle), counted)).await;
    agent.writes(&begins("b1", "Wait for the build"));
    agent.writes(&[turn_over()]);
    let build = Some("Wait for the build".to_owned());
    let both = Some(vec![build, None]);
    agent.tells((Some(Stage::Idle), both.clone())).await;
    sees(&mut agent.view, "Status: running").await;
    agent.tells((Some(Stage::Idle), both)).await;
    agent.writes(&[ends("b1")]);
    agent.tells((Some(Stage::Idle), Some(vec![None]))).await;
}

/// `session-10`, AC-2.
#[tokio::test(flavor = "multi_thread")]
async fn what_goes_on_in_a_terminal_is_told_and_what_cannot_be_told_too() {
    let place = Place::new();
    let agent = place.start("api", &["--at-rest"]).await;
    let left_one = place.start("docs", &["--with-shell"]).await;
    // Its screen does not say what runs in its background.
    let dark = place.start("web", &[]).await;
    let shell = place.shell(None, &[]).await;
    let busy = place.shell(Some("cmd.exe"), &["/d"]).await;
    for one in [&agent, &left_one, &dark] {
        place.talk(&one.id).await;
    }
    let mut view = place.attach(&shell.id).await;
    says(&mut view, "echo lemur-43").await;
    sees(&mut view, "lemur-43").await;
    let mut view = place.attach(&busy.id).await;
    says(&mut view, "ping -n 60 127.0.0.1").await;
    sees(&mut view, "127.0.0.1").await;

    let mut told = Vec::new();
    for _ in 0..50 {
        let request = Request::GoingOn {
            sessions: Vec::new(),
        };
        let Response::GoingOn { sessions } = place.call(request).await else {
            panic!("no answer")
        };
        told = sessions;
        // Between the line and the start of `ping` the shell has no prompt and no program yet.
        if told.len() == 3 && !told[2].what.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let ids = told.iter().map(|t| (t.session_id.as_str(), t.agent));
    let expected = [(&left_one, true), (&dark, true), (&busy, false)];
    let expected = expected.map(|(s, agent)| (s.id.as_str(), agent));
    assert!(ids.eq(expected), "{told:?}");
    assert_eq!((&*told[0].what, &*told[2].what), ("Claude Code", "ping"));
    // Only about the ones that were asked for.
    let request = Request::GoingOn {
        sessions: vec![shell.id.clone()],
    };
    let none = Response::GoingOn {
        sessions: Vec::new(),
    };
    assert_eq!(place.call(request).await, none);
}

/// `session-10`, AC-9: a command that only waits for a helper says so while that one runs, and
/// what the command is does not leave the service.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_waits_for_a_helper_says_so_while_that_runs() {
    let place = Place::new();
    let shell = place.shell(Some("cmd.exe"), &["/d"]).await;
    let helper = place.helper(&shell.id, "").await;
    assert_eq!(helper.started_by.as_deref(), Some(&*shell.id));
    // It has the same name, and nobody here started it.
    place.start("helper", &[]).await;
    let mut view = place.attach(&shell.id).await;
    says(&mut view, &format!("\"{}\" --with-shell", place.tool)).await;
    sees(&mut view, "fix lint errors").await;
    says(&mut view, "hello").await;
    sees(&mut view, "LIVE ANSWER: hello").await;

    let projects = std::fs::read_dir(place.home.path().join("claude/projects")).unwrap();
    let mut records = projects.flatten().map(|p| p.path());
    let record = records.find_map(|p| std::fs::read_dir(p).ok()?.flatten().next());
    let input = serde_json::json!({"command": "node wait-for.js helper",
        "description": "Wait for the review", "run_in_background": true});
    let asked = serde_json::json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": "u1", "name": "Bash", "input": input}]}});
    let began = serde_json::json!({"type": "user", "timestamp": "2026-12-25T10:00:00.000Z",
        "toolUseResult": {"backgroundTaskId": "b1"}, "message": {"content": [
        {"type": "tool_result", "tool_use_id": "u1", "content": ""}]}});
    let mut text = std::fs::read_to_string(record.as_ref().unwrap().path()).unwrap();
    text.push_str(&format!("{asked}\n{began}\n"));
    std::fs::write(record.unwrap().path(), text).unwrap();

    let work = async |waits: Option<&str>| {
        let mut last = None;
        for _ in 0..50 {
            let Response::Stages { stages } = place.call(Request::Stages).await else {
                panic!("no stages")
            };
            assert!(!format!("{stages:?}").contains("wait-for.js"));
            let agent = stages.into_iter().find(|s| s.session_id == shell.id);
            last = agent.and_then(|a| a.background);
            let one = last.as_deref().and_then(|work| match work {
                [one] => one.name.as_deref().map(|_| one.waits_for.as_deref()),
                _ => None,
            });
            if one == Some(waits) {
                return last.unwrap().remove(0);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("never {waits:?}: {last:?}")
    };
    let waiting = work(Some(&helper.id)).await;
    assert_eq!(waiting.name.as_deref(), Some("Wait for the review"));
    let end = Request::Terminate {
        target: helper.id.clone(),
    };
    place.call(end).await;
    let goes_on = work(None).await;
    assert_eq!(goes_on.id.as_deref(), Some("b1"));
}

/// `session-10`, AC-5 and AC-7: who starts a terminal from inside another one is found by the
/// process, and stays its starter when it goes on in a new session.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_started_inside_another_one_stands_below_it() {
    let place = Place::new();
    let other = place.home.path().join("web-shop");
    std::fs::create_dir_all(&other).unwrap();
    let shell = place.shell(Some("cmd.exe"), &["/d"]).await;
    let cwd = format!("--cwd \"{}\"", other.display());
    let helper = place.helper(&shell.id, &cwd).await;
    assert_eq!(helper.started_by.as_deref(), Some(&*shell.id));
    assert_eq!(helper.home.as_ref(), Some(&place.work));
    assert_eq!(helper.workspace, other);

    place.shows_all(&[&shell.id, &helper.id]).await;
    let forget = Request::ForgetWorkspace {
        path: place.work.clone(),
    };
    let end = Request::Terminate {
        target: shell.id.clone(),
    };
    session(place.call(end).await);
    let refused = Response::Error {
        code: "workspace_in_use".into(),
    };
    assert_eq!(place.call(forget).await, refused);
    place.restart();
    let (_, sessions, went_on) = place.go_on(&[]).await;
    assert_eq!(went_on.len(), 1);
    assert_eq!(sessions[0].home.as_ref(), Some(&place.work));
}

/// AC-9: where nobody looks, what was running goes on, and nothing else changes.
#[tokio::test(flavor = "multi_thread")]
async fn agents_go_on_in_every_workspace_and_only_one_is_opened() {
    let place = Place::new();
    let [web, docs] = ["shop-web", "shop-docs"].map(|name| place.folder(name));
    let mut agents = Vec::new();
    for (folder, name) in [(&place.work, "api"), (&web, "web"), (&docs, "docs")] {
        let agent = place.start_in(folder, name, &[]).await;
        place.talk(&agent.id).await;
        place.shows_in(folder, &[&agent.id]).await;
        agents.push(agent);
    }
    // A tab that nobody has started anything in yet: another surface may have just made it.
    let mut layout = Layout::new(Some(SessionId::parse(&agents[1].id).unwrap()));
    layout.new_tab("2");
    let save = Request::SaveLayout {
        path: web.clone(),
        layout: layout.clone(),
        revision: None,
        knows_pins: true,
    };
    assert_eq!(place.call(save).await, Response::Saved);
    place.restart();

    let (_, _, went_on) = place.go_on(&[]).await;
    assert_eq!(went_on.len(), 1, "the open one first: {went_on:?}");
    assert_eq!(place.running().await.len(), 1);
    let used = place.used().await;
    assert_eq!((used.len(), &used[0].0), (3, &place.work));
    let (now, went_on) = place.go_on_unseen(&web, &[]).await;
    let new = SessionId::parse(went_on[0].new.as_ref().unwrap()).unwrap();
    layout.assign(layout.tabs[0].focus, new);
    assert_eq!(now, layout);
    let (_, went_on) = place.go_on_unseen(&docs, &[]).await;
    assert_eq!((went_on.len(), went_on[0].alias.as_str()), (1, "docs"));
    let mut names: Vec<String> = place.running().await.into_iter().map(|s| s.alias).collect();
    names.sort();
    assert_eq!(names, ["api", "docs", "web"]);
    for one in place.running().await {
        sees(&mut place.attach(&one.id).await, "Resumed").await;
    }
    assert_eq!(place.used().await, used, "none was used since");

    // Once more there is nothing to do, and a folder does not become a workspace by it.
    assert_eq!(place.go_on_unseen(&web, &[]).await, (layout, Vec::new()));
    let other = opening(&place.folder("other"), Some(&[]), true);
    assert_eq!(place.call(other).await, Response::NotFound);
    assert_eq!(place.used().await, used);
    assert_eq!(place.running().await.len(), 3);
}

/// AC-10: G-2 to G-4 and G-9 where nobody looks, and G-13.
#[tokio::test(flavor = "multi_thread")]
async fn where_nobody_looks_the_same_ones_stay_as_they_are() {
    let place = Place::new();
    let (web, gone) = (place.folder("shop-web"), place.folder("gone"));
    let start = |name: &'static str, args: &'static [&'static str]| {
        let (place, web) = (&place, &web);
        async move {
            let one = place.start_in(web, name, args).await;
            place.talk(&one.id).await;
            one
        }
    };
    let unsure = start("unsure", &["--of-tomorrow", "fix-it"]).await;
    let away = start("away", &[]).await;
    let over = start("over", &[]).await;
    let certain = start("certain", &[]).await;
    let lost = place.start_in(&gone, "lost", &[]).await;
    place.talk(&lost.id).await;
    let all = [&unsure, &away, &over, &certain, &lost].map(|s| s.id.as_str());
    place.shows_in(&web, &all).await;
    let mut view = place.attach(&over.id).await;
    says(&mut view, "/exit").await;
    how_it_ended(&mut view).await;
    place.restart();
    std::fs::remove_dir(&gone).unwrap();

    // Turned off, nothing starts.
    let off = place.call(opening(&web, None, true)).await;
    assert!(matches!(off, Response::Workspace { went_on, .. } if went_on.is_empty()));
    assert!(place.running().await.is_empty());

    let (layout, went_on) = place.go_on_unseen(&web, &[&away.id]).await;
    let told: Vec<_> = went_on
        .iter()
        .map(|w| (w.old.as_str(), w.new.is_some(), w.refused.as_deref()))
        .collect();
    let expected = [
        (certain.id.as_str(), true, None),
        (lost.id.as_str(), false, Some("folder_missing")),
    ];
    assert_eq!(told, expected);
    let ids: Vec<String> = layout.sessions().iter().map(ToString::to_string).collect();
    let new = went_on[0].new.clone().unwrap();
    let now = [&unsure.id, &away.id, &over.id, &new, &lost.id];
    assert!(ids.iter().eq(now), "{ids:?}");

    // What could not go on was said. Whoever opens the workspace is told again.
    let (_, went_on) = place.go_on_unseen(&web, &[&away.id]).await;
    assert_eq!(went_on, []);
    let opened = place.call(opening(&web, Some(&[&away.id]), false)).await;
    let Response::Workspace { went_on, .. } = opened else {
        panic!("{opened:?}")
    };
    assert_eq!(went_on[0].refused.as_deref(), Some("folder_missing"));
}

/// AC-11: what is left from longer ago waits for its person, however often the service was
/// started since without anything in it.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_ran_last_goes_on_where_nobody_looks() {
    let place = Place::new();
    let web = place.folder("shop-web");
    for (folder, name) in [(&place.work, "api"), (&web, "web")] {
        let agent = place.start_in(folder, name, &[]).await;
        place.talk(&agent.id).await;
        place.shows_in(folder, &[&agent.id]).await;
    }
    place.restart();
    place.restart();
    let (_, went_on) = place.go_on_unseen(&web, &[]).await;
    assert_eq!(went_on.len(), 1, "nothing ran in between");
    sees(
        &mut place.attach(went_on[0].new.as_ref().unwrap()).await,
        "Resumed",
    )
    .await;
    place.restart();
    let work = place.work.clone();
    assert_eq!(place.go_on_unseen(&work, &[]).await.1, []);
    assert_eq!(place.go_on_unseen(&web, &[]).await.1.len(), 1);
    assert_eq!(place.go_on(&[]).await.2.len(), 1, "opened, it goes on");
}

/// AC-2 where one surface opens the workspace that another one lets go on unseen: nothing runs
/// twice, and each terminal is in the pane it had.
#[tokio::test(flavor = "multi_thread")]
async fn opened_while_it_goes_on_every_terminal_keeps_its_pane() {
    const MANY: usize = 6;
    let place = Place::new();
    let mut shells = Vec::new();
    for _ in 0..MANY {
        shells.push(place.shell(None, &[]).await.id);
    }
    for away in [Some(&[][..]), None] {
        let ids: Vec<&str> = shells.iter().map(String::as_str).collect();
        place.shows_all(&ids).await;
        place.restart();
        let work = place.work.clone();
        let opened = async {
            while place.running().await.is_empty() {}
            place.call(opening(&place.work, away, false)).await
        };
        let ((_, went_on), opened) = tokio::join!(place.go_on_unseen(&work, &[]), opened);
        let Response::Workspace {
            layout, sessions, ..
        } = opened
        else {
            panic!("{opened:?}")
        };
        let new: Vec<String> = went_on.iter().filter_map(|w| w.new.clone()).collect();
        let shown: Vec<String> = layout.sessions().iter().map(ToString::to_string).collect();
        // It failed once: one shell had not gone on. Not explained for certain, so say what there was.
        assert_eq!(
            (new.len(), &shown),
            (MANY, &new),
            "away: {away:?}\n{went_on:#?}\n{sessions:#?}"
        );
        assert_eq!(place.go_on(&[]).await.0, *layout);
        assert_eq!(place.running().await.len(), MANY);
        shells = new;
    }
}

/// AC-9 and G-14 in the terminal interface: whatever is closed in the middle goes on the next
/// time, and the person stays where they are.
#[tokio::test(flavor = "multi_thread")]
async fn the_interface_lets_every_workspace_go_on() {
    let place = Place::new();
    let [web, docs] = ["shop-web", "shop-docs"].map(|name| place.folder(name));
    for (folder, name) in [(&place.work, "api"), (&web, "web"), (&docs, "docs")] {
        let agent = place.start_in(folder, name, &[]).await;
        place.talk(&agent.id).await;
        place.shows_in(folder, &[&agent.id]).await;
    }
    let open = || screen::run_in_terminal(&place.home, &place.work, &[], &[]);
    let run = async |count: usize| {
        for _ in 0..300 {
            let mut names: Vec<String> =
                place.running().await.into_iter().map(|s| s.alias).collect();
            if names.len() >= count {
                names.sort();
                return names;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never {count}")
    };
    place.restart();
    let view = open();
    assert_eq!(run(1).await, ["api"], "the open one first");
    view.kill().unwrap();
    drop(view);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(run(1).await, ["api"], "nobody lets the others go on");

    let view = open();
    assert_eq!(run(3).await, ["api", "docs", "web"]);
    let shows = |wanted: &str| {
        let seen = || view.screen_text().contains(wanted);
        let seen = wait_until(Duration::from_secs(10), seen);
        assert!(seen, "never {wanted}:\n{}", view.screen_text());
    };
    shows("2 terminals went on where they were, in 2 workspaces");
    shows("› api");
    assert_eq!(place.used().await[0].0, place.work);
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());

    // Turned off, all of them wait.
    let settings = r#"{"welcomed":true,"stay_stopped":true}"#;
    std::fs::write(place.home.path().join("settings.json"), settings).unwrap();
    place.restart();
    let view = open();
    let shown = || view.screen_text().contains("Stopped with Weavr");
    assert!(wait_until(Duration::from_secs(20), shown));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(place.running().await.is_empty());
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

/// A tool that a person runs in a terminal of their own, outside Weavr.
struct Outside {
    process: std::process::Child,
    place: PathBuf,
    record: PathBuf,
}

const OUTSIDE: &str = "11111111-2222-4333-8444-555555555555";

impl Outside {
    fn new(place: &Place) -> Outside {
        use std::os::windows::process::CommandExt;
        /// Without a terminal the stand-in only waits.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let mut command = std::process::Command::new(&place.tool);
        command.current_dir(&place.work);
        command.creation_flags(DETACHED_PROCESS);
        let place = place.home.path().join("claude");
        let folders = std::fs::read_dir(place.join("projects")).unwrap().flatten();
        let folder = folders.map(|f| f.path()).next().unwrap();
        let outside = Outside {
            process: command.spawn().unwrap(),
            record: folder.join(format!("{OUTSIDE}.jsonl")),
            place,
        };
        outside.has_it_since(now_ms());
        outside
    }

    /// Says so where the real one does.
    fn has_it_since(&self, since: i64) {
        let pid = self.process.id();
        let said = json!({"pid": pid, "sessionId": OUTSIDE, "startedAt": 1, "sessionSince": since});
        let file = self.place.join("sessions").join(format!("{pid}.json"));
        std::fs::write(file, said.to_string()).unwrap();
    }

    fn talks(&self) {
        std::fs::write(&self.record, "{}\n").unwrap();
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn now_ms() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(now.unwrap().as_millis()).unwrap()
}

/// `adapter-13`, L-5: somebody who also works with the tool in an editor is not asked which
/// conversation this terminal had.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_outside_weavr_does_not_keep_an_agent_from_going_on() {
    let place = Place::new();
    let agent = place.start("api", &[]).await;
    place.talk(&agent.id).await;
    let outside = Outside::new(&place);
    outside.talks();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut view = place.attach(&agent.id).await;
    says(&mut view, "one more").await;
    sees(&mut view, "LIVE ANSWER: one more").await;
    place.shows_all(&[&agent.id]).await;
    place.restart();
    outside.talks();

    // It took that conversation up only now: it may be the one of this terminal after all.
    let since = now_ms();
    outside.has_it_since(since);
    let (_, sessions, went_on) = place.go_on(&[]).await;
    assert_eq!(went_on, Vec::new());
    assert_eq!(sessions[0].continues, Some(Continues::Choose));

    outside.has_it_since(since - 60_000);
    let (_, _, went_on) = place.go_on(&[]).await;
    assert_eq!(went_on.len(), 1, "{went_on:?}");
    let next = went_on[0].new.clone().unwrap();
    sees(&mut place.attach(&next).await, "Resumed").await;
}

/// `adapter-18`, AC-4, with a tool that does not say which conversation it has open. Two of them run
/// in one folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_does_not_say_its_conversation_goes_on_with_it_too() {
    let mut place = Place::new();
    let codex = place.home.path().join("codex.exe");
    std::fs::copy(fake_provider(), &codex).unwrap();
    place.tool = codex.display().to_string();
    let words = ["hangi kapı dinleniyor", "göçler hangi klasörde"];
    let mut all = Vec::new();
    for (name, said) in ["api", "web"].into_iter().zip(words) {
        let one = place.start(name, &["--model", "gpt-6", "--", said]).await;
        let answer = format!("LIVE ANSWER: {said}");
        sees(&mut place.attach(&one.id).await, &answer).await;
        all.push(one.id);
    }
    let day = || place.home.path().join("codex/sessions/2027/01/01");
    let of = |id: &str| {
        let files = std::fs::read_dir(day()).unwrap().flatten();
        let mut names = files.map(|f| f.file_name().to_string_lossy().into_owned());
        let name = names.find(|name| name.contains(id)).unwrap();
        std::fs::read_to_string(day().join(name)).unwrap()
    };
    // Twice: the second time nobody has said anything in between.
    for _ in 0..2 {
        // The interface asks every second.
        for _ in 0..4 {
            let _ = place.call(Request::AgentStages).await;
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        let ids: Vec<&str> = all.iter().map(String::as_str).collect();
        place.shows_all(&ids).await;
        place.restart();
        let (_, _, went_on) = place.go_on(&[]).await;
        assert_eq!(went_on.len(), 2, "{went_on:?}");
        let next = all.iter().map(|old| {
            let went = went_on.iter().find(|w| w.old == *old).unwrap();
            went.new.clone().expect("it runs")
        });
        all = next.collect();
        for (id, said) in all.iter().zip(words) {
            let given = whole_args(&place, id).await;
            assert_eq!(given[0], "resume", "{given:?}");
            assert_eq!(given[2..], ["--model", "gpt-6"]);
            assert!(of(&given[1]).contains(said), "its own conversation");
            sees(&mut place.attach(id).await, "Taken up").await;
        }
    }
    // R-7.
    how_it_is_ended(&place, &all[0]).await;
    let fresh = session(place.again(&all[0], false).await);
    assert_eq!(whole_args(&place, &fresh.id).await, ["--model", "gpt-6"]);
}

async fn how_it_is_ended(place: &Place, id: &str) {
    let mut view = place.attach(id).await;
    says(&mut view, "/exit").await;
    assert_eq!(how_it_ended(&mut view).await, Some(Continues::Yes));
}
