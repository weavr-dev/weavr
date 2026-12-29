//! A teammate's question answered from the owner's own browser (`conversation-6` AC-5), the whole
//! way: the question comes over the link, an agent is open in the terminal, and the page at the
//! other end of a stream decides. The test plays the relay and the page. Only in a build that
//! opens this (WR-SEC-13).
#![cfg(all(windows, feature = "answer-in-browser"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/channel.rs"]
mod channel;
mod support;

use channel::*;
use futures_util::SinkExt;
use serde_json::{Value, json};
use support::*;
use tokio_tungstenite::tungstenite::Message;

/// The owner's computer with a page connected to it.
struct Shop {
    home: TestHome,
    link: Socket,
    page: Page,
    relay: Relay,
    questions: u32,
    _bin: tempfile::TempDir,
    /// Of the program that plays an agent, under the name of each.
    bin: std::path::PathBuf,
}

const MODES: [&str; 4] = ["manual", "manual-both", "auto-intake", "auto"];

async fn shop() -> Shop {
    let mut relay = Relay::start().await;
    let home = paired_computer(&relay.server, true);
    let file = home.path().join("remote.json");
    let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    kept["browsers"][0]["remote_approval"] = json!(true);
    std::fs::write(&file, kept.to_string()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for name in ["claude.exe", "agy.exe"] {
        std::fs::copy(fake_provider(), dir.path().join(name)).unwrap();
    }
    let started = home
        .command(&["status"])
        .env("WEAVR_PROVIDER_CLAUDE_CODE", dir.path().join("claude.exe"))
        .env("FAKE_PROVIDER_VERSION", "1.4.3")
        .env("FAKE_PROVIDER_LOG", home.path().join("provider.log"))
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude"))
        .env("WEAVR_LINK_TICK_SECS", "1")
        .output()
        .unwrap();
    assert!(started.status.success(), "{}", text(&started.stderr));
    let (_, mut link) = relay.link().await;
    let page = browser(&mut relay, &mut link, 1).await;
    Shop {
        home,
        link,
        page,
        relay,
        questions: 0,
        bin: dir.path().to_owned(),
        _bin: dir,
    }
}

impl Shop {
    /// Starts a terminal and shares it once in each mode, by a grant with the mode's name.
    fn shares(&self, name: &str, command: &[&str]) -> String {
        let mut start = vec!["session", "start", "--json", "--name", name, "--"];
        start.extend(command);
        let id = json(&self.home, &start)["id"].as_str().unwrap().to_owned();
        let grant = |mode: &&str| {
            json!({"id": format!("grt_{mode}"), "session_id": id, "session_alias": name,
                "capabilities": ["ask"], "approval_mode": mode,
                "expires_at": "2999-01-01T00:00:00Z"})
        };
        let grants: Vec<_> = MODES.iter().map(grant).collect();
        let file = self.home.path().join("grants.json");
        std::fs::write(file, json!(grants).to_string()).unwrap();
        *self.relay.grants.lock().unwrap() = MODES.map(|m| format!("grt_{m}")).to_vec();
        id
    }

    /// Deniz asks; gives the id of the question.
    async fn asks(&mut self, session: &str, mode: &str, text: &str) -> String {
        self.questions += 1;
        let id = format!("req_{:024x}", self.questions);
        let envelope = json!({"version": 1, "type": "question", "message_id": "msg_1",
            "conversation_id": "cnv_0102030405060708090a0b0c", "request_id": id,
            "grant_id": format!("grt_{mode}"), "sender_account_id": "acc_deniz",
            "target_session_id": session, "sent_at": "2026-12-26T10:00:00Z",
            "body": {"text": text, "from": {"login": "deniz", "device": "Laptop"}}});
        let said = Message::text(envelope.to_string());
        self.link.send(said).await.unwrap();
        id
    }

    /// The question once it stands so in the list.
    async fn until(&mut self, id: &str, status: &str) -> Value {
        let mut last = Value::Null;
        for _ in 0..100 {
            let list = self.page.until("questions").await;
            assert_eq!(list["allowed"], true);
            let mut items = list["items"].as_array().unwrap().iter();
            if let Some(item) = items.find(|i| i["request_id"] == id) {
                last = item.clone();
                if item["status"] == status {
                    return last;
                }
            }
        }
        panic!("wanted {status}, got {last}");
    }

    async fn opens(&mut self, id: &str) -> Value {
        self.page
            .ask(json!({"type": "open", "request_id": id}))
            .await;
        self.page.until("question").await
    }

    /// Decides on what `question` says, and gives the answer to that.
    async fn decides(&mut self, question: &Value, decision: &str, text: Option<&str>) -> Value {
        let mut press = json!({"type": "decide", "request_id": question["request_id"],
            "rev": question["rev"], "decision": decision});
        if let Some(text) = text {
            press["text"] = json!(text);
        }
        self.page.ask(press).await;
        loop {
            let next = self.page.next().await;
            if next["type"] == "ok" || next["type"] == "error" {
                assert_eq!(next["id"], self.page.id);
                return next;
            }
        }
    }

    /// What goes to deniz next about this question, beside the news of how it stands.
    async fn leaves(&mut self, id: &str) -> Value {
        loop {
            let next = text_of(&mut self.link).await;
            if next["request_id"] == id && next["type"] != "receipt" {
                return next;
            }
        }
    }
}

/// AC-5, for the four choices of the share, with an agent that keeps a record.
#[tokio::test(flavor = "multi_thread")]
async fn ac_5_each_mode_ends_as_at_the_computer() {
    let mut shop = shop().await;
    let claude = shop.bin.join("claude.exe").display().to_string();
    let session = shop.shares("frontend", &[&claude, "--resume", "conv-42"]);

    // `manual`: accepted, and the answer goes by itself.
    let id = shop.asks(&session, "manual", "Port one?").await;
    let item = shop.until(&id, "delivered").await;
    assert_eq!(
        (&item["way"], &item["approve_answer"]),
        (&json!("live"), &json!(false))
    );
    assert_eq!(
        (&item["name"], &item["from"]),
        (&json!("frontend"), &json!("deniz"))
    );
    let question = shop.opens(&id).await;
    assert_eq!(
        (&question["text"], &question["draft"]),
        (&json!("Port one?"), &json!(null))
    );
    assert_eq!(shop.decides(&question, "accept", None).await["type"], "ok");
    let answer = shop.leaves(&id).await;
    assert_eq!(answer["type"], "answer");
    assert_eq!(answer["body"]["text"], "LIVE ANSWER: Port one?");

    // `manual-both`: accepted, read, and sent as it is.
    let id = shop.asks(&session, "manual-both", "Port two?").await;
    let item = shop.until(&id, "delivered").await;
    assert_eq!(item["approve_answer"], true);
    let question = shop.opens(&id).await;
    assert_eq!(shop.decides(&question, "accept", None).await["type"], "ok");
    let item = shop.until(&id, "draft").await;
    assert_eq!(item["decided_by"]["browser"], "Chrome");
    let question = shop.opens(&id).await;
    assert_eq!(question["draft"], "LIVE ANSWER: Port two?");
    assert_eq!(shop.decides(&question, "send", None).await["type"], "ok");
    let answer = shop.leaves(&id).await;
    assert_eq!(answer["body"]["text"], "LIVE ANSWER: Port two?");

    // `auto-intake`: only the answer waits. Its owner edits it.
    let id = shop.asks(&session, "auto-intake", "Port three?").await;
    let item = shop.until(&id, "draft").await;
    assert!(item.get("decided_by").is_none(), "{item}");
    let question = shop.opens(&id).await;
    let edited = shop.decides(&question, "send", Some("Port 5173")).await;
    assert_eq!(edited["type"], "ok");
    assert_eq!(shop.leaves(&id).await["body"]["text"], "Port 5173");

    // `auto`: nothing waits, and nobody decided.
    let id = shop.asks(&session, "auto", "Port four?").await;
    let answer = shop.leaves(&id).await;
    assert_eq!(answer["body"]["text"], "LIVE ANSWER: Port four?");
    let item = shop.until(&id, "sending").await;
    assert!(item.get("decided_by").is_none(), "{item}");

    // A draft that is thrown away: deniz hears that it was declined.
    let id = shop.asks(&session, "auto-intake", "Port five?").await;
    shop.until(&id, "draft").await;
    let question = shop.opens(&id).await;
    assert_eq!(shop.decides(&question, "discard", None).await["type"], "ok");
    let end = shop.leaves(&id).await;
    assert_eq!(
        (&end["type"], &end["body"]["reason"]),
        (&json!("decline"), &json!("declined"))
    );
}

/// AC-5: an answer that Weavr read from the screen waits for its owner in every mode.
#[tokio::test(flavor = "multi_thread")]
async fn ac_5_an_answer_from_the_screen_always_waits() {
    let mut shop = shop().await;
    let agent = shop.bin.join("agy.exe").display().to_string();
    let session = shop.shares("frontend", &[&agent]);
    let id = shop.asks(&session, "auto", "Which port?").await;
    shop.until(&id, "draft").await;
    let question = shop.opens(&id).await;
    assert_eq!(question["from_screen"], true, "{question}");
    assert_eq!(question["draft"], "LIVE ANSWER: Which port?");
    assert_eq!(shop.decides(&question, "send", None).await["type"], "ok");
    let answer = shop.leaves(&id).await;
    assert_eq!(answer["body"]["text"], "LIVE ANSWER: Which port?");
}

/// AC-5, B-4: without an agent nothing can be accepted, and the owner writes the answer.
#[tokio::test(flavor = "multi_thread")]
async fn ac_5_without_an_agent_the_owner_writes_the_answer() {
    let mut shop = shop().await;
    let session = shop.shares("shell", &["cmd.exe", "/d", "/q", "/k"]);
    let id = shop.asks(&session, "manual", "Which port?").await;
    let item = shop.until(&id, "delivered").await;
    assert_eq!(
        (&item["way"], &item["agent"]),
        (&json!("none"), &json!(null))
    );
    let question = shop.opens(&id).await;
    let refused = shop.decides(&question, "accept", None).await;
    assert_eq!(
        (&refused["code"], &refused["reason"]),
        (&json!("refused"), &json!("no_agent"))
    );
    let sent = shop.decides(&question, "send", Some("Port 5173")).await;
    assert_eq!(sent["type"], "ok", "{sent}");
    let answer = shop.leaves(&id).await;
    assert_eq!(
        answer["body"],
        json!({"text": "Port 5173", "source": "owner"})
    );

    // Taken back at the relay, which this computer's own copy does not know yet.
    let id = shop.asks(&session, "manual", "And the address?").await;
    shop.until(&id, "delivered").await;
    let question = shop.opens(&id).await;
    shop.relay.grants.lock().unwrap().clear();
    let refused = shop.decides(&question, "send", Some("shop.example")).await;
    assert_eq!(
        (&refused["code"], &refused["reason"]),
        (&json!("refused"), &json!("revoked"))
    );
    assert_eq!(shop.leaves(&id).await["body"]["reason"], "revoked");

    // WR-SEC-07, of everything that this service wrote down.
    let log = std::fs::read_to_string(shop.home.path().join("daemon.log")).unwrap();
    for text in ["Which port", "Port 5173", "the address", "shop.example"] {
        assert!(!log.contains(text), "{log}");
    }
}
