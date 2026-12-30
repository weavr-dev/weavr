//! Several computers with the services of their people, and a server between them that does what
//! 4.2 says, or lies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod by_list;
mod for_people;
mod held_here;
mod signs;
mod surfaces;
mod table;

use std::sync::atomic::{AtomicI64, Ordering};

use serde_json::{Value, json};
use weavr_client::{TalkList, TalkState, TalkView};
use weavr_protocol::sealed::SealedTalkBody;
use weavr_protocol::sealed::{HELD_AT_ONCE, Held, HeldNextBody, SEALED_HELD};
use weavr_protocol::{Envelope, Kind, RELAY_ACCOUNT, TALK, TALK_KEPT, from_relay, stamp_sender};

use super::super::Carry;
use super::*;
use crate::ipc::Response;
use crate::paths::StatePaths;
use crate::team_keys::{AccountId, Computer, DeviceId, TeamKey};

const TEAM: &str = "team_shop";

/// One computer of `login`, with the key that the server names for it.
struct Pc {
    login: &'static str,
    device: &'static str,
    dir: tempfile::TempDir,
    own: Own,
    keys: Arc<Keys>,
    talk: Talk,
    sent: Arc<Mutex<Vec<Envelope>>>,
    /// How far its clock is ahead.
    ahead: Arc<AtomicI64>,
    is_on: bool,
}

fn acc(login: &str) -> String {
    format!("acc_{login}")
}

fn account(login: &str, device: &str) -> Account {
    let account = json!({"server": "https://weavr.example.org", "account_id": acc(login),
        "login": login, "device_id": device, "device_name": device});
    serde_json::from_value(account).unwrap()
}

fn with_key(login: &str, device: &str) -> Own {
    let computer = Computer {
        account: AccountId::read(&acc(login)).unwrap(),
        device: DeviceId::read(device).unwrap(),
    };
    let key = TeamKey::generate().unwrap();
    Own::Ready(Arc::new(Here { computer, key }))
}

const FAR: &str = "2999-12-31";
const PAST: &str = "2026-01-01";

type Parts = (Talk, Arc<Keys>, Arc<Mutex<Vec<Envelope>>>, Arc<AtomicI64>);

/// Its service, as it starts in `dir`.
fn starts(dir: &tempfile::TempDir, day: &str) -> Parts {
    let paths = StatePaths::at(dir.path());
    let sent = Arc::new(Mutex::new(Vec::new()));
    let out = Arc::clone(&sent);
    let carry: Carry = Box::new(move |_, e| {
        held(&out).push(e.clone());
        true
    });
    let day = Arc::new(LastDay::new(&paths, Some(day)));
    let its = Arc::clone(&day);
    let keys = Arc::new(Keys::new(&paths, Box::new(move || its.is_over())));
    let mut talk = Talk::new(paths, carry).sealing(Arc::clone(&keys), day);
    let ahead = Arc::new(AtomicI64::new(0));
    let clock = Arc::clone(&ahead);
    let seal = talk.seal.as_mut().unwrap();
    seal.clock = Box::new(move || now_ms() + clock.load(Ordering::Relaxed));
    (talk, keys, sent, ahead)
}

impl Pc {
    fn new(login: &'static str, device: &'static str, own: Own, day: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let text = serde_json::to_vec(&account(login, device)).unwrap();
        std::fs::write(dir.path().join("account.json"), text).unwrap();
        let (talk, keys, sent, ahead) = starts(&dir, day);
        Pc {
            login,
            device,
            dir,
            own,
            keys,
            talk,
            sent,
            ahead,
            is_on: true,
        }
    }

    fn list(&self, sealed: bool) -> TalkList {
        match self.talk.list_for(None, sealed) {
            Response::Talk(list) => *list,
            other => panic!("{other:?}"),
        }
    }

    fn views(&self) -> Vec<TalkView> {
        self.list(true).messages.unwrap()
    }

    fn texts(&self) -> Vec<String> {
        self.views().into_iter().map(|v| v.text).collect()
    }

    /// Without those about one's own computers from the first day, which most of these have (N-1).
    fn lines(&self) -> Vec<TalkLine> {
        let mut lines = self.list(true).lines.unwrap();
        lines.retain(|l| l.case != LineCase::OwnFirstSeen);
        lines
    }

