//! The service's own handler with a link of the test's: what leaves for the owner's phones.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use weavr_protocol::PHONE_NOTICE;
use weavr_session::{SessionRegistry, Store, SystemClock};
use weavr_types::Stage;

use super::*;

const ELIF: &str = "acc_elif";
const DENIZ: &str = "acc_deniz";

fn service_in(dir: &tempfile::TempDir) -> Arc<DaemonHandler> {
    let paths = StatePaths::at(dir.path());
    paths.ensure_root().unwrap();
    let runtime = tokio::runtime::Handle::current();
    let link = crate::link::Link::start(paths.clone(), runtime.clone());
    let registry = SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    );
    DaemonHandler::new(&paths, registry, Arc::default(), &Arc::new(link), runtime)
}

/// The relay says whether a phone wants to hear.
fn phones(h: &DaemonHandler, body: Value) {
    let (id, at) = ("msg_1".to_owned(), "2026-12-28T09:15:00Z".to_owned());
    h.phones(weavr_protocol::from_relay(Kind::Phones, id, at, body));
}

fn agent(stage: Stage) -> Look {
    Look {
        session: "ses_1".into(),
        pid: 7,
        stage: Some(stage),
        background: Some(false),
        in_front: false,
    }
}

/// The looks of a service, at times of the test's.
struct Watch {
    following: Following,
    begin: Instant,
}

impl Watch {
    fn new() -> Watch {
        Watch {
            following: Following::default(),
            begin: Instant::now(),
        }
    }

    fn look(&mut self, h: &DaemonHandler, second: u64, stage: Stage) {
        let at = self.begin + Duration::from_secs(second);
        h.look_for_phones(&mut self.following, || Some((at, vec![agent(stage)])));
    }

    /// Works for a minute from `second` on and stays finished.
    fn a_minute_of_work(&mut self, h: &DaemonHandler, second: u64) {
        self.look(h, second, Stage::Working);
        self.look(h, second + 60, Stage::Idle);
        self.look(h, second + 70, Stage::Idle);
    }
}

/// The bodies that left since the last look, and that nothing but a notice did.
fn left(link: &mut UnboundedReceiver<String>) -> Vec<Value> {
    let mut bodies = Vec::new();
    while let Ok(text) = link.try_recv() {
        let envelope: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(envelope["type"], "notice", "{envelope}");
        bodies.push(envelope["body"].clone());
    }
    bodies
}

#[tokio::test]
async fn ac_1_without_a_phone_that_wants_it_nothing_is_sent_and_nothing_looked_at() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    let mut link = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    let mut watch = Watch::new();
    let not_looked = |h: &DaemonHandler| {
        h.look_for_phones(&mut Following::default(), || panic!("looked at"));
    };
    not_looked(&h);
    watch.a_minute_of_work(&h, 0);
    assert_eq!(left(&mut link), [] as [Value; 0]);

    phones(&h, json!({"wanted": true}));
    watch.a_minute_of_work(&h, 100);
    assert_eq!(left(&mut link), [json!({"kind": "agent_done"})]);
    // Said again it is the same wish, and what was seen counts on.
    watch.look(&h, 200, Stage::Working);
    phones(&h, json!({"wanted": true}));
    watch.look(&h, 240, Stage::Waiting);
    watch.look(&h, 250, Stage::Waiting);
    assert_eq!(left(&mut link), [json!({"kind": "agent_waiting"})]);

    // Taken back, or not to be understood.
    for unwanted in [
        json!({"wanted": false}),
        json!({}),
        json!({"wanted": "yes"}),
    ] {
        phones(&h, json!({"wanted": true}));
        phones(&h, unwanted);
        not_looked(&h);
        watch.a_minute_of_work(&h, 300);
        assert_eq!(left(&mut link), [] as [Value; 0]);
    }
}

