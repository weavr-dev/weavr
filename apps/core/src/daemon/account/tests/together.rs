//! Computers that lock messages for each other (`conversation-10`), each with the service's own
//! handler, over the relay of `support/relay.rs`; without one this is skipped, and says so.

use weavr_client::TalkView;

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
            _ => handler.change_account(request),
        });
        let reply = asked.await.unwrap();
        assert!(!matches!(reply, Response::Error { .. }), "{reply:?}");
        reply
    }

    /// Logged in, and not linked with a key yet.
    async fn of(login: &str, server: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let handler = started(&StatePaths::at(dir.path()));
        let pc = Pc { handler, dir };
        let begun = pc.ask(Request::LoginStart {
            server: server.into(),
            name: format!("{login}s computer"),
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

    fn starts_again(self) -> Pc {
        let Pc { handler, dir } = self;
        let paths = handler.paths.clone();
        drop(handler);
        let handler = started(&paths);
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
        panic!("{text}: {:?}", self.views());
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
    let second = Pc::of("elif", &server).await;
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
    let elif = elif.starts_again();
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
