//! Several computers with their own lists, and a server between them that names and carries what a
//! test wants.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;
use weavr_protocol::{PersonComputers, stamp_sender};

use super::super::key::Keeper;
use super::super::known::{Doubt, Way};
use super::super::who::PublicKey;
use super::*;
use crate::paths::StatePaths;

const NEW: Way = Way::NotConfirmed(Doubt::New);

struct Pc {
    keys: Keys,
    account: Account,
    is_on: bool,
    /// The public key that it named when it linked.
    public: String,
    dir: tempfile::TempDir,
}

struct World {
    pcs: Vec<Pc>,
    /// Another key that the server names to the first for the second.
    lies: Vec<(&'static str, &'static str, String)>,
    /// To the first of these the server does not name the second.
    hidden: Option<(&'static str, &'static str)>,
    /// To this one it does not say what is its account's own.
    unsaid: Option<&'static str>,
    /// Computers that ended at the server, and those that it goes on naming all the same.
    ended: BTreeSet<&'static str>,
    start: Instant,
    after: Duration,
    /// Everything that went over the server.
    carried: Vec<Envelope>,
}

fn account(login: &str, device: &str) -> Account {
    Account {
        server: "https://weavr.example.org".into(),
        account_id: format!("acc_{login}"),
        login: login.into(),
        device_id: device.into(),
        device_name: format!("PC {device}"),
        team: None,
    }
}

impl World {
    /// All of these from the first day: login and computer, each on.
    fn new(all: &[(&'static str, &'static str)]) -> World {
        let mut world = World::empty();
        for (login, device) in all {
            world.add(login, device);
        }
        world.names();
        world
    }

    fn empty() -> World {
        World {
            pcs: Vec::new(),
            lies: Vec::new(),
            ended: BTreeSet::new(),
            start: Instant::now(),
            after: Duration::ZERO,
            carried: Vec::new(),
            hidden: None,
            unsaid: None,
        }
    }

    fn now(&self) -> Moment {
        Moment {
            ms: 1_767_000_000_000 + i64::try_from(self.after.as_millis()).unwrap(),
            at: self.start + self.after,
        }
    }

    fn passes(&mut self, time: Duration) {
        self.after += time;
    }

    fn add(&mut self, login: &str, device: &str) {
        let dir = tempfile::tempdir().unwrap();
        self.pcs.push(pc(dir, account(login, device)));
    }

    /// A computer that was off all the time until now, with a login of its own.
    fn logs_in(&mut self, login: &str, device: &str) {
        self.add(login, device);
        let new = self.pcs.last().unwrap();
        new.keys
            .is_logged_in(&new.account, &BTreeSet::new(), self.now());
        self.names();
    }

    /// The same computer with another registration; the program starts anew.
    fn logs_in_again(&mut self, before: &'static str, device: &str) {
        let at = self.at(before);
        let old = self.pcs.remove(at);
        let login = old.account.login.clone();
        drop(old.keys);
        self.pcs.insert(at, pc(old.dir, account(&login, device)));
        self.ended.insert(before);
    }

    fn at(&self, device: &str) -> usize {
        let mut all = self.pcs.iter();
        all.position(|pc| pc.account.device_id == device).unwrap()
    }

    fn pc(&self, device: &str) -> &Pc {
        &self.pcs[self.at(device)]
    }

    fn turns(&mut self, device: &str, is_on: bool) {
        let at = self.at(device);
        self.pcs[at].is_on = is_on;
        if is_on {
            let account = self.pcs[at].account.account_id.clone();
            let pc = &self.pcs[at];
            pc.keys.begins(&pc.account);
            self.names();
            self.pcs.iter().for_each(|pc| pc.keys.is_present(&account));
        }
    }

    /// The server names everybody to everybody, all of them in one team.
    fn names(&self) {
        let accounts: BTreeSet<_> = self.pcs.iter().map(|pc| &pc.account.account_id).collect();
        for to in self.pcs.iter().filter(|pc| pc.is_on) {
            let of = |account: &String| -> PersonComputers {
                let its = self
                    .pcs
                    .iter()
                    .filter(|pc| pc.account.account_id == *account);
                let its = its.filter(|pc| !self.ended.contains(&*pc.account.device_id));
                let hidden = self
                    .hidden
                    .filter(|(from, _)| *from == to.account.device_id);
                let its = its.filter(|pc| hidden.is_none_or(|(_, d)| d != pc.account.device_id));
                let login = account.trim_start_matches("acc_");
                let computers: Vec<_> = its
                    .map(|pc| {
                        let device = &pc.account.device_id;
                        let lie = |l: &&(&str, &str, String)| {
                            (l.0, l.1) == (&*to.account.device_id, &**device)
                        };
                        let key = self.lies.iter().find(lie).map_or(&pc.public, |l| &l.2);
                        json!({"device": device, "name": pc.account.device_name, "key": key})
                    })
                    .collect();
                serde_json::from_value(
                    json!({"account": account, "login": login, "computers": computers}),
                )
                .unwrap()
            };
            let all: Vec<_> = accounts.iter().map(|a| of(a)).collect();
            let own = vec![of(&to.account.account_id)];
            for (team, people) in [(Some("team_1"), all), (None, own)] {
                if team.is_none() && self.unsaid == Some(&*to.account.device_id) {
                    continue;
                }
                let body = json!({"people": people});
                let mut e =
                    weavr_protocol::from_relay(Kind::Computers, "msg_c".into(), "x".into(), body);
                e.team_id = team.map(str::to_owned);
                assert!(to.keys.on_envelope(&e));
            }
        }
    }

    /// Passes on what `from` sends, and everything that comes of it.
    fn carries(&mut self, from: &str, envelopes: Vec<Envelope>) {
        let mut on_the_way: VecDeque<(String, Envelope)> = envelopes
            .into_iter()
            .map(|e| (from.to_owned(), e))
            .collect();
        while let Some((from, mut e)) = on_the_way.pop_front() {
            let sender = self.pc(&from);
            stamp_sender(&mut e, &sender.account.account_id, &from);
            self.carried.push(e.clone());
            let to = e.body["device"].as_str().unwrap().to_owned();
            let mut all = self.pcs.iter();
            let Some(pc) = all.find(|pc| pc.account.device_id == to && pc.is_on) else {
                continue;
            };
            let now = self.now();
            let back = pc
                .keys
                .on_check(&e, now)
                .or_else(|| pc.keys.on_note(&e, now));
            on_the_way.extend(back.into_iter().flatten().map(|e| (to.clone(), e)));
        }
    }

