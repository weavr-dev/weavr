//! What people of a team write to each other (`conversation-4`). The relay carries a message and
//! keeps none, so it stays here and at its readers, in `talk.json`, readable only by its user.
//! For whoever has no computer on it waits here, and goes when the relay says that one is back.
//! It waits until the reader's service says that it has it, where both sides can (#52): a
//! computer that fell asleep still counts as linked for a while.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use weavr_client::{TalkList, TalkState, TalkView, now_ms};
use weavr_protocol::{
    Envelope, Kind, LONGEST_TALK, PresentBody, RELAY_ACCOUNT, ReceiptBody, STATE_KEPT, TALK,
    TALK_KEPT, TalkBody, is_id,
};
use weavr_types::{iso8601_utc, ms_of_iso8601, shown_text};

use crate::account::Account;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;

/// Messages kept, the newest ones. TODO(OQ-09): how long they are kept is undecided; this only
/// bounds the file.
const KEPT: usize = 2_000;
/// So long a message waits for a reader whose computers are off.
const WAITS_MS: i64 = 14 * 24 * 3600 * 1000;
/// One of which the relay said nothing within this time is sent again. So is one that nobody
/// confirmed, then after twice the time and so on: it may be their word on it that got lost.
const RESEND_AFTER_MS: i64 = 30_000;
/// So many are sent again at once; the next turns take the others.
const AT_ONCE: usize = 25;
/// So many of those that wait go at a turn. The relay takes only some in a minute, and what is
/// written now must have room beside them.
const AT_A_TURN: usize = 10;

/// Sends an envelope if there is a link; `false` otherwise.
type Carry = Box<dyn Fn(&Envelope) -> bool + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    /// The account of this computer when it came: another one does not see it.
    account: String,
    #[serde(flatten)]
    view: TalkView,
    /// When it was last sent.
    #[serde(default)]
    tried_ms: i64,
    /// Those of `waits_for` who may have a computer on: the next turns try them again.
    #[serde(skip)]
    may_be_there: BTreeSet<String>,
    /// How often it was sent since the last news of them.
    #[serde(skip)]
    tries: u32,
}

impl Kept {
    fn new(account: String, view: TalkView) -> Kept {
        Kept {
            account,
            view,
            tried_ms: 0,
            may_be_there: BTreeSet::new(),
            tries: 0,
        }
    }

    /// Whether it is time to send it again.
    fn is_due(&self, now: i64) -> bool {
        let doubled = match self.view.state {
            TalkState::Sending => 0,
            _ if self.may_be_there.is_empty() => return false,
            _ => self.tries.saturating_sub(1).min(16),
        };
        waits(self) && now - self.tried_ms > RESEND_AFTER_MS << doubled
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    messages: Vec<Kept>,
    #[serde(skip)]
    revision: u64,
    /// The file does not have the last change.
    #[serde(skip)]
    unwritten: bool,
}

pub struct Talk {
    paths: StatePaths,
    carry: Carry,
    store: Mutex<Store>,
    /// Whether the relay of the last link knows messages.
    carried: Mutex<Option<bool>>,
    /// Whether it also passes on a reader's word that they have one.
    confirmed: Mutex<bool>,
}

fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file_of(paths: &StatePaths) -> PathBuf {
    paths.root.join("talk.json")
}

impl Talk {
    pub fn new(paths: StatePaths, carry: Carry) -> Talk {
        let kept = std::fs::read(file_of(&paths)).ok();
        let kept = kept.and_then(|b| serde_json::from_slice::<Store>(&b).ok());
        let mut store = kept.unwrap_or_default();
        // Not the number a surface may still have from an earlier service.
        store.revision = now_ms().unsigned_abs();
        Talk {
            paths,
            carry,
            store: Mutex::new(store),
            carried: Mutex::default(),
            confirmed: Mutex::default(),
        }
    }

    /// Changes the messages, and writes them down if `change` says that it did.
    fn update(&self, change: impl FnOnce(&mut Vec<Kept>) -> bool) -> bool {
        let mut store = held(&self.store);
        if !change(&mut store.messages) {
            return false;
        }
        let surplus = store.messages.len().saturating_sub(KEPT);
        store.messages.drain(..surplus);
        store.revision += 1;
        self.write(&mut store);
        true
    }

