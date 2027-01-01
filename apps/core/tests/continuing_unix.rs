//! An AI tool that was started behind `env`, with a folder of its own for its records, takes up its
//! conversation again. With a fake tool: no model runs.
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

/// The shell of a terminal that nothing was named for: that of a Mac where there is one.
fn login_shell() -> &'static str {
    match Path::new("/bin/zsh").exists() {
        true => "/bin/zsh",
        false => "/bin/bash",
    }
}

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
            .env("HOME", self.person.path())
            .env("SHELL", login_shell())
            .env_remove("ZDOTDIR")
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.person.path().join("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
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

/// A person's own computer: a `claude` of theirs on the `PATH`, and no other one.
fn person_with_claude() -> (Place, PathBuf) {
    let place = Place {
        state: tempfile::tempdir().unwrap(),
        person: tempfile::tempdir().unwrap(),
    };
    let person = place.person.path().canonicalize().unwrap();
    std::fs::create_dir(person.join("bin")).unwrap();
    let fake = Path::new(cli::CORE).with_file_name("examples/fake_provider");
    // Another program writes it: Linux starts nothing that is open for writing.
    let claude = person.join("bin/claude");
    let copied = Command::new("cp").arg(fake).arg(claude).status().unwrap();
    assert!(copied.success());
    // Also a login shell finds the fake first, whatever the system puts on its `PATH`.
    let path = format!(
        "PATH='{}':\"$PATH\"\nPS1='$ '\n",
        person.join("bin").display()
    );
    for startup in [".zshrc", ".bash_profile"] {
        std::fs::write(person.join(startup), &path).unwrap();
    }
    place.run(&["sessions"]);
    (place, person)
}

fn folder(person: &Path, name: &str) -> PathBuf {
    let folder = person.join(name);
    std::fs::create_dir(&folder).unwrap();
    folder
}

impl Place {
    async fn shell(&self, work: &Path, name: &str) -> SessionView {
        self.shell_of(work, name, Some("/bin/bash"), &["-i"]).await
    }

    async fn shell_of(
        &self,
        work: &Path,
        name: &str,
        program: Option<&str>,
        args: &[&str],
    ) -> SessionView {
        let request = Request::StartSession {
            alias: Some(name.to_owned()),
            program: program.map(str::to_owned),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            cwd: work.to_owned(),
            cols: 80,
            rows: 24,
        };
        session(self.call(request).await)
    }

    /// A shell in which `line` was typed and answered with `wanted`.
    async fn typed(&self, work: &Path, name: &str, line: &str, wanted: &str) -> SessionView {
        let shell = self.shell(work, name).await;
        self.type_in(&shell, line, wanted).await;
        shell
    }

    async fn type_in(&self, shell: &SessionView, line: &str, wanted: &str) {
        let mut view = self.attach(&shell.id).await;
        sees(&mut view, "$").await;
        view.send_input(format!("{line}\r").as_bytes())
            .await
            .unwrap();
        sees(&mut view, wanted).await;
    }

    /// A Claude Code typed with a folder of its own, with something said in it.
    async fn talked(&self, work: &Path, name: &str, own: &Path) -> (SessionView, String) {
        let line = format!("CLAUDE_CONFIG_DIR='{}' claude", own.display());
        let shell = self.typed(work, name, &line, "fix lint errors").await;
        let mut view = self.attach(&shell.id).await;
        view.send_input(b"hello").await.unwrap();
        view.send_input(b"\r").await.unwrap();
        sees(&mut view, "LIVE ANSWER: hello").await;
        (shell, records(own).remove(0))
    }

    async fn save(&self, work: &Path, shells: &[&SessionView]) {
        let mut layout = Layout::new(Some(SessionId::parse(&shells[0].id).unwrap()));
        for (number, shell) in shells.iter().enumerate().skip(1) {
            let pane = layout.new_tab(&number.to_string());
            layout.assign(pane, SessionId::parse(&shell.id).unwrap());
        }
        let save = Request::SaveLayout {
            path: work.to_owned(),
            layout,
            revision: None,
            knows_pins: true,
        };
        assert_eq!(self.call(save).await, Response::Saved);
    }

    fn restart(&self) {
        self.run(&["daemon", "stop", "--yes"]);
        self.run(&["sessions"]);
    }

    /// What went on, by the name of its terminal.
    async fn go_on(&self, work: &Path, unseen: bool) -> Vec<(String, String)> {
        let request = Request::OpenWorkspace {
            path: work.to_owned(),
            cols: 80,
            rows: 24,
            empty: true,
            ended: true,
            go_on: Some(Vec::new()),
            unseen,
        };
        let Response::Workspace { went_on, .. } = self.call(request).await else {
            panic!("no workspace");
        };
        let one = |w: weavr_client::WentOn| (w.alias, w.new.expect("it went on"));
        went_on.into_iter().map(one).collect()
    }
}

/// `adapter-13`: more than ten terminals, in the open workspace and in one that nobody looks at,
/// come back without a button being pressed.
#[tokio::test(flavor = "multi_thread")]
async fn every_terminal_comes_back_by_itself() {
    let (place, person) = person_with_claude();
    let (open, other) = (folder(&person, "open"), folder(&person, "other"));
    let mut all = Vec::new();
    let mut expected = Vec::new();
    for (work, name, shells) in [(&open, "a", 5), (&other, "b", 3)] {
        let own = folder(&person, &format!("claude {name}"));
        let mut here = Vec::new();
        for number in 0..shells {
            let name = format!("{name}-shell-{number}");
            here.push(place.shell(work, &name).await);
        }
        let (talked, id) = place.talked(work, &format!("{name}-talked"), &own).await;
        expected.push((format!("{name}-talked"), format!("Resumed {id}")));
        here.push(talked);
        let line = format!(
            "CLAUDE_CONFIG_DIR='{}' claude attach 00ab-{name}",
            own.display()
        );
        let wanted = format!("Attached 00ab-{name} in claude {name}");
        let viewer = format!("{name}-viewer");
        here.push(place.typed(work, &viewer, &line, &wanted).await);
        expected.push((viewer, wanted));
        // The same in the default shell, which is a login shell.
        let login = format!("{name}-login");
        let shell = place.shell_of(work, &login, None, &[]).await;
        let line = format!(
            "CLAUDE_CONFIG_DIR='{}' claude attach 00ef-{name}",
            own.display()
        );
        let wanted = format!("Attached 00ef-{name} in claude {name}");
        place.type_in(&shell, &line, &wanted).await;
        here.push(shell);
        expected.push((login, wanted));
        // Left again: only its shell comes back.
        let left = format!("{name}-left");
        let shell = place
            .typed(work, &left, "claude attach 00cd", "Attached 00cd")
            .await;
        let mut view = place.attach(&shell.id).await;
        view.send_input(b"quit\r").await.unwrap();
        sees(&mut view, "Detached").await;
        here.push(shell);
        place.save(work, &here.iter().collect::<Vec<_>>()).await;
        all.push(here.len());
    }
    assert!(all.iter().sum::<usize>() >= 10);

    // Twice: what went on is known again.
    for _ in 0..2 {
        place.restart();
        for (work, unseen, count) in [(&open, false, all[0]), (&other, true, all[1])] {
            let went_on = place.go_on(work, unseen).await;
            assert_eq!(went_on.len(), count, "{went_on:?}");
            for (name, id) in &went_on {
                if let Some((_, wanted)) = expected.iter().find(|(n, _)| n == name) {
                    sees(&mut place.attach(id).await, wanted).await;
                }
            }
        }
    }
}

/// G-2 holds with a folder of its own too: where another conversation was written to since, the
/// person chooses.
#[tokio::test(flavor = "multi_thread")]
async fn an_uncertain_conversation_in_its_own_folder_waits_for_its_person() {
    let (place, person) = person_with_claude();
    let (work, own) = (folder(&person, "work"), folder(&person, "claude-own"));
    let (shell, id) = place.talked(&work, "typed", &own).await;
    place.save(&work, &[&shell]).await;
    place.run(&["daemon", "stop", "--yes"]);
    let projects = std::fs::read_dir(own.join("projects")).unwrap();
    let records = projects.flatten().next().unwrap().path();
    assert!(records.join(format!("{id}.jsonl")).is_file());
    std::thread::sleep(Duration::from_millis(1100));
    let another = records.join("11111111-2222-4333-8444-555555555555.jsonl");
    std::fs::write(another, "{}").unwrap();
    place.run(&["sessions"]);
    assert_eq!(place.go_on(&work, false).await, Vec::new());
}