#[tokio::test]
async fn only_the_relay_itself_speaks_for_phones_and_only_one_that_named_the_feature() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    let _link = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    let (id, at) = ("msg_1".to_owned(), "2026-12-28T09:15:00Z".to_owned());
    let mut word = weavr_protocol::from_relay(Kind::Phones, id, at, json!({"wanted": true}));
    for sender in [None, Some(DENIZ.to_owned())] {
        word.sender_account_id = sender;
        h.phones(word.clone());
        assert_eq!(h.link.wish(), None);
    }
    let _link = h.link.stand_in_with(ELIF, &["talk"]);
    phones(&h, json!({"wanted": true}));
    assert_eq!(h.link.wish(), None);
}

/// D-2: whatever is known of the agent, this is the whole message.
#[tokio::test]
async fn ac_3_a_notice_holds_the_kind_and_nothing_else() {
    let mut ids = Vec::new();
    for (kind, word) in [
        (NoticeKind::AgentDone, "agent_done"),
        (NoticeKind::AgentWaiting, "agent_waiting"),
    ] {
        let mut said = serde_json::to_value(notice(kind)).unwrap();
        let said = said.as_object_mut().unwrap();
        assert!(said.remove("sent_at").is_some());
        ids.push(said.remove("message_id").unwrap());
        let whole = json!({"version": 1, "type": "notice", "body": {"kind": word}});
        assert_eq!(Value::Object(said.clone()), whole);
    }
    assert_ne!(ids[0], ids[1]);
}

/// Neither a link that comes back nor a service that starts again tells what happened before.
#[tokio::test]
async fn nothing_from_before_a_link_or_a_start_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    let mut link = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    phones(&h, json!({"wanted": true}));
    let mut watch = Watch::new();
    watch.look(&h, 0, Stage::Working);
    watch.look(&h, 60, Stage::Idle);
    let mut next = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    // The new link has not heard of a phone yet.
    watch.look(&h, 70, Stage::Idle);
    phones(&h, json!({"wanted": true}));
    watch.look(&h, 72, Stage::Idle);
    watch.look(&h, 200, Stage::Idle);
    assert_eq!(left(&mut link), [] as [Value; 0]);
    assert_eq!(left(&mut next), [] as [Value; 0]);
    // The same where both came between two looks.
    watch.look(&h, 300, Stage::Working);
    watch.look(&h, 360, Stage::Idle);
    let mut next = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    phones(&h, json!({"wanted": true}));
    watch.look(&h, 370, Stage::Idle);
    assert_eq!(left(&mut next), [] as [Value; 0]);
    watch.a_minute_of_work(&h, 400);
    assert_eq!(left(&mut next), [json!({"kind": "agent_done"})]);

    let again = service_in(&dir);
    let mut link = again.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    phones(&again, json!({"wanted": true}));
    let mut watch = Watch::new();
    for stage in [Stage::Idle, Stage::Waiting] {
        watch.look(&again, 0, stage);
        watch.look(&again, 500, stage);
        watch = Watch::new();
    }
    assert_eq!(left(&mut link), [] as [Value; 0]);
}

/// `identity-3`: the wish is that of the phones of one account.
#[tokio::test]
async fn another_accounts_phones_hear_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    let _elif = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    phones(&h, json!({"wanted": true}));
    let wish = h.link.wish().unwrap();
    let mut deniz = h.link.stand_in_with(DENIZ, &[PHONE_NOTICE]);
    // Found while elif was linked, and ready only now.
    h.link.notify(wish, &notice(NoticeKind::AgentDone));
    Watch::new().a_minute_of_work(&h, 0);
    assert_eq!(left(&mut deniz), [] as [Value; 0]);
    phones(&h, json!({"wanted": true}));
    assert_ne!(h.link.wish(), Some(wish));
}

