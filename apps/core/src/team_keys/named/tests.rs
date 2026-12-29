#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};

use super::super::known::{Known, Way};
use super::*;

fn elif() -> Account {
    Account {
        server: "https://weavr.example.org".into(),
        account_id: "acc_elif".into(),
        login: "elif".into(),
        device_id: "dev_1".into(),
        device_name: "Masaustu".into(),
        team: None,
    }
}

fn person(login: &str, devices: &[&str]) -> Value {
    let its = |device: &&str| json!({"device": device, "name": "PC", "key": null});
    let computers: Vec<_> = devices.iter().map(its).collect();
    json!({"account": format!("acc_{login}"), "login": login, "computers": computers})
}

fn envelope(team: Option<&str>, people: &[Value], more: bool) -> Envelope {
    let body = json!({"people": people, "more": more});
    let mut e = weavr_protocol::from_relay(Kind::Computers, "msg_1".into(), "x".into(), body);
    e.team_id = team.map(str::to_owned);
    e
}

struct Computer {
    dir: tempfile::TempDir,
    keys: Keys,
}

/// Nobody is logged in on it, so no store is asked: a link is only said to begin.
fn computer() -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    let keys = Keys::new(&paths, Box::new(|| false));
    let pc = Computer { dir, keys };
    pc.links();
    pc
}

impl Computer {
    fn links(&self) {
        *self.keys.link() = Some(OnLink::new(elif(), Own::NotKept));
    }

    fn hears(&self, team: Option<&str>, people: &[Value], more: bool) {
        assert!(self.keys.on_envelope(&envelope(team, people, more)));
    }

    fn known(&self) -> Known {
        known::of(&self.keys.paths, &elif()).unwrap()
    }

    fn ways(&self) -> Vec<(String, Way)> {
        let people = self.known().people.into_iter();
        let all = people.flat_map(|p| p.computers);
        all.map(|c| (c.device.into(), c.way)).collect()
    }

    fn told(&self) -> [bool; 2] {
        [Some("team_1"), None].map(|about| self.keys.is_told(about))
    }
}

fn sight(device: &str) -> (String, Way) {
    (device.into(), Way::FirstSight)
}

fn doubt(device: &str) -> (String, Way) {
    let new = Way::NotConfirmed(super::known::Doubt::New);
    (device.into(), new)
}

const T: Option<&str> = Some("team_1");

#[test]
fn the_whole_is_taken_once_all_of_it_is_there() {
    let pc = computer();
    pc.hears(T, &[person("deniz", &["dev_d"])], true);
    assert_eq!((pc.told(), pc.ways()), ([false, false], vec![]));
    // Another one in between.
    pc.hears(None, &[person("elif", &["dev_1", "dev_2"])], false);
    assert_eq!(
        (pc.told(), pc.ways()),
        ([false, true], vec![sight("dev_2")])
    );
    pc.hears(T, &[person("mert", &["dev_m"])], false);
    assert_eq!(pc.told(), [true, true]);
    assert_eq!(pc.ways(), ["dev_2", "dev_d", "dev_m"].map(sight));

    // While the next one is on its way the one before holds, and nobody has left.
    pc.hears(T, &[person("deniz", &["dev_d"])], true);
    let is_there = |login: &str| {
        let account = format!("acc_{login}");
        let people = pc.known().people;
        people
            .iter()
            .any(|p| p.account.as_str() == account && p.teams.contains_key("team_1"))
    };
    assert!(is_there("mert") && pc.told()[0]);
    pc.hears(T, &[], false);
    assert!(!is_there("mert") && is_there("deniz"));
}

/// The rest of it would look like the whole, and whoever stood in the first part as gone.
#[test]
fn a_whole_of_which_something_was_refused_is_not_taken_from_its_middle() {
    let good = || [person("deniz", &["dev_d"])];
    let broken = [
        vec![person("deniz", &["dev_d", "dev_d"])],
        vec![json!({"account": "acc_deniz"})],
        vec![json!({"account": "acc_deniz", "login": "deniz",
            "computers": [{"device": "dev_d", "name": "PC"}]})],
    ];
    for part in broken {
        let pc = computer();
        pc.hears(T, &good(), false);
        let before = pc.known();
        pc.hears(T, &part, true);
        assert_eq!(pc.told(), [false, false], "how it is now nobody knows");
        pc.hears(T, &[person("mert", &["dev_m"])], true);
        pc.hears(T, &[person("can", &["dev_c"])], false);
        assert_eq!((pc.told(), pc.known()), ([false, false], before));
        // The next whole one is.
        pc.hears(T, &good(), false);
        assert!(pc.told()[0]);
    }
}

