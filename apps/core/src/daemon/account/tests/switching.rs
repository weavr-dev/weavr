//! Accounts that stay, and switching between them (`identity-3`): elif's computer, on which deniz
//! and mert were before. Each has a share, a paired browser and a question of their own.

use std::path::Path;

use weavr_client::{AccountView, Held, now_ms};
use weavr_policy::{ApprovalMode, Capability, Length, Scope};
use weavr_protocol::remote::ByeReason;

use super::*;
use crate::files::trouble::{self, Trouble};
use crate::grants::{self, NewGrant};
use crate::remote_access::access::{Ticket, tests::call};
use crate::remote_access::store::{Owner, Store as Paired};

#[cfg(feature = "lock-messages")]
mod keys;

const TAKEN: &str = "grt_9192939495969798999a9b9c";
/// Those who are here, each with the computer's id for them and their share.
const ALL: [(&str, &str, &str); 3] = [
    ("mert", "dev_3", "grt_7172737475767778797a7b7c"),
    ("deniz", "dev_2", "grt_6162636465666768696a6b6c"),
    ("elif", "dev_1", GRANT),
];

fn asked(capabilities: &[Capability], length: Length) -> NewGrant {
    NewGrant {
        grantee: Some("can".into()),
        scope: Scope::Session("ses_1".into()),
        workspace: None,
        alias: "api".into(),
        capabilities: capabilities.to_vec(),
        length,
        mode: ApprovalMode::Manual,
        team: None,
    }
}

/// The relay made it for `owner`, whoever is active when it says so.
fn made(paths: &StatePaths, owner: &Account, id: &str, asked: &NewGrant) -> Option<Held> {
    let reply = json!({"id": id, "team_id": "team_1"});
    grants::keep_made(paths, owner, asked, reply)
        .ok()
        .map(|made| made.held)
}

/// Everything that one account has here.
#[derive(Debug, PartialEq, Eq)]
struct Has {
    login: String,
    shares: Vec<String>,
    browsers: Vec<String>,
    questions: Vec<(String, String)>,
}

fn all_of(login: &str) -> Has {
    let known = ALL.iter().find(|(name, ..)| *name == login);
    let its = |text: String| known.iter().map(|_| text.clone()).collect();
    Has {
        login: login.into(),
        shares: known.iter().map(|(_, _, id)| (*id).to_owned()).collect(),
        browsers: its(format!("Chrome of {login}")),
        questions: known
            .iter()
            .map(|_| (format!("req_{login}"), "delivered".into()))
            .collect(),
    }
}

fn cut(browser: &Ticket) -> Option<ByeReason> {
    *browser.cut().borrow()
}

/// With an entry for each login, as the secure store has.
async fn store(name: &str) -> Option<PathBuf> {
    alone(&format!("switching::{name}")).await
}

fn empty(store: &Path) {
    let _ = std::fs::remove_dir_all(store);
    std::fs::create_dir_all(store).unwrap();
}

impl Computer {
    async fn new(store: &Path) -> Computer {
        let (said, server) = elifs_relay().await;
        Computer::at(store, said, &server)
    }

    fn at(store: &Path, said: Arc<Mutex<Said>>, server: &str) -> Computer {
        empty(store);
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let mut asked_of = Vec::new();
        for (n, (login, device, share)) in (1..).zip(ALL) {
            let account = account_of(login, device, server);
            let credential = format!("{device} of {login}");
            credentials::keep(&paths, &account, &credential).unwrap();
            credentials::switch(&paths, &kept::id(&account), false).unwrap();
            for id in [share, TAKEN] {
                made(
                    &paths,
                    &account,
                    id,
                    &asked(&[Capability::Ask], Length::Unlimited),
                );
            }
            grants::forget(&paths, TAKEN);
            let mut paired = Paired::load(&paths, Some(Owner::of(&account)), now_ms());
            paired
                .add([n; 32], &format!("Chrome of {login}"), now_ms())
                .unwrap();
            credentials::remote_key(&account).unwrap();
            let whose = json!({"account_id": account.account_id, "device_id": device});
            said.lock().unwrap().knows.insert(credential, whose);
            asked_of.push(json!({"account": account.account_id, "sent": [], "inbox": [
                {"request_id": format!("req_{login}"), "conversation_id": null, "grant_id": share,
                "from": "can", "from_device": "pc", "session_id": "ses_1", "alias": "api",
                "question": "Which port?", "status": "delivered", "draft": null, "source": null,
                "detail": null, "created_ms": 1, "updated_ms": 1}]}));
        }
        let mut here = asked_of.pop().unwrap();
        here["others"] = json!(asked_of);
        std::fs::write(paths.root.join("conversations.json"), here.to_string()).unwrap();
        let handler = started(&paths);
        assert_eq!(handler.remote_set(true), Response::Saved);
        let pc = Computer { handler, said, dir };
        assert_eq!(pc.has(), all_of("elif"));
        pc
    }

    fn server(&self) -> String {
        account::load(&self.handler.paths).unwrap().server
    }

    /// The service stops, and begins again.
    fn starts_again(self) -> Computer {
        let Computer { handler, said, dir } = self;
        let paths = handler.paths.clone();
        drop(handler);
        let handler = started(&paths);
        Computer { handler, said, dir }
    }