#[tokio::test]
async fn the_owners_switch_ends_it_and_stays_as_it_was_left() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    assert!(h.notices.is_on(), "nothing is said before a phone asks");
    let mut link = h.link.stand_in_with(ELIF, &[PHONE_NOTICE]);
    phones(&h, json!({"wanted": true}));
    let mut watch = Watch::new();
    watch.look(&h, 0, Stage::Working);
    watch.look(&h, 60, Stage::Idle);
    assert_eq!(h.notices.set(false), Response::Saved);
    watch.look(&h, 70, Stage::Idle);
    watch.a_minute_of_work(&h, 100);
    assert_eq!(left(&mut link), [] as [Value; 0]);
    // Turned off while the look was taken.
    assert_eq!(h.notices.set(true), Response::Saved);
    let mut watch = Watch::new();
    watch.look(&h, 0, Stage::Working);
    watch.look(&h, 60, Stage::Idle);
    let at = watch.begin + Duration::from_secs(70);
    h.look_for_phones(&mut watch.following, || {
        h.notices.set(false);
        Some((at, vec![agent(Stage::Idle)]))
    });
    assert_eq!(left(&mut link), [] as [Value; 0]);
    assert!(!service_in(&dir).notices.is_on(), "after a start, too");
    h.notices.set(true);
    assert!(service_in(&dir).notices.is_on());
}

#[tokio::test]
async fn a_switch_that_cannot_be_read_or_saved_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let h = service_in(&dir);
    let kept = file(&h.paths);
    for broken in ["", "{", "{}", r#"{"on": "yes"}"#] {
        std::fs::write(&kept, broken).unwrap();
        assert!(!service_in(&dir).notices.is_on(), "{broken}");
    }
    // A folder is in the place of the file.
    std::fs::remove_file(&kept).unwrap();
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("full"), "").unwrap();
    assert!(!service_in(&dir).notices.is_on());
    assert_eq!(h.notices.set(false), refusal("remote_notices_not_saved"));
    assert!(!h.notices.is_on(), "it holds all the same");
    assert_eq!(h.notices.set(true), refusal("remote_notices_failed"));
    assert!(!h.notices.is_on());
}

/// The same through real terminals, whose shell stands for the tool.
#[cfg(windows)]
mod terminals {
    use weavr_session::{Alias, CommandSpec, SessionId, TermSize};

    use super::*;
    use crate::ipc::{Caller, Handler as _, Request};

    const SIZE: TermSize = TermSize { cols: 80, rows: 24 };

    struct Ends(Arc<DaemonHandler>);

    impl Drop for Ends {
        fn drop(&mut self) {
            for s in self.0.registry.list() {
                let _ = self.0.registry.terminate(&s.id);
            }
        }
    }

