//! `session-21` on the system that servers have: the command that `ssh` gets is run there by a real
//! shell. A script stands in for `ssh` and for the other computer.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use cli::cli;
use weavr_client::{AttachEvent, Request, Response, ServerView, StatePaths};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(cli());
        let credential = self.0.path().join("credential.test");
        command.args(args).env("WEAVR_HOME", self.0.path());
        command.env("WEAVR_CREDENTIAL_FILE", credential);
        command.env("WEAVR_CORE", cli::CORE);
        command.env("WEAVR_NO_COUNT", "1").env("WEAVR_LANG", "en");
        command
    }

    fn ok(&self, args: &[&str]) {
        let done = self.command(args).output().unwrap();
        assert!(done.status.success(), "{done:?}");
    }

    async fn call(&self, request: Request) -> Response {
        let paths = StatePaths::at(self.0.path());
        let mut conn = weavr_client::connect(&paths).await.unwrap();
        conn.call(request).await.unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.command(&["daemon", "stop", "--yes"]).output();
    }
}

/// Another program writes it: Linux starts nothing that is open for writing, and a test beside this
/// one may take the open file along.
fn write_program(file: &Path, script: &str) {
    let line = "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"";
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", line, "sh"])
        .arg(format!("#!/bin/sh\n{script}\n"));
    assert!(command.arg(file).status().unwrap().success());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_of_a_linux_server_is_listed_shown_and_typed_in() {
    let (here, there) = (Home::new(), Home::new());
    there.ok(&["sessions"]);
    let start = Request::StartSession {
        alias: Some("uzak".into()),
        program: Some("/bin/sh".into()),
        args: Vec::new(),
        cwd: there.0.path().into(),
        cols: 80,
        rows: 24,
    };
    assert!(matches!(there.call(start).await, Response::Session { .. }));

    let ssh = here.0.path().join("ssh");
    let folder = Path::new(&cli()).parent().unwrap().display().to_string();
    // As the server there does it: the shell of the person gets the last argument as one line.
    let script = format!(
        "echo 'Hoş geldin'\nfor last; do :; done\nWEAVR_HOME='{}' PATH=\"{folder}:$PATH\" \
         exec env -u WEAVR_IN_SESSION -u WEAVR_SPAWNED_DAEMON /bin/sh -c \"$last\"",
        there.0.path().display()
    );
    write_program(&ssh, &script);
    let service = here.command(&["sessions"]).env("WEAVR_SSH", &ssh).output();
    assert!(service.unwrap().status.success());
    let set = Request::ServerSet {
        name: "web".into(),
        on: true,
    };
    here.call(set).await;
    let ends = Instant::now() + Duration::from_secs(40);
    let seen: ServerView = loop {
        let Response::Servers { mut servers } = here.call(Request::Servers).await else {
            panic!("no list");
        };
        let one = servers.remove(0);
        assert_eq!(one.trouble, None);
        if one.here {
            break one;
        }
        assert!(Instant::now() < ends, "{one:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(seen.sessions[0].alias, "uzak");

    let show = Request::ServerShow {
        name: "web".into(),
        session: Some(seen.sessions[0].id.clone()),
        cwd: None,
        cols: 80,
        rows: 24,
    };
    let reply = here.call(show).await;
    let Response::Session { session } = reply else {
        panic!("{reply:?}");
    };
    let paths = StatePaths::at(here.0.path());
    let conn = weavr_client::connect(&paths).await.unwrap();
    let mut view = conn.attach(&session.id, 80, 24).await.unwrap();
    let sees = async {
        let (mut all, mut typed) = (String::new(), false);
        while !all.contains("42uzak") {
            match view.next_event().await.unwrap() {
                AttachEvent::Snapshot(b) | AttachEvent::Output(b) => {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
                AttachEvent::Ended { .. } => panic!("it ended: {all}"),
                AttachEvent::Resized { .. } => {}
            }
            if !typed && (all.contains('$') || all.contains('#')) {
                typed = true;
                view.send_input(b"echo $((40+2))uzak\r").await.unwrap();
            }
        }
    };
    let done = tokio::time::timeout(Duration::from_secs(30), sees).await;
    done.expect("its answer");
}