    /// A turn of every computer that is on, until nothing goes any more.
    fn turn(&mut self) {
        for _ in 0..20 {
            let mut is_still = true;
            for n in 0..self.pcs.len() {
                if self.pcs[n].is_on {
                    let due = self.pcs[n].keys.due(self.now());
                    is_still &= due.is_empty();
                    self.carries(&self.pcs[n].account.device_id.clone(), due);
                }
            }
            if is_still {
                return;
            }
        }
        panic!("it never comes to rest");
    }

    /// The person reads the code at `shows` and types it at `types`; whether that one compared.
    fn joins(&mut self, shows: &str, types: &str) -> bool {
        let code = self.shows(shows);
        self.types(types, &code) == Some(shows.to_owned())
    }

    fn shows(&self, device: &str) -> PairCode {
        let pc = self.pc(device);
        pc.keys
            .show_code(&pc.account.account_id, self.now())
            .unwrap()
            .0
    }

    fn types(&mut self, device: &str, code: &PairCode) -> Option<String> {
        let pc = self.pc(device);
        let whose = pc.account.account_id.clone();
        let (first, compared) = pc.keys.enter_code(code, &whose, None).ok()?;
        self.carries(device, first);
        self.pc(device).keys.stops_typing();
        compared.try_recv().ok().map(String::from)
    }

    fn known(&self, device: &str) -> Known {
        let pc = self.pc(device);
        known::of(&pc.keys.paths, &pc.account).unwrap()
    }

    /// How `at` knows the computer `of`.
    fn way(&self, at: &str, of: &str) -> Way {
        self.known(at).one(of).way
    }

    /// Those that a message of `at` to `login` is locked for.
    fn reads(&self, at: &str, login: &str) -> Vec<String> {
        let account = &self.pc(at).account;
        let readers = self
            .known(at)
            .readers(account, "team_1", &format!("acc_{login}"));
        readers
            .into_iter()
            .map(|t| t.computer.device.into())
            .collect()
    }
}

fn pc(dir: tempfile::TempDir, account: Account) -> Pc {
    let paths = StatePaths::at(dir.path());
    let mut keys = Keys::new(&paths, Box::new(|| false));
    keys.keeper = Keeper::in_test(&paths, dir.path().join("store"));
    // As the service does when it starts.
    keys.keeper.settle();
    let public = keys.begins(&account).unwrap();
    Pc {
        keys,
        account,
        is_on: true,
        public,
        dir,
    }
}

fn some_key() -> String {
    super::super::who::TeamKey::generate()
        .unwrap()
        .public()
        .clone()
        .into()
}

/// elif with two computers, deniz and mert, from the first day.
fn four() -> World {
    World::new(&[
        ("elif", "dev_e1"),
        ("elif", "dev_e2"),
        ("deniz", "dev_d"),
        ("mert", "dev_m"),
    ])
}

#[test]
fn n_5_a_code_brings_a_new_computer_to_everybody() {
    let mut world = four();
    world.turn();
    assert!(
        world.carried.is_empty(),
        "on the first day there is nothing to say"
    );
    world.turns("dev_m", false);
    world.logs_in("elif", "dev_e3");
    world.turn();
    for at in ["dev_e1", "dev_e2", "dev_d"] {
        assert_eq!(world.way(at, "dev_e3"), NEW, "{at}");
    }
    assert!(world.known("dev_e3").joins.is_some());
    assert_eq!(
        world.reads("dev_e1", "elif"),
        ["dev_e2"],
        "none of one's messages before"
    );

    assert!(world.joins("dev_e3", "dev_e1"));
    assert_eq!(
        (world.way("dev_e1", "dev_e3"), world.way("dev_e3", "dev_e1")),
        (Way::Code, Way::Code)
    );
    assert!(world.known("dev_e3").joins.is_none());
    world.turn();
    // Teammates by themselves; and the other one of elif, as it knows the first one.
    assert_eq!(world.way("dev_d", "dev_e3"), Way::Introduced);
    assert_eq!(world.way("dev_e2", "dev_e3"), Way::FirstSight);
    assert!(!world.known("dev_e2").says_something());
    assert_eq!(world.reads("dev_d", "elif"), ["dev_e1", "dev_e2", "dev_e3"]);
    // Nobody is told of the second one: at the first it is known by the server's word alone.
    assert_eq!(world.way("dev_d", "dev_e2"), Way::FirstSight);
    assert_eq!(world.way("dev_e3", "dev_e2"), Way::FirstSight);

    // Whoever was away gets it when they are back; and nothing more is sent after that.
    assert_eq!(world.way("dev_m", "dev_e1"), Way::FirstSight);
    world.passes(Duration::from_secs(20 * 24 * 3600));
    world.turns("dev_m", true);
    assert_eq!(world.way("dev_m", "dev_e3"), NEW);
    world.turn();
    assert_eq!(world.way("dev_m", "dev_e3"), Way::Introduced);
    let before = world.carried.len();
    world.passes(Duration::from_secs(3 * 24 * 3600));
    world.turn();
    assert_eq!(world.carried.len(), before);
}