    fn cases(&self) -> Vec<LineCase> {
        self.lines().into_iter().map(|l| l.case).collect()
    }

    fn public(&self) -> Option<String> {
        match &self.own {
            Own::Ready(here) => Some(here.key.public().clone().into()),
            _ => None,
        }
    }

    fn write(&self, to: Option<&str>, text: &str) {
        let to = to.map(acc);
        let written = self.talk.send(TEAM, to.as_deref(), text);
        assert_eq!(written, Response::Saved);
    }
}

/// The server, and everybody's computers.
struct World {
    pcs: Vec<Pc>,
    /// Who is in the team.
    team: Vec<&'static str>,
    /// Whether it names `sealed.1`.
    seals: bool,
    /// The keys and names it lies about: a computer and what it says of its key.
    lies: Vec<(&'static str, Option<String>)>,
    /// What it calls somebody, instead of their login.
    calls: Vec<(&'static str, &'static str)>,
    /// Computers it does not name.
    hides: Vec<&'static str>,
    /// Everything that it ever got.
    got: Vec<Envelope>,
    /// What it does with what it passes on, before a computer gets it.
    meddles: Box<dyn Fn(&mut Envelope)>,
    /// Whether it holds what is for a computer that is away, and what it holds: for which computer, and
    /// whether that got it on this link.
    holds: bool,
    held: std::cell::RefCell<Vec<(String, Envelope, bool)>>,
}

impl World {
    fn new(pcs: Vec<Pc>) -> World {
        World::of(pcs, true)
    }

    fn of(pcs: Vec<Pc>, seals: bool) -> World {
        let mut team: Vec<&str> = pcs.iter().map(|pc| pc.login).collect();
        team.sort_unstable();
        team.dedup();
        let mut world = World {
            pcs,
            team,
            seals,
            lies: Vec::new(),
            calls: Vec::new(),
            hides: Vec::new(),
            got: Vec::new(),
            meddles: Box::new(|_| {}),
            holds: false,
            held: Default::default(),
        };
        for at in 0..world.pcs.len() {
            world.links(at);
        }
        world.pump();
        world
    }

    fn at(&self, device: &str) -> usize {
        let mut all = self.pcs.iter();
        all.position(|pc| pc.device == device).unwrap()
    }

    fn pc(&self, device: &str) -> &Pc {
        &self.pcs[self.at(device)]
    }

    fn person(&self, login: &str) -> Value {
        let its = self.pcs.iter().filter(|pc| pc.login == login);
        let its = its.filter(|pc| !self.hides.contains(&pc.device));
        let its = its.map(|pc| {
            let lie = self.lies.iter().find(|(device, _)| *device == pc.device);
            let key = lie.map_or_else(|| pc.public(), |(_, key)| key.clone());
            json!({"device": pc.device, "name": pc.device, "key": key})
        });
        let called = self.calls.iter().find(|(who, _)| *who == login);
        let called = called.map_or(login, |(_, now)| now);
        json!({"account": acc(login), "login": called, "computers": its.collect::<Vec<_>>()})
    }

    fn computers(&self, about: Option<&str>, people: Vec<Value>) -> Envelope {
        let mut e = from_relay(
            Kind::Computers,
            "msg_c".into(),
            "x".into(),
            json!({"people": people}),
        );
        e.team_id = about.map(str::to_owned);
        e
    }

    /// Names everybody's computers to the one at `at`.
    fn names(&self, at: usize) {
        let pc = &self.pcs[at];
        let own = self.computers(None, vec![self.person(pc.login)]);
        let there = self.team.contains(&pc.login);
        let team = self.team.iter().filter(|_| there);
        let team = team.map(|login| self.person(login)).collect();
        for e in [own, self.computers(Some(TEAM), team)] {
            assert!(pc.keys.on_envelope(&e));
        }
        pc.talk.computers_changed();
    }

    fn names_all(&self) {
        let on = (0..self.pcs.len()).filter(|at| self.pcs[*at].is_on);
        on.for_each(|at| self.names(at));
    }

