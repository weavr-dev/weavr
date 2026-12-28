//! The switch of a paired browser (`conversation-6` S-1 – S-4), in the service's own handler. The
//! build feature `answer-in-browser` opens it, so these tests run with it and without it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;
use weavr_session::{RandomIds, SessionRegistry, Store, SystemClock};

use super::*;
use crate::ipc::{Handler, Request};
use crate::remote_access::access::tests::account;

const PHONE: &str = "rbr_2122232425262728292a2b2c";
const DESK: &str = "rbr_3132333435363738393a3b3c";

struct Computer {
    handler: Arc<DaemonHandler>,
    dir: tempfile::TempDir,
}

/// Logged in, with remote access on. In its file the phone has the switch and the desk has not.
fn computer() -> Computer {
    computer_with(|_| ())
}

/// `before`: what else is there when the service starts.
fn computer_with(before: impl FnOnce(&crate::paths::StatePaths)) -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::paths::StatePaths::at(dir.path());
    let owner = account();
    crate::credentials::save(&paths, &owner).unwrap();
    let now = weavr_client::now_ms();
    let browser = |id: &str, digit: &str, switch: bool| {
        json!({"id": id, "public_key": digit.repeat(64), "label": "Chrome · Android",
            "paired_at": now, "last_used_at": now, "remote_approval": switch})
    };
    let kept = json!({
        "owner": {"server": owner.server, "account_id": owner.account_id,
            "device_id": owner.device_id},
        "on": true,
        "browsers": [browser(PHONE, "1", true), browser(DESK, "2", false)],
    });
    std::fs::write(dir.path().join("remote.json"), kept.to_string()).unwrap();
    before(&paths);
    let runtime = tokio::runtime::Handle::current();
    let link = link::Link::start(paths.clone(), runtime.clone());
    let registry = SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    );
    let handler = DaemonHandler::new(&paths, registry, Arc::default(), &Arc::new(link), runtime);
    Computer { handler, dir }
}

impl Computer {
    /// `on` as a person's request, whose caller was checked; `off` as anybody's.
    fn asks(&self, on: bool, browser: Option<&str>) -> Response {
        let browser = browser.map(str::to_owned);
        let request = Request::RemoteApproval { on, browser };
        match on {
            true => self.handler.person_request(request),
            false => self.handler.handle(request),
        }
    }

    /// The switch of the phone and of the desk, as every surface is told.
    fn told(&self) -> Vec<Option<bool>> {
        match self.handler.remote_status() {
            Response::Remote(status) => {
                let browsers = status.browsers.iter();
                browsers.map(|b| b.remote_approval).collect()
            }
            other => panic!("{other:?}"),
        }
    }
}

/// S-1, S-2: each browser on its own, and only while it can reach this computer.
#[cfg(feature = "answer-in-browser")]
#[tokio::test(flavor = "multi_thread")]
async fn ac_1_a_person_lets_one_browser_answer_and_takes_it_back() {
    let computer = computer();
    assert_eq!(computer.told(), [Some(true), Some(false)]);
    assert_eq!(computer.asks(true, Some(DESK)), Response::Saved);
    assert_eq!(computer.told(), [Some(true), Some(true)]);
    assert_eq!(computer.asks(false, Some(PHONE)), Response::Saved);
    assert_eq!(computer.told(), [Some(false), Some(true)]);
    for on in [true, false] {
        assert_eq!(computer.asks(on, Some("rbr_yok")), Response::NotFound);
    }
    assert_eq!(computer.asks(true, None), refusal("invalid_request"));
    assert_eq!(computer.told(), [Some(false), Some(true)]);
    assert_eq!(computer.asks(false, None), Response::Saved);
    assert_eq!(computer.told(), [Some(false), Some(false)]);

    let off = computer.handler.remote_set(false);
    assert!(matches!(off, Response::RemoteOff(_)));
    assert_eq!(computer.asks(true, Some(DESK)), refusal("remote_off"));
    assert_eq!(computer.told(), [Some(false), Some(false)]);
}