/// N-6: what comes with a comparison of two people's computers, and what does not.
#[test]
fn n_6_comparing_covers_the_two_and_whom_one_of_them_introduces() {
    let mut world = four();
    let deniz = world.pc("dev_d");
    let code = deniz.keys.show_code("acc_elif", world.now()).unwrap().0;
    let elif = world.pc("dev_e1");
    let (first, compared) = elif.keys.enter_code(&code, "acc_deniz", None).unwrap();
    world.carries("dev_e1", first);
    assert_eq!(
        compared.try_recv().ok().map(String::from).as_deref(),
        Some("dev_d")
    );
    assert_eq!(
        (world.way("dev_e1", "dev_d"), world.way("dev_d", "dev_e1")),
        (Way::Code, Way::Code)
    );
    assert_eq!(
        world.way("dev_d", "dev_e2"),
        Way::FirstSight,
        "the other one of elif"
    );
    // Neither gets the list of the other, nor hears anything of it.
    let pc = world.pc("dev_e1");
    assert!(pc.keys.joins().owed.is_none() && world.pc("dev_d").keys.joins().trusted.is_none());
    world.carried.clear();
    world.turn();
    assert!(world.carried.is_empty());
    // Whom elif joins afterwards is introduced to deniz, as to everybody.
    world.logs_in("elif", "dev_e3");
    assert!(world.joins("dev_e3", "dev_e1"));
    world.turn();
    assert_eq!(world.way("dev_d", "dev_e3"), Way::Introduced);
}

/// AC-15 between two people: the server gave each a key of its own from the first day.
#[test]
fn n_6_comparing_shows_a_key_that_was_false_from_the_first_day() {
    let mut world = World::empty();
    for (login, device) in [("elif", "dev_e1"), ("deniz", "dev_d")] {
        world.add(login, device);
    }
    world.lies = vec![
        ("dev_e1", "dev_d", some_key()),
        ("dev_d", "dev_e1", some_key()),
    ];
    world.names();
    assert_eq!(world.reads("dev_e1", "deniz"), ["dev_d"], "nobody notices");
    let code = world
        .pc("dev_d")
        .keys
        .show_code("acc_elif", world.now())
        .unwrap()
        .0;
    let elif = world.pc("dev_e1");
    let (first, compared) = elif.keys.enter_code(&code, "acc_deniz", None).unwrap();
    world.carries("dev_e1", first);
    assert!(compared.try_recv().is_err());
    let one = world.known("dev_e1").one("dev_d").clone();
    assert!(one.told_other.is_some() && one.way != Way::Code);
    assert!(
        world.reads("dev_e1", "deniz").is_empty(),
        "nothing goes there any more"
    );
}

/// Neither the code nor whose computer it is worth something to the server.
#[test]
fn n_5_the_code_is_in_nothing_that_the_server_carries() {
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    let code = world.shows("dev_e3");
    assert_eq!(world.types("dev_e1", &code).as_deref(), Some("dev_e3"));
    world.turn();
    let carried = serde_json::to_string(&world.carried).unwrap();
    let plain = code.0.replace('-', "");
    assert!(!carried.contains(&code.0) && !carried.contains(&plain));
    // Names of others are in locked notes alone.
    assert!(!carried.contains("PC dev_"));
    assert!(!format!("{code:?}").contains(&code.0));
}

/// AC-15: the server names a false key for the new computer, or for the earlier one to it.
#[test]
fn ac_15_with_a_false_key_a_code_confirms_nothing() {
    for (at, of) in [("dev_e1", "dev_e3"), ("dev_e3", "dev_e1")] {
        let mut world = four();
        world.lies.push((at, of, some_key()));
        world.logs_in("elif", "dev_e3");
        assert!(!world.joins("dev_e3", "dev_e1") || at == "dev_e3");
        world.turn();
        let one = world.known(at).one(of).clone();
        assert!(
            one.told_other.is_some(),
            "the line for another key stands at {at}"
        );
        assert_ne!(one.way, Way::Code);
        assert!(!world.reads(at, "elif").contains(&of.to_owned()));
        // The second one of elif has nobody's word for it, unless the first one compared.
        assert_eq!(world.known("dev_e3").joins.is_some(), at == "dev_e1");
        assert_eq!(world.way("dev_d", "dev_e3") == NEW, at == "dev_e1");
    }
    // One that names it to a teammate alone: the introduction has the right one.
    let mut world = four();
    world.lies.push(("dev_d", "dev_e3", some_key()));
    world.logs_in("elif", "dev_e3");
    assert!(world.joins("dev_e3", "dev_e1"));
    world.turn();
    let one = world.known("dev_d").one("dev_e3").clone();
    let right = PublicKey::read(&world.pc("dev_e3").public).unwrap();
    assert_eq!((one.way, one.key), (Way::Introduced, Some(right)));
    assert!(one.other_key.is_some() && !world.reads("dev_d", "elif").contains(&"dev_e3".into()));
}

/// Wherever the code is shown and wherever it is typed: the new computer hears whom the other one
/// knows. Where that is not what the server told it, nothing goes there, also once the server names
/// the right key.
#[test]
fn n_5_the_new_computer_gets_the_list_whichever_of_the_two_shows_the_code() {
    for (shows, types) in [("dev_e3", "dev_e1"), ("dev_e1", "dev_e3")] {
        let mut world = four();
        world.lies.push(("dev_e3", "dev_d", some_key()));
        world.logs_in("elif", "dev_e3");
        assert_eq!(world.reads("dev_e3", "deniz"), ["dev_d"]);
        assert!(world.joins(shows, types));
        world.turn();
        let one = world.known("dev_e3").one("dev_d").clone();
        assert!(one.told_other.is_some(), "typed at {types}");
        world.lies.clear();
        world.names();
        assert!(world.reads("dev_e3", "deniz").is_empty());
        assert_eq!(world.reads("dev_e3", "mert"), ["dev_m"]);
        // Nor from the other one, which heard of the other key: that can be the right one, too.
        assert!(world.reads("dev_e1", "deniz").is_empty());
        assert_eq!(world.reads("dev_e1", "mert"), ["dev_m"]);
    }
}