    /// A new link of the computer at `at`; the others hear that its person is there.
    fn links(&mut self, at: usize) {
        self.pcs[at].is_on = true;
        let pc = &self.pcs[at];
        pc.keys
            .begins_with(&account(pc.login, pc.device), pc.own.clone());
        let mut features = vec![TALK.to_owned(), TALK_KEPT.to_owned()];
        features.extend(self.seals.then(|| SEALED.to_owned()));
        features.extend(self.holds.then(|| SEALED_HELD.to_owned()));
        for (to, _, went) in self.held.borrow_mut().iter_mut() {
            *went &= *to != pc.device;
        }
        pc.talk.linked(&features);
        if self.seals {
            self.names(at);
        }
        let mut here = from_relay(
            Kind::Present,
            "msg_p".into(),
            "x".into(),
            json!({"account": acc(pc.login)}),
        );
        here.sender_account_id = Some(RELAY_ACCOUNT.into());
        for other in self.pcs.iter().filter(|o| o.is_on && o.login != pc.login) {
            other.talk.on_envelope(&here);
        }
    }

    fn turns_off(&mut self, device: &str) {
        let at = self.at(device);
        self.pcs[at].is_on = false;
    }

    /// The service of the computer ends and starts again.
    fn restarts(&mut self, device: &str) {
        let at = self.at(device);
        let pc = &mut self.pcs[at];
        let kept = std::fs::read(pc.dir.path().join("talk.json")).unwrap();
        serde_json::from_slice::<super::super::Store>(&kept).unwrap();
        let (talk, keys, sent, ahead) = starts(&pc.dir, FAR);
        ahead.store(pc.ahead.load(Ordering::Relaxed), Ordering::Relaxed);
        (pc.talk, pc.keys, pc.sent, pc.ahead) = (talk, keys, sent, ahead);
        self.links(at);
        self.pump();
    }

    /// Carries until nobody has anything to say.
    fn pump(&mut self) {
        for _ in 0..50 {
            let mut all = Vec::new();
            for (at, pc) in self.pcs.iter().enumerate() {
                let sent = std::mem::take(&mut *held(&pc.sent));
                all.extend(sent.into_iter().filter(|_| pc.is_on).map(|e| (at, e)));
            }
            if all.is_empty() {
                return;
            }
            for (at, e) in all {
                self.got.push(e.clone());
                self.carries(at, &e);
            }
        }
        panic!("it never ends");
    }