    fn write(&self, store: &mut Store) {
        let bytes = serde_json::to_vec(store).map_err(std::io::Error::from);
        let file = file_of(&self.paths);
        let written = bytes.and_then(|b| crate::ipc::transport::write_private_file(&file, &b));
        store.unwritten = written.is_err();
    }

    /// Whether the file has everything; what did not work is tried once more.
    fn is_written(&self) -> bool {
        let mut store = held(&self.store);
        if store.unwritten {
            self.write(&mut store);
        }
        !store.unwritten
    }

    fn account(&self) -> Option<Account> {
        crate::account::load(&self.paths)
    }

    // ---- For surfaces -----------------------------------------------------------------------

    pub fn list(&self, known: Option<u64>) -> Response {
        let account = self.account().map(|a| a.account_id);
        let store = held(&self.store);
        let changed = known != Some(store.revision);
        let mine = |kept: &&Kept| Some(&kept.account) == account.as_ref();
        let all = || {
            let all = store.messages.iter().filter(mine);
            all.map(|kept| kept.view.clone()).collect()
        };
        Response::Talk(Box::new(TalkList {
            revision: store.revision,
            carried: *held(&self.carried),
            messages: changed.then(all),
        }))
    }

    /// Writes to `to`, or to everybody in the team.
    pub fn send(&self, team: &str, to: Option<&str>, text: &str) -> Response {
        let text = shown_text(text).trim().to_owned();
        if text.is_empty() {
            return refusal("empty_message");
        }
        if text.len() > LONGEST_TALK {
            return refusal("message_too_long");
        }
        let Some(account) = self.account() else {
            return refusal("not_logged_in");
        };
        if !is_id(team, "") || !to.is_none_or(|to| is_id(to, "") && to != account.account_id) {
            return refusal("member_not_found");
        }
        if *held(&self.carried) == Some(false) {
            return refusal("server_too_old");
        }
        let view = TalkView {
            id: crate::conversation::new_id("msg"),
            team: team.to_owned(),
            room: to.unwrap_or(team).to_owned(),
            login: account.login,
            mine: true,
            text,
            at_ms: now_ms(),
            unread: false,
            state: TalkState::Sending,
            waits_for: Vec::new(),
        };
        let id = view.id.clone();
        self.update(|all| {
            all.push(Kept::new(account.account_id, view));
            true
        });
        self.carry_these(|kept| kept.view.id == id, None, 1);
        Response::Saved
    }

    /// Another account may be here now: what a surface has is not to be shown as this one's.
    pub fn account_changed(&self) {
        held(&self.store).revision += 1;
    }

    pub fn read(&self, room: &str) -> Response {
        let account = self.account().map(|a| a.account_id);
        self.update(|all| {
            let of_room =
                |k: &&mut Kept| k.view.room == room && Some(&k.account) == account.as_ref();
            let unread = all.iter_mut().filter(of_room).filter(|k| k.view.unread);
            unread.map(|kept| kept.view.unread = false).count() > 0
        });
        Response::Saved
    }

    // ---- To the relay -----------------------------------------------------------------------

    /// Sends the first `most` that `which` names: to `only` one account, or to all that still
    /// wait.
    fn carry_these(&self, which: impl Fn(&Kept) -> bool, only: Option<&str>, most: usize) {
        let Some(account) = self.account().map(|a| a.account_id) else {
            return;
        };
        // Not before the relay said that it can: an older one answers with an error only.
        if *held(&self.carried) != Some(true) {
            return;
        }
        let now = now_ms();
        let these: Vec<Kept> = {
            let mut store = held(&self.store);
            let mine = |k: &&mut Kept| k.view.mine && k.account == account;
            let these = store.messages.iter_mut().filter(mine);
            let these = these.filter(|k| which(k)).take(most);
            let tried = these.map(|kept| {
                kept.tried_ms = now;
                kept.tries = kept.tries.saturating_add(1);
                kept.clone()
            });
            tried.collect()
        };
        for kept in these {
            if !(self.carry)(&envelope(&kept.view, only)) {
                return;
            }
        }
    }