/// A computer that was there before the new one, in each way in which it could still count as one
/// that joins. Whichever of the two shows the code, it learns no key and nobody becomes known there.
#[test]
fn n_5_the_computer_that_was_there_before_keeps_what_it_knows() {
    let cases = [
        "alone",
        "answered",
        "never answered",
        "late",
        "logged in anew",
        "switched",
    ];
    // What the new one is told of mert: another key, or nothing of their computer. And how long
    // after its login the first one is asked: a list is taken within a fortnight.
    let all = cases.map(|case| [(case, true, 13), (case, false, 13)]);
    let long = ["never answered", "late"].map(|case| [(case, true, 14), (case, false, 14)]);
    for (case, is_other_key, days) in all.into_iter().chain(long).flatten() {
        for is_shown_there in [true, false] {
            let what = format!("{case}, {is_other_key}, {days}, shown there: {is_shown_there}");
            let mut world = World::empty();
            world.add("elif", "dev_o");
            world.add("mert", "dev_m");
            let old = world.pc("dev_o");
            old.keys
                .is_logged_in(&old.account, &BTreeSet::new(), world.now());
            match case {
                "answered" => {
                    world.add("elif", "dev_x");
                    let other = world.pc("dev_x");
                    other
                        .keys
                        .is_logged_in(&other.account, &BTreeSet::new(), world.now());
                }
                "never answered" => {
                    world.add("elif", "dev_x");
                    world.pcs.last_mut().unwrap().is_on = false;
                }
                "late" => world.unsaid = Some("dev_o"),
                _ => {}
            }
            world.names();
            world.turn();
            let old = world.pc("dev_o");
            match case {
                "logged in anew" => {
                    old.keys
                        .is_logged_in(&old.account, &BTreeSet::new(), world.now())
                }
                "switched" => {
                    old.keys.ends();
                    old.keys.begins(&old.account).unwrap();
                }
                _ => {}
            }
            // Days later, on another link: a second computer of mert that nobody confirmed.
            world.passes(Duration::from_secs(days * 24 * 3600));
            world.unsaid = None;
            world.add("mert", "dev_p");
            world.pc("dev_o").keys.begins(&world.pc("dev_o").account);
            // The new one is told something else of mert, and of somebody whom nobody here knows.
            match is_other_key {
                true => world.lies = vec![("dev_n", "dev_m", some_key())],
                false => world.hidden = Some(("dev_n", "dev_m")),
            }
            world.logs_in("elif", "dev_n");
            let ada = json!([{"account": "acc_ada", "login": "ada", "computers": []}]);
            let ada: Vec<PersonComputers> = serde_json::from_value(ada).unwrap();
            let new = world.pc("dev_n");
            let learns = |known: &mut Known| {
                known.takes_list(&new.account, &ada, Some(0), new.keys.at(world.now()));
            };
            known::change(&new.keys.paths, &new.account, learns).unwrap();
            assert_eq!(world.way("dev_n", "dev_p"), Way::FirstSight, "{what}");

            let before = world.known("dev_o");
            assert_eq!(before.way("dev_p"), NEW, "{what}");
            let (shows, types) = match is_shown_there {
                true => ("dev_o", "dev_n"),
                false => ("dev_n", "dev_o"),
            };
            assert!(world.joins(shows, types), "{what}");
            world.turn();
            let after = world.known("dev_o");
            assert_eq!(after.way("dev_n"), Way::Code, "{what}");
            // It does not take the list at all, but where nobody could tell that it was first.
            let has_ada = after.people.iter().any(|p| p.login == "ada");
            let is_open = ["never answered", "late"].contains(&case) && days < 14;
            assert_eq!(has_ada, is_open, "{what}");
            for device in ["dev_m", "dev_p"] {
                let (one, was) = (after.one(device), before.one(device));
                assert_eq!(one.key, was.key, "{what}: {device}");
                // There, whom the list does not name waits, and nobody becomes known.
                let waits = is_open && !is_other_key && device == "dev_m";
                let way = if waits { NEW } else { was.way };
                assert_eq!(one.way, way, "{what}: {device}");
            }
            // Of two keys nobody can tell the right one, so nothing goes to either.
            let to_mert: &[&str] = match is_open || is_other_key {
                true => &[],
                false => &["dev_m"],
            };
            assert_eq!(world.reads("dev_o", "mert"), to_mert, "{what}");
        }
    }
}

/// N-5: a computer that takes no list compares it all the same.
#[test]
fn n_5_a_list_that_is_not_taken_is_compared() {
    for (shows, types) in [("dev_n", "dev_o"), ("dev_o", "dev_n")] {
        let mut world = World::empty();
        world.add("elif", "dev_o");
        world.add("mert", "dev_m");
        world.add("deniz", "dev_d");
        world.names();
        world.lies = vec![("dev_n", "dev_m", some_key())];
        // At first it is told that it is alone in its account.
        world.hidden = Some(("dev_n", "dev_o"));
        world.logs_in("elif", "dev_n");
        world.hidden = None;
        world.add("ada", "dev_a");
        world.pc("dev_o").keys.begins(&world.pc("dev_o").account);
        world.names();
        assert!(world.known("dev_n").joins.is_none());
        assert_eq!(world.reads("dev_n", "mert"), ["dev_m"]);
        let before = world.known("dev_n");

        assert!(world.joins(shows, types));
        world.turn();
        let now = world.known("dev_n");
        assert!(now.one("dev_m").told_other.is_some(), "typed at {types}");
        assert!(world.reads("dev_n", "mert").is_empty());
        assert_eq!(world.reads("dev_n", "deniz"), ["dev_d"]);
        assert_eq!(now.people.len(), before.people.len(), "it adds nobody");
        for device in ["dev_m", "dev_d", "dev_a"] {
            let (one, was) = (now.one(device), before.one(device));
            assert_eq!((&one.key, one.way), (&was.key, was.way), "{device}");
        }
    }
}