    fn carries(&self, at: usize, e: &Envelope) {
        let from = &self.pcs[at];
        let pass = |to: &Pc, team: Option<&str>, body: Value| {
            let mut e = from_relay(e.kind, e.message_id.clone(), e.sent_at.clone(), body);
            stamp_sender(&mut e, &acc(from.login), from.device);
            e.team_id = team.map(str::to_owned);
            (self.meddles)(&mut e);
            to.talk.on_envelope(&e);
        };
        let on = || {
            self.pcs
                .iter()
                .filter(|pc| pc.is_on && pc.device != from.device)
        };
        let team = e.team_id.as_deref();
        let is_member = |a: &String| self.team.iter().any(|login| acc(login) == *a);
        match e.kind {
            Kind::SealedTalk => {
                let body: SealedTalkBody = serde_json::from_value(e.body.clone()).unwrap();
                assert!(body.is_valid() && self.seals);
                let has = |pc: &&Pc| body.boxes.iter().any(|b| b.device == pc.device);
                let its = |pc: &&Pc, a: &String| acc(pc.login) == *a && has(pc);
                let there = |a: &&String| is_member(a) && on().any(|pc| its(&pc, a));
                let (way, not): (Vec<&String>, Vec<&String>) = body.to.iter().partition(there);
                let (missing, gone): (Vec<&String>, Vec<&String>) =
                    not.into_iter().partition(|a| is_member(a));
                let (mut held, mut missing) = (Vec::new(), missing);
                for one in body.boxes.iter().filter(|_| self.holds && body.hold) {
                    let mut all = self.pcs.iter().filter(|pc| !pc.is_on);
                    let Some(pc) = all.find(|pc| pc.device == one.device) else {
                        continue;
                    };
                    held.extend(missing.extract_if(.., |a| **a == acc(pc.login)));
                    let read = json!({"content": body.content, "box": one.r#box});
                    self.keeps(from, pc.device, e, read);
                }
                self.receipt(
                    from,
                    e,
                    json!({"on_the_way": way, "missing": missing, "gone": gone, "held": held}),
                );
                for one in &body.boxes {
                    let owner = on().find(|pc| pc.device == one.device);
                    let meant =
                        |pc: &&Pc| pc.login == from.login || body.to.contains(&acc(pc.login));
                    if let Some(pc) = owner.filter(meant) {
                        let read = json!({"content": body.content, "box": one.r#box});
                        pass(pc, team, read);
                    }
                }
            }
            Kind::SealedNote => {
                let to = on().find(|pc| e.body["device"] == pc.device);
                if to.is_none() && self.holds && e.body["hold"] == true {
                    let device = e.body["device"].as_str().unwrap();
                    self.keeps(from, device, e, e.body.clone());
                }
                to.into_iter().for_each(|pc| pass(pc, None, e.body.clone()));
            }
            Kind::HeldNext => self.next(from, e),
            Kind::Talk => {
                let named: Vec<String> =
                    serde_json::from_value(e.body["to"].clone()).unwrap_or_default();
                let readers: Vec<String> = match named.is_empty() {
                    true => self
                        .team
                        .iter()
                        .filter(|l| **l != from.login)
                        .map(|l| acc(l))
                        .collect(),
                    false => named,
                };
                let there = |a: &&String| is_member(a) && on().any(|pc| acc(pc.login) == **a);
                let (way, not): (Vec<&String>, Vec<&String>) = readers.iter().partition(there);
                let (missing, gone): (Vec<&String>, Vec<&String>) =
                    not.into_iter().partition(|a| is_member(a));
                self.receipt(
                    from,
                    e,
                    json!({"on_the_way": way, "missing": missing, "gone": gone}),
                );
                let mut body = e.body.clone();
                body["from"] = json!({"login": from.login, "device": from.device});
                for pc in on().filter(|pc| pc.login == from.login || way.contains(&&acc(pc.login)))
                {
                    pass(pc, team, body.clone());
                }
            }
            // A reader's word on a message that was not locked.
            Kind::Receipt => {
                let author = e.body["author"].as_str().unwrap();
                let id = e.in_reply_to.as_deref();
                for pc in on().filter(|pc| acc(pc.login) == author) {
                    let said =
                        json!({"message_id": id, "state": "kept", "reached": [acc(from.login)]});
                    self.receipt_of(pc, id.unwrap(), said);
                }
            }
            other => panic!("{other:?}"),
        }
    }

    /// Holds it for `device`, in the place of what is there under that id.
    fn keeps(&self, from: &Pc, device: &str, e: &Envelope, body: Value) {
        let mut kept = from_relay(e.kind, e.message_id.clone(), e.sent_at.clone(), body);
        stamp_sender(&mut kept, &acc(from.login), from.device);
        kept.team_id.clone_from(&e.team_id);
        let mut held = self.held.borrow_mut();
        let its = |(to, there, _): &(String, Envelope, bool)| {
            to == device && there.message_id == kept.message_id
        };
        held.retain(|one| !its(one));
        held.push((device.to_owned(), kept, false));
    }

    fn next(&self, to: &Pc, e: &Envelope) {
        assert!(self.holds, "it does not know this");
        let body: HeldNextBody = serde_json::from_value(e.body.clone()).unwrap();
        assert!(body.is_valid(), "{:?}", e.body);
        let next: Vec<Envelope> = {
            let mut held = self.held.borrow_mut();
            held.retain(|(device, e, _)| {
                let author = e.sender_account_id.as_deref().unwrap();
                let named = |d: &Held| d.author == author && d.message_id == e.message_id;
                device != to.device || !body.done.iter().any(named)
            });
            let new = held
                .iter_mut()
                .filter(|(device, _, went)| device == to.device && !went);
            let new = new.take(HELD_AT_ONCE).map(|(_, e, went)| {
                *went = true;
                e.clone()
            });
            new.collect()
        };
        let many = next.len();
        for (n, mut e) in next.into_iter().enumerate() {
            e.body["held_left"] = json!(many - 1 - n);
            to.talk.on_envelope(&e);
        }
    }

    fn receipt(&self, to: &Pc, e: &Envelope, mut body: Value) {
        body["message_id"] = json!(e.message_id);
        body["state"] = json!("sent");
        self.receipt_of(to, &e.message_id, body);
    }

    fn receipt_of(&self, to: &Pc, id: &str, body: Value) {
        let mut said = from_relay(Kind::Receipt, "msg_r".into(), "x".into(), body);
        said.in_reply_to = Some(id.to_owned());
        to.talk.on_envelope(&said);
    }

    /// How many envelopes of `kind` it got since the last look.
    fn takes(&mut self, kind: Kind) -> Vec<Envelope> {
        let all = std::mem::take(&mut self.got);
        all.into_iter().filter(|e| e.kind == kind).collect()
    }
}

fn keyed(login: &'static str, device: &'static str) -> Pc {
    Pc::new(login, device, with_key(login, device), FAR)
}

/// One of a version from before, or one that cannot keep a key.
fn without(login: &'static str, device: &'static str) -> Pc {
    Pc::new(login, device, Own::NotKept, FAR)
}

/// elif with two computers, and deniz with two.
fn four() -> World {
    World::new(vec![
        keyed("elif", "dev_e"),
        keyed("elif", "dev_e2"),
        keyed("deniz", "dev_d"),
        keyed("deniz", "dev_d2"),
    ])
}

/// AC-8, AC-1: everybody who is to read it does, and the server gets no word of it.
#[test]
fn ac_1_ac_8_all_computers_of_readers_and_writer_show_it_and_the_server_cannot() {
    let mut w = four();
    w.pcs.push(keyed("mert", "dev_m"));
    w.team.push("mert");
    w.links(4);
    w.names_all();
    w.pc("dev_e").write(None, "marked text /review");
    w.pump();
    for device in ["dev_e", "dev_e2", "dev_d", "dev_d2", "dev_m"] {
        assert_eq!(w.pc(device).texts(), ["marked text /review"], "{device}");
    }
    let own = w.pc("dev_e").views().remove(0);
    assert_eq!((own.state, own.waits_for), (TalkState::Sent, vec![]));
    assert_eq!(
        (own.locked, own.account.as_deref()),
        (Some(true), Some("acc_elif"))
    );

    w.pc("dev_d").write(Some("elif"), "marked word for one");
    w.pump();
    let shown = |device: &str| w.pc(device).texts().len();
    assert_eq!(
        ["dev_e", "dev_e2", "dev_d", "dev_d2", "dev_m"].map(shown),
        [2, 2, 2, 2, 1]
    );
    let room = |device: &str| w.pc(device).views()[1].room.clone();
    assert_eq!(
        ["dev_e", "dev_d", "dev_d2"].map(room),
        ["acc_deniz", "acc_elif", "acc_elif"]
    );
    for e in &w.got {
        let text = serde_json::to_string(e).unwrap();
        assert!(
            !text.contains("marked") && !text.contains("review"),
            "{text}"
        );
        assert_ne!(e.kind, Kind::Talk);
    }
}

/// AC-7, M-6: only a reader's own word counts.
#[test]
fn ac_7_nothing_the_server_says_makes_a_message_arrive() {
    let mut w = four();
    // Nobody's word gets through.
    w.meddles = Box::new(|e| {
        if e.kind == Kind::SealedNote {
            e.body["box"] = json!("00".repeat(60));
        }
    });
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    let waits = |w: &World| w.pc("dev_e").views()[0].waits_for.clone();
    assert_eq!(waits(&w), ["acc_deniz"]);
    let id = w.pc("dev_e").views()[0].id.clone();
    for (state, body) in [
        ("kept", json!({"reached": ["acc_deniz"]})),
        (
            "sent",
            json!({"reached": ["acc_deniz"], "on_the_way": ["acc_deniz"]}),
        ),
        ("sent", json!({})),
    ] {
        let mut body = body;
        body["message_id"] = json!(id);
        body["state"] = json!(state);
        w.receipt_of(w.pc("dev_e"), &id, body);
        assert_eq!(waits(&w), ["acc_deniz"], "{state}");
    }
    // One who left has words of their own.
    let gone = json!({"message_id": id, "state": "sent", "gone": ["acc_deniz", "acc_can"]});
    w.receipt_of(w.pc("dev_e"), &id, gone);
    let view = w.pc("dev_e").views().remove(0);
    assert_eq!(
        (view.waits_for, view.left),
        (vec![], vec!["acc_deniz".to_owned()])
    );
    // 3.4: on a phone that is the end of it.
    let phone = w.pc("dev_e").talk.list_of("acc_elif", None).unwrap();
    assert_eq!(phone.messages.unwrap()[0].state, TalkState::GivenUp);
    assert_eq!(view.state, TalkState::Sent);
}

/// AC-9, M-2.
#[test]
fn ac_9_what_waits_reaches_a_computer_that_is_known_by_now_and_nobody_who_came_later() {
    let mut w = four();
    w.turns_off("dev_d");
    w.turns_off("dev_d2");
    w.pc("dev_e").write(None, "before mert came");
    w.pump();
    assert_eq!(w.pc("dev_e").views()[0].waits_for, ["acc_deniz"]);
    w.pcs.push(keyed("mert", "dev_m"));
    w.team.push("mert");
    w.links(4);
    w.names_all();
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(w.pc("dev_d").texts(), ["before mert came"]);
    assert!(w.pc("dev_m").texts().is_empty());
    let own = w.pc("dev_e").views().remove(0);
    assert!(own.waits_for.is_empty(), "one of deniz's computers has it");
    // The other one was off, and nobody makes anything of it.
    w.got.clear();
    w.links(w.at("dev_d2"));
    w.pump();
    assert!(w.takes(Kind::SealedTalk).is_empty());
    assert!(w.pc("dev_d2").texts().is_empty());
    assert_eq!(w.pc("dev_d2").cases(), [LineCase::NewPerson]);
}

/// AC-14, N-3: nothing goes to it, nothing of it is shown, and nobody is told that it arrived.
#[test]
fn ac_14_a_computer_that_is_not_confirmed_gets_nothing_and_says_nothing() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.pcs.push(keyed("deniz", "dev_d9"));
    w.links(2);
    w.names_all();
    w.pc("dev_d9").write(None, "press the button /review");
    w.pc("dev_e")
        .write(Some("deniz"), "only where you are known");
    w.pump();
    assert_eq!(w.pc("dev_e").texts(), ["only where you are known"]);
    assert!(
        !w.pc("dev_d9")
            .texts()
            .contains(&"only where you are known".to_owned())
    );
    let boxes: Vec<_> = w
        .got
        .iter()
        .filter(|e| e.kind == Kind::SealedTalk)
        .collect();
    let to_new = |e: &&&Envelope| e.message_id == w.pc("dev_e").views()[0].id;
    let sent = boxes.iter().find(to_new).unwrap();
    assert_eq!(sent.body["boxes"].as_array().unwrap().len(), 1);
    let theirs = w.pc("dev_d9").views().remove(0);
    assert_eq!(theirs.waits_for, ["acc_elif"], "it waits there");
    // Once it is known, its message comes.
    change_list(w.pc("dev_e"), |computer| {
        if computer["way"].is_object() {
            computer["way"] = json!("press");
        }
    });
    w.restarts("dev_e");
    w.links(w.at("dev_d9"));
    w.pump();
    assert!(
        w.pc("dev_e")
            .texts()
            .contains(&"press the button /review".to_owned())
    );
    assert!(w.pc("dev_d9").views()[0].waits_for.is_empty());
}

/// Changes each computer on the list of `pc`, which has to start anew to see it.
fn change_list(pc: &Pc, change: impl Fn(&mut Value)) {
    let file = pc.dir.path().join("known-computers.json");
    let mut list: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for account in list["accounts"].as_object_mut().unwrap().values_mut() {
        for person in account["people"].as_array_mut().unwrap() {
            let computers = person["computers"].as_array_mut().unwrap();
            computers.iter_mut().for_each(&change);
        }
    }
    std::fs::write(file, list.to_string()).unwrap();
}

/// It wrote before it was known here, and that was not kept for long enough. As soon as it is known,
/// a new link lets its writer try again, and not only after the growing pause between two tries.
#[test]
fn n_3_a_computer_that_becomes_known_is_asked_for_what_it_wrote() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), without("deniz", "dev_d")]);
    let elif = |w: &World| w.pc("dev_e").talk.computers_changed();
    // deniz's Weavr was updated, and the server is slow to name the key.
    w.pcs[1].own = with_key("deniz", "dev_d");
    w.lies = vec![("dev_d", None)];
    w.links(1);
    w.pc("dev_d").write(None, "the first one with a key");
    w.pump();
    assert!(w.pc("dev_e").texts().is_empty());
    let clock = &w.pc("dev_e").ahead;
    clock.store(EARLY_MS, Ordering::Relaxed);
    assert!(!elif(&w));
    w.lies.clear();
    let team = w.computers(Some(TEAM), vec![w.person("elif"), w.person("deniz")]);
    assert!(w.pc("dev_e").keys.on_envelope(&team));
    assert!(elif(&w));
    assert!(!elif(&w), "once");
    w.links(0);
    w.pump();
    assert_eq!(w.pc("dev_e").texts(), ["the first one with a key"]);
}