#[test]
fn what_stands_twice_in_two_parts_is_refused() {
    let first = || person("deniz", &["dev_d"]);
    for second in [
        first(),
        person("deniz", &["dev_d2"]),
        person("mert", &["dev_d"]),
    ] {
        let pc = computer();
        pc.hears(T, &[first()], true);
        pc.hears(T, std::slice::from_ref(&second), false);
        assert_eq!((pc.told(), pc.ways()), ([false, false], vec![]), "{second}");
        // Nor was that the first day.
        pc.hears(T, &[first()], false);
        assert_eq!(pc.known().people[0].teams["team_1"], None);
    }
}

#[test]
fn n_1_the_first_day_ends_with_the_link_on_which_it_began() {
    let pc = computer();
    pc.hears(T, &[person("deniz", &["dev_d"])], false);
    pc.hears(Some("team_2"), &[person("mert", &["dev_m"])], false);
    pc.links();
    assert_eq!(
        pc.told(),
        [false, false],
        "an earlier link does not count (R-5)"
    );
    // Only now the server names what is the account's own, and a third team.
    pc.hears(None, &[person("elif", &["dev_1", "dev_2"])], false);
    pc.hears(Some("team_3"), &[person("can", &["dev_c"])], false);
    let now = [
        sight("dev_d"),
        sight("dev_m"),
        doubt("dev_2"),
        sight("dev_c"),
    ];
    assert_eq!(pc.ways(), now);
    let came = pc.known().people.into_iter().flat_map(|p| p.teams);
    let said: Vec<_> = came.map(|(team, new)| (team, new.is_some())).collect();
    let is = |n: u8, new| (format!("team_{n}"), new);
    assert_eq!(said, [is(1, false), is(2, false), is(3, true)]);
}

#[test]
fn only_the_server_names_computers_and_only_while_an_account_is_linked() {
    let pc = computer();
    let mut of_mert = envelope(T, &[person("mert", &["dev_m"])], false);
    of_mert.sender_account_id = Some("acc_mert".into());
    assert!(pc.keys.on_envelope(&of_mert));
    of_mert.sender_account_id = None;
    assert!(pc.keys.on_envelope(&of_mert));
    of_mert.kind = Kind::Talk;
    assert!(!pc.keys.on_envelope(&of_mert), "somebody else's");
    pc.keys.ends();
    pc.hears(T, &[person("mert", &["dev_m"])], false);
    assert_eq!((pc.told(), pc.keys.own().is_none()), ([false, false], true));
    assert_eq!(std::fs::read_dir(pc.dir.path()).unwrap().count(), 0);
}