/// N-7: which computer is meant is not the server's word alone.
#[test]
fn n_7_a_computer_keeps_the_name_that_it_had_first() {
    let mut world = World::new(&[("elif", "dev_1"), ("elif", "dev_2"), ("elif", "dev_3")]);
    let names = |world: &World| {
        let pc = world.pc("dev_3");
        let own = pc.keys.people(&pc.account, None).unwrap().remove(0);
        let one = |c: KnownComputer| (c.name, c.before, c.since_ms > 0);
        own.computers.into_iter().map(one).collect::<Vec<_>>()
    };
    let is = |name: &str, before: Option<&str>| (name.to_owned(), before.map(str::to_owned), true);
    assert_eq!(names(&world), [is("PC dev_1", None), is("PC dev_2", None)]);
    let since = world.known("dev_3").one("dev_1").since_ms;
    // The server exchanges them.
    for (device, name) in [("dev_1", "PC dev_2"), ("dev_2", "PC dev_1")] {
        let at = world.at(device);
        world.pcs[at].account.device_name = name.into();
    }
    world.names();
    let exchanged = [
        is("PC dev_2", Some("PC dev_1")),
        is("PC dev_1", Some("PC dev_2")),
    ];
    assert_eq!(names(&world), exchanged);
    // A name that two have had says of neither that it is meant; an id does.
    let pc = world.pc("dev_3");
    assert!(pc.keys.own_computer(&pc.account, "pc dev_1").is_none());
    let one = pc.keys.own_computer(&pc.account, "dev_1").unwrap();
    assert_eq!(one.before.as_deref(), Some("PC dev_1"));
    // Lines say both, the first one first; and it is not younger for what happened since.
    assert!(pc.keys.takes_out(&pc.account, "dev_1"));
    let known = world.known("dev_3");
    let one = known.shown_one(&world.pc("dev_3").account, "dev_1");
    assert_eq!(one.unwrap().2.since_ms, since);
    let lines = known.lines(&world.pc("dev_3").account, None, now_ms());
    let of_2 = lines.iter().find(|l| l.device.as_deref() == Some("dev_2"));
    let called = of_2.unwrap().computer.clone();
    assert_eq!(called.as_deref(), Some("PC dev_2 (PC dev_1)"));
}

/// N-5: so long after its login a computer takes the list of another one, by its own clock.
#[test]
fn n_5_a_list_is_taken_within_a_fortnight_after_the_login() {
    const DAY: i64 = 24 * 3600 * 1000;
    for (after_ms, takes) in [(14 * DAY - 1, true), (14 * DAY, false), (-1, false)] {
        let mut world = four();
        world.logs_in("elif", "dev_e3");
        let new = world.pc("dev_e3");
        let logged_in = world.now().ms() - after_ms;
        let change = |known: &mut Known| known.joins_since = logged_in;
        known::change(&new.keys.paths, &new.account, change).unwrap();
        // Somebody whom only the earlier one knows.
        let ada = json!([{"account": "acc_ada", "login": "ada", "computers": []}]);
        let ada: Vec<PersonComputers> = serde_json::from_value(ada).unwrap();
        let old = world.pc("dev_e1");
        let learns = |known: &mut Known| {
            known.takes_list(&old.account, &ada, Some(0), old.keys.at(world.now()));
        };
        known::change(&old.keys.paths, &old.account, learns).unwrap();
        assert!(world.joins("dev_e3", "dev_e1"), "compared all the same");
        world.turn();
        let now = world.known("dev_e3");
        assert_eq!(now.person("acc_ada").is_some(), takes, "{after_ms}");
        assert_eq!(world.way("dev_e3", "dev_e1"), Way::Code);
    }
}

/// One person's computer that says more and more of its account stops nobody else.
#[test]
fn n_8_what_one_person_says_leaves_the_list_of_the_others_open() {
    let mut world = World::new(&[("elif", "dev_e"), ("deniz", "dev_d"), ("mert", "dev_m")]);
    world.turn();
    let of = |device: &str| world.pc(device).keys.linked().unwrap().here;
    let (from, to) = (of("dev_m"), of("dev_e"));
    let to = There {
        computer: to.computer.clone(),
        key: to.key.public().clone(),
    };
    for n in 1..=60_u64 {
        // More than a word can have, and then as many as one has.
        let count = if n < 20 { 400 } else { 100 };
        let gone = (0..count).map(|i| DeviceId::read(&format!("dev_{n}x{i}")).unwrap());
        let note = Note::Introduction {
            n,
            here: vec![],
            gone: gone.collect(),
        };
        let (_, note) = locked(&from, &to, &note, None).unwrap();
        world.carries("dev_m", vec![note]);
    }
    world.add("can", "dev_c");
    world.names();
    assert!(world.pc("dev_e").keys.is_told(Some("team_1")));
    for login in ["deniz", "mert", "can"] {
        assert_eq!(world.reads("dev_e", login).len(), 1, "{login}");
    }
}

#[test]
fn n_5_a_code_works_once_for_five_minutes_and_five_tries() {
    let moment = Duration::from_millis(1);
    for (after, works) in [
        (CODE_LIFE - moment, true),
        (CODE_LIFE, false),
        (CODE_LIFE + moment, false),
    ] {
        let mut world = four();
        world.logs_in("elif", "dev_e3");
        let code = world.shows("dev_e3");
        world.passes(after);
        assert_eq!(world.types("dev_e1", &code).is_some(), works, "{after:?}");
        // Once.
        assert_eq!(world.types("dev_e2", &code), None);
        assert!(world.pc("dev_e3").keys.joins().used_up.is_none());
    }
    // As a person types it; the letters that look like digits, too.
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    let code = world
        .shows("dev_e3")
        .0
        .to_lowercase()
        .replace('-', " ")
        .replace('0', "o");
    assert!(world.types("dev_e1", &PairCode(code)).is_some());
    assert_eq!(world.types("dev_e1", &PairCode("7K3M".into())), None);

    let wrong = PairCode("0000-0000-0000-0000".into());
    for tries in [4, 5] {
        let mut world = four();
        world.logs_in("elif", "dev_e3");
        let code = world.shows("dev_e3");
        for _ in 0..tries {
            assert_eq!(world.types("dev_e1", &wrong), None);
        }
        let used_up = || world.pc("dev_e3").keys.joins().used_up;
        assert_eq!(used_up().is_some(), tries == 5);
        assert_eq!(
            world.types("dev_e1", &code).is_some(),
            tries == 4,
            "after {tries}"
        );
        // A new one works, and says nothing of the one before.
        let code = world.shows("dev_e3");
        assert!(world.pc("dev_e3").keys.joins().used_up.is_none());
        assert!(world.types("dev_e1", &code).is_some());
    }
}

