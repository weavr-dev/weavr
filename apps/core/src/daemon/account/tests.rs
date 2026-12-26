//! Changing the user (`identity-2`), in the service's own handler with a relay of the test's.
//! What a request from a person needs besides, `person.rs` and its tests say.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::{any, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use weavr_client::StatePaths;
use weavr_session::{RandomIds, SessionRegistry, Store, SystemClock};

use super::*;

const STORE: &str = "WEAVR_CREDENTIAL_FILE";
const GRANT: &str = "grt_4142434445464748494a4b4c";

/// What the relay will say, and what it was told.
struct Said {
    /// To whoever asks whether a login was confirmed.
    confirmed: Value,
    logout: StatusCode,
    asked: usize,
    /// The credentials that logged out.
    left: Vec<String>,
}

struct Computer {
    handler: Arc<DaemonHandler>,
    said: Arc<Mutex<Said>>,
    dir: tempfile::TempDir,
}

/// The credential lies in the user's own secure store unless the environment names a file, and
/// a test may not change its own. So it runs itself once more; `None`: here, and it passed.
async fn elifs_computer(name: &str) -> Option<Computer> {
    let Some(store) = std::env::var_os(STORE).map(PathBuf::from) else {
        let dir = tempfile::tempdir().unwrap();
        let mut again = tokio::process::Command::new(std::env::current_exe().unwrap());
        again.args([&format!("daemon::account::tests::{name}"), "--exact"]);
        let done = again.env(STORE, dir.path().join("credential"));
        let done = done.output().await.unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(done.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return None;
    };
    let said = Arc::new(Mutex::new(Said {
        confirmed: json!({"status": "pending"}),
        logout: StatusCode::NO_CONTENT,
        asked: 0,
        left: Vec::new(),
    }));
    let server = relay(&said).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    let elif = Account {
        server,
        account_id: "acc_elif".into(),
        login: "elif".into(),
        device_id: "dev_1".into(),
        device_name: "Masaustu".into(),
        team: Some("team_1".into()),
    };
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

    let runtime = tokio::runtime::Handle::current();
    let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
    let registry = SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    );
    let handler = DaemonHandler::new(&paths, registry, Arc::default(), &link, runtime);
    assert_eq!(handler.remote_set(true), Response::Saved);
    Some(Computer { handler, said, dir })
}

async fn relay(said: &Arc<Mutex<Said>>) -> String {
    let (polled, told) = (Arc::clone(said), Arc::clone(said));
    let start = || async {
        Json(
            json!({"login_id": "l", "user_code": "AB-12", "interval": 0, "expires_in": 600,
            "verification_uri": "https://github.com/login/device"}),
        )
    };
    let poll = move || async move {
        let mut said = polled.lock().unwrap();
        said.asked += 1;
        Json(said.confirmed.clone())
    };
    let logout = move |headers: HeaderMap| async move {
        let mut said = told.lock().unwrap();
        let bearer = headers["authorization"].to_str().unwrap();
        said.left.push(bearer.replace("Bearer ", ""));
        said.logout
    };
    let routes = Router::new()
        .route("/api/login/start", post(start))
        .route("/api/login/poll", post(poll))
        .route("/api/logout", post(logout))
        // No link comes about.
        .fallback(any(|| async { StatusCode::SERVICE_UNAVAILABLE }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, routes).await });
    address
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
        self.said.lock().unwrap().confirmed = json!({"status": "done", "login": login,
            "account_id": format!("acc_{login}"), "device_id": device,
            "credential": format!("{device} of {login}")});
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