/// AC-5: who wrote, where and when is what the list and the lock say.
#[test]
fn ac_5_what_the_server_adds_changes_nothing_that_is_shown() {
    let mut w = four();
    w.meddles = Box::new(|e| {
        if e.kind == Kind::SealedTalk {
            e.sender_account_id = Some("acc_mert".into());
            e.sent_at = "2020-01-01T00:00:00Z".into();
            e.body["to_all"] = json!(false);
            e.body["from"] = json!({"login": "mert", "device": "pc"});
        }
    });
    w.pc("dev_e").write(None, "hello");
    w.pump();
    let view = w.pc("dev_d").views().remove(0);
    assert_eq!((view.login.as_str(), view.room.as_str()), ("elif", TEAM));
    assert_eq!(view.account.as_deref(), Some("acc_elif"));
    assert!(now_ms() - view.at_ms < DAY_MS);

    // Another team, another id or another computer: it does not open, and the room says so.
    let meddles: [fn(&mut Envelope); 3] = [
        |e| e.team_id = Some("team_other".into()),
        |e| e.message_id = "msg_other".into(),
        |e| e.sender_device_id = Some("dev_e2".into()),
    ];
    for meddle in meddles {
        let mut w = four();
        w.meddles = Box::new(move |e| {
            if e.kind == Kind::SealedTalk {
                meddle(e);
            }
        });
        w.pc("dev_e").write(None, "hello");
        w.pump();
        assert!(w.pc("dev_d").texts().is_empty());
        assert_eq!(w.pc("dev_d").cases(), [LineCase::NotOpened]);
        let line = w.pc("dev_d").lines().remove(0);
        assert_eq!(
            (line.login.as_deref(), line.room.as_deref()),
            (Some("elif"), Some("acc_elif"))
        );
        assert_eq!(w.pc("dev_e").views()[0].waits_for, ["acc_deniz"]);
    }
}