/// AC-15: whoever types does not know where it is shown. Only that one counts, and answers.
#[test]
fn n_5_only_the_computer_that_shows_a_code_answers_and_only_to_its_person() {
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    let code = world.shows("dev_e3");
    world.carried.clear();
    assert_eq!(world.types("dev_e1", &code).as_deref(), Some("dev_e3"));
    let answers = world.carried.iter().filter(|e| e.kind == Kind::KeyCheck);
    let steps: Vec<_> = answers.map(|e| e.body["step"].as_u64().unwrap()).collect();
    assert_eq!(steps, [1, 1, 2, 3]);

    // deniz got to see it. The code is for elif, so it is not even a try.
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    let code = world.shows("dev_e3");
    let deniz = world.pc("dev_d");
    let (first, compared) = deniz.keys.enter_code(&code, "acc_elif", None).unwrap();
    world.carries("dev_d", first);
    assert!(compared.try_recv().is_err());
    assert_eq!(
        world
            .pc("dev_e3")
            .keys
            .joins()
            .shown
            .as_ref()
            .unwrap()
            .tries,
        0
    );
    assert!(world.types("dev_e1", &code).is_some());
}

/// AC-15: a list comes once, from the computer that was just compared.
#[test]
fn n_5_a_list_is_taken_right_after_the_code_and_once() {
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    assert!(world.joins("dev_e3", "dev_e1"));
    world.turn();
    let is_list = |e: &&Envelope| {
        e.kind == Kind::SealedNote && e.sender_device_id.as_deref() == Some("dev_e1")
    };
    let notes: Vec<_> = world.carried.iter().filter(is_list).cloned().collect();
    let to_new = notes
        .into_iter()
        .filter(|e| e.body["device"] == "dev_e3")
        .collect::<Vec<_>>();
    let new = world.pc("dev_e3");
    // Something that was learnt since stays, whatever the server sends once more.
    let change = |known: &mut Known| {
        let mut all = known.people.iter_mut().flat_map(|p| &mut p.computers);
        let one = all.find(|c| c.device.as_str() == "dev_d").unwrap();
        one.is_in_doubt(Doubt::New, 1);
    };
    known::change(&new.keys.paths, &new.account, change).unwrap();
    for note in &to_new {
        new.keys.on_note(note, world.now());
    }
    assert_eq!(world.way("dev_e3", "dev_d"), NEW);

    // From the same computer, too late; and from another one of elif, which nobody compared.
    for (from, after, is_taken) in [
        ("dev_e1", CODE_LIFE - Duration::from_millis(1), true),
        ("dev_e1", CODE_LIFE, false),
        ("dev_e2", Duration::ZERO, false),
    ] {
        let mut world = four();
        world.logs_in("elif", "dev_e3");
        assert!(world.joins("dev_e3", "dev_e1"));
        world.passes(after);
        let ada = json!([{"account": "acc_ada", "login": "ada", "computers": []}]);
        let people = serde_json::from_value(ada).unwrap();
        let from_pc = world.pc(from);
        let here = from_pc.keys.linked().unwrap().here;
        let new = world.pc("dev_e3");
        let to = There {
            computer: new.keys.linked().unwrap().here.computer.clone(),
            key: PublicKey::read(&new.public).unwrap(),
        };
        let (_, mut note) = locked(&here, &to, &Note::Known { people }, None).unwrap();
        stamp_sender(&mut note, "acc_elif", from);
        new.keys.on_note(&note, world.now());
        let has = world
            .known("dev_e3")
            .people
            .iter()
            .any(|p| p.account.as_str() == "acc_ada");
        assert_eq!(has, is_taken, "{from} {after:?}");
    }
}

/// AC-11: on the first day the server names elif a computer of its own as one of elif's, and that one
/// brings another. Teammates, whose first day was without either, hear nothing of them from elif.
#[test]
fn ac_11_teammates_are_not_told_of_one_that_the_server_brought_over_a_step() {
    let mut world = World::empty();
    for (login, device) in [("elif", "dev_e1"), ("elif", "dev_x"), ("deniz", "dev_d")] {
        world.add(login, device);
    }
    world.hidden = Some(("dev_d", "dev_x"));
    world.names();
    assert_eq!(world.way("dev_e1", "dev_x"), Way::FirstSight);
    world.hidden = None;
    world.logs_in("elif", "dev_y");
    assert!(world.joins("dev_y", "dev_x"));
    world.turn();
    // For elif it is as good as the one that brought it, which only the server had named.
    assert_eq!(world.way("dev_e1", "dev_y"), Way::FirstSight);
    for device in ["dev_x", "dev_y"] {
        assert_eq!(world.way("dev_d", device), NEW, "{device}");
    }
    assert_eq!(world.reads("dev_d", "elif"), ["dev_e1"]);
}

/// AC-13, and the server goes on naming what was removed.
#[test]
fn n_7_removing_reaches_everybody_whatever_the_server_names() {
    let mut world = four();
    world.turns("dev_m", false);
    let one = world.pc("dev_e1");
    assert!(one.keys.takes_out(&one.account, "dev_e2"));
    world.turn();
    assert_eq!(
        (world.way("dev_e1", "dev_e2"), world.way("dev_d", "dev_e2")),
        (Way::Gone, Way::Gone)
    );
    world.names();
    assert_eq!(world.reads("dev_d", "elif"), ["dev_e1"]);
    world.passes(Duration::from_secs(30 * 24 * 3600));
    world.turns("dev_m", true);
    world.turn();
    assert_eq!(world.reads("dev_m", "elif"), ["dev_e1"]);
}

#[test]
fn n_7_two_that_remove_each_other_are_both_not_confirmed() {
    for order in [["dev_e1", "dev_e2"], ["dev_e2", "dev_e1"]] {
        let mut world = four();
        for (by, device) in [("dev_e1", "dev_e2"), ("dev_e2", "dev_e1")] {
            let pc = world.pc(by);
            assert!(pc.keys.takes_out(&pc.account, device));
        }
        for by in order {
            let due = world.pc(by).keys.due(world.now());
            world.carries(by, due);
        }
        for at in ["dev_d", "dev_m"] {
            for of in ["dev_e1", "dev_e2"] {
                let disputed = Way::NotConfirmed(Doubt::Disputed);
                assert_eq!(world.way(at, of), disputed, "{order:?} at {at}");
            }
            assert!(world.reads(at, "elif").is_empty());
        }
    }
}