/// WR-SEC-13: until the review a released program neither offers it nor turns it on, whatever its
/// file says. Taking it away works.
#[cfg(not(feature = "answer-in-browser"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_released_program_offers_no_switch() {
    let computer = computer();
    assert_eq!(computer.told(), [None, None]);
    let status = json!(computer.handler.remote_status()).to_string();
    assert!(!status.contains("approval"), "{status}");
    let closed = refusal("capability_unavailable");
    assert_eq!(computer.asks(true, Some(DESK)), closed);
    assert_eq!(computer.asks(false, Some(PHONE)), Response::Saved);
    let kept = std::fs::read(computer.dir.path().join("remote.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(kept["browsers"][0]["remote_approval"], false);
}

/// What a stream asks this service for: whose questions, and when each one ends.
#[tokio::test(flavor = "multi_thread")]
async fn ac_2_the_questions_are_those_of_the_account_that_is_asked_for() {
    let now = weavr_client::now_ms();
    let hour = 3_600_000;
    let ends = now / 1000 * 1000 + hour;
    let computer = computer_with(|paths| {
        let question = |id: &str, grant: &str| {
            json!({"request_id": id, "conversation_id": null, "grant_id": grant, "from": "deniz",
                "from_device": "Laptop", "session_id": "ses_1", "alias": "frontend",
                "question": "Which port?", "status": "delivered", "draft": null, "source": null,
                "detail": null, "created_ms": now, "updated_ms": now, "expires_ms": now + 24 * hour})
        };
        let mine = [question("req_1", "grt_1"), question("req_2", "grt_2")];
        let theirs =
            json!({"account": "acc_other", "sent": [], "inbox": [question("req_1", "grt_3")]});
        let kept = json!({"account": account().account_id, "sent": [], "inbox": mine,
            "others": [theirs]});
        std::fs::write(paths.root.join("conversations.json"), kept.to_string()).unwrap();
        let share = json!([{"id": "grt_1", "session_id": "ses_1", "capabilities": ["ask"],
            "expires_at": weavr_types::iso8601_utc(ends)}]);
        std::fs::write(weavr_client::grants_file(paths), share.to_string()).unwrap();
    });
    let asked = |account: &str| {
        let asked = Local::questions(&*computer.handler, account).into_iter();
        let ends = asked.map(|a| (a.view.request_id, a.ends_ms, a.agent));
        ends.collect::<Vec<_>>()
    };
    let own = [
        ("req_1".into(), ends, None),
        ("req_2".into(), now + 24 * hour, None),
    ];
    assert_eq!(asked(&account().account_id), own);
    for other in ["acc_other", ""] {
        assert_eq!(asked(other), []);
    }
}

/// Whoever did not log in is told that first, in every build. And what cannot be saved is said:
/// off counts all the same until a restart.
#[tokio::test(flavor = "multi_thread")]
async fn the_switch_needs_an_account_and_a_file() {
    let computer = computer();
    let file = computer.dir.path().join("remote.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("x")).unwrap();
    let off = computer.asks(false, None);
    assert_eq!(off, refusal("remote_approval_not_saved"));
    if cfg!(feature = "answer-in-browser") {
        let on = computer.asks(true, Some(DESK));
        assert_eq!(on, refusal("remote_approval_failed"));
        assert_eq!(computer.told(), [Some(false), Some(false)]);
    }
    std::fs::remove_file(crate::account::account_file(&computer.handler.paths)).unwrap();
    assert_eq!(computer.asks(true, Some(DESK)), refusal("not_logged_in"));
}

/// `conversation-9` S-1, S-2: the switch for messages stands in every build, apart from the one for
/// questions, and is off where nobody set it.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_lets_one_device_have_the_messages_and_takes_it_back() {
    let computer = computer();
    let asks = |on: bool, browser: Option<&str>| {
        let browser = browser.map(str::to_owned);
        let request = Request::RemoteMessages { on, browser };
        match on {
            true => computer.handler.person_request(request),
            false => computer.handler.handle(request),
        }
    };
    let told = || match computer.handler.remote_status() {
        Response::Remote(status) => {
            let browsers = status.browsers.iter();
            browsers.map(|b| b.remote_messages).collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    let questions = computer.told();
    assert_eq!(told(), [Some(false), Some(false)]);
    assert_eq!(asks(true, Some(DESK)), Response::Saved);
    assert_eq!(told(), [Some(false), Some(true)]);
    assert_eq!(computer.told(), questions, "the other switch stays");
    for on in [true, false] {
        assert_eq!(asks(on, Some("rbr_yok")), Response::NotFound);
    }
    assert_eq!(asks(true, None), refusal("invalid_request"));
    assert_eq!(asks(false, None), Response::Saved);
    assert_eq!(told(), [Some(false), Some(false)]);

    let off = computer.handler.remote_set(false);
    assert!(matches!(off, Response::RemoteOff(_)));
    assert_eq!(asks(true, Some(DESK)), refusal("remote_off"));
    computer.handler.remote.set_on(true).unwrap();
    let file = computer.dir.path().join("remote.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("x")).unwrap();
    assert_eq!(asks(true, Some(DESK)), refusal("remote_messages_failed"));
    assert_eq!(asks(false, None), refusal("remote_messages_not_saved"));
    std::fs::remove_file(crate::account::account_file(&computer.handler.paths)).unwrap();
    assert_eq!(asks(true, Some(DESK)), refusal("not_logged_in"));
}