    fn has(&self) -> Has {
        let shares = grants::local_copy(&self.handler.paths).into_iter();
        let browsers = self.handler.remote.browsers().into_iter();
        let text = |v: &Value, key: &str| v[key].as_str().unwrap().to_owned();
        let questions = self.inbox().into_iter();
        Has {
            login: account::load(&self.handler.paths).unwrap().login,
            shares: shares.map(|g| g.id).collect(),
            browsers: browsers.map(|b| b.label).collect(),
            questions: questions
                .map(|q| (text(&q, "request_id"), text(&q, "status")))
                .collect(),
        }
    }

    /// Their names, the active one first; `!` after one that needs a login.
    async fn names(&self) -> Vec<String> {
        let Response::Accounts { accounts } = self.ask(Request::Accounts).await else {
            panic!("no list")
        };
        assert!(accounts.iter().skip(1).all(|a| !a.active));
        let mark = |a: AccountView| format!("{}{}", a.login, if a.login_needed { "!" } else { "" });
        accounts.into_iter().map(mark).collect()
    }

    async fn id(&self, login: &str) -> String {
        let Response::Accounts { accounts } = self.ask(Request::Accounts).await else {
            panic!("no list")
        };
        let its = accounts.into_iter().find(|a| a.login == login);
        its.unwrap_or_else(|| panic!("{login}")).id
    }

    async fn switch(&self, login: &str) -> Response {
        let account = self.id(login).await;
        self.ask(Request::AccountUse {
            account,
            end_live: false,
        })
        .await
    }

    async fn turns_to(&self, login: &str) {
        let (account, same, relay) = logged_in(self.switch(login).await);
        assert_eq!((account.login.as_str(), same, relay), (login, false, None));
        assert_eq!(self.has(), all_of(login));
        assert!(!self.remote_is_on());
    }

    /// Its person agreed that what is live ends.
    async fn ends_live_for(&self, login: &str) -> Response {
        let account = self.id(login).await;
        let end_live = true;
        self.ask(Request::AccountUse { account, end_live }).await
    }

    async fn remove(&self, login: &str) -> Response {
        let account = self.id(login).await;
        self.ask(Request::AccountRemove { account }).await
    }

    async fn adds(&self, server: &str) -> Response {
        self.ask(Request::AccountAdd {
            server: server.into(),
            name: "Masaustu".into(),
            dev: None,
        })
        .await
    }

    /// Adds whom the relay confirms: `login`, as `device`.
    async fn added(&self, login: &str, device: &str) -> Response {
        let Response::LoginStarted { login: id, .. } = self.adds(&self.server()).await else {
            panic!("no login")
        };
        self.confirms(login, device);
        self.wait(&id).await
    }

    /// The answers of the secure store's stand-in: the names of its entries.
    fn entries(store: &Path) -> Vec<String> {
        let files = std::fs::read_dir(store).unwrap();
        let name = |f: std::io::Result<std::fs::DirEntry>| {
            let name = f.unwrap().file_name().into_string().unwrap();
            name[name.find("dev_").unwrap()..].to_owned()
        };
        let mut all: Vec<_> = files.map(name).collect();
        all.sort();
        all
    }

    /// Every file of the service, by its name.
    fn state(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut folders = vec![self.dir.path().to_owned()];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => files.push((path.clone(), std::fs::read(&path).unwrap())),
                }
            }
        }
        files.sort();
        files
    }

    /// elif's own browser connects.
    fn is_reached(&self) -> Ticket {
        let ticket = self.handler.remote.admit(&call()).unwrap();
        assert_eq!(ticket.proved(&[3; 32]), Ok(()));
        ticket
    }
}

