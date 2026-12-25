//! People of a team write to each other (`conversation-4`), with two services and the relay of
//! `support/relay.rs`; without one the tests are skipped, and say so. No command writes to people
//! yet, so the services are asked as the desktop app asks them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;
#[path = "support/relay.rs"]
mod relay;

use std::process::{Command, Output};
use std::time::Duration;

use weavr_client::{Request, Response, StatePaths, TalkState, TalkView, connect};

fn skipped(why: &str) {
    use std::io::Write;
    let test = std::thread::current().name().unwrap_or("?").to_owned();
    // Not eprintln: the test runner keeps that to itself when a test passes.
    let _ = writeln!(std::io::stderr(), "SKIPPED: {test}: {why}");
}

struct Home(tempfile::TempDir);

impl Home {
    fn weavr(&self, args: &[&str]) -> Output {
        let mut command = Command::new(cli::cli());
        command
            .args(args)
            .env("WEAVR_HOME", self.0.path())
            .env(
                "WEAVR_CREDENTIAL_FILE",
                self.0.path().join("credential.test"),
            )
            .env("WEAVR_CORE", cli::CORE)
            .env("WEAVR_LANG", "en")
            .env("WEAVR_LINK_TICK_SECS", "1")
            .env("WEAVR_RELEASES_URL", "http://127.0.0.1:9");
        command.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.weavr(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn logged_in(server: &str, account: &str) -> Home {
        let home = Home(tempfile::tempdir().unwrap());
        home.ok(&[
            "login", "--server", server, "--dev", account, "--name", account,
        ]);
        home
    }

    async fn ask(&self, request: Request) -> Response {
        let paths = StatePaths::at(self.0.path());
        let mut service = connect(&paths).await.unwrap();
        service.call(request).await.unwrap()
    }

    async fn messages(&self) -> Vec<TalkView> {
        match self.ask(Request::Talk { known: None }).await {
            Response::Talk(list) => list.messages.unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// The messages as soon as they are as `wanted`.
    async fn when(&self, wanted: impl Fn(&[TalkView]) -> bool) -> Vec<TalkView> {
        for _ in 0..150 {
            let there = self.messages().await;
            if wanted(&there) {
                return there;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{:?}", self.messages().await)
    }

    async fn write(&self, team: &str, to: Option<&str>, text: &str) {
        let (team, to, text) = (team.to_owned(), to.map(str::to_owned), text.to_owned());
        let sent = self.ask(Request::TalkSend { team, to, text }).await;
        assert!(!matches!(sent, Response::Error { .. }), "{sent:?}");
    }

    async fn carried(&self) {
        for _ in 0..150 {
            if let Response::Talk(list) = self.ask(Request::Talk { known: None }).await
                && list.carried == Some(true)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("the relay carries no messages")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.weavr(&["daemon", "stop", "--yes"]);
    }
}

fn texts(messages: &[TalkView]) -> Vec<&str> {
    messages.iter().map(|m| m.text.as_str()).collect()
}

/// The id of the only team in an answer.
fn find_id(answer: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    match answer {
        Value::String(text) if text.starts_with("team_") => Some(text.clone()),
        Value::Array(list) => list.iter().find_map(find_id),
        Value::Object(parts) => parts.values().find_map(find_id),
        _ => None,
    }
}

/// AC-1 to AC-3: to the room of the team, to one person, and to somebody whose computer is off.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_arrives_also_when_its_reader_was_away() {
    let Some(server) = relay::fresh().await else {
        return;
    };
    let deniz = Home::logged_in(&server, "deniz");
    let elif = Home::logged_in(&server, "elif");
    deniz.ok(&["team", "create", "Shop"]);
    let invite = deniz.ok(&["team", "invite", "@elif", "--json"]);
    let invite: serde_json::Value = serde_json::from_str(&invite).unwrap();
    elif.ok(&["team", "join", invite["code"].as_str().unwrap()]);
    let teams = elif.ask(Request::Teams).await;
    let teams = serde_json::to_value(&teams).unwrap();
    let team = find_id(&teams).unwrap_or_else(|| panic!("{teams}"));
    let team = team.as_str();
    deniz.carried().await;
    elif.carried().await;

    elif.write(team, None, "Could you look at my pull requests?")
        .await;
    let got = deniz.when(|m| m.len() == 1).await;
    assert_eq!((got[0].login.as_str(), got[0].unread), ("elif", true));
    assert_eq!((got[0].room.as_str(), got[0].mine), (team, false));
    let sent = elif
        .when(|m| m.len() == 1 && m[0].state == TalkState::Sent)
        .await;
    assert!(sent[0].mine && sent[0].waits_for.is_empty(), "{sent:?}");

    deniz.write(team, None, "Yes").await;
    let answer = elif.when(|m| m.len() == 2).await;
    assert_eq!(
        texts(&answer),
        ["Could you look at my pull requests?", "Yes"]
    );
    // His computer goes off, and the next one waits.
    deniz.ok(&["daemon", "stop", "--yes"]);
    elif.write(team, None, "And this one").await;
    let waits = elif
        .when(|m| m.len() == 3 && !m[2].waits_for.is_empty())
        .await;
    assert_eq!(waits[2].waits_for.len(), 1);
    // Any command starts the service again.
    deniz.ok(&["sessions"]);
    let all = deniz.when(|m| m.len() == 3).await;
    assert_eq!(texts(&all)[2], "And this one");
    elif.when(|m| m[2].waits_for.is_empty()).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(deniz.messages().await.len(), 3, "each is there once");
}