const SECOND: i64 = 1000;

/// `conversation-12` L-1 (AC-7): four days back and one ahead, by the clock of the reader and of the
/// writer.
#[test]
fn l_1_a_message_that_was_locked_too_long_ago_waits_until_the_clocks_agree() {
    // How much later the reader's clock is, if the other one is right.
    for (who, later) in [("dev_e", -1), ("dev_d", 1)] {
        for (since, taken) in [
            (4 * DAY_MS - 5 * SECOND, true),
            (4 * DAY_MS + 5 * SECOND, false),
            (5 * SECOND - DAY_MS, true),
            (-DAY_MS - 5 * SECOND, false),
        ] {
            let ahead = later * since;
            let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
            w.pc(who).ahead.store(ahead, Ordering::Relaxed);
            w.pc("dev_e").write(None, "hello");
            w.pump();
            assert_eq!(
                w.pc("dev_d").texts().len(),
                usize::from(taken),
                "{who} {ahead}"
            );
            if taken {
                assert!(w.pc("dev_d").cases().is_empty());
                continue;
            }
            let line = w.pc("dev_d").lines().remove(0);
            assert_eq!(
                (line.case, line.account.as_deref()),
                (LineCase::ClocksDiffer, Some("acc_elif"))
            );
            assert_eq!(w.pc("dev_e").views()[0].waits_for, ["acc_deniz"]);
            // Once it is right, the message comes, and the line goes.
            w.pc(who).ahead.store(0, Ordering::Relaxed);
            w.links(w.at("dev_d"));
            w.pump();
            assert_eq!(w.pc("dev_d").texts(), ["hello"], "{who} {ahead}");
            assert!(w.pc("dev_d").cases().is_empty());
            assert!(w.pc("dev_e").views()[0].waits_for.is_empty());
        }
    }
}

