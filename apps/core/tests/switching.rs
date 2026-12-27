//! Accounts that stay, and switching between them (`identity-3`), with the relay of
//! `support/relay.rs`; without one the tests are skipped, and say so. Adding one
//! takes a browser, so the service is asked for that as the desktop app asks it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;
#[path = "support/relay.rs"]
mod relay;

use std::process::{Command, Output};
use std::time::Duration;

use serde_json::Value;
use weavr_client::{Account, Request, Response, StatePaths, connect};

fn skipped(why: &str) {
    use std::io::Write;
    let test = std::thread::current().name().unwrap_or("?").to_owned();
    // Not eprintln: the test runner keeps that to itself when a test passes.
    let _ = writeln!(std::io::stderr(), "SKIPPED: {test}: {why}");
}

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        let home = Home(tempfile::tempdir().unwrap());
        // With an entry for each login, as the secure store has.
        std::fs::create_dir(home.0.path().join("credentials")).unwrap();
        home
    }

    fn weavr(&self, args: &[&str]) -> Output {
        let mut command = Command::new(cli::cli());
        command
            .args(args)
            .env("WEAVR_HOME", self.0.path())
            .env("WEAVR_CREDENTIAL_FILE", self.0.path().join("credentials"))
            .env("WEAVR_CORE", cli::CORE)
            .env("WEAVR_LANG", "en")
            .env("WEAVR_LINK_TICK_SECS", "1")
            .env("WEAVR_RELEASES_URL", "http://127.0.0.1:9")
            .env("WEAVR_NO_COUNT", "1");
        command.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.weavr(args);
        let why = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{args:?}: {why}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    fn logs_in(&self, server: &str, login: &str) {
        self.ok(&["login", "--server", server, "--dev", login, "--name", login]);
    }

    async fn ask(&self, request: Request) -> Response {
        let paths = StatePaths::at(self.0.path());
        let mut service = connect(&paths).await.unwrap();
        service.call(request).await.unwrap()
    }

    /// The accounts here by name, the active one first, and whether each needs a login.
    async fn accounts(&self) -> Vec<(String, bool)> {
        match self.ask(Request::Accounts).await {
            Response::Accounts { accounts } => {
                assert!(accounts.iter().skip(1).all(|a| !a.active));
                let all = accounts.into_iter();
                all.map(|a| (a.login, a.login_needed)).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    async fn switch(&self, login: &str) -> Response {
        let Response::Accounts { accounts } = self.ask(Request::Accounts).await else {
            panic!("no list")
        };
        let its = accounts.into_iter().find(|a| a.login == login).unwrap();
        self.ask(Request::AccountUse {
            account: its.id,
            end_live: false,
        })
        .await
    }

    async fn adds(&self, server: &str, login: &str) -> (Account, bool) {
        let add = Request::AccountAdd {
            server: server.to_owned(),
            name: "both".into(),
            dev: Some(login.to_owned()),
        };
        let Response::LoginStarted { login, .. } = self.ask(add).await else {
            panic!("no login")
        };
        loop {
            let login = login.clone();
            match self.ask(Request::LoginWait { login }).await {
                Response::LoginWaiting { again_in_ms } => {
                    tokio::time::sleep(Duration::from_millis(again_in_ms)).await;
                }
                other => return logged_in(other),
            }
        }
    }

    /// What `args` shows as soon as it is as `wanted`.
    async fn when(&self, args: &[&str], wanted: impl Fn(&Value) -> bool) -> Value {
        let mut last = Value::Null;
        for _ in 0..150 {
            let out = self.weavr(args);
            last = serde_json::from_slice(&out.stdout).unwrap_or_default();
            if wanted(&last) {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{args:?}: {last}")
    }

    /// Asks elif's terminal without waiting for an answer.
    async fn asks(&self, question: &str) -> String {
        let shared = |list: &Value| {
            let mut all = list.as_array().into_iter().flatten();
            all.any(|s| s["alias"] == "api" && s["state"] != "offline")
        };
        self.when(&["team", "sessions", "--json"], shared).await;
        let out = self.weavr(&["ask", "@elif/api", question, "--timeout", "1"]);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        let mut words = said.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let id = words.find(|w| w.starts_with("req_"));
        id.unwrap_or_else(|| panic!("{said}")).to_owned()
    }

    async fn is(&self, what: &str, id: &str, status: &str) -> Value {
        let args = [what, "show", id, "--json"];
        self.when(&args, |item| item["status"] == status).await
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.weavr(&["daemon", "stop", "--yes"]);
    }
}

fn logged_in(reply: Response) -> (Account, bool) {
    match reply {
        Response::LoggedIn { account, same, .. } => (*account, same),
        other => panic!("{other:?}"),
    }
}

fn joins(whom: &str, by: &Home, on: &Home) {
    let invite = by.json(&["team", "invite", &format!("@{whom}"), "--json"]);
    on.ok(&["team", "join", invite["code"].as_str().unwrap()]);
}

/// AC-1, AC-2 and AC-6: elif and deniz have one computer, and mert asks elif.
#[tokio::test(flavor = "multi_thread")]
async fn two_accounts_take_turns_on_one_computer() {
    let Some(server) = relay::fresh().await else {
        return;
    };
    let (mert, both) = (Home::new(), Home::new());
    mert.logs_in(&server, "mert");
    mert.ok(&["team", "create", "Shop"]);
    both.logs_in(&server, "elif");
    joins("elif", &mert, &both);
    let shell: &[&str] = match cfg!(windows) {
        true => &["cmd.exe", "/d", "/q", "/k"],
        false => &["sh"],
    };
    both.ok(&[&["session", "start", "--name", "api", "--"], shell].concat());
    both.ok(&["grant", "@mert", "api", "--ask", "--yes"]);
    let first = mert.asks("Which port?").await;
    both.is("inbox", &first, "delivered").await;
    let shares = both.ask(Request::SharesHere).await;

    // Another one is added, and elif stays.
    let (deniz, same) = both.adds(&server, "deniz").await;
    assert_eq!((deniz.login.as_str(), same), ("deniz", false));
    let elif = |needs: bool| ("elif".to_owned(), needs);
    assert_eq!(
        both.accounts().await,
        [("deniz".into(), false), elif(false)]
    );
    joins("deniz", &mert, &both);
    assert!(
        both.json(&["inbox", "--json"])
            .as_array()
            .unwrap()
            .is_empty()
    );
    let none = both.ask(Request::SharesHere).await;
    assert_ne!(none, shares);
    assert!(!format!("{none:?}").contains("grt_"), "{none:?}");
    let answer = Request::InboxRelease {
        request_id: first.clone(),
        text: Some("8080".into()),
    };
    assert_eq!(both.ask(answer.clone()).await, Response::NotFound);
    // For a teammate elif's computer is off now.
    let off = |list: &Value| {
        let mut all = list.as_array().into_iter().flatten();
        !all.any(|s| s["alias"] == "api" && s["state"] != "offline")
    };
    mert.when(&["team", "sessions", "--json"], off).await;

    // Back without a login: all of it is there, and works.
    let (account, same) = logged_in(both.switch("elif").await);
    assert_eq!((account.login.as_str(), same), ("elif", false));
    assert_eq!(both.ask(Request::SharesHere).await, shares);
    both.is("inbox", &first, "delivered").await;
    let second = mert.asks("And which host?").await;
    both.is("inbox", &second, "delivered").await;
    let sent = both.ask(answer).await;
    assert!(!matches!(sent, Response::Error { .. }), "{sent:?}");
    let answered = mert.is("conversation", &first, "answered").await;
    assert_eq!(answered["answer"], "8080");

    // A login that confirms one of the two gives the new one back: each has one computer.
    let (again, same) = both.adds(&server, "deniz").await;
    assert_eq!((again.device_id, same), (deniz.device_id, false));
    let (_, same) = both.adds(&server, "deniz").await;
    assert!(same);
    for login in ["deniz", "elif"] {
        logged_in(both.switch(login).await);
        let connected = |list: &Value| list[0]["connected"] == true;
        let list = both.when(&["devices", "--json"], connected).await;
        assert_eq!(list.as_array().unwrap().len(), 1, "{login}: {list}");
    }

    // elif takes this computer off their account from another one: only a login helps then.
    logged_in(both.switch("deniz").await);
    let other = Home::new();
    other.logs_in(&server, "elif");
    let list = other.json(&["devices", "--json"]);
    let ids = list.as_array().unwrap().iter().map(|d| d["id"].as_str());
    let gone = ids.flatten().find(|id| *id == account.device_id).unwrap();
    other.ok(&["devices", "remove", gone, "--yes"]);
    let refused = both.switch("elif").await;
    let needed = Response::Error {
        code: "login_needed".into(),
    };
    assert_eq!(refused, needed);
    assert_eq!(both.accounts().await, [("deniz".into(), false), elif(true)]);
    let (anew, _) = both.adds(&server, "elif").await;
    assert_ne!(anew.device_id, account.device_id);
    assert_eq!(
        both.accounts().await,
        [elif(false), ("deniz".into(), false)]
    );
    // The shares were the earlier computer's.
    assert!(!format!("{:?}", both.ask(Request::SharesHere).await).contains("grt_"));

    // Removing the other one tells the relay, and leaves this one as it is.
    let Response::Accounts { accounts } = both.ask(Request::Accounts).await else {
        panic!("no list")
    };
    let account = accounts[1].id.clone();
    let removed = both.ask(Request::AccountRemove { account }).await;
    assert_eq!(removed, Response::LoggedOut { relay: None });
    assert_eq!(both.accounts().await, [elif(false)]);
    let left = std::fs::read_dir(both.0.path().join("credentials")).unwrap();
    assert_eq!(left.count(), 1);
}

/// AC-16, AC-9: the same with the commands.
#[tokio::test(flavor = "multi_thread")]
async fn the_commands_list_switch_and_log_out_of_all() {
    let Some(server) = relay::fresh().await else {
        return;
    };
    let both = Home::new();
    assert!(both.ok(&["accounts"]).contains("Local use"));
    both.logs_in(&server, "elif");
    both.adds(&server, "deniz").await;
    let listed = || -> Vec<(String, bool)> {
        let list = both.json(&["accounts", "--json"]);
        let all = list.as_array().unwrap().iter();
        all.map(|a| (a["login"].as_str().unwrap().to_owned(), a["active"] == true))
            .collect()
    };
    let (deniz, elif) = ("deniz".to_owned(), "elif".to_owned());
    assert_eq!(listed(), [(deniz.clone(), true), (elif.clone(), false)]);
    let said = both.ok(&["account", "use", "@elif"]);
    assert!(said.contains("@elif"), "{said}");
    assert_eq!(listed(), [(elif, true), (deniz.clone(), false)]);
    assert!(both.ok(&["whoami"]).contains("elif"));

    // Logging out leaves the other one, and says so.
    let said = both.ok(&["logout"]);
    assert!(said.contains("@deniz"), "{said}");
    assert_eq!(listed(), [(deniz, false)]);
    both.ok(&["account", "use", "deniz"]);
    both.adds(&server, "elif").await;
    let out = both.weavr(&["logout", "--all"]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.contains("@deniz") && said.contains("@elif"), "{said}");
    assert!(out.stderr.is_empty(), "the relay was told of both");
    assert!(listed().is_empty());
    let left = std::fs::read_dir(both.0.path().join("credentials")).unwrap();
    assert_eq!(left.count(), 0);
}
