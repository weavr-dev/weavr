//! People of a team write to each other (`conversation-4`), with two services and the relay of
//! `support/relay.rs`; without one the tests are skipped, and say so. No command writes to people
//! yet, so the services are asked as the desktop app asks them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;
#[path = "support/relay.rs"]
mod relay;

use std::path::PathBuf;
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
            .env("WEAVR_RELEASES_URL", "http://127.0.0.1:9")
            .env("WEAVR_NO_COUNT", "1");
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
        match self
            .ask(Request::Talk {
                known: None,
                sealed: false,
            })
            .await
        {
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
        let login = None;
        let send = Request::TalkSend {
            team,
            to,
            login,
            text,
        };
        let sent = self.ask(send).await;
        assert!(!matches!(sent, Response::Error { .. }), "{sent:?}");
    }

    async fn shows(&self, names: &[&str]) {
        let names = names.iter().map(|&n| n.to_owned()).collect();
        let own = Vec::new();
        let saved = self.ask(Request::TalkCommands { names, own }).await;
        assert!(!matches!(saved, Response::Error { .. }), "{saved:?}");
    }

    /// The names of commands that each teammate shows here.
    async fn shown(&self) -> Vec<Vec<String>> {
        match self
            .ask(Request::Talk {
                known: None,
                sealed: false,
            })
            .await
        {
            Response::Talk(list) => {
                let of_each = list.commands.unwrap().into_iter();
                of_each.map(|teammate| teammate.names).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    async fn when_shown(&self, wanted: &[&[&str]]) {
        for _ in 0..150 {
            if self.shown().await == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(self.shown().await, wanted);
    }

    async fn carried(&self) {
        for _ in 0..150 {
            if let Response::Talk(list) = self
                .ask(Request::Talk {
                    known: None,
                    sealed: false,
                })
                .await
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

/// Two people whose computers are linked, and their team.
async fn two_of_a_team(server: &str) -> (Home, Home, String) {
    let deniz = Home::logged_in(server, "deniz");
    let elif = Home::logged_in(server, "elif");
    deniz.ok(&["team", "create", "Shop"]);
    let invite = deniz.ok(&["team", "invite", "@elif", "--json"]);
    let invite: serde_json::Value = serde_json::from_str(&invite).unwrap();
    elif.ok(&["team", "join", invite["code"].as_str().unwrap()]);
    let teams = elif.ask(Request::Teams).await;
    let teams = serde_json::to_value(&teams).unwrap();
    let team = find_id(&teams).unwrap_or_else(|| panic!("{teams}"));
    deniz.carried().await;
    elif.carried().await;
    (deniz, elif, team)
}

/// AC-1 to AC-3: to the room of the team, to one person, and to somebody whose computer is off.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_arrives_also_when_its_reader_was_away() {
    let Some(server) = relay::fresh().await else {
        return;
    };
    let (deniz, elif, team) = two_of_a_team(&server).await;
    let team = team.as_str();

    elif.write(team, None, "Could you look at my pull requests?")
        .await;
    let got = deniz.when(|m| m.len() == 1).await;
    assert_eq!((got[0].login.as_str(), got[0].unread), ("elif", true));
    assert_eq!((got[0].room.as_str(), got[0].mine), (team, false));
    // Once the reader's own service said so.
    let there = |m: &TalkView| m.state == TalkState::Sent && m.waits_for.is_empty();
    let sent = elif.when(|m| m.len() == 1 && there(&m[0])).await;
    assert!(sent[0].mine);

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

/// `conversation-5` AC-4, AC-7: names of commands reach a teammate and nobody else, stay while
/// their owner is away, and go also where the teammate was away.
#[tokio::test(flavor = "multi_thread")]
async fn a_teammate_sees_which_commands_somebody_shows_and_no_longer_shows() {
    let Some(server) = relay::fresh().await else {
        return;
    };
    let (deniz, elif, _) = two_of_a_team(&server).await;
    let mert = Home::logged_in(&server, "mert");
    mert.carried().await;

    elif.shows(&["review", "Ship-It"]).await;
    deniz.when_shown(&[&["review", "Ship-It"]]).await;
    assert!(mert.shown().await.is_empty(), "he is in no team");
    assert!(elif.shown().await.is_empty(), "nobody shows her any");

    elif.ok(&["daemon", "stop", "--yes"]);
    deniz.ok(&["daemon", "stop", "--yes"]);
    deniz.ok(&["sessions"]);
    deniz.when_shown(&[&["review", "Ship-It"]]).await;

    // Now he is away, and she is there again and shows one less.
    deniz.ok(&["daemon", "stop", "--yes"]);
    elif.ok(&["sessions"]);
    elif.shows(&["review"]).await;
    deniz.ok(&["sessions"]);
    deniz.when_shown(&[&["review"]]).await;
    deniz.ok(&["daemon", "stop", "--yes"]);
    elif.shows(&[]).await;
    deniz.ok(&["sessions"]);
    deniz.when_shown(&[]).await;
}

/// Not a test of its own: the test below runs it inside a session.
#[tokio::test]
#[ignore = "run inside a session by the test below"]
async fn shows_a_command_from_inside_a_session() {
    let home = PathBuf::from(std::env::var_os("WEAVR_HOME").unwrap());
    let mut service = connect(&StatePaths::at(&home)).await.unwrap();
    let (names, own) = (Vec::new(), vec!["review".to_owned()]);
    let request = Request::TalkCommands { names, own };
    let said = service.call(request).await.unwrap();
    std::fs::write(home.join("said.part"), format!("{said:?}")).unwrap();
    std::fs::rename(home.join("said.part"), home.join("said.txt")).unwrap();
}

/// `conversation-5` AC-9: which names teammates see is a person's to say.
#[test]
fn a_program_in_a_terminal_cannot_show_commands() {
    let home = Home(tempfile::tempdir().unwrap());
    let this = std::env::current_exe().unwrap();
    home.ok(&[
        "session",
        "start",
        "--",
        this.to_str().unwrap(),
        "shows_a_command_from_inside_a_session",
        "--exact",
        "--ignored",
    ]);
    let file = home.0.path().join("said.txt");
    for _ in 0..300 {
        if file.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let said = std::fs::read_to_string(&file).unwrap();
    assert!(said.contains("refused_from_session"), "{said}");
}

/// A service that stands still, as on a computer that fell asleep: its link stays open and
/// answers nothing. It goes on when this is dropped, also when a test fails: nothing could stop
/// it otherwise.
#[cfg(unix)]
struct Asleep(String);

#[cfg(unix)]
impl Asleep {
    fn new(home: &Home) -> Asleep {
        let file = std::fs::read_to_string(home.0.path().join("daemon.json")).unwrap();
        let file: serde_json::Value = serde_json::from_str(&file).unwrap();
        let asleep = Asleep(file["pid"].as_u64().unwrap().to_string());
        assert!(asleep.signal("STOP"));
        asleep
    }

    fn signal(&self, name: &str) -> bool {
        let done = Command::new("kill").args(["-s", name, &self.0]).status();
        done.is_ok_and(|status| status.success())
    }
}

#[cfg(unix)]
impl Drop for Asleep {
    fn drop(&mut self) {
        self.signal("CONT");
    }
}

/// AC-2 for a computer that fell asleep (#52), at first longer than its link stands, then shorter.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_message_for_a_computer_that_sleeps_arrives_once_and_its_sender_knows() {
    // A silent link is closed after two to three of these.
    const QUIET: &[(&str, &str)] = &[("WEAVR_LINK_PING_SECS", "2")];
    let Some(server) = relay::fresh_with(QUIET).await else {
        return;
    };
    let (deniz, elif, team) = two_of_a_team(&server).await;
    for (i, sleeps_ms) in [9_000, 0].into_iter().enumerate() {
        let text = format!("Could you look at number {i}?");
        let asleep = Asleep::new(&deniz);
        elif.write(&team, None, &text).await;
        let sent = |m: &[TalkView]| m.len() == i + 1 && m[i].state == TalkState::Sent;
        let waits = |m: &[TalkView]| m[i].waits_for.len() == 1;
        let shown = elif.when(sent).await;
        assert!(waits(&shown), "nobody has it yet: {shown:?}");
        tokio::time::sleep(Duration::from_millis(sleeps_ms)).await;
        assert!(waits(&elif.messages().await), "nor now");
        drop(asleep);
        let got = deniz.when(|m| m.len() == i + 1).await;
        assert_eq!(texts(&got)[i], text);
        elif.when(|m| m[i].waits_for.is_empty()).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(deniz.messages().await.len(), i + 1, "each is there once");
    }
}