/// AC-6: sent again it is there once, also when the list does not have the first copy any more.
#[test]
fn ac_6_the_same_message_twice_is_there_once() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    let copies = Arc::new(Mutex::new(Vec::new()));
    let all = Arc::clone(&copies);
    w.meddles = Box::new(move |e| {
        if e.kind == Kind::SealedTalk {
            held(&all).push(e.clone());
        }
    });
    w.pc("dev_e").write(None, "once");
    w.pump();
    let copy = held(&copies).remove(0);
    let again = |w: &World| assert!(w.pc("dev_d").talk.on_envelope(&copy));
    again(&w);
    assert_eq!(w.pc("dev_d").texts(), ["once"]);
    // It is confirmed once more: the first word may have got lost.
    w.got.clear();
    w.pump();
    assert_eq!(w.takes(Kind::SealedNote).len(), 1);
    // So many others came that it left the list.
    w.pc("dev_d").talk.update(|all| {
        let new = |n| {
            let mut kept = all[0].clone();
            kept.view.id = format!("msg_n{n}");
            kept
        };
        let more: Vec<_> = (0..super::super::KEPT).map(new).collect();
        all.extend(more);
        true
    });
    let has = |w: &World| {
        w.pc("dev_d").texts().contains(&"once".to_owned())
            && w.pc("dev_d")
                .views()
                .iter()
                .any(|v| v.id == copy.message_id)
    };
    assert!(!has(&w));
    again(&w);
    assert!(!has(&w), "it left the list and does not come back");
    w.restarts("dev_d");
    again(&w);
    assert!(!has(&w), "nor after a restart");
}