    /// `account`, or everybody that is waited for, may have a computer on now: what waits for
    /// them goes, as much as may go at once, and the rest at the next turns.
    fn try_again(&self, account: Option<&str>) {
        let meant = |waiting: &String| account.is_none_or(|a| a == waiting);
        for kept in &mut held(&self.store).messages {
            let there = kept.view.waits_for.iter().filter(|a| meant(a));
            let there: Vec<String> = there.cloned().collect();
            if !there.is_empty() {
                kept.may_be_there.extend(there);
                kept.tries = 0;
            }
        }
        let theirs = |k: &Kept| account.is_none() || k.view.waits_for.iter().any(meant);
        self.carry_these(|k| waits(k) && theirs(k), account, AT_ONCE);
    }

    /// A link stands, and the relay named what it can do.
    pub fn linked(&self, features: &[String]) {
        let named = |feature: &str| features.iter().any(|f| f == feature);
        *held(&self.carried) = Some(named(TALK));
        *held(&self.confirmed) = named(TALK_KEPT);
        self.try_again(None);
    }

    /// Now and then while linked: what got lost goes again, and what waited too long ends.
    pub fn turn(&self) {
        let now = now_ms();
        self.update(|all| {
            let late = |k: &&mut Kept| waits(k) && now - k.view.at_ms > WAITS_MS;
            let late = all.iter_mut().filter(late);
            late.map(|k| k.view.state = TalkState::GivenUp).count() > 0
        });
        let unanswered = |k: &Kept| k.view.state == TalkState::Sending;
        self.carry_these(|k| unanswered(k) && k.is_due(now), None, AT_ONCE);
        self.carry_these(|k| !unanswered(k) && k.is_due(now), None, AT_A_TURN);
    }

    // ---- From the relay ---------------------------------------------------------------------

    /// Whether this envelope was for here.
    pub fn on_envelope(&self, e: &Envelope) -> bool {
        match e.kind {
            Kind::Talk => self.on_talk(e),
            Kind::Present if e.sender_account_id.as_deref() == Some(RELAY_ACCOUNT) => {
                if let Ok(body) = serde_json::from_value::<PresentBody>(e.body.clone()) {
                    self.try_again(Some(&body.account));
                }
            }
            Kind::Present => {}
            Kind::Receipt | Kind::Error if e.request_id.is_none() => return self.on_reply(e),
            _ => return false,
        }
        true
    }

    fn on_talk(&self, e: &Envelope) {
        let (Some(me), Some(from), Some(team)) = (self.account(), &e.sender_account_id, &e.team_id)
        else {
            return;
        };
        let Ok(body) = serde_json::from_value::<TalkBody>(e.body.clone()) else {
            return;
        };
        let mine = *from == me.account_id;
        let room = match (body.to_all, mine) {
            (true, _) => Some(team),
            (false, false) => Some(from),
            // Written on another computer of this account.
            (false, true) => body.to.first(),
        };
        let Some(room) = room.filter(|room| is_id(room, "")) else {
            return;
        };
        let text = shown_text(&body.text).trim().to_owned();
        let names = is_id(&e.message_id, "msg_") && is_id(team, "") && is_id(from, "");
        if !names || text.is_empty() || body.text.len() > LONGEST_TALK {
            return;
        }
        let word = kept_receipt(&e.message_id, team, from);
        let now = now_ms();
        let view = TalkView {
            id: e.message_id.clone(),
            team: team.clone(),
            room: room.clone(),
            login: shown_text(&body.from.map(|f| f.login).unwrap_or_default()),
            mine,
            text,
            // Another computer's clock may be ahead.
            at_ms: ms_of_iso8601(&e.sent_at).map_or(now, |at| at.min(now)),
            unread: !mine,
            state: TalkState::Sent,
            waits_for: Vec::new(),
        };
        self.update(|all| {
            // The same id of somebody else is another message, and not a way to hide this one.
            let same = |k: &Kept| k.view.id == view.id && k.view.login == view.login;
            if all.iter().any(|k| k.account == me.account_id && same(k)) {
                return false;
            }
            // One that waited for this computer stands where it was written. Its time came in whole
            // seconds: within the same one it stands last, or an answer would precede its question.
            let second = |ms: i64| ms.div_euclid(1000);
            let at = all.partition_point(|k| second(k.view.at_ms) <= second(view.at_ms));
            all.insert(at, Kept::new(me.account_id, view));
            true
        });
        // Also for one that was here already: the word on it may have got lost.
        if !mine && *held(&self.confirmed) && self.is_written() {
            (self.carry)(&word);
        }
    }

