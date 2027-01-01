//! What becomes of a session that ended: an AI tool behind `env`, with a folder of its own for its
//! records, takes up its conversation again, and one that was ended on purpose says no error. With
//! a fake tool: no model runs.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use cli::cli;
use weavr_client::{AttachEvent, Attached, Connection, Request, Response, SessionView, StatePaths};
use weavr_session::{Layout, SessionId};
use weavr_types::Continues;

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

fn records(folder: &Path) -> Vec<String> {
    let list = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten();
    let files = list(folder.join("projects")).flat_map(|folder| list(folder.path()));
    let names = files.map(|f| f.path().file_stem().unwrap().to_string_lossy().into_owned());
    names.collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_behind_env_with_its_own_records_goes_on_after_the_service_was_gone() {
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
    let line = [
        format!("CLAUDE_CONFIG_DIR={}", own.display()),
        tool.display().to_string(),
        "--name".to_owned(),
        "r-1".to_owned(),
        "review".to_owned(),
    ];
    place.run(&["sessions"]);

    let request = Request::StartSession {
        alias: Some("api".to_owned()),
        program: Some("/usr/bin/env".to_owned()),
        args: line.to_vec(),
        cwd: work.clone(),
        cols: 80,
        rows: 24,
    };
    let started = session(place.call(request).await);
    let mut view = place.attach(&started.id).await;
    // Typed before the tool reads its keys, the line would be the terminal's to edit.
    sees(&mut view, "fix lint errors").await;
    view.send_input(b"hello").await.unwrap();
    view.send_input(b"\r").await.unwrap();
    sees(&mut view, "LIVE ANSWER: hello").await;
    let id = records(&own).remove(0);
    let save = Request::SaveLayout {
        path: work.clone(),
        layout: Layout::new(Some(SessionId::parse(&started.id).unwrap())),
        revision: None,
        knows_pins: true,
    };
    assert_eq!(place.call(save).await, Response::Saved);
    place.run(&["daemon", "stop", "--yes"]);
    drop(view);
    place.run(&["sessions"]);

    let open = Request::OpenWorkspace {
        path: work,
        cols: 80,
        rows: 24,
        empty: true,
        ended: true,
        go_on: None,
        unseen: false,
    };
    let Response::Workspace { sessions, .. } = place.call(open).await else {
        panic!("no workspace");
    };
    assert_eq!(sessions[0].continues, Some(Continues::Yes));

    let again = Request::StartAgain {
        session: started.id,
        going_on: true,
        cols: 80,
        rows: 24,
    };
    let next = session(place.call(again).await);
    let mut view = place.attach(&next.id).await;
    let wanted = [&line[..4], &["--resume".to_owned(), id.clone()]].concat();
    // The status line that every Claude Code gets stands at the end (`adapter-16`).
    let (args, more) = view.session.args.split_at(wanted.len());
    assert_eq!(args, wanted);
    assert_eq!(more[0], "--settings");
    assert!(more.len() == 2 && more[1].ends_with("claude-status-line.json"));
    sees(&mut view, &format!("Resumed {id}")).await;
}

/// How a program ends that somebody closed is no word about it: no window shows an error for that.
/// Its tab is gone for whoever looks at the workspace again.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_was_ended_on_purpose_says_no_error() {
    let place = Place {
        state: tempfile::tempdir().unwrap(),
        person: tempfile::tempdir().unwrap(),
    };
    let work = place.person.path().canonicalize().unwrap();
    place.run(&["sessions"]);
    let request = Request::StartSession {
        alias: Some("api".to_owned()),
        program: Some("/bin/sh".to_owned()),
        args: Vec::new(),
        cwd: work.clone(),
        cols: 80,
        rows: 24,
    };
    let started = session(place.call(request).await);
    let save = Request::SaveLayout {
        path: work.clone(),
        layout: Layout::new(Some(SessionId::parse(&started.id).unwrap())),
        revision: None,
        knows_pins: true,
    };
    assert_eq!(place.call(save).await, Response::Saved);
    let end = Request::Terminate {
        target: started.id.clone(),
    };
    assert_eq!(session(place.call(end).await).exit_code, None);
    let open = Request::OpenWorkspace {
        path: work,
        cols: 80,
        rows: 24,
        empty: true,
        ended: true,
        go_on: None,
        unseen: false,
    };
    let Response::Workspace { layout, .. } = place.call(open).await else {
        panic!("no workspace");
    };
    // Looked at again, the workspace has no tab for it any more.
    assert!(layout.tabs.is_empty(), "{layout:?}");
    let Response::Sessions { sessions } = place.call(Request::ListSessions).await else {
        panic!("no sessions");
    };
    let listed = sessions.iter().find(|one| one.id == started.id).unwrap();
    assert_eq!((listed.exit_code, listed.left), (None, false));
}
