//! Computers that lock messages for each other (`conversation-10`), each with the service's own
//! handler, over the relay of `support/relay.rs`; without one this is skipped, and says so.

use weavr_client::{TalkSign, TalkView};

use super::*;

#[path = "../../../../tests/support/relay.rs"]
mod relay;

fn skipped(why: &str) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED: messages that are locked: {why}"
    );
}

struct Pc {
    handler: Arc<DaemonHandler>,
    dir: tempfile::TempDir,
}

impl Pc {
    async fn ask(&self, request: Request) -> Response {
        let handler = Arc::clone(&self.handler);
        let asked = tokio::task::spawn_blocking(move || match request {
            Request::Teams => handler.read_account(request),
            _ => handler.person_request(request),
        });
        let reply = asked.await.unwrap();
        assert!(!matches!(reply, Response::Error { .. }), "{reply:?}");
        reply
    }

    /// Logged in, and not linked with a key yet.
    async fn of(login: &str, server: &str) -> Pc {
        Pc::called(&format!("{login}s computer"), login, server).await
    }

    async fn called(name: &str, login: &str, server: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let handler = started(&StatePaths::at(dir.path()));
        Pc { handler, dir }.logs_in_as(name, login, server).await
    }

    async fn logs_in(self, login: &str, server: &str) -> Pc {
        let name = format!("{login}s computer");
        self.logs_in_as(&name, login, server).await
    }