    /// The relay's word on a message of this computer; `false` if it is about something else.
    fn on_reply(&self, e: &Envelope) -> bool {
        let Some(id) = e.in_reply_to.as_deref().filter(|id| is_id(id, "msg_")) else {
            return false;
        };
        if e.sender_account_id.as_deref() != Some(RELAY_ACCOUNT) {
            return false;
        }
        let known = |k: &&mut Kept| k.view.mine && k.view.id == id;
        if e.kind == Kind::Error {
            let code = e.body["code"].as_str().unwrap_or("failed").to_owned();
            return self.update(|all| {
                let kept = all.iter_mut().find(known);
                kept.is_some_and(|kept| {
                    // Too many at once: it goes at a later turn.
                    if code != "limit_exceeded" && code != "internal" {
                        kept.view.state = TalkState::Refused(shown_text(&code));
                        kept.view.waits_for.clear();
                    }
                    true
                })
            });
        }
        let Ok(body) = serde_json::from_value::<ReceiptBody>(e.body.clone()) else {
            return false;
        };
        self.update(|all| {
            let Some(kept) = all.iter_mut().find(known) else {
                return false;
            };
            let first = kept.view.state == TalkState::Sending;
            if first && body.state == STATE_KEPT {
                // Who else is to get it, only the relay's own answer says.
                return true;
            }
            let waits = &mut kept.view.waits_for;
            if first {
                *waits = [&body.missing[..], &body.on_the_way].concat();
                kept.tries = 1;
            }
            let done: BTreeSet<&String> = body.reached.iter().chain(&body.gone).collect();
            waits.retain(|account| !done.contains(account) && is_id(account, ""));
            let there = &mut kept.may_be_there;
            there.extend(body.on_the_way);
            there.retain(|account| waits.contains(account) && !body.missing.contains(account));
            kept.view.state = TalkState::Sent;
            true
        })
    }
}

/// Whether somebody is still to get it.
fn waits(kept: &Kept) -> bool {
    match kept.view.state {
        TalkState::Sending => true,
        TalkState::Sent => !kept.view.waits_for.is_empty(),
        _ => false,
    }
}

fn envelope(view: &TalkView, only: Option<&str>) -> Envelope {
    let to_all = view.room == view.team;
    let to = match (only, view.waits_for.as_slice()) {
        (Some(only), _) => vec![only.to_owned()],
        (None, []) if to_all => Vec::new(),
        (None, []) => vec![view.room.clone()],
        (None, waiting) => waiting.to_vec(),
    };
    let body = serde_json::to_value(TalkBody {
        text: view.text.clone(),
        to_all,
        to,
        from: None,
    });
    let (id, body) = (view.id.clone(), body.unwrap_or_default());
    from_here(Kind::Talk, id, &view.team, view.at_ms, body)
}

/// This computer's word that it has the message `id`, which `author` wrote.
fn kept_receipt(id: &str, team: &str, author: &str) -> Envelope {
    let body = serde_json::to_value(ReceiptBody {
        message_id: id.to_owned(),
        state: STATE_KEPT.into(),
        author: Some(author.to_owned()),
        ..ReceiptBody::default()
    });
    let (own, body) = (crate::conversation::new_id("msg"), body.unwrap_or_default());
    let mut receipt = from_here(Kind::Receipt, own, team, now_ms(), body);
    receipt.in_reply_to = Some(id.to_owned());
    receipt
}

fn from_here(kind: Kind, message_id: String, team: &str, at_ms: i64, body: Value) -> Envelope {
    Envelope {
        version: weavr_protocol::VERSION,
        kind,
        message_id,
        conversation_id: None,
        request_id: None,
        grant_id: None,
        in_reply_to: None,
        team_id: Some(team.to_owned()),
        sender_device_id: None,
        sender_account_id: None,
        target_session_id: None,
        sent_at: iso8601_utc(at_ms),
        body,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    struct Desk {
        talk: Talk,
        sent: Arc<Mutex<Vec<Envelope>>>,
        dir: tempfile::TempDir,
    }

    fn desk(login: &str) -> Desk {
        let dir = tempfile::tempdir().unwrap();
        log_in(&dir, login);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let talk = open(&dir, &sent);
        talk.linked(&named(&[TALK, TALK_KEPT]));
        Desk { talk, sent, dir }
    }

    fn named(features: &[&str]) -> Vec<String> {
        features.iter().map(|&f| f.to_owned()).collect()
    }

    fn log_in(dir: &tempfile::TempDir, login: &str) {
        let account = json!({"server": "http://x", "account_id": format!("acc_{login}"), "login": login,
            "device_id": "dev_1", "device_name": "pc"});
        std::fs::write(dir.path().join("account.json"), account.to_string()).unwrap();
    }

    fn open(dir: &tempfile::TempDir, sent: &Arc<Mutex<Vec<Envelope>>>) -> Talk {
        let paths = StatePaths::at(dir.path());
        let sent = Arc::clone(sent);
        let carry = move |e: &Envelope| {
            held(&sent).push(e.clone());
            true
        };
        Talk::new(paths, Box::new(carry))
    }

    impl Desk {
        fn sent(&self) -> Vec<Envelope> {
            std::mem::take(&mut *held(&self.sent))
        }

        fn views(&self) -> Vec<TalkView> {
            match self.talk.list(None) {
                Response::Talk(list) => list.messages.unwrap(),
                other => panic!("{other:?}"),
            }
        }

        fn receipt(&self, id: &str, reached: &[&str], missing: &[&str]) {
            self.told(id, "sent", json!({"reached": reached, "missing": missing}));
        }

        /// The relay's receipt with `state` and with what `body` has beside it.
        fn told(&self, id: &str, state: &str, mut body: Value) {
            body["message_id"] = json!(id);
            body["state"] = json!(state);
            let mut e = weavr_protocol::from_relay(Kind::Receipt, "msg_r".into(), "x".into(), body);
            e.in_reply_to = Some(id.to_owned());
            assert!(self.talk.on_envelope(&e));
        }

        fn hears(&self, from: &str, id: &str, body: Value) {
            self.hears_at("2026-12-25T09:15:00Z", from, id, body);
        }

        fn hears_at(&self, at: &str, from: &str, id: &str, body: Value) {
            let body = json!({"from": {"login": from, "device": "pc"}, "text": body["text"], "to_all": body["to_all"],
                "to": body.get("to").cloned().unwrap_or(json!([]))});
            let mut e = weavr_protocol::from_relay(Kind::Talk, id.into(), at.into(), body);
            weavr_protocol::stamp_sender(&mut e, &format!("acc_{from}"), "dev_9");
            e.team_id = Some("team_1".into());
            self.talk.on_envelope(&e);
        }
    }

    fn present(account: &str) -> Envelope {
        let body = json!({"account": account});
        weavr_protocol::from_relay(Kind::Present, "msg_p".into(), "x".into(), body)
    }

    #[test]
    fn what_nobody_took_waits_and_goes_when_its_reader_is_back() {
        let d = desk("elif");
        assert_eq!(
            d.talk.send("team_1", None, " hello \u{1b}[2J"),
            Response::Saved
        );
        let first = d.sent().remove(0);
        assert_eq!(first.body, json!({"text": "hello [2J", "to_all": true}));
        assert_eq!(d.views()[0].state, TalkState::Sending);
        d.receipt(&first.message_id, &["acc_can"], &["acc_deniz"]);
        let view = d.views().remove(0);
        assert_eq!(
            (view.state, view.waits_for),
            (TalkState::Sent, vec!["acc_deniz".to_owned()])
        );
        // Somebody else is back.
        d.talk.on_envelope(&present("acc_can"));
        assert!(d.sent().is_empty());
        d.talk.on_envelope(&present("acc_deniz"));
        let again = d.sent().remove(0);
        assert_eq!(
            (&again.message_id, &again.sent_at),
            (&first.message_id, &first.sent_at)
        );
        assert_eq!(
            again.body,
            json!({"text": "hello [2J", "to_all": true, "to": ["acc_deniz"]})
        );
        d.receipt(&first.message_id, &["acc_deniz"], &[]);
        assert!(d.views()[0].waits_for.is_empty());
        d.talk.on_envelope(&present("acc_deniz"));
        assert!(d.sent().is_empty(), "it has it");
    }

    #[test]
    fn it_waits_for_a_link_and_over_a_restart() {
        let d = desk("elif");
        *held(&d.talk.carried) = None;
        assert_eq!(
            d.talk.send("team_1", Some("acc_deniz"), "later"),
            Response::Saved
        );
        assert!(d.sent().is_empty());
        let again = open(&d.dir, &d.sent);
        again.linked(&named(&[TALK]));
        let sent = d.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].body,
            json!({"text": "later", "to_all": false, "to": ["acc_deniz"]})
        );
        again.turn();
        assert!(d.sent().is_empty(), "the relay still has time to answer");
    }