/// Every step of a switch and of adding, once as one that fails while the service runs on, and
/// once as the last moment before a stop.
#[tokio::test(flavor = "multi_thread")]
async fn ac_7_an_error_at_any_write_leaves_one_complete_account() {
    let name = "ac_7_an_error_at_any_write_leaves_one_complete_account";
    let Some(store) = store(name).await else {
        return;
    };
    let (said, server) = elifs_relay().await;
    let kinds: [fn(usize) -> Trouble; 2] = [Trouble::At, Trouble::From];
    for (adds, kind) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
        for n in 0.. {
            let pc = Computer::at(&store, Arc::clone(&said), &server);
            let (to, before) = if adds { ("can", 0) } else { ("deniz", 1) };
            let id = match before {
                1 => pc.id(to).await,
                _ => match pc.adds(&server).await {
                    Response::LoginStarted { login, .. } => login,
                    other => panic!("{other:?}"),
                },
            };
            pc.confirms("can", "dev_9");
            let request = match adds {
                true => Request::LoginWait { login: id },
                false => Request::AccountUse {
                    account: id,
                    end_live: false,
                },
            };
            let trouble = kinds[kind](n);
            trouble::expect(Some(trouble));
            let reply = pc.ask(request).await;
            let steps = trouble::expect(None);
            let at = format!("{trouble:?} of {steps}, adds={adds}: {reply:?}");
            let active = match &reply {
                Response::LoggedIn { .. } => to,
                Response::Error { .. } => "elif",
                _ => panic!("{at}"),
            };

            // The service that runs on: none of another's, and soon all of its own.
            let now = pc.has();
            assert_eq!(now.login, active, "{at}");
            let its = all_of(active);
            assert!(now.shares.iter().all(|id| its.shares.contains(id)), "{at}");
            if trouble == Trouble::At(n) {
                // What came to nothing was put back at once.
                assert!(active != "elif" || now == its, "{at}: {now:?}");
                pc.handler.finish_switch();
                assert_eq!(pc.has(), its, "{at}");
            }
            // The next start.
            let pc = pc.starts_again();
            assert_eq!(pc.has(), its, "{at}");
            assert!(!pc.remote_is_on() || active == "elif", "{at}");
            // Nobody is lost, once written down, and each still has their own.
            let mut there = pc.names().await;
            there.sort();
            let known = |login: &str| there.iter().any(|l| l == login);
            assert!(
                ALL.iter().all(|(login, ..)| known(login)),
                "{at}: {there:?}"
            );
            assert!(known("can") || active != "can", "{at}: {there:?}");
            for login in there.iter().filter(|l| *l != active) {
                let reply = pc.switch(login).await;
                // Only a stop between the two leaves a record without a credential.
                let half = login == "can" && matches!(trouble, Trouble::From(_));
                if half && matches!(&reply, Response::Error { code } if code == "login_needed") {
                    continue;
                }
                assert!(
                    matches!(reply, Response::LoggedIn { .. }),
                    "{at}: {reply:?}"
                );
                assert_eq!(pc.has(), all_of(login), "{at}");
            }
            if steps <= n {
                assert!(n > 5, "{at}");
                break;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_1_there_and_back_needs_no_login() {
    let Some(store) = store("ac_1_there_and_back_needs_no_login").await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let elif = account::load(&pc.handler.paths).unwrap();
    let key = || credentials::remote_key(&elif).unwrap().public().to_owned();
    let before = key();
    assert_eq!(pc.names().await, ["elif", "deniz", "mert"]);
    pc.turns_to("deniz").await;
    assert_eq!(pc.names().await, ["deniz", "elif", "mert"]);
    pc.turns_to("mert").await;
    pc.turns_to("elif").await;
    assert_eq!(account::load(&pc.handler.paths).unwrap(), elif);
    assert_eq!(key(), before);
    let asked = pc.said.lock().unwrap().asked;
    assert_eq!((asked, pc.left().len()), (0, 0));
    // Pressed twice, or in two windows.
    let (account, same, _) = logged_in(pc.switch("elif").await);
    assert_eq!((account, same), (elif, true));
    let account = "0".repeat(24);
    let end_live = false;
    let reply = pc.ask(Request::AccountUse { account, end_live }).await;
    assert_eq!(code(&reply), "account_not_found");
}

/// A terminal that runs until this is dropped.
struct Terminal(Arc<DaemonHandler>, String);

impl Terminal {
    fn new(handler: &Arc<DaemonHandler>) -> Terminal {
        let spec = CommandSpec {
            program: None,
            args: Vec::new(),
            cwd: std::env::temp_dir(),
        };
        match handler.start_session(None, spec, TermSize { cols: 80, rows: 24 }) {
            Response::Session { session } => Terminal(Arc::clone(handler), session.id),
            other => panic!("{other:?}"),
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        for session in self.0.registry.list() {
            let _ = self.0.registry.terminate(&session.id);
        }
    }
}

/// What left over this link since it was last looked at.
fn left_over(link: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<Value> {
    std::iter::from_fn(|| link.try_recv().ok())
        .map(|text| serde_json::from_str(&text).unwrap())
        .collect()
}

/// WR-SEC-01: what is elif's stands still while deniz is here.
#[tokio::test(flavor = "multi_thread")]
async fn ac_2_nothing_of_an_account_that_is_not_active_is_in_force() {
    let name = "ac_2_nothing_of_an_account_that_is_not_active_is_in_force";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let h = Arc::clone(&pc.handler);
    let terminal = Terminal::new(&h);
    let elif = account::load(&h.paths).unwrap();
    let of_the_terminal = NewGrant {
        scope: Scope::Session(terminal.1.clone()),
        ..asked(&[Capability::Ask], Length::Unlimited)
    };
    made(&h.paths, &elif, TAKEN, &of_the_terminal).unwrap();
    let _ = h.talk.send("team_1", None, "from elif");
    pc.turns_to("deniz").await;
    h.link.close().await;
    let mut link = h.link.stand_in("acc_deniz");
    h.talk.linked(&[weavr_protocol::TALK.into()]);
    h.talk.turn();

    // Two questions that deniz's relay brings: one names elif's share, one deniz's own.
    let question = |id: &str, share: &str| -> weavr_protocol::Envelope {
        serde_json::from_value(
            json!({"version": 1, "type": "question", "message_id": "msg_1",
            "request_id": id, "grant_id": share, "target_session_id": "ses_1",
            "sent_at": "2026-12-26T09:15:00Z",
            "body": {"text": "Which port?", "from": {"login": "can", "device": "pc"}}}),
        )
        .unwrap()
    };
    let there: Vec<crate::ipc::SessionView> = serde_json::from_value(json!([{"id": "ses_1",
        "alias": "api", "workspace": "shop", "state": "running", "started_at_ms": 1,
        "exit_code": null}]))
    .unwrap();
    let questions = [question("req_a", GRANT), question("req_b", ALL[1].2)];
    let handler = Arc::clone(&h);
    let answers = move || {
        for question in questions {
            handler.conversations.on_envelope(question, &there);
        }
        handler.conversations.end_ungranted();
        [
            handler.conversations.accept("req_elif"),
            handler.conversations.decline("req_elif", false),
            handler
                .conversations
                .release("req_elif", Some("8080".into())),
        ]
    };
    let answers = tokio::task::spawn_blocking(answers).await.unwrap();
    assert_eq!(answers, [const { Response::NotFound }; 3]);
    let mut now = pc.has().questions;
    now.sort();
    let is = |id: &str, status: &str| (id.to_owned(), status.to_owned());
    let expected = [
        is("req_a", "revoked"),
        is("req_b", "delivered"),
        is("req_deniz", "delivered"),
    ];
    assert_eq!(now, expected);
    h.tell_shares(true);
    let left = left_over(&mut link);
    let kinds: Vec<_> = left.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["decline", "receipt", "sessions"], "{left:?}");
    assert_eq!(left[0]["request_id"], "req_a");
    assert_eq!(left[2]["body"]["sessions"], json!([]));

    // Back with elif it is there as it was, and goes over that link.
    logged_in(pc.switch("elif").await);
    let mut its = all_of("elif");
    its.shares.push(TAKEN.into());
    assert_eq!(pc.has(), its);
    h.link.close().await;
    let mut link = h.link.stand_in("acc_elif");
    // As each link begins.
    #[cfg(feature = "lock-messages")]
    h.team_keys.begins(&account::load(&h.paths).unwrap());
    h.talk.linked(&[weavr_protocol::TALK.into()]);
    h.tell_shares(true);
    let left = left_over(&mut link);
    let kinds: Vec<_> = left.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["talk", "sessions"], "{left:?}");
    assert_eq!(left[0]["body"]["text"], "from elif");
    assert_eq!(left[1]["body"]["sessions"][0]["session_id"], terminal.1);
}

/// Its time ran on, and its terminal ended meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn ac_3_a_share_that_ended_meanwhile_is_over_on_return() {
    let name = "ac_3_a_share_that_ended_meanwhile_is_over_on_return";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let paths = &pc.handler.paths;
    let elif = account::load(paths).unwrap();
    let short = asked(&[Capability::Ask], Length::Secs(2));
    let held = made(paths, &elif, TAKEN, &short).unwrap();
    let end = weavr_types::ms_of_iso8601(held.expires_at.as_deref().unwrap()).unwrap();
    let at = |ms: i64| held.holds(&weavr_types::iso8601_utc(ms));
    assert_eq!(
        [at(end - 1000), at(end), at(end + 1000)],
        [true, false, false]
    );
    logged_in(pc.switch("deniz").await);
    tokio::time::sleep(Duration::from_millis(3100)).await;
    logged_in(pc.switch("elif").await);
    let now = grants::now();
    let copy = grants::local_copy(paths);
    let holds: Vec<_> = copy.iter().filter(|g| g.holds(&now)).collect();
    assert_eq!(holds.len(), 1, "{copy:?}");
    assert_eq!(holds[0].id, GRANT);
    // The first word to the relay says that the terminal is gone, and its shares go with it.
    pc.handler.link.close().await;
    let mut link = pc.handler.link.stand_in("acc_elif");
    pc.handler.tell_shares(true);
    let told: Value = serde_json::from_str(&link.try_recv().unwrap()).unwrap();
    assert_eq!(told["body"]["ended"], json!(["ses_1"]));
    assert!(grants::local_copy(paths).is_empty());
    pc.handler.conversations.end_ungranted();
    assert_eq!(pc.inbox()[0]["status"], "revoked");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_whoever_cannot_say_yes_changes_nothing() {
    let Some(store) = store("ac_4_whoever_cannot_say_yes_changes_nothing").await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let browser = pc.is_reached();
    let before = pc.state();
    let use_deniz = Request::AccountUse {
        account: pc.id("deniz").await,
        // Also where its person agreed that it ends.
        end_live: true,
    };
    let ask = || pc.ask(use_deniz.clone());
    let is_live = || cut(&browser).is_none() && pc.remote_is_on();

    pc.said.lock().unwrap().silent = Some(StatusCode::BAD_GATEWAY);
    let error = RelayError::Failed(502, "failed".into());
    assert_eq!(ask().await, Response::RelayRefused { error });
    assert!(pc.state() == before && is_live());
    pc.said.lock().unwrap().silent = None;

    // The store does not give the credential, and does not say that it has none either.
    let entry = std::fs::read_dir(&store)
        .unwrap()
        .map(|f| f.unwrap().path());
    let is_its = |f: &PathBuf| f.to_str().unwrap().ends_with("dev_2");
    let entry = { entry }.find(is_its).unwrap();
    let credential = std::fs::read_to_string(&entry).unwrap();
    std::fs::remove_file(&entry).unwrap();
    std::fs::create_dir(&entry).unwrap();
    assert_eq!(code(&ask().await), "credential_unreadable");
    assert!(pc.state() == before && is_live());
    std::fs::remove_dir(&entry).unwrap();
    std::fs::write(&entry, &credential).unwrap();
    assert_eq!(pc.names().await, ["elif", "deniz", "mert"]);

    pc.said.lock().unwrap().knows.remove(&credential);
    assert_eq!(code(&ask().await), "login_needed");
    assert!(is_live());
    assert_eq!(pc.names().await, ["elif", "deniz!", "mert"]);
    // Nothing but the mark.
    let changed: Vec<_> = pc.state().into_iter().zip(&before).collect();
    let changed: Vec<_> = changed.iter().filter(|(now, then)| now != *then).collect();
    assert_eq!(changed.len(), 1);
    assert!(changed[0].0.0.ends_with("account.json"));
    // It is no fault of the account that stays, and passes when the relay takes it again.
    let whose = json!({"account_id": "acc_deniz", "device_id": "dev_2"});
    pc.said.lock().unwrap().knows.insert(credential, whose);
    logged_in(ask().await);
    assert_eq!(pc.has(), all_of("deniz"));
    assert_eq!(pc.names().await, ["deniz", "elif", "mert"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_5_what_is_live_ends_only_with_its_persons_yes_and_for_good() {
    let name = "ac_5_what_is_live_ends_only_with_its_persons_yes_and_for_good";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let browser = pc.is_reached();
    assert_eq!(code(&pc.switch("deniz").await), "live_now");
    assert!(cut(&browser).is_none() && pc.remote_is_on());
    assert_eq!(pc.has().login, "elif");
    // The same for one that a login has just confirmed: it is there, and not in use.
    assert_eq!(code(&pc.added("can", "dev_9").await), "live_now");
    assert_eq!(pc.names().await, ["elif", "can", "deniz", "mert"]);

    logged_in(pc.ends_live_for("deniz").await);
    assert!(cut(&browser).is_some());
    assert_eq!(pc.has(), all_of("deniz"));
    assert!(pc.handler.remote.admit(&call()).is_err());
    pc.turns_to("elif").await;
    assert_eq!(pc.handler.remote_set(true), Response::Saved);
    // It is known as it was.
    pc.is_reached();
}

/// The same with a terminal that is shared live: its grant is taken back as well.
#[tokio::test(flavor = "multi_thread")]
async fn ac_5_a_terminal_that_was_shared_live_is_not_on_return() {
    let name = "ac_5_a_terminal_that_was_shared_live_is_not_on_return";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let paths = &pc.handler.paths;
    let elif = account::load(paths).unwrap();
    let live = asked(&[Capability::View], Length::Secs(3600));
    let held = made(paths, &elif, TAKEN, &live).unwrap();
    pc.handler.remote.share(&elif, &held).unwrap();
    assert_eq!(code(&pc.switch("deniz").await), "live_now");
    assert!(pc.handler.remote.shares(TAKEN) && pc.has().shares.len() == 2);

    logged_in(pc.ends_live_for("deniz").await);
    assert_eq!(pc.has(), all_of("deniz"));
    let taken_back = (
        "dev_1 of elif".to_owned(),
        format!("DELETE /api/grants/{TAKEN}"),
    );
    assert!(pc.said.lock().unwrap().rest.contains(&taken_back));
    pc.turns_to("elif").await;
    assert!(!pc.handler.remote.is_live());
}

/// Section 3.3 of the spec: whoever the relay says it was.
#[tokio::test(flavor = "multi_thread")]
async fn ac_6_whom_a_login_confirms() {
    let Some(store) = store("ac_6_whom_a_login_confirms").await else {
        return;
    };
    // The active one.
    let pc = Computer::new(&store).await;
    let before = pc.state();
    let (account, same, relay) = logged_in(pc.added("elif", "dev_9").await);
    assert_eq!(
        (account.device_id.as_str(), same, relay),
        ("dev_1", true, None)
    );
    assert_eq!(pc.left(), ["dev_9 of elif"]);
    assert!(pc.state() == before && pc.remote_is_on());

    // One that is kept: all that it has here belongs to the login it was kept with.
    let (account, same, _) = logged_in(pc.added("deniz", "dev_9").await);
    assert_eq!((account.device_id.as_str(), same), ("dev_2", false));
    assert_eq!(pc.has(), all_of("deniz"));
    assert_eq!(pc.left(), ["dev_9 of elif", "dev_9 of deniz"]);
    assert_eq!(pc.names().await, ["deniz", "elif", "mert"]);

    // Another one.
    let (account, same, _) = logged_in(pc.added("can", "dev_4").await);
    assert_eq!((account.login.as_str(), same), ("can", false));
    assert_eq!(pc.has(), all_of("can"));
    assert_eq!(pc.names().await, ["can", "deniz", "elif", "mert"]);
    assert_eq!(pc.left().len(), 2);

    // One that needs a login: its shares and browsers were the earlier one's.
    pc.said.lock().unwrap().knows.remove("dev_3 of mert");
    assert_eq!(code(&pc.switch("mert").await), "login_needed");
    logged_in(pc.added("mert", "dev_5").await);
    let mut its = all_of("mert");
    its.shares.clear();
    its.browsers.clear();
    its.questions[0].1 = "revoked".into();
    assert_eq!(pc.has(), its);
    assert_eq!(pc.here(), ("mert".into(), "dev_5 of mert".into()));
    assert_eq!(pc.left().len(), 2);
    assert!(
        !Computer::entries(&store)
            .iter()
            .any(|e| e.starts_with("dev_3"))
    );

    // Nobody can say whether the one that is kept still works: nothing changes.
    pc.said.lock().unwrap().silent = Some(StatusCode::BAD_GATEWAY);
    let reply = pc.added("deniz", "dev_6").await;
    assert!(matches!(reply, Response::RelayRefused { .. }), "{reply:?}");
    assert_eq!(pc.left()[2..], ["dev_6 of deniz"]);
    assert_eq!(pc.names().await, ["mert", "can", "deniz", "elif"]);
}

/// The first account is active and does not work any more: the login is for that one.
#[tokio::test(flavor = "multi_thread")]
async fn ac_6_a_login_for_an_active_account_that_needs_it_takes_its_place() {
    let name = "ac_6_a_login_for_an_active_account_that_needs_it_takes_its_place";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let entry = std::fs::read_dir(&store)
        .unwrap()
        .map(|f| f.unwrap().path());
    let is_its = |f: &PathBuf| f.to_str().unwrap().ends_with("dev_1");
    std::fs::remove_file({ entry }.find(is_its).unwrap()).unwrap();
    pc.handler.link.reload();
    assert_eq!(pc.names().await, ["elif!", "deniz", "mert"]);
    let (account, same, _) = logged_in(pc.added("elif", "dev_9").await);
    assert_eq!((account.device_id.as_str(), same), ("dev_9", false));
    assert_eq!(pc.names().await, ["elif", "deniz", "mert"]);
    assert_eq!((pc.shares(), pc.has().browsers.len()), (0, 0));
}

/// The first login confirms somebody, and the older way to change the user does as it did.
#[tokio::test(flavor = "multi_thread")]
async fn ac_6_a_change_of_the_user_from_before_finds_a_kept_account() {
    let name = "ac_6_a_change_of_the_user_from_before_finds_a_kept_account";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let login = pc.change().await;
    pc.confirms("deniz", "dev_9");
    logged_in(pc.wait(&login).await);
    assert_eq!(pc.has(), all_of("deniz"));
    assert_eq!(
        pc.left(),
        ["dev_9 of deniz", "dev_1 of elif"]
            .map(str::to_owned)
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
    );
    assert_eq!(pc.names().await, ["deniz", "mert"]);
}

/// The relay's word came after the switch.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_a_grant_on_its_way_goes_to_the_account_that_asked_for_it() {
    let name = "ac_8_a_grant_on_its_way_goes_to_the_account_that_asked_for_it";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let paths = &pc.handler.paths;
    let elif = account::load(paths).unwrap();
    pc.turns_to("deniz").await;
    let ask = asked(&[Capability::Ask], Length::Unlimited);
    assert!(made(paths, &elif, TAKEN, &ask).is_some());
    credentials::change(paths, &elif, |a| a.device_name = "Ofis".into()).unwrap();
    assert_eq!(pc.has(), all_of("deniz"));
    logged_in(pc.switch("elif").await);
    assert_eq!(pc.has().shares, [GRANT, TAKEN]);
    assert_eq!(account::load(paths).unwrap().device_name, "Ofis");
    // One that left has nowhere to put it.
    let relay = None;
    assert_eq!(pc.ask(Request::Logout).await, Response::LoggedOut { relay });
    assert!(made(paths, &elif, TAKEN, &ask).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_9_a_logout_and_a_removal_leave_the_others() {
    let Some(store) = store("ac_9_a_logout_and_a_removal_leave_the_others").await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let told = |error: Option<RelayError>| Response::LoggedOut { relay: error };
    let before = (pc.has(), pc.handler.paths.root.join("grants.json"));
    assert_eq!(pc.remove("deniz").await, told(None));
    assert_eq!(pc.left(), ["dev_2 of deniz"]);
    assert_eq!(
        (pc.has(), pc.names().await),
        (before.0, vec!["elif".into(), "mert".into()])
    );
    assert!(pc.remote_is_on());

    // Not told: it is gone from here all the same.
    pc.said.lock().unwrap().logout = StatusCode::INTERNAL_SERVER_ERROR;
    let error = RelayError::Failed(500, "failed".into());
    assert_eq!(pc.remove("mert").await, told(Some(error)));
    assert_eq!(pc.names().await, ["elif"]);
    pc.said.lock().unwrap().logout = StatusCode::NO_CONTENT;

    let pc = Computer::new(&store).await;
    assert_eq!(pc.ask(Request::Logout).await, told(None));
    assert_eq!(pc.left(), ["dev_1 of elif"]);
    assert!(account::load(&pc.handler.paths).is_none());
    // Local use: nobody takes the place, and nobody asks the network.
    let heard = async |pc: &Computer| {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let said = pc.said.lock().unwrap();
        (said.rest.len(), said.links.len(), said.asked)
    };
    let before = heard(&pc).await;
    let pc = pc.starts_again();
    background::start(&pc.handler);
    assert_eq!(pc.names().await, ["deniz", "mert"]);
    assert_eq!(heard(&pc).await, before);
    assert_eq!(pc.handler.link.state(), LinkState::Local);
    logged_in(pc.switch("deniz").await);
    assert_eq!(pc.names().await, ["deniz", "mert"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_9_removing_the_active_account_is_logging_out() {
    let Some(store) = store("ac_9_removing_the_active_account_is_logging_out").await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let gone = Response::LoggedOut { relay: None };
    assert_eq!(pc.remove("elif").await, gone);
    assert_eq!(pc.names().await, ["deniz", "mert"]);
    assert!(account::load(&pc.handler.paths).is_none());
    assert!(!pc.remote_is_on());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_10_five_fit_and_one_that_needs_a_login_still_gets_it() {
    let Some(store) = store("ac_10_five_fit_and_one_that_needs_a_login_still_gets_it").await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let server = pc.server();
    logged_in(pc.added("can", "dev_4").await);
    // Begun before there were five.
    let Response::LoginStarted { login, .. } = pc.adds(&server).await else {
        panic!("no login")
    };
    logged_in(pc.added("ada", "dev_5").await);
    assert_eq!(pc.names().await, ["ada", "can", "deniz", "elif", "mert"]);
    assert_eq!(code(&pc.adds(&server).await), "too_many_accounts");
    pc.confirms("naz", "dev_6");
    assert_eq!(code(&pc.wait(&login).await), "too_many_accounts");
    assert_eq!(
        (pc.left(), pc.names().await.len()),
        (vec!["dev_6 of naz".into()], 5)
    );

    pc.said.lock().unwrap().knows.remove("dev_3 of mert");
    assert_eq!(code(&pc.switch("mert").await), "login_needed");
    assert_eq!(code(&pc.added("naz", "dev_6").await), "too_many_accounts");
    logged_in(pc.added("mert", "dev_7").await);
    assert_eq!(pc.names().await, ["mert", "ada", "can", "deniz", "elif"]);
}

/// A version from before knows only `account.json` and what is beside it.
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_an_earlier_version_in_between_finds_the_active_account() {
    let name = "ac_12_an_earlier_version_in_between_finds_the_active_account";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let paths = pc.handler.paths.clone();
    // It writes the file without the names, and took a share back there.
    let as_it_writes = |ids: &[&str]| {
        let entry = |id| {
            json!({"id": id, "session_id": "ses_1", "capabilities": ["ask"],
            "unlimited": true})
        };
        let all: Vec<_> = ids.iter().map(entry).collect();
        std::fs::write(weavr_client::grants_file(&paths), json!(all).to_string()).unwrap();
    };
    as_it_writes(&[TAKEN]);
    let pc = pc.starts_again();
    assert_eq!(pc.has().shares, [TAKEN]);
    logged_in(pc.switch("deniz").await);
    assert_eq!(pc.has(), all_of("deniz"));
    logged_in(pc.switch("elif").await);
    assert_eq!(pc.has().shares, [TAKEN]);

    // It changed the user to deniz, whom it does not know to be kept: a computer of its own.
    let server = pc.server();
    let deniz = account_of("deniz", "dev_8", &server);
    pc.confirms("deniz", "dev_8");
    std::fs::write(
        account::account_file(&paths),
        serde_json::to_vec(&deniz).unwrap(),
    )
    .unwrap();
    as_it_writes(&[GRANT]);
    let pc = pc.starts_again();
    assert_eq!(pc.has().shares, [GRANT]);
    assert_eq!(pc.has().browsers, Vec::<String>::new());
    let soon = async |holds: &dyn Fn() -> bool| {
        for _ in 0..200 {
            if holds() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    };
    // What was kept of the earlier one is dropped, and the relay hears of it.
    assert!(
        soon(&|| pc.left() == ["dev_2 of deniz"]).await,
        "{:?}",
        pc.left()
    );
    assert!(
        !Computer::entries(&store)
            .iter()
            .any(|e| e.starts_with("dev_2"))
    );
    let names: Vec<_> = pc.names().await;
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[1] == "mert", "{names:?}");
}

/// Put there by hand: elif's files beside the record of deniz, and nobody wrote down elif.
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_shares_beside_the_record_of_another_account_are_not_in_force() {
    let name = "ac_12_shares_beside_the_record_of_another_account_are_not_in_force";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let paths = pc.handler.paths.clone();
    let deniz = account_of("deniz", "dev_2", &pc.server());
    credentials::save(&paths, &deniz).unwrap();
    assert!(grants::local_copy(&paths).is_empty());
    assert_eq!(grants::whole_copy(&paths), None);
    let pc = pc.starts_again();
    assert_eq!(pc.has(), all_of("deniz"));
    assert!(!pc.remote_is_on());
    assert_eq!(pc.names().await, ["deniz", "mert"]);
}

/// Taken back while the file that lists it could not be moved into place yet.
#[tokio::test(flavor = "multi_thread")]
async fn ac_13_a_share_that_was_taken_back_does_not_return_with_its_file() {
    let name = "ac_13_a_share_that_was_taken_back_does_not_return_with_its_file";
    let Some(store) = store(name).await else {
        return;
    };
    let (said, server) = elifs_relay().await;
    let take_back: [fn(&DaemonHandler) -> Response; 3] = [
        |h| h.revoke_grant(ALL[1].2, None),
        |h| h.revoke_grant(ALL[1].2, Some("ask")),
        |h| h.revoke_session_grants("ses_1"),
    ];
    for (which, take_back) in take_back.into_iter().enumerate() {
        said.lock().unwrap().does_all = false;
        let mut waits = None;
        for n in 0..30 {
            let pc = Computer::at(&store, Arc::clone(&said), &server);
            let account = pc.id("deniz").await;
            let end_live = false;
            trouble::expect(Some(Trouble::At(n)));
            let _ = pc.ask(Request::AccountUse { account, end_live }).await;
            trouble::expect(None);
            if kept::grants_wait(&pc.handler.paths) {
                waits = Some(pc);
                break;
            }
        }
        let pc = waits.expect("a switch whose last step failed");
        said.lock().unwrap().does_all = true;
        let handler = Arc::clone(&pc.handler);
        let taken = tokio::task::spawn_blocking(move || take_back(&handler));
        let value = Value::Null;
        assert_eq!(taken.await.unwrap(), Response::Json { value }, "{which}");
        pc.handler.finish_switch();
        assert_eq!(pc.has().login, "deniz");
        assert!(pc.has().shares.is_empty(), "{which}");
        let pc = pc.starts_again();
        assert!(pc.has().shares.is_empty(), "{which}");
        // What elif shares of the same terminal is not deniz's to take back.
        logged_in(pc.switch("elif").await);
        assert_eq!(pc.has().shares, [GRANT], "{which}");
    }
}

/// AC-14 and AC-15: in the secure store and nowhere else, and there only while the account is.
#[tokio::test(flavor = "multi_thread")]
async fn ac_15_a_credential_is_in_the_secure_store_alone_and_leaves_with_its_account() {
    let name = "ac_15_a_credential_is_in_the_secure_store_alone_and_leaves_with_its_account";
    let Some(store) = store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let log = pc.dir.path().join("daemon.log");
    std::fs::write(&log, "").unwrap();
    let file = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    // As the service does.
    let logger = tracing_subscriber::fmt().with_writer(Mutex::new(file));
    logger.try_init().unwrap();
    let mut hidden = [
        "dev_1 of elif",
        "dev_2 of deniz",
        "dev_3 of mert",
        "dev_4 of can",
    ]
    .map(str::to_owned)
    .to_vec();
    for entry in std::fs::read_dir(&store).unwrap() {
        hidden.push(std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    assert_eq!(hidden.len(), 10);
    let entries = || Computer::entries(&store);
    let both = |devices: &[&str]| {
        let of = |device: &&str| [(*device).to_owned(), format!("{device}_remote")];
        devices.iter().flat_map(of).collect::<Vec<_>>()
    };
    assert_eq!(entries(), both(&["dev_1", "dev_2", "dev_3"]));
    let mut said = Vec::new();
    said.push(pc.switch("deniz").await);
    said.push(pc.ask(Request::Accounts).await);
    said.push(pc.added("can", "dev_4").await);
    assert_eq!(entries().len(), 7);
    said.push(pc.remove("mert").await);
    assert_eq!(
        entries(),
        [both(&["dev_1", "dev_2"]), vec!["dev_4".into()]].concat()
    );
    said.push(pc.ask(Request::Logout).await);
    assert_eq!(entries(), both(&["dev_1", "dev_2"]));
    said.push(pc.remove("elif").await);
    assert_eq!(entries(), both(&["dev_2"]));
    assert_eq!(
        pc.left(),
        ["dev_3 of mert", "dev_4 of can", "dev_1 of elif"]
    );
    said.push(pc.switch("deniz").await);
    pc.said.lock().unwrap().knows.clear();
    pc.handler.link.reload();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!std::fs::read_to_string(&log).unwrap().is_empty());
    let files = pc.state();
    let texts = files.iter().map(|(_, text)| String::from_utf8_lossy(text));
    let shown = said.iter().map(|reply| format!("{reply:?}").into());
    for text in texts.chain(shown) {
        assert!(hidden.iter().all(|value| !text.contains(value)), "{text}");
    }
}

/// Any two that begin together: the second one waits, and nothing of a third is lost.
#[tokio::test(flavor = "multi_thread")]
async fn ac_17_of_two_changes_begun_together_one_waits_for_the_other() {
    let name = "ac_17_of_two_changes_begun_together_one_waits_for_the_other";
    let Some(store) = store(name).await else {
        return;
    };
    let (said, server) = elifs_relay().await;
    // While one is at it, none of the others changes anything.
    let pc = Computer::at(&store, Arc::clone(&said), &server);
    let deniz = pc.id("deniz").await;
    let Response::LoginStarted { login, .. } = pc.adds(&server).await else {
        panic!("no login")
    };
    pc.confirms("can", "dev_4");
    let all = || {
        let account = deniz.clone();
        let use_it = Request::AccountUse {
            account: account.clone(),
            end_live: false,
        };
        let login = login.clone();
        [
            use_it,
            Request::AccountRemove { account },
            Request::Logout,
            Request::LoginWait { login },
        ]
    };
    let before = pc.state();
    let first = pc.handler.logins.alone().await;
    for request in all() {
        let early = tokio::time::timeout(Duration::from_millis(200), pc.ask(request)).await;
        assert!(early.is_err(), "{early:?}");
    }
    assert!(pc.state() == before);
    drop(first);
    // They were not taken back: all four go on now. Whatever came last, mert has everything.
    for _ in 0..200 {
        if pc.said.lock().unwrap().left.len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    for (one, other) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
        let pc = Computer::at(&store, Arc::clone(&said), &server);
        let Response::LoginStarted { login, .. } = pc.adds(&server).await else {
            panic!("no login")
        };
        pc.confirms("can", "dev_4");
        let mut all = all();
        all[3] = Request::LoginWait { login };
        let [one, other] = [one, other].map(|n: usize| all[n].clone());
        let at = format!("{one:?} and {other:?}");
        let (a, b) = tokio::join!(pc.ask(one), pc.ask(other));
        let at = format!("{at}: {a:?}, {b:?}");
        if let Some(here) = account::load(&pc.handler.paths) {
            assert_eq!(pc.has(), all_of(&here.login), "{at}");
        }
        assert_eq!(logged_in(pc.switch("mert").await).0.login, "mert", "{at}");
        assert_eq!(pc.has(), all_of("mert"), "{at}");
    }
}