    async fn logs_in_as(self, name: &str, login: &str, server: &str) -> Pc {
        let pc = self;
        let begun = pc.ask(Request::LoginStart {
            server: server.into(),
            name: name.into(),
            dev: Some(login.into()),
            replace_removed: false,
            change: false,
        });
        let Response::LoginStarted { login, .. } = begun.await else {
            panic!("no login began");
        };
        for _ in 0..100 {
            let login = login.clone();
            if let Response::LoggedIn { .. } = pc.ask(Request::LoginWait { login }).await {
                return pc;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the login was not confirmed");
    }

    /// The service ends, and its link with it, as when its process ends.
    async fn starts_again(self) -> Pc {
        Pc::turned_on(self.turned_off().await)
    }

    /// What is left of it while its computer is off.
    async fn turned_off(self) -> tempfile::TempDir {
        let Pc { handler, dir } = self;
        handler.link.close().await;
        dir
    }

    fn turned_on(dir: tempfile::TempDir) -> Pc {
        let handler = started(&StatePaths::at(dir.path()));
        background::start(&handler);
        Pc { handler, dir }
    }

    fn write(&self, team: &str, to: Option<&str>, text: &str) {
        assert_eq!(self.handler.talk.send(team, to, text), Response::Saved);
    }

    fn views(&self) -> Vec<TalkView> {
        match self.handler.talk.list(None) {
            Response::Talk(list) => list.messages.unwrap(),
            other => panic!("{other:?}"),
        }
    }

    async fn shows(&self, text: &str) -> TalkView {
        self.when(text, |_| true).await
    }

    async fn when(&self, text: &str, holds: impl Fn(&TalkView) -> bool) -> TalkView {
        for _ in 0..300 {
            let mut views = self.views().into_iter();
            if let Some(view) = views.find(|v| v.text == text && holds(v)) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let me = account::load(&self.handler.paths).unwrap();
        let (which, views) = (me.device_name, self.views());
        panic!("{which} does not show {text}: {views:?}");
    }

    /// Waits until this computer can lock for `other` and for one more of its own person.
    async fn knows_keys(&self, team: &str, other: &str) {
        let me = account::load(&self.handler.paths).unwrap();
        for _ in 0..300 {
            let known = self.handler.team_keys.known(&me).unwrap();
            let can_lock_for = |account: &str| known.readers(&me, team, account).len() == 1;
            if can_lock_for(other) && can_lock_for(&me.account_id) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the relay did not name the keys");
    }

    fn account(&self) -> String {
        account::load(&self.handler.paths).unwrap().account_id
    }
}

fn find_team(answer: &Value) -> Option<String> {
    match answer {
        Value::String(text) if text.starts_with("team_") => Some(text.clone()),
        Value::Array(list) => list.iter().find_map(find_team),
        Value::Object(parts) => parts.values().find_map(find_team),
        _ => None,
    }
}

/// deniz with one computer and elif with two; all of them were there before the first link.
#[tokio::test(flavor = "multi_thread")]
async fn ac_8_computers_lock_messages_for_each_other_through_a_real_relay() {
    let name = "together::ac_8_computers_lock_messages_for_each_other_through_a_real_relay";
    if std::env::var_os("WEAVR_TEST_RELAY").is_none() {
        return skipped("WEAVR_TEST_RELAY is not set");
    }
    let Some(store) = alone(name).await else {
        return;
    };
    std::fs::create_dir_all(&store).unwrap();
    let server = relay::fresh().await.unwrap();
    let deniz = Pc::of("deniz", &server).await;
    let elif = Pc::of("elif", &server).await;
    let second = Pc::called("elifs second one", "elif", &server).await;
    deniz
        .ask(Request::TeamCreate {
            name: "Shop".into(),
        })
        .await;
    let teams = serde_json::to_value(deniz.ask(Request::Teams).await).unwrap();
    let team = find_team(&teams).unwrap();
    let invite = deniz.ask(Request::TeamInvite {
        team: team.clone(),
        login: Some("elif".into()),
        expires_in_secs: None,
    });
    let invite = serde_json::to_value(invite.await).unwrap();
    let invite = invite["invite"]["code"].as_str().unwrap().to_owned();
    elif.ask(Request::TeamJoin { invite }).await;
    for pc in [&deniz, &elif, &second] {
        background::start(&pc.handler);
    }
    // Right after the welcome a relay that can do this names the account's own computers.
    let mut tries = 0..50;
    while !elif.handler.team_keys.is_told(None) {
        if tries.next().is_none() {
            return skipped("this relay is from before `sealed.1`");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Whoever has named no key yet would get it unlocked (3.5), and then it says so for good.
    elif.knows_keys(&team, &deniz.account()).await;

    elif.write(&team, None, "look at the till /review");
    for pc in [&deniz, &second] {
        let view = pc.shows("look at the till /review").await;
        assert_eq!((view.locked, view.may_run), (Some(true), Some(false)));
        assert_eq!(view.account, Some(elif.account()));
        assert_eq!(view.login, "elif");
    }
    let arrived = |v: &TalkView| v.waits_for.is_empty() && v.locked == Some(true);
    elif.when("look at the till /review", arrived).await;

    // One of them starts anew, and what was written meanwhile finds it.
    let me = elif.account();
    let elif = elif.starts_again().await;
    // One computer of a reader is enough, so this one has to be there when it goes.
    let is_linked = || elif.handler.team_keys.is_told(None);
    until("it has its link again", is_linked).await;
    deniz.write(&team, Some(&me), "only for elif");
    for pc in [&elif, &second] {
        let view = pc.shows("only for elif").await;
        assert_eq!((view.locked, view.room), (Some(true), deniz.account()));
    }
    deniz.when("only for elif", arrived).await;
    elif.write(&team, Some(&deniz.account()), "thank you");
    deniz.shows("thank you").await;
    second.shows("thank you").await;
}

impl Pc {
    fn device(&self) -> String {
        account::load(&self.handler.paths).unwrap().device_id
    }

    /// The computers that a message of this one to `login` is locked for.
    fn locks_for(&self, team: &str, account: &str) -> Vec<String> {
        let me = account::load(&self.handler.paths).unwrap();
        let known = self.handler.team_keys.known(&me).unwrap();
        let readers = known.readers(&me, team, account).into_iter();
        readers.map(|t| t.computer.device.into()).collect()
    }

    fn says(&self, case: weavr_client::LineCase) -> bool {
        match self.handler.talk.list(None) {
            Response::Talk(list) => list.lines.unwrap().iter().any(|l| l.case == case),
            other => panic!("{other:?}"),
        }
    }
}

/// M-3: whoever links last is told the keys of all the others at once, and they hear of its key only
/// when the relay tells them of a change again, which it does three times and then after a pause. What
/// it writes in between comes before its key, and is there all the same. The teammate is away: one who
/// asks for the message again would bring it to the other computer, too.
#[tokio::test(flavor = "multi_thread")]
async fn m_3_a_message_that_is_faster_than_its_key_arrives_through_a_real_relay() {
    let name = "together::m_3_a_message_that_is_faster_than_its_key_arrives_through_a_real_relay";
    if std::env::var_os("WEAVR_TEST_RELAY").is_none() {
        return skipped("WEAVR_TEST_RELAY is not set");
    }
    let Some(store) = alone(name).await else {
        return;
    };
    std::fs::create_dir_all(&store).unwrap();
    let server = relay::fresh().await.unwrap();
    let elif = Pc::of("elif", &server).await;
    let second = Pc::called("elifs second one", "elif", &server).await;
    background::start(&second.handler);
    let mut tries = 0..50;
    while !second.handler.team_keys.is_told(None) {
        if tries.next().is_none() {
            return skipped("this relay is from before `sealed.1`");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let create = Request::TeamCreate {
        name: "Shop".into(),
    };
    second.ask(create).await;
    let teams = serde_json::to_value(second.ask(Request::Teams).await).unwrap();
    let team = find_team(&teams).unwrap();
    let deniz = Pc::of("deniz", &server).await;
    let invite = second.ask(Request::TeamInvite {
        team: team.clone(),
        login: Some("deniz".into()),
        expires_in_secs: None,
    });
    let invite = serde_json::to_value(invite.await).unwrap();
    let invite = invite["invite"]["code"].as_str().unwrap().to_owned();
    deniz.ask(Request::TeamJoin { invite }).await;
    background::start(&deniz.handler);
    let is_told = || deniz.handler.team_keys.is_told(Some(&team));
    until("deniz is told of the team", is_told).await;
    // So many changes that the next one waits.
    for n in 0..4 {
        let (device, name) = (second.device(), format!("elifs second one {n}"));
        second.ask(Request::DeviceRename { device, name }).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    deniz.handler.link.close().await;

    background::start(&elif.handler);
    elif.knows_keys(&team, &deniz.account()).await;
    let me = elif.account();
    elif.write(&team, None, "good morning");
    let known = second.locks_for(&team, &me);
    assert!(known.is_empty(), "the key was there before the message");
    let view = second.shows("good morning").await;
    assert_eq!((view.locked, &*view.login), (Some(true), "elif"));
    deniz.handler.link.reload();
    deniz.shows("good morning").await;
}

async fn until(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..300 {
        if holds() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}");
}

/// N-5, N-7 and K-3 (AC-13, AC-16): a new computer joins by a code, a teammate hears of it by
/// itself, it is taken out again, and the first one logs in anew.
#[tokio::test(flavor = "multi_thread")]
async fn n_5_a_new_computer_joins_and_is_taken_out_through_a_real_relay() {
    use weavr_client::LineCase;
    let name = "together::n_5_a_new_computer_joins_and_is_taken_out_through_a_real_relay";
    if std::env::var_os("WEAVR_TEST_RELAY").is_none() {
        return skipped("WEAVR_TEST_RELAY is not set");
    }
    let Some(store) = alone(name).await else {
        return;
    };
    std::fs::create_dir_all(&store).unwrap();
    let server = relay::fresh().await.unwrap();
    let deniz = Pc::of("deniz", &server).await;
    let elif = Pc::of("elif", &server).await;
    // Each with its key before they share a team, so that no key comes as a late one.
    for pc in [&deniz, &elif] {
        background::start(&pc.handler);
        let mut tries = 0..50;
        while !pc.handler.team_keys.is_told(None) {
            if tries.next().is_none() {
                return skipped("this relay is from before `sealed.1`");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let create = Request::TeamCreate {
        name: "Shop".into(),
    };
    deniz.ask(create).await;
    let teams = serde_json::to_value(deniz.ask(Request::Teams).await).unwrap();
    let team = find_team(&teams).unwrap();
    let invite = deniz.ask(Request::TeamInvite {
        team: team.clone(),
        login: Some("elif".into()),
        expires_in_secs: None,
    });
    let invite = serde_json::to_value(invite.await).unwrap();
    let invite = invite["invite"]["code"].as_str().unwrap().to_owned();
    elif.ask(Request::TeamJoin { invite }).await;
    let whose = elif.account();
    until("they know each other", || {
        deniz.locks_for(&team, &whose) == [elif.device()]
            && !elif.locks_for(&team, &deniz.account()).is_empty()
    })
    .await;

    // N-6: the two people compare theirs.
    let account = Some(whose.clone());
    let shown = deniz.ask(Request::CodeShow { account }).await;
    let Response::CodeShown { code, .. } = shown else {
        panic!("{shown:?}")
    };
    let (account, device) = (Some(deniz.account()), None);
    let compared = Request::CodeEnter {
        code,
        account,
        device,
    };
    let compared = elif.ask(compared).await;
    assert!(
        matches!(&compared, Response::Compared { login, .. } if login == "deniz"),
        "{compared:?}"
    );
    until("both say so", || {
        deniz.says(LineCase::Compared) && elif.says(LineCase::Compared)
    })
    .await;

    let laptop = Pc::of("elif", &server).await;
    background::start(&laptop.handler);
    until("it is new to both", || {
        elif.says(LineCase::OwnNewComputer) && deniz.says(LineCase::NewComputer)
    })
    .await;
    until("it says so itself", || laptop.says(LineCase::OwnNotJoined)).await;
    assert_eq!(deniz.locks_for(&team, &whose), [elif.device()]);
    let shown = laptop.ask(Request::CodeShow { account: None }).await;
    let Response::CodeShown { code, .. } = shown else {
        panic!("{shown:?}")
    };
    let (account, device) = (None, None);
    let enter = Request::CodeEnter {
        code,
        account,
        device,
    };
    let compared = elif.ask(enter).await;
    assert!(
        matches!(compared, Response::Compared { .. }),
        "{compared:?}"
    );
    until("deniz hears of it", || {
        deniz.locks_for(&team, &whose).len() == 2
    })
    .await;
    until("it has joined", || {
        laptop.says(LineCase::Compared) && !laptop.says(LineCase::OwnNotJoined)
    })
    .await;
    assert!(!deniz.says(LineCase::NewComputer) && !elif.says(LineCase::OwnNewComputer));
    deniz.write(&team, Some(&whose), "for both of them");
    for pc in [&elif, &laptop] {
        assert_eq!(pc.shows("for both of them").await.locked, Some(true));
    }

    let device = laptop.device();
    elif.ask(Request::DeviceRemove { device }).await;
    until("deniz hears that it is gone", || {
        deniz.says(LineCase::ComputerRemoved) && deniz.locks_for(&team, &whose) == [elif.device()]
    })
    .await;

    // The login of the first one is lost, with its key still there.
    let (before, entry) = (elif.device(), std::fs::read_dir(&store).unwrap());
    let its = |f: &PathBuf| f.to_str().unwrap().ends_with(&before);
    let entry = { entry }.map(|f| f.unwrap().path()).find(its).unwrap();
    std::fs::remove_file(entry).unwrap();
    elif.handler.link.reload();
    let elif = elif.logs_in("elif", &server).await;
    assert_ne!(elif.device(), before);
    // Beside the one before: the server was not told that it ended.
    until("deniz knows the new login by itself", || {
        deniz.locks_for(&team, &whose).contains(&elif.device())
    })
    .await;
    assert!(!deniz.says(LineCase::NewComputer) && !deniz.says(LineCase::NewComputerAlone));
    deniz.write(&team, Some(&whose), "still you");
    elif.shows("still you").await;
    until("the earlier key has gone", || {
        let mut keys = store.as_os_str().to_owned();
        keys.push(".team");
        let keys = std::fs::read_dir(keys).unwrap();
        let mut names = keys.map(|f| f.unwrap().file_name().into_string().unwrap());
        names.all(|n| !n.contains(&before))
    })
    .await;
}

/// `conversation-12` AC-1: elif and deniz are never there at the same time. What elif writes waits at the
/// relay, and so do the words that it arrived and that it was read.
#[tokio::test(flavor = "multi_thread")]
async fn ac_1_two_who_are_never_there_together_reach_each_other_through_a_real_relay() {
    let name =
        "together::ac_1_two_who_are_never_there_together_reach_each_other_through_a_real_relay";
    if std::env::var_os("WEAVR_TEST_RELAY").is_none() {
        return skipped("WEAVR_TEST_RELAY is not set");
    }
    let Some(store) = alone(name).await else {
        return;
    };
    std::fs::create_dir_all(&store).unwrap();
    let server = relay::fresh_with(&[("WEAVR_HOLD_MESSAGES", "1")]).await;
    let server = server.unwrap();
    let elif = Pc::of("elif", &server).await;
    let deniz = Pc::of("deniz", &server).await;
    let shop = Request::TeamCreate {
        name: "Shop".into(),
    };
    elif.ask(shop).await;
    let teams = serde_json::to_value(elif.ask(Request::Teams).await).unwrap();
    let team = find_team(&teams).unwrap();
    let invite = elif.ask(Request::TeamInvite {
        team: team.clone(),
        login: Some("deniz".into()),
        expires_in_secs: None,
    });
    let invite = serde_json::to_value(invite.await).unwrap();
    let invite = invite["invite"]["code"].as_str().unwrap().to_owned();
    deniz.ask(Request::TeamJoin { invite }).await;
    for pc in [&elif, &deniz] {
        background::start(&pc.handler);
    }
    let knows = |pc: &Pc, other: &Pc| pc.locks_for(&team, &other.account()).len() == 1;
    until("they know each other's keys", || {
        knows(&elif, &deniz) && knows(&deniz, &elif)
    })
    .await;
    if !elif.handler.talk.is_held_for_others() {
        return skipped("this relay holds no messages");
    }
    let sign = |sign: TalkSign| move |v: &TalkView| v.sign == Some(sign);

    let deniz = deniz.turned_off().await;
    elif.write(&team, None, "the till is ready");
    elif.when("the till is ready", sign(TalkSign::Server)).await;

    let elif = elif.turned_off().await;
    let deniz = Pc::turned_on(deniz);
    let view = deniz.shows("the till is ready").await;
    assert!(view.unread && view.locked == Some(true) && view.sign.is_none());
    deniz.ask(Request::TalkRead { room: team }).await;
    let file = deniz.dir.path().join("talk.json");
    let is_told = || {
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("tells_read")
    };
    until("deniz's computer told that it was read", is_told).await;

    drop(deniz.turned_off().await);
    let elif = Pc::turned_on(elif);
    let view = elif.when("the till is ready", sign(TalkSign::Read)).await;
    assert!(view.waits_for.is_empty());
}