    /// Between computers a time has no parts of a second.
    #[test]
    fn a_quick_answer_stands_below_what_it_answers() {
        let d = desk("deniz");
        d.talk.send("team_1", None, "Could you look?");
        let asked = d.views().remove(0).at_ms;
        d.talk.update(|all| {
            all[0].view.at_ms = asked - asked % 1000 + 900;
            true
        });
        let same_second = iso8601_utc(asked);
        d.hears_at(
            &same_second,
            "elif",
            "msg_9",
            json!({"text": "Yes", "to_all": true}),
        );
        let texts: Vec<_> = d.views().into_iter().map(|v| v.text).collect();
        assert_eq!(texts, ["Could you look?", "Yes"]);
    }

    #[test]
    fn a_message_is_there_once_in_its_room_and_unread_until_it_is_read() {
        let d = desk("deniz");
        let said = json!({"text": "look\u{202e} at this", "to_all": false, "to": ["acc_deniz"]});
        d.hears("elif", "msg_1", said.clone());
        d.hears("elif", "msg_1", said);
        d.hears("can", "msg_2", json!({"text": "hi all", "to_all": true}));
        let views = d.views();
        assert_eq!(views.len(), 2);
        let rooms: Vec<_> = views
            .iter()
            .map(|v| (v.room.as_str(), v.unread, v.mine))
            .collect();
        assert_eq!(rooms, [("acc_elif", true, false), ("team_1", true, false)]);
        assert_eq!(views[0].text, "look at this");
        d.talk.read("acc_elif");
        assert_eq!(
            d.views().iter().map(|v| v.unread).collect::<Vec<_>>(),
            [false, true]
        );
        // From this person's other computer.
        d.hears(
            "deniz",
            "msg_3",
            json!({"text": "on it", "to_all": false, "to": ["acc_elif"]}),
        );
        let last = d.views().remove(2);
        assert_eq!(
            (last.room.as_str(), last.mine, last.unread),
            ("acc_elif", true, false)
        );
    }