/// AC-16: teammates confirm the new registration by themselves.
#[test]
fn k_3_the_earlier_key_introduces_the_new_one_and_goes() {
    let mut world = four();
    world.turns("dev_m", false);
    world.logs_in_again("dev_e1", "dev_e9");
    let stored = |world: &World| {
        let files = std::fs::read_dir(world.pc("dev_e9").dir.path().join("store.team"));
        files.unwrap().count()
    };
    assert_eq!(stored(&world), 2);
    world.names();
    assert_eq!(world.way("dev_d", "dev_e9"), NEW);
    world.turn();
    assert_eq!(world.way("dev_d", "dev_e9"), Way::Introduced);
    // The other one of elif knew it from first sight, and does so now (N-8).
    assert_eq!(world.way("dev_e2", "dev_e9"), Way::FirstSight);
    // The second one of elif has answered, so this computer is not new in the account.
    assert!(world.known("dev_e9").joins.is_none());
    // mert is away, so the earlier key stays: just within 14 days, and mert is back.
    assert_eq!(stored(&world), 2);
    let almost = Duration::from_millis(u64::try_from(INTRODUCES_MS - 1).unwrap());
    world.passes(almost);
    world.turn();
    assert_eq!(stored(&world), 2);
    world.turns("dev_m", true);
    world.turn();
    assert_eq!(world.way("dev_m", "dev_e9"), Way::Introduced);
    assert_eq!(stored(&world), 1);
    assert_eq!(world.known("dev_e9").registrations.len(), 1);
    // And once more, by the one that is here now.
    world.logs_in_again("dev_e9", "dev_e10");
    world.names();
    world.turn();
    assert_eq!(world.way("dev_m", "dev_e10"), Way::Introduced);
}

/// The sentence in K-3: it does not stay for ever because somebody does.
#[test]
fn k_3_after_fourteen_days_the_earlier_key_goes_and_who_was_away_asks() {
    let mut world = four();
    assert!(world.joins("dev_e2", "dev_e1"));
    world.turn();
    world.turns("dev_m", false);
    world.logs_in_again("dev_e1", "dev_e9");
    world.names();
    world.turn();
    world.passes(Duration::from_millis(u64::try_from(INTRODUCES_MS).unwrap()));
    world.turn();
    let files = std::fs::read_dir(world.pc("dev_e9").dir.path().join("store.team"));
    assert_eq!(files.unwrap().count(), 1);
    world.turns("dev_m", true);
    world.turn();
    // The second one of elif was compared by a code with the first, so it says it, too.
    assert_eq!(world.way("dev_m", "dev_e9"), Way::Introduced);

    // One that knows it from first sight alone does not.
    let mut world = four();
    world.turns("dev_m", false);
    world.logs_in_again("dev_e1", "dev_e9");
    world.names();
    world.turn();
    world.passes(Duration::from_millis(u64::try_from(INTRODUCES_MS).unwrap()));
    world.turn();
    world.turns("dev_m", true);
    world.turn();
    assert_eq!(world.way("dev_m", "dev_e9"), NEW);
}

/// Before the server has said who is there, nobody can tell whether all have heard.
#[test]
fn k_3_the_earlier_key_waits_for_the_list_of_the_server() {
    let mut world = World::new(&[("elif", "dev_e1")]);
    world.logs_in_again("dev_e1", "dev_e9");
    world.turn();
    assert_eq!(world.known("dev_e9").registrations.len(), 2);
    world.names();
    world.turn();
    assert_eq!(world.known("dev_e9").registrations.len(), 1);
}

/// R-7, and a server that never says that it could not pass one on.
#[test]
fn a_note_goes_again_until_it_is_confirmed_with_growing_waits() {
    let mut world = World::new(&[("elif", "dev_e1"), ("deniz", "dev_d")]);
    world.logs_in("elif", "dev_e2");
    assert!(world.joins("dev_e2", "dev_e1"));
    world.turn();
    let one = world.pc("dev_e1");
    assert!(one.keys.takes_out(&one.account, "dev_e2"));
    let mut sent = Vec::new();
    for second in (0..4_000_u64).step_by(10) {
        world.after = Duration::from_secs(second);
        // Nothing arrives.
        if !world.pc("dev_e1").keys.due(world.now()).is_empty() {
            sent.push(second);
        }
    }
    let waits: Vec<_> = sent.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(waits, [30, 60, 120, 240, 480, 960, 1920]);
    // At once on a new link, and when its person is back.
    let one = world.pc("dev_e1");
    assert!(one.keys.due(world.now()).is_empty());
    one.keys.is_present("acc_mert");
    assert!(one.keys.due(world.now()).is_empty());
    one.keys.is_present("acc_deniz");
    assert_eq!(one.keys.due(world.now()).len(), 1);
    one.keys.begins(&one.account);
    assert_eq!(one.keys.due(world.now()).len(), 1);

    let logins: Vec<_> = (0..15)
        .map(|n| {
            (
                format!("p{n}").leak() as &str,
                format!("dev_p{n}").leak() as &str,
            )
        })
        .collect();
    let mut all = vec![("elif", "dev_e1"), ("elif", "dev_e2")];
    all.extend(logins);
    let world = World::new(&all);
    let one = world.pc("dev_e1");
    assert!(one.keys.takes_out(&one.account, "dev_e2"));
    let turns = [(); 3].map(|()| one.keys.due(world.now()).len());
    assert_eq!(turns, [AT_A_TURN, 5, 0]);
}

/// A word that could not be written down is not said: its number would come twice.
#[test]
fn n_8_a_word_is_written_down_before_it_is_said() {
    let world = four();
    let one = world.pc("dev_e1");
    assert!(one.keys.takes_out(&one.account, "dev_e2"));
    let file = one.dir.path().join("known-computers.json");
    let text = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(one.keys.due(world.now()).is_empty());
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, text).unwrap();
    assert_eq!(one.keys.due(world.now()).len(), 2);
    assert_eq!(world.known("dev_e1").word.n, 1);
}

