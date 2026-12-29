//! Changing the user (`identity-2`), in the service's own handler with a relay of the test's.
//! What a request from a person needs besides, `person.rs` and its tests say.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};
use weavr_client::StatePaths;
use weavr_session::{CommandSpec, RandomIds, SessionRegistry, Store, SystemClock, TermSize};

use super::super::background;
use super::*;

#[path = "../../../tests/support/login_relay.rs"]
mod login_relay;
use login_relay::{Said, relay};

mod switching;
#[cfg(feature = "lock-messages")]
mod together;
mod told;

const STORE: &str = "WEAVR_CREDENTIAL_FILE";
const GRANT: &str = "grt_4142434445464748494a4b4c";

struct Computer {
    handler: Arc<DaemonHandler>,
    said: Arc<Mutex<Said>>,
    dir: tempfile::TempDir,
}

async fn soon(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..500 {
        if holds() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

/// The credential lies in the user's own secure store unless the environment names a file, and
/// a test may not change its own. So it runs itself once more, and gets the name of that file;
/// `None`: here, and it passed.
async fn alone(name: &str) -> Option<PathBuf> {
    if let Some(store) = std::env::var_os(STORE) {
        return Some(store.into());
    }
    let dir = tempfile::tempdir().unwrap();
    let mut again = tokio::process::Command::new(std::env::current_exe().unwrap());
    again.args([&format!("daemon::account::tests::{name}"), "--exact"]);
    let done = again.env(STORE, dir.path().join("credential"));
    let done = done.output().await.unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    let why = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}{why}");
    assert!(said.contains("1 passed"), "{said}");
    for skipped in why.lines().filter(|line| line.starts_with("SKIPPED")) {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "{skipped}");
    }
    None
}

/// A relay that knows elif's computer, and its address.
async fn elifs_relay() -> (Arc<Mutex<Said>>, String) {
    let elif = json!({"account_id": "acc_elif", "device_id": "dev_1"});
    let said = Arc::new(Mutex::new(Said {
        confirmed: json!({"status": "pending"}),
        logout: StatusCode::NO_CONTENT,
        knows: [("first of elif".to_owned(), elif)].into(),
        ..Said::default()
    }));
    let server = relay(&said).await;
    (said, server)
}

fn account_of(login: &str, device: &str, server: &str) -> Account {
    Account {
        server: server.into(),
        account_id: format!("acc_{login}"),
        login: login.into(),
        device_id: device.into(),
        device_name: "Masaustu".into(),
        team: Some("team_1".into()),
    }
}

/// The service's own handler on what is in this folder.
fn started(paths: &StatePaths) -> Arc<DaemonHandler> {
    let runtime = tokio::runtime::Handle::current();
    let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
    let registry = SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    );
    DaemonHandler::new(paths, registry, Arc::default(), &link, runtime)
}

async fn elifs_computer(name: &str) -> Option<Computer> {
    let store = alone(name).await?;
    let (said, server) = elifs_relay().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    let elif = account_of("elif", "dev_1", &server);
    std::fs::write(&store, "first of elif").unwrap();
    credentials::save(&paths, &elif).unwrap();
    let shares = json!([{"id": GRANT, "grantee": "can", "session_id": "ses_1",
        "capabilities": ["ask"], "unlimited": true}]);
    std::fs::write(weavr_client::grants_file(&paths), shares.to_string()).unwrap();
    let asked = json!({"sent": [], "inbox": [{"request_id": "req_1", "conversation_id": null,
        "grant_id": GRANT, "from": "can", "from_device": "pc", "session_id": "ses_1",
        "alias": "api", "question": "Which port?", "status": "delivered", "draft": null,
        "source": null, "detail": null, "created_ms": 1, "updated_ms": 1}]});
    std::fs::write(paths.root.join("conversations.json"), asked.to_string()).unwrap();

    let handler = started(&paths);
    assert_eq!(handler.remote_set(true), Response::Saved);
    Some(Computer { handler, said, dir })
}

impl Computer {
    /// As requests are handled: on a thread that may wait.
    async fn ask(&self, request: Request) -> Response {
        let handler = Arc::clone(&self.handler);
        let asked = tokio::task::spawn_blocking(move || handler.change_account(request));
        asked.await.unwrap()
    }

    async fn begin(&self, change: bool) -> Response {
        let account = account::load(&self.handler.paths);
        self.ask(Request::LoginStart {
            server: account.map(|a| a.server).unwrap_or_default(),
            name: "Masaustu".into(),
            dev: None,
            replace_removed: true,
            change,
        })
        .await
    }

    /// A change that waits for its person.
    async fn change(&self) -> String {
        match self.begin(true).await {
            Response::LoginStarted { login, .. } => login,
            other => panic!("{other:?}"),
        }
    }