    #[test]
    fn another_account_on_this_computer_sees_nothing_of_it() {
        let d = desk("deniz");
        d.hears(
            "elif",
            "msg_1",
            json!({"text": "private", "to_all": false, "to": ["acc_deniz"]}),
        );
        assert_eq!(d.sent().len(), 1, "that it is here");
        let Response::Talk(before) = d.talk.list(None) else {
            panic!("no list");
        };
        log_in(&d.dir, "mert");
        assert!(d.views().is_empty());
        // `identity-2` AC-6: nor does a surface that has the messages of the one before.
        d.talk.account_changed();
        let Response::Talk(now) = d.talk.list(Some(before.revision)) else {
            panic!("no list");
        };
        assert_eq!(now.messages, Some(Vec::new()));
        d.talk.linked(&named(&[TALK]));
        assert!(d.sent().is_empty());
    }

    #[test]
    fn an_older_relay_is_not_sent_any() {
        let d = desk("elif");
        d.talk.linked(&[]);
        assert_eq!(
            d.talk.send("team_1", None, "hello"),
            refusal("server_too_old")
        );
        assert!(d.sent().is_empty() && d.views().is_empty());
    }

    #[test]
    fn what_the_relay_refuses_says_why_and_what_is_too_much_goes_later() {
        let d = desk("elif");
        let refuse = |id: &str, code: &str| {
            let body = json!({"code": code, "detail": "x"});
            let mut e = weavr_protocol::from_relay(Kind::Error, "msg_e".into(), "x".into(), body);
            e.in_reply_to = Some(id.to_owned());
            assert!(d.talk.on_envelope(&e));
        };
        d.talk.send("team_1", None, "one");
        refuse(&d.sent()[0].message_id, "limit_exceeded");
        assert_eq!(d.views()[0].state, TalkState::Sending);
        refuse(&d.views()[0].id, "not_available");
        assert_eq!(
            d.views()[0].state,
            TalkState::Refused("not_available".into())
        );
        assert_eq!(d.talk.send("team_1", None, " \n"), refusal("empty_message"));
        let long = "x".repeat(LONGEST_TALK + 1);
        assert_eq!(
            d.talk.send("team_1", None, &long),
            refusal("message_too_long")
        );
    }