/// A list that cannot be read or written: nobody becomes known, and the first day is still to
/// come once it can.
#[test]
fn nobody_becomes_known_by_what_could_not_be_written_down() {
    let pc = computer();
    let file = pc.dir.path().join("known-computers.json");
    std::fs::create_dir(&file).unwrap();
    pc.hears(T, &[person("deniz", &["dev_d"])], false);
    pc.hears(T, &[person("deniz", &["dev_d", "dev_d2"])], false);
    pc.keys.turn();
    assert_eq!(pc.told(), [false, false]);
    std::fs::remove_dir(&file).unwrap();
    pc.keys.turn();
    assert_eq!(pc.told(), [true, false]);
    assert_eq!(pc.ways(), ["dev_d", "dev_d2"].map(sight), "the later one");

    // One that is of somebody else, or half of one, stays as it is.
    let good = std::fs::read(&file).unwrap();
    for text in ["{\"version\": 2, \"accounts\": {}}", "", "{"] {
        std::fs::write(&file, text).unwrap();
        pc.links();
        pc.hears(T, &[person("mert", &["dev_m"])], false);
        pc.keys.turn();
        assert_eq!(pc.told(), [false, false]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
    std::fs::write(&file, &good).unwrap();
    pc.keys.turn();
    assert_eq!(pc.known().people[1].login, "mert");
    assert!(
        pc.known().people[1].teams["team_1"].is_some(),
        "no first day"
    );
    // What came after it and was refused takes its place too.
    std::fs::write(&file, "").unwrap();
    pc.hears(T, &[person("can", &["dev_c"])], false);
    pc.hears(T, &[json!({})], false);
    std::fs::write(&file, &good).unwrap();
    pc.keys.turn();
    assert_eq!(pc.told(), [false, false]);
    assert_eq!(pc.known().people.len(), 1);
}

/// A server that never comes to the end of it does not fill the memory.
#[test]
fn what_goes_on_without_an_end_is_given_up_until_the_next_link() {
    let good = [person("deniz", &["dev_d"])];
    let names: Vec<_> = (0..600).map(|n| format!("dev_x{n}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let one_team = |pc: &Computer| {
        for n in 0..20 {
            pc.hears(T, &[person(&format!("p{n}"), &names)], true);
        }
    };
    let many_teams = |pc: &Computer| {
        for n in 0..=2 * MOST {
            pc.hears(Some(&format!("team_x{n}")), &[], true);
        }
    };
    let ways: [&dyn Fn(&Computer); 2] = [&one_team, &many_teams];
    for goes_on in ways {
        let pc = computer();
        pc.hears(T, &good, false);
        goes_on(&pc);
        let parts = pc.keys.link().as_ref().unwrap().parts.len();
        assert_eq!((parts, pc.told()), (0, [false, false]));
        pc.hears(T, &good, false);
        assert_eq!(pc.told(), [false, false]);
        pc.links();
        pc.hears(T, &good, false);
        assert_eq!(pc.told(), [true, false]);
    }
}

/// Nobody is named in a team: this account left it. Whoever stood there is known as before.
#[test]
fn a_team_without_anybody_is_one_that_this_account_left() {
    let pc = computer();
    pc.hears(
        T,
        &[person("elif", &["dev_1"]), person("mert", &["dev_m"])],
        false,
    );
    assert!(!pc.keys.has_left("team_1"));
    let before = pc.keys.known(&elif()).unwrap();
    let there = |known: &Known| known.members("team_1").count();
    assert_eq!(there(&before), 1, "without the account itself");
    pc.hears(T, &[], false);
    assert!(pc.keys.has_left("team_1") && pc.told()[0]);
    // What was read before is not taken for how it is now.
    let now = pc.keys.known(&elif()).unwrap();
    assert_eq!(there(&now), 0);
    assert!(now.person("acc_mert").is_some());
    pc.hears(T, &[person("elif", &["dev_1"])], false);
    assert!(!pc.keys.has_left("team_1"));
}

/// N-13, before the server has said anything on the new link: what it does not say would otherwise
/// look like a first day.
#[test]
fn n_13_the_list_goes_on_when_a_link_begins() {
    let pc = computer();
    pc.hears(T, &[person("deniz", &["dev_d"])], false);
    let other = Account {
        account_id: "acc_other".into(),
        device_id: "dev_9".into(),
        ..elif()
    };
    pc.keys
        .is_logged_in(&other, &BTreeSet::new(), Moment::now());
    for account in [&other, &elif()] {
        pc.keys.begins_with(account, Own::NotKept);
        let known = known::of(&pc.keys.paths, account).unwrap();
        assert!(known.begun);
        assert_eq!(known.went_on.is_some(), account == &other);
        assert_eq!(known.people[0].login, "deniz");
        // It did not begin with this login (N-5).
        assert!(known.takes_a_list.is_none());
    }
    let somebody_else = Account {
        login: "naz".into(),
        ..other
    };
    pc.keys.begins_with(&somebody_else, Own::NotKept);
    assert!(pc.known().begun, "each has its own");
}

/// N-1: whoever is named later is no part of the first day, however long its link lasts.
#[test]
fn n_1_the_first_day_lasts_ten_minutes() {
    let ago = |ms: i64| {
        let pc = computer();
        pc.hears(T, &[person("deniz", &["dev_d"])], false);
        *pc.keys.link().as_mut().unwrap().began_ms.as_mut().unwrap() -= ms;
        pc.hears(None, &[person("elif", &["dev_1", "dev_2"])], false);
        pc.hears(Some("team_2"), &[person("mert", &["dev_m"])], false);
        let is_new = pc.known().people[2].teams["team_2"].is_some();
        (pc.known().people[1].computers[0].way, is_new)
    };
    let new = Way::NotConfirmed(super::known::Doubt::New);
    assert_eq!(ago(FIRST_DAY_MS - 60_000), (Way::FirstSight, false));
    assert_eq!(ago(FIRST_DAY_MS), (new, true));
    // Nor longer because the clock was set back.
    assert_eq!(ago(-60_000), (new, true));
}

/// 3.5: what a server does not say counts only where nobody was ever known.
#[test]
fn ac_19_nobody_is_known_only_where_no_list_has_begun() {
    let pc = computer();
    let knows_nobody = |login: &str, id: &str| {
        let account = Account {
            account_id: id.into(),
            login: login.into(),
            device_id: "dev_9".into(),
            ..elif()
        };
        pc.keys.knows_nobody(&account).unwrap()
    };
    assert!(knows_nobody("elif", "acc_elif"));
    // One that has begun, though nobody in it has a key.
    pc.hears(T, &[person("deniz", &["dev_d"])], false);
    assert!(!knows_nobody("elif", "acc_elif"));
    // For another account of this login it is the keys that count.
    assert!(knows_nobody("Elif", "acc_other"));
    let mut deniz = person("deniz", &["dev_d"]);
    deniz["computers"][0]["key"] = Value::from("09".repeat(32));
    pc.hears(T, &[deniz], false);
    assert!(!knows_nobody("Elif", "acc_other"));
    assert!(knows_nobody("naz", "acc_naz"));
    std::fs::write(pc.dir.path().join("known-computers.json"), "{").unwrap();
    assert!(pc.keys.knows_nobody(&elif()).is_err());
}