    fn shell(h: &DaemonHandler, name: &str, by: Option<&SessionId>) -> SessionId {
        let spec = CommandSpec {
            program: Some("cmd.exe".into()),
            args: ["/d", "/q", "/k"].map(String::from).to_vec(),
            cwd: h.paths.root.clone(),
        };
        let alias = Some(Alias::new(name).unwrap());
        match h.start_session_as(alias, spec, None, SIZE, by) {
            Response::Session { session } => SessionId::parse(&session.id).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn with_an_agent(dir: &tempfile::TempDir) -> Ends {
        let h = service_in(dir);
        let agents = h.paths.agents_dir();
        std::fs::create_dir_all(&agents).unwrap();
        let tool = json!({"id": "example-agent", "name": "Example Agent", "programs": ["cmd"]});
        std::fs::write(agents.join("example-agent.json"), tool.to_string()).unwrap();
        Ends(h)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_that_another_one_started_or_that_answers_is_not_the_owners() {
        let dir = tempfile::tempdir().unwrap();
        let service = with_an_agent(&dir);
        let h = &service.0;
        let lead = shell(h, "lead", None);
        let _helper = shell(h, "helper", Some(&lead));
        let looks = h.looks(Instant::now()).unwrap();
        let sessions: Vec<&str> = looks.iter().map(|l| l.session.as_str()).collect();
        assert_eq!(sessions, [lead.as_str()]);
        assert_eq!(looks[0].background, Some(false));
        assert!(!looks[0].in_front, "nothing shows it");
        h.conversations.takes(lead.as_str());
        assert!(h.looks(Instant::now()).unwrap().is_empty());
    }

    /// The program that shows terminals; one that runs, as the service looks for its caller.
    fn this_program() -> Option<u32> {
        Some(std::process::id())
    }

    /// N-3.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_terminal_is_in_front_while_its_owner_has_it_open_in_sight() {
        let dir = tempfile::tempdir().unwrap();
        let service = with_an_agent(&dir);
        let h = &service.0;
        let id = shell(h, "api", None);
        let process = h.registry.process(&id).unwrap();
        let in_front = || h.looks(Instant::now()).unwrap().remove(0).in_front;
        let app = this_program();

        let teammate = h.sizes.teammate(id.as_str(), &process);
        assert!(!in_front(), "somebody else sees it");
        let phone = h.sizes.remote(id.as_str(), &process);
        assert!(in_front());
        drop((phone, teammate));
        assert!(!in_front());

        // `weavr attach` has no window to speak of and says nothing: what is typed counts.
        let attached = h.seat(id.as_str(), &process, Some(8));
        assert!(!in_front(), "it only stands open");
        attached.typed(b"\x1b[I");
        assert!(!in_front(), "its terminal said that by itself");
        attached.typed(b"y");
        assert!(in_front());
        drop(attached);
        assert!(!in_front());

        let window = h.windows.open_for(app);
        let pane = h.seat(id.as_str(), &process, app);
        assert!(!in_front());
        h.sizes.presence().said(Some(8), Instant::now());
        assert!(!in_front(), "another program is used");
        let reply = h.handle_from(Request::PersonHere, Caller::of(app));
        assert!(matches!(reply, Response::Json { .. }), "{reply:?}");
        assert!(in_front());
        // Minimised it goes on following the terminal, but nobody sees that.
        drop(window);
        assert!(!in_front());
        let window = h.windows.open_for(app);
        assert!(in_front());
        drop((window, pane));
        assert!(!in_front());

        // The app has ended, and the system gave its number to `weavr attach`.
        let attached = h.seat(id.as_str(), &process, app);
        attached.typed(b"y");
        assert!(in_front());
        // A second view of a hidden program does not bring it in sight.
        drop(h.windows.open_for(app));
        let second = h.seat(id.as_str(), &process, app);
        assert!(!in_front());
        drop((attached, second));
    }

    /// The desk: the window stands open the whole time, and its owner may have left.
    #[tokio::test(flavor = "multi_thread")]
    async fn whoever_left_the_desk_hears_of_it_and_whoever_sits_there_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let service = with_an_agent(&dir);
        let h = &service.0;
        let id = shell(h, "api", None);
        let process = h.registry.process(&id).unwrap();
        let app = this_program();
        let _window = h.windows.open_for(app);
        let _pane = h.seat(id.as_str(), &process, app);
        let mut begin = Instant::now();
        // An agent works for five minutes and then is as `then` for one; the owner uses the
        // window at `signs`.
        let mut told = |then: Stage, signs: &[u64]| {
            begin += Duration::from_secs(3600);
            let mut agents = Agents::default();
            let mut news = Vec::new();
            for second in (0..360).step_by(2) {
                let now = begin + Duration::from_secs(second);
                if signs.contains(&second) {
                    h.sizes.presence().said(app, now);
                }
                let mut look = agent(if second < 300 { Stage::Working } else { then });
                look.in_front = h.in_front(id.as_str(), now);
                news.extend(agents.see(now, &[look]));
            }
            news
        };
        for (then, kind) in [
            (Stage::Idle, NoticeKind::AgentDone),
            (Stage::Waiting, NoticeKind::AgentWaiting),
        ] {
            assert_eq!(told(then, &[0, 100, 120]), [kind], "left 3 minutes before");
            assert_eq!(told(then, &[]), [kind]);
            assert_eq!(told(then, &[0, 100, 240]), [], "there a minute before");
            assert_eq!(told(then, &[0, 304]), [], "came back in time to see it");
            assert_eq!(told(then, &[0, 340]), [kind], "came back later");
        }
    }
}