/// WR-SEC-07 and N-3: nothing is answered to whoever is not known here.
#[test]
fn n_3_a_computer_that_is_not_confirmed_gets_no_word_back() {
    let mut world = four();
    world.logs_in("elif", "dev_e3");
    let new = world.pc("dev_e3");
    assert!(new.keys.takes_out(&new.account, "dev_e1"));
    let due = new.keys.due(world.now());
    assert!(!due.is_empty());
    world.carried.clear();
    let asked = due.len();
    world.carries("dev_e3", due);
    assert_eq!(world.carried.len(), asked, "no answer");
    for at in ["dev_d", "dev_m", "dev_e2"] {
        assert_eq!(world.way(at, "dev_e1"), Way::FirstSight, "{at}");
    }
}

/// The server says from which computer a note comes. The earlier key proves who wrote it, and
/// nobody else hears that it arrived.
#[test]
fn n_3_a_note_under_another_name_is_answered_to_nobody() {
    let mut world = World::new(&[("elif", "dev_e1"), ("deniz", "dev_d")]);
    world.logs_in_again("dev_e1", "dev_e9");
    world.logs_in("elif", "dev_e5");
    let due = world.pc("dev_e9").keys.due(world.now());
    let is_its = |e: &Envelope| e.body["device"] == "dev_d" && e.body.get("by").is_some();
    let mut note = due.into_iter().find(is_its).unwrap();
    stamp_sender(&mut note, "acc_elif", "dev_e5");
    let back = world.pc("dev_d").keys.on_note(&note, world.now());
    assert_eq!(back, Some(vec![]));
    assert_eq!(world.way("dev_d", "dev_e5"), NEW);
}

/// Two that were there before keys came are not new to each other, whichever of them logs in or is
/// updated later: the other one answers, and nobody is asked for a code.
#[test]
fn n_5_a_computer_that_the_others_know_does_not_ask_for_a_code() {
    let mut world = four();
    let one = world.pc("dev_e2");
    one.keys
        .is_logged_in(&one.account, &BTreeSet::new(), world.now());
    world.turns("dev_e1", false);
    world.turn();
    assert!(world.known("dev_e2").joins.is_some());
    world.turns("dev_e1", true);
    world.turn();
    assert!(world.known("dev_e2").joins.is_none());
    assert_eq!(world.way("dev_e1", "dev_e2"), Way::FirstSight);
    assert_eq!(
        world.way("dev_d", "dev_e2"),
        Way::FirstSight,
        "nothing follows from it"
    );
}

/// Without a link, or without a key, there is no code; and why is said.
#[test]
fn a_code_needs_a_link_and_a_key() {
    let world = four();
    let pc = world.pc("dev_e1");
    let show = || pc.keys.show_code("acc_elif", world.now()).err();
    let code = PairCode("7K3M-Q2XV-9TBD-H4NE".into());
    let enter = || pc.keys.enter_code(&code, "acc_elif", None).err();
    for (own, why) in [
        (Own::NotKept, NoCode::KeyNotKept),
        (Own::Lost, NoCode::KeyLost),
        (Own::Unreadable, NoCode::KeyUnreadable),
        (Own::ListUnreadable, NoCode::KeyUnreadable),
    ] {
        pc.keys.link().as_mut().unwrap().own = own;
        assert_eq!((show(), enter()), (Some(why), Some(why)));
        assert!(pc.keys.due(world.now()).is_empty());
    }
    pc.keys.ends();
    assert_eq!(
        (show(), enter()),
        (Some(NoCode::NotLinked), Some(NoCode::NotLinked))
    );
    // Nobody there who could show one, or take it.
    let pc = world.pc("dev_d");
    assert_eq!(
        pc.keys.show_code("acc_deniz", world.now()).err(),
        Some(NoCode::Nobody)
    );
    assert_eq!(
        pc.keys.enter_code(&code, "acc_deniz", None).err(),
        Some(NoCode::NotAccepted)
    );
}

/// Which write fails is the whole process's, so such a test runs itself once more, alone in one.
fn is_alone(name: &str) -> bool {
    const ALONE: &str = "WEAVR_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let mut again = std::process::Command::new(std::env::current_exe().unwrap());
    again.args([&format!("team_keys::joining::tests::{name}"), "--exact"]);
    let done = again.env(ALONE, "1").output().unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(done.status.success() && said.contains("1 passed"), "{said}");
    false
}

/// AC-16: at each write of K-3, here or at the teammate, once as one that fails and once as the
/// last moment before both stop.
#[test]
fn k_3_a_stop_at_any_write_ends_with_the_new_one_known_and_the_earlier_key_gone() {
    use crate::files::trouble::{self, Trouble};
    if !is_alone("k_3_a_stop_at_any_write_ends_with_the_new_one_known_and_the_earlier_key_gone") {
        return;
    }
    let kinds: [fn(usize) -> Trouble; 2] = [Trouble::At, Trouble::From];
    for kind in kinds {
        for n in 0.. {
            let mut world = World::new(&[("elif", "dev_e1"), ("deniz", "dev_d")]);
            world.logs_in_again("dev_e1", "dev_e9");
            world.names();
            let public = world.pc("dev_e9").public.clone();
            trouble::expect(Some(kind(n)));
            world.turn();
            let steps = trouble::expect(None);
            for device in ["dev_e9", "dev_d"] {
                let at = world.at(device);
                let old = world.pcs.remove(at);
                drop(old.keys);
                world.pcs.insert(at, pc(old.dir, old.account));
            }
            world.names();
            world.passes(Duration::from_secs(3600));
            world.turn();
            let at = format!("{:?} of {steps}", kind(n));
            assert_eq!(world.pc("dev_e9").public, public, "{at}");
            assert_eq!(world.way("dev_d", "dev_e9"), Way::Introduced, "{at}");
            assert_eq!(world.known("dev_e9").registrations.len(), 1, "{at}");
            let store = world.pc("dev_e9").dir.path().join("store.team");
            assert_eq!(std::fs::read_dir(store).unwrap().count(), 1, "{at}");
            if steps <= n {
                assert!(n > 4, "{at}");
                break;
            }
        }
    }
}