    async fn wait(&self, login: &str) -> Response {
        let login = login.to_owned();
        self.ask(Request::LoginWait { login }).await
    }

    fn confirms(&self, login: &str, device: &str) {
        let account = format!("acc_{login}");
        let credential = format!("{device} of {login}");
        let mut said = self.said.lock().unwrap();
        said.confirmed = json!({"status": "done", "login": login, "account_id": account,
            "device_id": device, "credential": credential});
        let whose = json!({"account_id": account, "device_id": device});
        said.knows.insert(credential, whose);
    }

    fn left(&self) -> Vec<String> {
        self.said.lock().unwrap().left.clone()
    }

    fn here(&self) -> (String, String) {
        let account = account::load(&self.handler.paths).unwrap();
        let credential = credentials::credential(&account).unwrap();
        (account.login, credential)
    }

    /// Everything that is written down here, the credential too.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let files = std::fs::read_dir(self.dir.path()).unwrap();
        let files = files.map(|file| file.unwrap().path());
        let files = files.chain([PathBuf::from(std::env::var_os(STORE).unwrap())]);
        let read = files.map(|f| (f.display().to_string(), std::fs::read(&f).unwrap()));
        let mut all: Vec<_> = read.collect();
        all.sort();
        all
    }

    fn remote_is_on(&self) -> bool {
        match self.handler.remote_status() {
            Response::Remote(status) => status.on,
            other => panic!("{other:?}"),
        }
    }

    fn shares(&self) -> usize {
        crate::grants::local_copy(&self.handler.paths).len()
    }

    fn inbox(&self) -> Vec<Value> {
        match self.handler.conversations.list_inbox() {
            Response::Json { value } => value.as_array().unwrap().clone(),
            other => panic!("{other:?}"),
        }
    }
}

fn logged_in(reply: Response) -> (Account, bool, Option<RelayError>) {
    match reply {
        Response::LoggedIn {
            account,
            same,
            relay,
        } => (*account, same, relay),
        other => panic!("{other:?}"),
    }
}

