//! A tool behind `env`, with a folder of its own for its records, goes on as a chat with its
//! conversation, its history and what was set for it. With a fake tool: no model runs.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use cli::cli;
use weavr_client::{AttachEvent, Attached, Connection, Request, Response, SessionView, StatePaths};
use weavr_types::{ChatPiece, ChatState};

struct Place {
    state: tempfile::TempDir,
    person: tempfile::TempDir,
}

impl Place {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(cli());
        command
            .args(args)
            .env("WEAVR_HOME", self.state.path())
            .env("WEAVR_USER_HOME", self.person.path())
            .env(
                "WEAVR_CREDENTIAL_FILE",
                self.state.path().join("credential.test"),
            )
            .env("WEAVR_CORE", cli::CORE)
            .env("WEAVR_NO_COUNT", "1")
            .env("WEAVR_RELEASES_URL", "http://127.0.0.1:9")
            .env("WEAVR_LANG", "en")
            .env("FAKE_AT_REST", "1")
            .env_remove("WEAVR_IN_SESSION")
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) {
        assert!(self.command(args).output().unwrap().status.success());
    }

    async fn connect(&self) -> Connection {
        weavr_client::connect(&StatePaths::at(self.state.path()))
            .await
            .unwrap()
    }

    async fn call(&self, request: Request) -> Response {
        self.connect().await.call(request).await.unwrap()
    }

    async fn attach(&self, id: &str) -> Attached {
        self.connect().await.attach(id, 80, 24).await.unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = self.command(&["daemon", "stop", "--yes"]).output();
    }
}

fn session(reply: Response) -> SessionView {
    match reply {
        Response::Session { session } => *session,
        other => panic!("{other:?}"),
    }
}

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
    let _ = tokio::time::timeout(Duration::from_secs(30), look).await;
    assert!(seen.contains(wanted), "never {wanted}: {seen}");
}

fn answers(view: &weavr_client::ChatView) -> Vec<&str> {
    let said = view.items.iter().filter_map(|item| match &item.piece {
        ChatPiece::Said { text } | ChatPiece::Answer { text, .. } => Some(text.as_str()),
        _ => None,
    });
    said.collect()
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let list = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten();
    let projects = folder.join("projects");
    list(projects)
        .flat_map(|folder| list(folder.path()))
        .map(|f| f.path())
        .collect()
}

/// A folder of work, a fake `claude` and a folder of its own for the records of that tool.
struct Behind {
    place: Place,
    work: PathBuf,
    own: PathBuf,
    tool: PathBuf,
}

impl Behind {
    fn new() -> Behind {
        let place = Place {
            state: tempfile::tempdir().unwrap(),
            person: tempfile::tempdir().unwrap(),
        };
        let person = place.person.path().canonicalize().unwrap();
        let work = person.join("shop-api");
        std::fs::create_dir(&work).unwrap();
        let tool = person.join("claude");
        let fake = Path::new(cli::CORE).with_file_name("examples/fake_provider");
        // Another program writes it: Linux starts nothing that is open for writing.
        let copied = Command::new("cp").arg(fake).arg(&tool).status().unwrap();
        assert!(copied.success());
        let own = person.join("claude-work");
        place.run(&["sessions"]);
        Behind {
            place,
            work,
            own,
            tool,
        }
    }

    /// A terminal that runs the tool behind `env`, with these arguments, ready for its keys.
    async fn starts(&self, alias: &str, args: [&str; 2]) -> (SessionView, Attached) {
        let mut line = vec![
            format!("CLAUDE_CONFIG_DIR={}", self.own.display()),
            self.tool.display().to_string(),
        ];
        line.extend(args.map(str::to_owned));
        let request = Request::StartSession {
            alias: Some(alias.to_owned()),
            program: Some("/usr/bin/env".to_owned()),
            args: line,
            cwd: self.work.clone(),
            cols: 80,
            rows: 24,
        };
        let started = session(self.place.call(request).await);
        let mut view = self.place.attach(&started.id).await;
        // Typed before the tool reads its keys, the line would be the terminal's to edit.
        sees(&mut view, "fix lint errors").await;
        (started, view)
    }
}

async fn says_hello(view: &mut Attached) {
    view.send_input(b"hello").await.unwrap();
    view.send_input(b"\r").await.unwrap();
    sees(view, "LIVE ANSWER: hello").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_behind_env_with_its_own_records_goes_on_as_a_chat() {
    let behind = Behind::new();
    let (started, mut view) = behind.starts("api", ["--name", "r-1"]).await;
    says_hello(&mut view).await;
    drop(view);
    let Behind {
        place, work, own, ..
    } = &behind;

    let (chat, trouble) = opened(place, &started.id).await;
    assert_eq!(trouble, None);
    assert!(chat.chat && chat.id != started.id);
    let before = read(place, &chat.id).await;
    assert_eq!(answers(&before), ["hello", "LIVE ANSWER: hello"]);

    let said = place
        .call(Request::ChatSay {
            target: chat.id.clone(),
            text: "mavi".to_owned(),
        })
        .await;
    assert!(matches!(said, Response::Json { .. }), "{said:?}");
    let ends = Instant::now() + Duration::from_secs(20);
    loop {
        let view = read(place, &chat.id).await;
        let said = answers(&view);
        if said.contains(&"CHAT ANSWER: mavi") && view.state == ChatState::Idle {
            break;
        }
        assert!(Instant::now() < ends, "{view:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The chat was given the variables of its terminal: its record is in that folder.
    let records = files(own);
    assert!(!records.is_empty(), "{records:?}");
    let written = records.iter().any(|file| {
        std::fs::read_to_string(file).is_ok_and(|text| text.contains("CHAT ANSWER: mavi"))
    });
    assert!(written, "{records:?}");
    assert!(!work.join("projects").exists());
}

/// What another terminal has open is not opened a second time, also where both keep their records
/// in a folder of their own.
#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_that_is_open_behind_env_is_not_opened_twice() {
    let behind = Behind::new();
    let (started, mut view) = behind.starts("api", ["--name", "r-1"]).await;
    says_hello(&mut view).await;
    let record = files(&behind.own).pop().unwrap();
    let conversation = record.file_stem().unwrap().to_str().unwrap();
    let _other = behind.starts("web", ["--resume", conversation]).await;

    let ends = Instant::now() + Duration::from_secs(20);
    loop {
        let request = Request::ChatOpen {
            target: started.id.clone(),
            drops_text: false,
            begins: None,
            cols: 80,
            rows: 24,
        };
        let reply = format!("{:?}", behind.place.call(request).await);
        if reply.contains("open_elsewhere") {
            break;
        }
        assert!(
            !reply.starts_with("ChatMoved") && Instant::now() < ends,
            "{reply}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn opened(place: &Place, id: &str) -> (SessionView, Option<String>) {
    let ends = Instant::now() + Duration::from_secs(20);
    loop {
        let request = Request::ChatOpen {
            target: id.to_owned(),
            drops_text: false,
            begins: None,
            cols: 80,
            rows: 24,
        };
        match place.call(request).await {
            Response::ChatMoved { session, trouble } => return (*session, trouble),
            refused if Instant::now() > ends => panic!("{refused:?}"),
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

async fn read(place: &Place, id: &str) -> weavr_client::ChatView {
    let request = Request::ChatRead {
        target: id.to_owned(),
        after: 0,
        wait_ms: 0,
    };
    match place.call(request).await {
        Response::Chat(view) => *view,
        other => panic!("{other:?}"),
    }
}