    /// A surface that has the newest does not get all of them again.
    #[test]
    fn only_a_change_brings_the_messages() {
        let d = desk("elif");
        let Response::Talk(first) = d.talk.list(None) else {
            panic!()
        };
        let Response::Talk(same) = d.talk.list(Some(first.revision)) else {
            panic!()
        };
        assert_eq!((same.messages, same.carried), (None, Some(true)));
        d.talk.send("team_1", None, "one");
        let Response::Talk(new) = d.talk.list(Some(first.revision)) else {
            panic!()
        };
        assert_eq!(new.messages.unwrap().len(), 1);
    }

    /// The time since the messages were last sent, as if it had passed.
    fn pass(d: &Desk, ms: i64) {
        d.talk.update(|all| {
            all.iter_mut().for_each(|k| k.tried_ms -= ms);
            true
        });
    }

    fn waits_for(d: &Desk) -> Vec<String> {
        d.views().remove(0).waits_for
    }

    /// #52: a computer that fell asleep is sent a message and never takes it.
    #[test]
    fn a_reader_is_waited_for_until_their_computer_has_it() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        let on_the_way = json!({"on_the_way": ["acc_deniz"], "missing": ["acc_can"]});
        d.told(&id, "sent", on_the_way);
        assert_eq!(d.views()[0].state, TalkState::Sent);
        let mut both = waits_for(&d);
        both.sort();
        assert_eq!(both, ["acc_can", "acc_deniz"]);
        // It slept, and is back.
        d.talk.on_envelope(&present("acc_deniz"));
        assert_eq!(d.sent()[0].body["to"], json!(["acc_deniz"]));
        d.told(&id, "sent", json!({"on_the_way": ["acc_deniz"]}));
        d.told(&id, STATE_KEPT, json!({"reached": ["acc_deniz"]}));
        assert_eq!(waits_for(&d), ["acc_can"]);
        d.talk.on_envelope(&present("acc_deniz"));
        assert!(d.sent().is_empty(), "it has it");
    }

    #[test]
    fn a_readers_word_before_the_relays_takes_nobody_else_off_the_list() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.told(&id, STATE_KEPT, json!({"reached": ["acc_deniz"]}));
        assert_eq!(d.views()[0].state, TalkState::Sending);
        d.told(
            &id,
            "sent",
            json!({"missing": ["acc_can"], "reached": ["acc_deniz"]}),
        );
        assert_eq!(waits_for(&d), ["acc_can"]);
    }

    /// The receipt of a reader who stays linked can get lost.
    #[test]
    fn what_nobody_confirms_goes_again_and_ever_more_seldom() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.told(&id, "sent", json!({"on_the_way": ["acc_deniz"]}));
        d.talk.turn();
        assert!(d.sent().is_empty(), "it had no time yet");
        for pauses in [1, 2, 4, 8] {
            pass(&d, pauses * RESEND_AFTER_MS - 1000);
            d.talk.turn();
            assert!(d.sent().is_empty(), "not before {pauses}");
            pass(&d, 2000);
            d.talk.turn();
            assert_eq!(d.sent().len(), 1, "after {pauses}");
        }
        // The relay closed the link of a computer that sleeps: now its return is waited for.
        d.told(&id, "sent", json!({"missing": ["acc_deniz"]}));
        pass(&d, WAITS_MS / 2);
        d.talk.turn();
        assert!(d.sent().is_empty());
        assert_eq!(waits_for(&d), ["acc_deniz"]);
    }

    #[test]
    fn all_that_waited_for_somebody_goes_when_they_are_back_not_only_the_first() {
        let d = desk("elif");
        for i in 0..AT_ONCE + 5 {
            d.talk.send("team_1", Some("acc_deniz"), &format!("no {i}"));
        }
        for e in d.sent() {
            d.receipt(&e.message_id, &[], &["acc_deniz"]);
        }
        pass(&d, RESEND_AFTER_MS + 1000);
        d.talk.turn();
        assert!(d.sent().is_empty(), "nobody is there");
        d.talk.on_envelope(&present("acc_deniz"));
        let first = d.sent();
        assert_eq!(first.len(), AT_ONCE);
        for e in &first {
            d.receipt(&e.message_id, &["acc_deniz"], &[]);
        }
        d.talk.turn();
        assert_eq!(d.sent().len(), 5);
    }

    /// Above its limit the relay takes nothing, so what waited leaves room for what is written now.
    #[test]
    fn what_is_new_does_not_stand_behind_what_waited() {
        let d = desk("elif");
        for i in 0..2 * AT_ONCE {
            d.talk.send("team_1", Some("acc_deniz"), &format!("no {i}"));
        }
        for e in d.sent() {
            d.receipt(&e.message_id, &[], &["acc_deniz"]);
        }
        d.talk.on_envelope(&present("acc_deniz"));
        d.sent();
        d.talk.send("team_1", Some("acc_can"), "new");
        assert_eq!(d.sent().len(), 1, "the relay says nothing to it");
        pass(&d, RESEND_AFTER_MS + 1000);
        d.talk.turn();
        let sent = d.sent();
        assert_eq!(sent[0].body["text"], "new");
        assert!(sent.len() <= AT_ONCE / 2, "{}", sent.len());
    }

    #[test]
    fn whoever_left_the_team_is_not_waited_for() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.receipt(&id, &[], &["acc_can", "acc_deniz"]);
        // An answer about one of them says nothing of the other.
        d.receipt(&id, &[], &["acc_can"]);
        assert_eq!(waits_for(&d), ["acc_can", "acc_deniz"]);
        d.told(
            &id,
            "sent",
            json!({"missing": ["acc_can"], "gone": ["acc_deniz"]}),
        );
        assert_eq!(waits_for(&d), ["acc_can"]);
    }

    /// Also when it comes again: the first word on it may have been lost.
    #[test]
    fn a_reader_says_that_it_has_a_message_each_time_it_comes() {
        let d = desk("deniz");
        let said = json!({"text": "look", "to_all": true});
        for _ in 0..2 {
            d.hears("elif", "msg_1", said.clone());
            let word = d.sent().remove(0);
            assert_eq!(
                (word.kind, word.in_reply_to.as_deref(), &word.body),
                (
                    Kind::Receipt,
                    Some("msg_1"),
                    &json!({"message_id": "msg_1", "state": "kept", "author": "acc_elif"})
                )
            );
        }
        assert_eq!(d.views().len(), 1);
        // Neither its own, from another computer, nor what cannot be read.
        d.hears("deniz", "msg_2", said.clone());
        d.hears("elif", "msg_3", json!({"text": "\u{1b}", "to_all": true}));
        assert!(d.sent().is_empty());
        // A relay from before it would not know what this is.
        d.talk.linked(&named(&[TALK]));
        d.hears("elif", "msg_4", said);
        assert!(d.sent().is_empty());
        assert_eq!(d.views().len(), 3);
    }

    #[test]
    fn a_message_that_could_not_be_written_down_is_not_confirmed() {
        let d = desk("deniz");
        let file = file_of(&StatePaths::at(d.dir.path()));
        std::fs::create_dir(&file).unwrap();
        let said = json!({"text": "look", "to_all": true});
        d.hears("elif", "msg_1", said.clone());
        assert!(d.sent().is_empty());
        std::fs::remove_dir(&file).unwrap();
        d.hears("elif", "msg_1", said);
        assert_eq!(d.sent().len(), 1);
        assert!(std::fs::read_to_string(&file).unwrap().contains("look"));
        assert_eq!(d.views().len(), 1);
    }

    /// Nobody but the relay says who is there and what came of a message.
    #[test]
    fn only_the_relays_word_counts() {
        let d = desk("elif");
        d.talk.send("team_1", Some("acc_deniz"), "hello");
        let id = d.sent()[0].message_id.clone();
        d.receipt(&id, &[], &["acc_deniz"]);
        let mut false_word = present("acc_deniz");
        weavr_protocol::stamp_sender(&mut false_word, "acc_mallory", "dev_m");
        d.talk.on_envelope(&false_word);
        assert!(d.sent().is_empty());
    }
}