fn code(reply: &Response) -> &str {
    match reply {
        Response::Error { code } => code,
        other => panic!("not refused: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_1_until_the_confirmation_nothing_changes() {
    let Some(pc) = elifs_computer("ac_1_until_the_confirmation_nothing_changes").await else {
        return;
    };
    let before = pc.files();
    let login = pc.change().await;
    let waiting = pc.wait(&login).await;
    assert!(
        matches!(waiting, Response::LoginWaiting { .. }),
        "{waiting:?}"
    );
    assert_eq!(pc.files(), before);

    tokio::time::sleep(Duration::from_millis(300)).await;
    pc.said.lock().unwrap().confirmed = json!({"status": "failed", "reason": "access_denied"});
    let refused = pc.wait(&login).await;
    let reason = "access_denied".into();
    assert_eq!(refused, Response::LoginRefused { reason });
    assert_eq!(pc.files(), before);
    assert_eq!((pc.left(), pc.remote_is_on()), (Vec::new(), true));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_2_the_other_account_takes_the_place_of_the_first() {
    let Some(pc) = elifs_computer("ac_2_the_other_account_takes_the_place_of_the_first").await
    else {
        return;
    };
    let login = pc.change().await;
    pc.confirms("deniz", "dev_2");
    let (account, same, relay) = logged_in(pc.wait(&login).await);
    assert_eq!(
        (account.login.as_str(), same, relay),
        ("deniz", false, None)
    );
    assert_eq!(account.team, None);
    assert_eq!(pc.here(), ("deniz".into(), "dev_2 of deniz".into()));
    assert_eq!(pc.left(), ["first of elif"]);
    assert_eq!((pc.shares(), pc.remote_is_on()), (0, false));
    // AC-6: elif's question is over, and deniz does not see it.
    assert_eq!(pc.inbox(), Vec::<Value>::new());

    let login = pc.change().await;
    pc.confirms("elif", "dev_3");
    let (account, ..) = logged_in(pc.wait(&login).await);
    assert_eq!(account.login, "elif");
    assert_eq!(pc.left(), ["first of elif", "dev_2 of deniz"]);
    assert_eq!(pc.inbox()[0]["status"], "revoked");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_3_a_relay_that_cannot_be_told_is_named_and_stops_nothing() {
    let name = "ac_3_a_relay_that_cannot_be_told_is_named_and_stops_nothing";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let login = pc.change().await;
    pc.confirms("deniz", "dev_2");
    pc.said.lock().unwrap().logout = StatusCode::INTERNAL_SERVER_ERROR;
    let (account, same, relay) = logged_in(pc.wait(&login).await);
    assert_eq!((account.login.as_str(), same), ("deniz", false));
    assert_eq!(relay, Some(RelayError::Failed(500, "failed".into())));
    assert_eq!(pc.here(), ("deniz".into(), "dev_2 of deniz".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_the_same_account_changes_nothing_and_what_was_made_for_it_goes_back() {
    let name = "ac_4_the_same_account_changes_nothing_and_what_was_made_for_it_goes_back";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let before = pc.files();
    let login = pc.change().await;
    pc.confirms("elif", "dev_2");
    let (account, same, relay) = logged_in(pc.wait(&login).await);
    assert_eq!(
        (account.device_id.as_str(), same, relay),
        ("dev_1", true, None)
    );
    assert_eq!(pc.left(), ["dev_2 of elif"], "not the one in use");
    assert_eq!(pc.files(), before);
    assert!(pc.remote_is_on());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_5_of_two_changes_begun_together_the_second_finds_the_first() {
    let name = "ac_5_of_two_changes_begun_together_the_second_finds_the_first";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let (first, second) = (pc.change().await, pc.change().await);
    pc.confirms("deniz", "dev_2");
    logged_in(pc.wait(&first).await);
    pc.confirms("mert", "dev_3");
    assert_eq!(code(&pc.wait(&second).await), "already_logged_in");
    assert_eq!(pc.here().0, "deniz");
    // Asked, the relay would have made mert's computer already.
    assert_eq!(pc.said.lock().unwrap().asked, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_7_without_the_wish_to_change_an_account_that_works_is_not_replaced() {
    let name = "ac_7_without_the_wish_to_change_an_account_that_works_is_not_replaced";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    assert_eq!(code(&pc.begin(false).await), "already_logged_in");
    assert_eq!(pc.here(), ("elif".into(), "first of elif".into()));
}

/// A keyring that nobody unlocked yet has the login: nothing of it goes, and the link comes by
/// itself once it can be read.
#[tokio::test(flavor = "multi_thread")]
async fn a_login_out_of_reach_is_not_forgotten_and_comes_back_by_itself() {
    let name = "a_login_out_of_reach_is_not_forgotten_and_comes_back_by_itself";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let locked = PathBuf::from(std::env::var_os(STORE).unwrap()).with_extension("locked");
    let first = pc.change().await;
    std::fs::write(&locked, "").unwrap();
    let begun = std::time::Instant::now();
    background::start(&pc.handler);
    assert!(begun.elapsed() < Duration::from_secs(1), "nobody waits");
    let missing = || pc.handler.link.state() == LinkState::CredentialMissing;
    soon("said", missing).await;
    for change in [false, true] {
        assert_eq!(code(&pc.begin(change).await), "keyring_locked");
    }
    pc.confirms("deniz", "dev_2");
    assert_eq!(code(&pc.wait(&first).await), "keyring_locked");
    std::fs::remove_file(&locked).unwrap();
    assert_eq!(pc.here(), ("elif".into(), "first of elif".into()));
    assert!(weavr_client::grants_file(&pc.handler.paths).exists());
    soon("a link", || !missing()).await;
}

/// `identity-3`: the relay made it for elif's computer, and deniz is here when it says so.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_a_grant_made_for_an_account_that_left_is_not_kept_for_the_next() {
    let name = "ac_8_a_grant_made_for_an_account_that_left_is_not_kept_for_the_next";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let paths = &pc.handler.paths;
    let asked = crate::grants::NewGrant {
        grantee: Some("can".into()),
        scope: weavr_policy::Scope::Session("ses_1".into()),
        workspace: None,
        alias: "api".into(),
        capabilities: vec![weavr_policy::Capability::Ask],
        length: weavr_policy::Length::Unlimited,
        mode: weavr_policy::ApprovalMode::Manual,
        team: None,
    };
    let made = |by: &Account| {
        let reply = json!({"id": "grt_5152535455565758595a5b5c", "team_id": "team_1"});
        crate::grants::keep_made(paths, by, &asked, reply)
    };
    let elif = account::load(paths).unwrap();
    assert!(made(&elif).is_ok());
    assert_eq!(pc.shares(), 2);
    let login = pc.change().await;
    pc.confirms("deniz", "dev_2");
    logged_in(pc.wait(&login).await);
    let refused = made(&elif).err();
    assert_eq!(refused, Some(refusal("server:unauthenticated")));
    assert_eq!(pc.shares(), 0);
    assert!(made(&account::load(paths).unwrap()).is_ok());
    assert_eq!(pc.shares(), 1);
}

/// `identity-3`: a message that came for elif is written down as elif's, also when elif leaves in
/// that moment.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_what_still_arrives_is_the_account_s_that_it_came_for() {
    let name = "ac_8_what_still_arrives_is_the_account_s_that_it_came_for";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let login = pc.change().await;
    pc.confirms("deniz", "dev_2");
    let (arrives, came) = tokio::sync::oneshot::channel();
    let (paths, seen) = (pc.handler.paths.clone(), Arc::new(Mutex::new(None)));
    let sees = Arc::clone(&seen);
    pc.handler.link.works_on(move || {
        arrives.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        *sees.lock().unwrap() = account::load(&paths).map(|a| a.login);
    });
    came.await.unwrap();
    logged_in(pc.wait(&login).await);
    assert_eq!(seen.lock().unwrap().as_deref(), Some("elif"));
    assert_eq!(pc.here().0, "deniz");
}

/// `identity-3`: over real links, one after the other. The relay brings each a message that names
/// the login it is for.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_each_account_has_a_link_of_its_own() {
    let Some(pc) = elifs_computer("ac_8_each_account_has_a_link_of_its_own").await else {
        return;
    };
    background::start(&pc.handler);
    let messages = || match pc.handler.talk.list(None) {
        Response::Talk(list) => {
            let all = list.messages.unwrap().into_iter();
            all.map(|m| m.text).collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    let links = |what: &str| {
        let said = pc.said.lock().unwrap();
        let of = said.links.iter().filter(|(_, is)| is == what);
        of.map(|(whose, _)| whose.clone()).collect::<Vec<_>>()
    };
    let soon = async |holds: &dyn Fn() -> bool| {
        for _ in 0..500 {
            if holds() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{:?} {:?}", messages(), pc.said.lock().unwrap().links);
    };
    let (elif, deniz) = ("first of elif", "dev_2 of deniz");
    soon(&|| messages() == [elif] && links("receipt") == [elif]).await;
    soon(&|| links("sessions").contains(&elif.into())).await;

    let login = pc.change().await;
    pc.confirms("deniz", "dev_2");
    logged_in(pc.wait(&login).await);
    soon(&|| messages() == [deniz] && links("receipt") == [elif, deniz]).await;
    soon(&|| links("ends") == [elif]).await;
    // Another surface asks for it anew: the same account, linked once.
    let again = Arc::clone(&pc.handler);
    let reload = move || again.person_request(Request::ReloadAccount);
    let reply = tokio::task::spawn_blocking(reload).await.unwrap();
    assert!(matches!(reply, Response::Link { .. }), "{reply:?}");
    soon(&|| links("opens") == [elif, deniz, deniz] && links("ends") == [elif, deniz]).await;
    assert_eq!(
        (messages(), pc.here().0),
        (vec![deniz.into()], "deniz".into())
    );

    assert_eq!(
        pc.ask(Request::Logout).await,
        Response::LoggedOut { relay: None }
    );
    soon(&|| links("ends") == [elif, deniz, deniz]).await;
    assert_eq!(pc.handler.link.state(), LinkState::Local);
    assert_eq!(links("opens").len(), 3);
}

/// `identity-3`: the list of what elif shares is not told as deniz's.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_what_an_account_shares_is_told_over_its_own_link() {
    let name = "ac_8_what_an_account_shares_is_told_over_its_own_link";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    for (account, told) in [("acc_deniz", 0), ("acc_elif", 1)] {
        let mut link = pc.handler.link.stand_in(account);
        pc.handler.tell_shares(true);
        let left = std::iter::from_fn(|| link.try_recv().ok()).count();
        assert_eq!(left, told, "{account}");
    }
}

/// `identity-3`: the end of an account waits for a login that is just being confirmed.
#[tokio::test(flavor = "multi_thread")]
async fn a_logout_waits_for_a_login_that_ends_in_that_moment() {
    let name = "a_logout_waits_for_a_login_that_ends_in_that_moment";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let confirming = pc.handler.logins.alone().await;
    let out = pc.ask(Request::Logout);
    tokio::pin!(out);
    let early = tokio::time::timeout(Duration::from_millis(500), &mut out).await;
    assert!(early.is_err(), "{early:?}");
    assert_eq!(pc.here().0, "elif");
    drop(confirming);
    assert_eq!(out.await, Response::LoggedOut { relay: None });
    assert!(account::load(&pc.handler.paths).is_none());
}

/// U-6: somebody logged out meanwhile, in another window.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_with_no_account_left_is_a_login_like_any_other() {
    let name = "a_change_with_no_account_left_is_a_login_like_any_other";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let login = pc.change().await;
    let out = pc.ask(Request::Logout).await;
    assert_eq!(out, Response::LoggedOut { relay: None });
    pc.confirms("elif", "dev_2");
    let (account, same, _) = logged_in(pc.wait(&login).await);
    assert_eq!((account.device_id.as_str(), same), ("dev_2", false));
    assert_eq!(pc.left(), ["first of elif"]);
}