/// `conversation-12` L-2 (AC-7): its writer locks it for the last time after 14 days, and for four more
/// it could be taken.
#[test]
fn l_2_the_id_of_a_message_is_known_for_twenty_days() {
    let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("deniz", "dev_d")]);
    w.pc("dev_e").write(None, "once");
    w.pump();
    let kept = held(&w.pc("dev_d").talk.store).messages.remove(0);
    let had = |remembered: &Remembered| remembered.had("acc_deniz", "acc_elif", &kept.view.id);
    let mut remembered = Remembered::default();
    remembered.note_past([&kept].into_iter(), 0);
    for (days, known) in [(19, true), (20, true), (21, false)] {
        remembered.note_past(std::iter::empty(), days * DAY_MS);
        assert_eq!(had(&remembered), known, "{days}");
    }
}

/// AC-8, M-9: with one's own others, 100 computers are the most.
#[test]
fn ac_8_a_message_for_more_than_100_computers_is_refused() {
    for (n, fits) in [(99, true), (100, false)] {
        let mut w = World::new(vec![keyed("elif", "dev_e"), keyed("elif", "dev_e2")]);
        let key = w.pc("dev_e2").public();
        let many = |i| json!({"device": format!("dev_m{i}"), "name": "pc", "key": key});
        let mert = json!({"account": "acc_mert", "login": "mert",
            "computers": (0..n).map(many).collect::<Vec<_>>()});
        w.team.push("mert");
        let team = w.computers(Some(TEAM), vec![w.person("elif"), mert]);
        assert!(w.pc("dev_e").keys.on_envelope(&team));
        w.pc("dev_e").talk.computers_changed();
        let sent = w.pc("dev_e").talk.send(TEAM, None, "to all of them");
        assert_eq!(sent == Response::Saved, fits, "{n}: {sent:?}");
        w.pump();
        let boxes = w.takes(Kind::SealedTalk);
        let boxes = boxes
            .first()
            .map(|e| e.body["boxes"].as_array().unwrap().len());
        assert_eq!(boxes, fits.then_some(100));
        assert_eq!(w.pc("dev_e").texts().len(), usize::from(fits));
    }
}

/// Over a restart of either side: whom it is for, and who has it.
#[test]
fn what_waits_goes_on_after_a_restart() {
    let mut w = four();
    w.turns_off("dev_d");
    w.turns_off("dev_d2");
    w.pc("dev_e").write(None, "are you there?");
    w.pump();
    w.restarts("dev_e");
    let own = w.pc("dev_e").views().remove(0);
    assert_eq!(
        (own.waits_for, own.locked),
        (vec!["acc_deniz".to_owned()], Some(true))
    );
    w.links(w.at("dev_d2"));
    w.pump();
    assert_eq!(w.pc("dev_d2").texts(), ["are you there?"]);
    assert!(w.pc("dev_e").views()[0].waits_for.is_empty());
}
