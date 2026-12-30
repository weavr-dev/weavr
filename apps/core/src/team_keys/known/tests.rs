#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_protocol::ComputerKey;

use super::*;

pub(in crate::team_keys) const NOW: i64 = 1_767_000_000_000;
pub(in crate::team_keys) const TEAM: &str = "team_shop";

/// The key of the computer with this number.
pub(in crate::team_keys) fn key(n: usize) -> String {
    format!("{n:064x}").replacen("00", "09", 1)
}

pub(in crate::team_keys) fn public(n: usize) -> PublicKey {
    PublicKey::read(&key(n)).unwrap()
}

pub(in crate::team_keys) fn own() -> Account {
    Account {
        server: "https://weavr.example.org".into(),
        account_id: "acc_elif".into(),
        login: "elif".into(),
        device_id: "dev_1".into(),
        device_name: "Masaustu".into(),
        team: None,
    }
}

fn computer(device: &str, key: Option<String>) -> ComputerKey {
    let name = format!("PC of {device}");
    let device = device.to_owned();
    ComputerKey { device, name, key }
}

/// Somebody with computers that have the keys of these numbers; 0: none.
pub(in crate::team_keys) fn person(login: &str, computers: &[(&str, usize)]) -> PersonComputers {
    let its = |(device, n): &(&str, usize)| computer(device, (*n > 0).then(|| key(*n)));
    PersonComputers {
        account: format!("acc_{login}"),
        login: login.into(),
        computers: computers.iter().map(its).collect(),
    }
}

pub(in crate::team_keys) fn team(people: &[PersonComputers]) -> Whole {
    Whole {
        team: Some(TEAM.into()),
        people: people.to_vec(),
    }
}

/// What the server names as the account's own.
pub(in crate::team_keys) fn ours(computers: &[(&str, usize)]) -> Whole {
    Whole {
        team: None,
        people: vec![person("elif", computers)],
    }
}

pub(in crate::team_keys) fn at(now: i64) -> At {
    At {
        now,
        first_day: false,
        last_day_over: false,
    }
}

pub(in crate::team_keys) fn first() -> At {
    At {
        first_day: true,
        ..at(NOW)
    }
}

pub(in crate::team_keys) fn late(now: i64) -> At {
    At {
        last_day_over: true,
        ..at(now)
    }
}

impl Known {
    pub(in crate::team_keys) fn takes(&mut self, whole: &Whole, at: At) {
        assert_eq!(self.take(&own(), whole, at), Ok(()));
        assert!(self.is_sound());
    }

    pub(in crate::team_keys) fn who(&self, login: &str) -> &Person {
        let account = format!("acc_{login}");
        let mut people = self.people.iter();
        people.find(|p| p.account.as_str() == account).unwrap()
    }

    pub(in crate::team_keys) fn one(&self, device: &str) -> &KnownComputer {
        let mut all = self.people.iter().flat_map(|p| &p.computers);
        all.find(|c| c.device.as_str() == device).unwrap()
    }

    pub(in crate::team_keys) fn reads(&self, login: &str) -> Vec<String> {
        let account = format!("acc_{login}");
        let readers = self.readers(&own(), TEAM, &account).into_iter();
        let its = readers.map(|there| {
            assert_eq!(there.computer.account.as_str(), account);
            let known = self.one(there.computer.device.as_str());
            assert_eq!(known.key.as_ref(), Some(&there.key));
            there.computer.device.into()
        });
        its.collect()
    }
}

/// deniz with one computer, known from the first day.
pub(in crate::team_keys) fn deniz() -> Known {
    let mut known = Known::default();
    known.takes(&team(&[person("deniz", &[("dev_d", 1)])]), first());
    known
}

pub(in crate::team_keys) const NEW: Way = Way::NotConfirmed(Doubt::New);

/// The table of 3.2: each way with its two rights. And whatever the server names afterwards, none
/// of them becomes a better one.
#[test]
fn ac_10_each_way_has_its_two_rights_and_the_server_gives_none() {
    let ways = [
        (Way::FirstSight, true, true),
        (Way::Code, true, true),
        (Way::Introduced, true, true),
        (Way::Press, true, false),
        (NEW, false, false),
        (Way::NotConfirmed(Doubt::LateKey), false, false),
        (Way::NotConfirmed(Doubt::SameLogin), false, false),
        (Way::Gone, false, false),
    ];
    let same = person("deniz", &[("dev_d", 1)]);
    for (way, gets, introduces) in ways {
        let mut known = deniz();
        known.people[0].computers[0].way = way;
        let has = |known: &Known| (known.reads("deniz").len() == 1, known.one("dev_d").way);
        assert_eq!(way.may_introduce(), introduces, "{way:?}");
        assert_eq!(has(&known), (gets, way));
        // Named again, also after a restart (N-7).
        let mut known: Known =
            serde_json::from_slice(&serde_json::to_vec(&known).unwrap()).unwrap();
        known.takes(&team(std::slice::from_ref(&same)), late(NOW + 1));
        assert_eq!(has(&known), (gets, way));
        for (named, still) in [
            (person("deniz", &[("dev_d", 0)]), gets),
            (person("deniz", &[("dev_d", 2)]), false),
            (person("deniz", &[]), false),
            (person("deniz", &[("dev_d2", 1)]), false),
            (person("mert", &[("dev_d", 1)]), false),
        ] {
            let mut known = known.clone();
            known.takes(&team(std::slice::from_ref(&named)), at(NOW + 2));
            assert_eq!(has(&known), (still, way), "{way:?} {named:?}");
            assert_eq!(known.one("dev_d").key, Some(public(1)));
            // As it was before: nothing is gained and nothing lost.
            known.takes(&team(std::slice::from_ref(&same)), at(NOW + 3));
            assert_eq!(has(&known), (gets, way), "{way:?} {named:?}");
        }
    }
}

#[test]
fn n_1_on_the_first_day_everybody_is_taken_and_no_room_says_so() {
    let mut known = Known::default();
    let all = [
        person("deniz", &[("dev_d", 1), ("dev_d2", 0)]),
        person("elif", &[("dev_1", 9), ("dev_2", 2)]),
    ];
    known.takes(&team(&all), first());
    let mut second = team(&[
        person("deniz", &[("dev_d", 1), ("dev_d2", 0)]),
        person("mert", &[("dev_m", 3)]),
    ]);
    second.team = Some("team_two".into());
    known.takes(&second, first());
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    for device in ["dev_d", "dev_d2", "dev_2", "dev_m"] {
        assert_eq!(known.one(device).way, Way::FirstSight, "{device}");
    }
    let teams = |login: &str| known.who(login).teams.clone();
    let none = |team: &str| (team.to_owned(), None);
    assert_eq!(teams("deniz"), [none(TEAM), none("team_two")].into());
    assert_eq!(teams("mert"), [none("team_two")].into());
    // This computer is none of the others, and one without a key gets nothing locked.
    assert!(
        known
            .who("elif")
            .computers
            .iter()
            .all(|c| c.device.as_str() != "dev_1")
    );
    assert_eq!(known.reads("elif"), ["dev_2"]);
    assert_eq!(known.reads("deniz"), ["dev_d"]);
    assert_eq!(
        known.reads("mert"),
        Vec::<String>::new(),
        "not in this team"
    );
}

#[test]
fn n_2_somebody_new_is_taken_and_the_room_can_say_so() {
    let mut known = deniz();
    let both = [
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 3)]),
    ];
    known.takes(&team(&both), at(NOW + 5));
    assert_eq!(known.one("dev_m").way, Way::FirstSight);
    let came = |known: &Known, login: &str, team: &str| known.who(login).teams[team];
    assert_eq!(came(&known, "mert", TEAM), Some(NOW + 5));
    assert_eq!(came(&known, "deniz", TEAM), None);
    // Said once, with the time it was.
    known.takes(&team(&both), at(NOW + 6));
    assert_eq!(came(&known, "mert", TEAM), Some(NOW + 5));

    // A team that comes later: those who are not known, and nobody else.
    let mut two = team(&[both[0].clone(), person("can", &[("dev_c", 4)])]);
    two.team = Some("team_two".into());
    known.takes(&two, at(NOW + 7));
    assert_eq!(came(&known, "deniz", "team_two"), None);
    assert_eq!(came(&known, "can", "team_two"), Some(NOW + 7));
    // Then also somebody known who is new there.
    two.people.push(both[1].clone());
    known.takes(&two, at(NOW + 8));
    assert_eq!(came(&known, "mert", "team_two"), Some(NOW + 8));
}

#[test]
fn n_3_a_new_computer_of_somebody_known_is_not_confirmed() {
    let mut known = deniz();
    let two = person("deniz", &[("dev_d", 1), ("dev_d2", 2)]);
    known.takes(&team(&[two]), at(NOW + 1));
    assert_eq!(
        (known.one("dev_d2").way, known.one("dev_d2").since_ms),
        (NEW, NOW + 1)
    );
    assert_eq!(known.reads("deniz"), ["dev_d"]);

    // Also if that person had left the team.
    let mut known = deniz();
    known.takes(&team(&[]), at(NOW + 1));
    assert_eq!(known.reads("deniz"), Vec::<String>::new());
    known.takes(&team(&[person("deniz", &[("dev_d3", 3)])]), at(NOW + 2));
    assert_eq!(known.one("dev_d3").way, NEW);
    assert_eq!(
        known.who("deniz").teams[TEAM],
        Some(NOW + 2),
        "the room says who came back"
    );
    assert_eq!(
        known.one("dev_d").unnamed,
        Some(NOW + 2),
        "and what is missing"
    );
}

#[test]
fn n_3_a_first_key_is_taken_until_the_last_day() {
    for (over, way) in [
        (false, Way::FirstSight),
        (true, Way::NotConfirmed(Doubt::LateKey)),
    ] {
        let mut known = Known::default();
        known.takes(&team(&[person("deniz", &[("dev_d", 0)])]), first());
        let when = if over { late(NOW + 1) } else { at(NOW + 1) };
        known.takes(&team(&[person("deniz", &[("dev_d", 1)])]), when);
        let one = known.one("dev_d");
        assert_eq!((one.way, one.key.clone()), (way, Some(public(1))));
        assert_eq!(known.reads("deniz").len(), usize::from(!over));
        // It does not become better or worse by the day alone.
        known.takes(&team(&[person("deniz", &[("dev_d", 1)])]), late(NOW + 2));
        assert_eq!(known.one("dev_d").way, way);
    }
}

#[test]
fn n_3_nobody_comes_with_the_login_of_somebody_else() {
    let same = Way::NotConfirmed(Doubt::SameLogin);
    let like = |login: &str| PersonComputers {
        login: login.into(),
        ..person("other", &[("dev_o", 7)])
    };
    let there = person("deniz", &[("dev_d", 1)]);
    // elif is whose computer this is; deniz-k is what the server calls deniz now.
    for login in ["deniz", "Deniz", "elif", "deniz-k"] {
        let mut known = deniz();
        let mut called = there.clone();
        called.login = "deniz-k".into();
        known.takes(&team(&[called]), at(NOW + 1));
        known.takes(&team(&[there.clone(), like(login)]), at(NOW + 2));
        if login == "deniz-k" {
            // It is not called that any more.
            assert_eq!(known.one("dev_o").way, Way::FirstSight);
            let mut known = deniz();
            let mut called = there.clone();
            called.login = login.into();
            known.takes(&team(&[called.clone(), like(login)]), at(NOW + 2));
            assert_eq!(known.one("dev_o").way, same);
            continue;
        }
        assert_eq!(
            (known.one("dev_o").way, known.reads("other").len()),
            (same, 0),
            "{login}"
        );
        assert!(known.who("other").same_login);
        // Nor does another computer of that account.
        let mut two = like(login);
        two.computers.push(computer("dev_o2", Some(key(8))));
        known.takes(&team(&[there.clone(), two]), at(NOW + 3));
        assert_eq!(known.one("dev_o2").way, same);
    }
    // Two at once, on the first day too: whose it is cannot be told.
    let mut known = Known::default();
    let two = [like("Mert"), person("mert", &[("dev_m", 3)])];
    known.takes(&team(&two), first());
    assert_eq!(
        (known.one("dev_o").way, known.one("dev_m").way),
        (same, same)
    );
}

/// The list is of an account that is there from the beginning: a server that names an own computer
/// only later does not get it in.
#[test]
fn n_1_ones_own_others_are_taken_on_the_first_day_alone() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 1));
    assert_eq!(known.one("dev_2").way, NEW);
    let mut known = deniz();
    let with_us = [
        person("deniz", &[("dev_d", 1)]),
        person("elif", &[("dev_2", 2)]),
    ];
    known.takes(&team(&with_us), at(NOW + 1));
    assert_eq!(known.one("dev_2").way, NEW);
    // And one that comes after the first of them.
    let mut known = Known::default();
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2), ("dev_3", 3)]), first());
    assert_eq!(
        (known.one("dev_2").way, known.one("dev_3").way),
        (Way::FirstSight, NEW)
    );
}

#[test]
fn n_9_a_computer_that_is_not_named_gets_nothing() {
    let mut known = Known::default();
    let named = |its: &[(&str, usize)]| team(&[person("deniz", its)]);
    known.takes(&named(&[("dev_d", 1), ("dev_d2", 2)]), first());
    known.takes(&named(&[("dev_d", 1)]), at(NOW + 1));
    known.takes(&named(&[("dev_d", 1)]), at(NOW + 2));
    assert_eq!(known.reads("deniz"), ["dev_d"]);
    assert_eq!(known.one("dev_d2").unnamed, Some(NOW + 1), "since when");
    // Nor one that is suddenly somebody else's, in a team in which its person is not.
    let mut elsewhere = team(&[person("mert", &[("dev_d", 1)])]);
    elsewhere.team = Some("team_two".into());
    known.takes(&elsewhere, at(NOW + 2));
    assert_eq!(known.reads("deniz"), Vec::<String>::new());
    assert!(known.who("mert").computers.is_empty());
    // It stays on the list, and is no new one when it is there again.
    known.takes(&named(&[("dev_d", 1), ("dev_d2", 2)]), at(NOW + 3));
    assert_eq!(known.reads("deniz"), ["dev_d", "dev_d2"]);
}

#[test]
fn n_10_another_key_is_never_taken() {
    let mut known = deniz();
    let named = |n| team(&[person("deniz", &[("dev_d", n)])]);
    for (n, now) in [(2, NOW + 1), (3, NOW + 2), (0, NOW + 3)] {
        known.takes(&named(n), at(now));
        let one = known.one("dev_d");
        assert_eq!(
            (one.key.clone(), one.other_key),
            (Some(public(1)), Some(NOW + 1))
        );
        assert_eq!(known.reads("deniz"), Vec::<String>::new());
    }
    // Its own key again: that one was never in doubt.
    known.takes(&named(1), at(NOW + 4));
    assert_eq!(known.reads("deniz"), ["dev_d"]);
    // The first key of one that is not confirmed stays in the same way.
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 5)])]),
        at(NOW + 5),
    );
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 6)])]),
        at(NOW + 6),
    );
    let one = known.one("dev_e");
    assert_eq!(
        (one.way, one.key.clone(), one.other_key),
        (NEW, Some(public(5)), Some(NOW + 6))
    );
}

/// R-4: the server names the first key of this computer, so teammates would get another one.
#[test]
fn n_10_another_key_for_this_computer_is_noticed() {
    let mut known = Known::default();
    let registration = |device: &str, n| {
        Registration::new(&own().server, DeviceId::read(device).unwrap(), public(n))
    };
    known.registrations = vec![registration("dev_0", 8), registration("dev_1", 9)];
    known.takes(&ours(&[("dev_0", 7), ("dev_1", 9)]), first());
    assert!(known.registrations.iter().all(|r| r.other_key.is_none()));
    // Neither this registration nor the earlier one is another computer.
    assert!(known.who("elif").computers.is_empty());
    known.takes(&ours(&[("dev_1", 7)]), at(NOW + 1));
    known.takes(&ours(&[("dev_1", 7)]), at(NOW + 2));
    assert_eq!(known.registrations[1].other_key, Some(NOW + 1));
    assert_eq!(known.registrations[1].key, public(9));
    known.takes(
        &team(&[person("deniz", &[("dev_1", 9), ("dev_0", 8)])]),
        at(NOW + 3),
    );
    assert!(
        known.who("deniz").computers.is_empty(),
        "nor somebody else's"
    );
}

/// M-3: whose it is and with which key it opens stands in the list; an envelope gives neither.
#[test]
fn m_3_a_writer_is_who_the_list_says_with_the_key_that_it_has() {
    let ways = [
        (Way::FirstSight, true),
        (Way::Press, true),
        (NEW, false),
        (Way::Gone, false),
    ];
    for (way, is_known) in ways {
        let mut known = deniz();
        known.people[0].computers[0].way = way;
        // The server says mert, and another key.
        let named = [
            person("deniz", &[("dev_d", 2)]),
            person("mert", &[("dev_m", 0)]),
        ];
        known.takes(&team(&named), at(NOW + 1));
        let writer = known.writer("dev_d");
        assert_eq!(writer.is_some(), is_known, "{way:?}");
        if let Some(there) = writer {
            assert_eq!(there.computer.account.as_str(), "acc_deniz");
            assert_eq!(
                (there.computer.device.as_str(), there.key),
                ("dev_d", public(1))
            );
        }
        assert_eq!(known.writer("dev_m"), None, "it has no key");
        assert_eq!(known.writer("dev_x"), None);
    }
}

#[test]
fn n_11_the_login_is_that_of_the_list() {
    let mut known = deniz();
    let named = |login: &str| {
        let mut deniz = person("deniz", &[("dev_d", 1)]);
        deniz.login = login.into();
        team(&[deniz])
    };
    let called = |known: &Known| {
        let deniz = known.who("deniz");
        assert_eq!(deniz.login, "deniz");
        deniz.called.clone()
    };
    known.takes(&named("deniz-k"), at(NOW + 1));
    assert_eq!(called(&known).as_deref(), Some("deniz-k"));
    known.takes(&named("de niz"), at(NOW + 2));
    assert_eq!(
        called(&known).as_deref(),
        Some("deniz-k"),
        "no login at all"
    );
    known.takes(&named("Deniz"), at(NOW + 3));
    assert_eq!(called(&known), None);

    let longest = "a".repeat(39);
    for (login, is_one) in [
        ("a", true),
        (longest.as_str(), true),
        ("deniz_shop", true),
        ("-", true),
        ("", false),
        (&"a".repeat(40), false),
        ("deniz k", false),
        ("deniz\n", false),
        ("deniz.k", false),
        ("ayşe", false),
        ("@deniz", false),
    ] {
        let mut known = Known::default();
        known.takes(&named(login), first());
        assert_eq!(known.people.len(), usize::from(is_one), "{login:?}");
        // One's own computers are not lost by it.
        let mut own = ours(&[("dev_2", 2)]);
        own.people[0].login = login.into();
        known.takes(&own, first());
        assert_eq!(known.who("elif").login, if is_one { login } else { "elif" });
    }
    // Where neither the server nor the account has one, nothing is written that cannot be read.
    let mut nameless = own();
    nameless.login = String::new();
    let mut all = ours(&[("dev_2", 2)]);
    all.people[0].login = String::new();
    let mut known = Known::default();
    known.take(&nameless, &all, first()).unwrap();
    assert!(known.people.is_empty() && known.is_sound());
}

#[test]
fn what_contradicts_itself_is_not_taken_at_all() {
    let deniz_1 = || person("deniz", &[("dev_d", 1)]);
    let weak = ComputerKey {
        key: Some("0".repeat(64)),
        ..computer("dev_m", None)
    };
    let mut with_weak = person("mert", &[]);
    with_weak.computers.push(weak);
    let mut nowhere = team(&[deniz_1()]);
    nowhere.team = Some("shop".into());
    let mut not_us = ours(&[]);
    not_us.people = vec![deniz_1()];
    let mut two = ours(&[]);
    two.people.push(deniz_1());
    let mut nobody = ours(&[]);
    nobody.people.clear();
    for whole in [
        team(&[deniz_1(), deniz_1()]),
        team(&[person("deniz", &[("dev_d", 1), ("dev_d", 1)])]),
        team(&[person("deniz", &[("dev_d", 1), ("dev_d", 2)])]),
        team(&[deniz_1(), person("mert", &[("dev_d", 1)])]),
        team(&[deniz_1(), with_weak]),
        nowhere,
        not_us,
        two,
        nobody,
    ] {
        for (mut known, when) in [(Known::default(), first()), (deniz(), at(NOW + 1))] {
            let before = known.clone();
            assert!(known.take(&own(), &whole, when).is_err(), "{whole:?}");
            assert_eq!(known, before);
        }
    }
}

/// AC-4 for `computers`: the keys of the contract with which every exchange gives zero.
#[test]
fn ac_4_a_weak_key_is_refused_when_it_is_learnt() {
    let folder = env!("CARGO_MANIFEST_DIR");
    let file = "../../crates/protocol/contract/conversation-10/refused.json";
    let text = std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
    let refused: serde_json::Value = serde_json::from_str(&text).unwrap();
    let weak = refused["weak_keys"].as_array().unwrap();
    assert_eq!(weak.len(), 7);
    for key in weak {
        let mut mert = person("mert", &[("dev_m", 0)]);
        mert.computers[0].key = Some(key.as_str().unwrap().into());
        let known = Known::default().take(&own(), &team(&[mert]), first());
        assert_eq!(known, Err("a weak key"));
    }
}

#[test]
fn the_list_has_room_for_so_many_and_forgets_nobody_for_more() {
    let many = |from: usize, n: usize| {
        let names: Vec<_> = (from..from + n).map(|n| format!("dev_{n}x")).collect();
        let its: Vec<_> = names.iter().map(|name| (name.as_str(), 0)).collect();
        person("deniz", &its)
    };
    let mut known = Known::default();
    let over = known.take(&own(), &team(&[many(0, MOST + 1)]), first());
    assert_eq!((over, &known), (Err("too many"), &Known::default()));
    // One person has room for so many; the others in the same whole are taken as they are.
    let mert = person("mert", &[("dev_m", 3)]);
    known.takes(&team(&[many(0, MOST - 1), mert.clone()]), first());
    assert_eq!(known.who("deniz").computers.len(), 100);
    let before = known.clone();
    known.takes(&team(&[many(1000, MOST - 1), mert]), at(NOW + 1));
    assert_eq!(known.reads("mert"), ["dev_m"]);
    let deniz = known.who("deniz");
    assert_eq!(deniz.computers.len(), 200, "as many that wait");
    let stays = |c: &KnownComputer| deniz.computers.iter().any(|n| n.device == c.device);
    assert!(before.who("deniz").computers.iter().all(stays));

    // All of them together: what is new then is left out, and what is known is still compared.
    let full = |from: usize| -> Vec<_> {
        let its = |n: usize| PersonComputers {
            account: format!("acc_p{}", from + n),
            login: format!("p{}", from + n),
            ..many((from + n) * 100, 99)
        };
        (0..50).map(its).collect()
    };
    let mut known = Known::default();
    known.takes(&team(&full(0)), first());
    known.takes(&team(&full(50)), at(NOW + 1));
    let all = known
        .people
        .iter()
        .map(|p| p.computers.len())
        .sum::<usize>();
    assert_eq!(all, MOST);
    known.takes(&team(&full(0)), at(NOW + 2));
    assert!(
        known
            .who("p49")
            .computers
            .iter()
            .all(|c| c.unnamed.is_none())
    );
}

/// N-2: somebody who had no computer so far comes with their first one as somebody new does.
#[test]
fn n_2_the_first_computer_of_somebody_known_is_taken() {
    let mut known = deniz();
    let with = |computers: &[(&str, usize)]| {
        team(&[person("deniz", &[("dev_d", 1)]), person("can", computers)])
    };
    known.takes(&with(&[]), at(NOW + 1));
    assert_eq!(known.who("can").teams[TEAM], Some(NOW + 1));
    known.takes(&with(&[("dev_c", 3), ("dev_c2", 4)]), at(NOW + 9));
    assert_eq!(known.reads("can"), ["dev_c", "dev_c2"]);
    assert_eq!(
        known.who("can").teams[TEAM],
        Some(NOW + 9),
        "and it is said"
    );
    // Once: from then on another one waits.
    known.takes(&with(&[("dev_c", 3), ("dev_c3", 5)]), at(NOW + 10));
    assert_eq!(known.way("dev_c3"), NEW);
    assert_eq!(known.who("can").teams[TEAM], Some(NOW + 9));

    // Not for whoever had one, or comes with the login of somebody else, nor in one's own account.
    let mut known = deniz();
    let same = |computers| {
        let can = PersonComputers {
            login: "deniz".into(),
            ..person("can", computers)
        };
        team(&[person("deniz", &[("dev_d", 1)]), can])
    };
    known.takes(&ours(&[("dev_1", 9)]), first());
    known.takes(&same(&[]), at(NOW + 1));
    known.takes(&same(&[("dev_c", 3)]), at(NOW + 2));
    assert_eq!(known.way("dev_c"), Way::NotConfirmed(Doubt::SameLogin));
    assert_eq!(known.who("can").teams[TEAM], Some(NOW + 1));
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 2));
    assert_eq!(known.way("dev_2"), NEW);
    for change in [
        (|p| p.computers[0].way = Way::Gone) as fn(&mut Person),
        |p| p.computers[0].way = NEW,
        // That one left the list, and is not forgotten.
        |p| p.computers.clear(),
    ] {
        let mut known = deniz();
        change(&mut known.people[0]);
        known.takes(&team(&[person("deniz", &[("dev_x", 5)])]), at(NOW + 1));
        assert_eq!(known.way("dev_x"), NEW);
    }
    // On the first day nothing is said of it, as of nobody.
    let mut known = Known::default();
    known.takes(&with(&[]), first());
    known.takes(&with(&[("dev_c", 3)]), first());
    assert_eq!(known.reads("can"), ["dev_c"]);
    assert_eq!(known.who("can").teams[TEAM], None);
}

/// N-5: whoever is the only computer of the account has nobody to join.
#[test]
fn n_5_a_computer_without_another_one_does_not_join() {
    let this = || Some(DeviceId::read("dev_1").unwrap());
    for (named, joins) in [
        (&[][..], false),
        (&[("dev_1", 9)], false),
        (&[("dev_1", 9), ("dev_0", 8)], false),
        // Also where Weavr is old there.
        (&[("dev_1", 9), ("dev_2", 0)], true),
    ] {
        let mut known = Known {
            joins: this(),
            ..Known::default()
        };
        let earlier = DeviceId::read("dev_0").unwrap();
        known.registrations = vec![Registration::new(&own().server, earlier, public(8))];
        known.takes(&team(&[person("deniz", &[("dev_d", 1)])]), first());
        assert_eq!(known.joins, this(), "a team says nothing of it");
        known.takes(&ours(named), first());
        assert_eq!(known.joins.is_some(), joins, "{named:?}");
        // Later there is another one: that is the new one then.
        known.takes(&ours(&[("dev_1", 9), ("dev_3", 3)]), at(NOW + 1));
        assert_eq!(known.joins.is_some(), joins, "{named:?}");
    }
}

#[test]
fn a_list_with_a_field_that_was_dropped_can_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    let known = deniz();
    save(&paths, &All::from([("a".to_owned(), known.clone())])).unwrap();
    let text = std::fs::read_to_string(file(&paths)).unwrap();
    assert!(!text.contains("leaving"));
    let before = text.replacen("\"joins\":", "\"leaving\": [\"dev_2\"], \"joins\":", 1);
    std::fs::write(file(&paths), before).unwrap();
    assert!(load(&paths).unwrap()["a"] == known);
}

/// N-7: what was taken out before the server ever named it stays out.
#[test]
fn n_7_a_computer_that_was_taken_out_is_not_taken_on_the_first_day() {
    let mut known = Known::default();
    known.takes_out(&own(), &DeviceId::read("dev_2").unwrap(), NOW);
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    assert_eq!(known.way("dev_2"), Way::Gone);
}

/// Whatever a server names, in whatever order: after somebody is on the list, none of their
/// computers becomes known by it, no key changes and nobody disappears.
#[test]
fn whatever_the_server_names_nobody_becomes_known_by_it() {
    let mut random = 7_u64;
    let mut next = |below: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(random >> 33).unwrap() % below
    };
    for _ in 0..60 {
        let mut known = Known::default();
        for step in 0..12 {
            let mut left: Vec<_> = (0..8).collect();
            let mut people = Vec::new();
            for login in ["elif", "deniz", "mert", "can"] {
                let mut its = Vec::new();
                while next(3) > 0 && !left.is_empty() {
                    its.push((left.remove(next(left.len())), next(4)));
                }
                let its: Vec<_> = its.iter().map(|(d, k)| (format!("dev_{d}"), *k)).collect();
                let its: Vec<_> = its.iter().map(|(d, k)| (d.as_str(), *k)).collect();
                let mut one = person(login, &its);
                if next(4) == 0 {
                    one.login = ["deniz", "ada", "??"][next(3)].into();
                }
                if next(4) > 0 {
                    people.push(one);
                }
            }
            let when = At {
                now: NOW + step,
                first_day: step < 3,
                last_day_over: step > 8,
            };
            let before = known.clone();
            known.takes(&team(&people), when);
            for person in &before.people {
                let now = known.people.iter().find(|p| p.account == person.account);
                let now = now.expect("nobody leaves the list");
                assert_eq!(
                    (&now.login, now.same_login),
                    (&person.login, person.same_login)
                );
                for computer in &person.computers {
                    let same = now.computers.iter().find(|c| c.device == computer.device);
                    let same = same.expect("no computer leaves it");
                    assert!(same.key == computer.key || computer.key.is_none());
                    assert!(same.way == computer.way || !same.way.is_known());
                }
                // Only somebody who never had one comes with their first (N-2).
                let had_none = person.computers.is_empty() && !person.had_key;
                if had_none && person.account.as_str() != own().account_id {
                    continue;
                }
                let is_new =
                    |c: &&KnownComputer| person.computers.iter().all(|b| b.device != c.device);
                assert!(
                    now.computers
                        .iter()
                        .filter(is_new)
                        .all(|c| !c.way.is_known())
                );
            }
        }
    }
}

/// The same login, confirmed as another account.
fn anew() -> Account {
    Account {
        server: "https://weavr.example.org/".into(),
        account_id: "acc_new".into(),
        login: "ELIF".into(),
        device_id: "dev_9".into(),
        ..own()
    }
}

/// What elif knows: deniz and mert, one of whose computers is gone, and an own second one.
fn earlier() -> Known {
    let mut known = Known::default();
    let team = team(&[
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 3), ("dev_m2", 4)]),
    ]);
    known.takes(&team, first());
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    let gone = &mut known.people[1].computers[1];
    gone.way = Way::Gone;
    let device = DeviceId::read("dev_1").unwrap();
    known.registrations = vec![Registration::new(&own().server, device, public(9))];
    known
}

impl Known {
    /// The first thing that the server names for the new account.
    fn begins(&mut self, others: &[Known], whole: &Whole, now: i64) {
        self.goes_on(&anew(), others.iter(), now);
        let first_day = !self.begun;
        self.take(
            &anew(),
            whole,
            At {
                first_day,
                ..at(now)
            },
        )
        .unwrap();
        assert!(self.is_sound());
    }

    pub(in crate::team_keys) fn way(&self, device: &str) -> Way {
        self.one(device).way
    }
}

const SAME: Way = Way::NotConfirmed(Doubt::SameLogin);

#[test]
fn n_13_another_account_of_the_same_login_goes_on_with_the_list() {
    let before = earlier();
    let mut known = Known::default();
    let named = team(&[
        person("deniz", &[("dev_d", 5), ("dev_d2", 6)]),
        person("mert", &[("dev_m", 3), ("dev_m2", 4)]),
        person("can", &[("dev_c", 7)]),
        person("elif", &[("dev_1", 9), ("dev_2", 2)]),
        person("new", &[("dev_9", 8), ("dev_8", 8)]),
    ]);
    known.begins(std::slice::from_ref(&before), &named, NOW + 9);
    assert_eq!(known.went_on, Some(NOW + 9));

    // Whoever was known is, with the first key; and nobody else by first sight in silence.
    assert_eq!(known.way("dev_d"), Way::FirstSight);
    let one = known.one("dev_d");
    assert_eq!(
        (one.key.clone(), one.other_key),
        (Some(public(1)), Some(NOW + 9))
    );
    assert_eq!((known.way("dev_d2"), known.way("dev_m2")), (NEW, Way::Gone));
    assert_eq!(known.who("can").teams[TEAM], Some(NOW + 9));
    assert_eq!(known.who("deniz").teams[TEAM], None);
    assert!(known.reads("deniz").is_empty());
    assert_eq!(known.reads("mert"), ["dev_m"]);

    // Its own others are not confirmed, and it is not on the list itself.
    let own_others = &known.who("new").computers;
    assert_eq!(own_others.len(), 1);
    assert_eq!(known.way("dev_8"), NEW);
    // The earlier account is somebody else with this login: that very computer, and the second.
    assert!(known.who("elif").same_login);
    assert_eq!((known.way("dev_1"), known.way("dev_2")), (SAME, SAME));
    assert!(known.writer("dev_2").is_none() && known.reads("elif").is_empty());
    // Neither its registration nor its key is this account's (K-1).
    assert!(known.registrations.is_empty());

    // Only once: from now on each list is by itself.
    let mut later = before;
    later.people[0].computers[0].way = Way::Gone;
    known.begins(&[later], &named, NOW + 10);
    assert_eq!(
        (known.went_on, known.way("dev_d")),
        (Some(NOW + 9), Way::FirstSight)
    );
}

#[test]
fn n_13_nobody_else_goes_on_with_it() {
    let named = team(&[person("deniz", &[("dev_d", 5)])]);
    let with = |change: &dyn Fn(&mut Known, &mut Account)| {
        let (mut before, mut account) = (earlier(), anew());
        change(&mut before, &mut account);
        let mut known = Known::default();
        known.goes_on(&account, [before].iter(), NOW + 9);
        let first_day = !known.begun;
        let when = At {
            first_day,
            ..at(NOW + 9)
        };
        known.take(&account, &named, when).unwrap();
        let key = known.one("dev_d").key.clone();
        assert_eq!(known.went_on.is_some(), key == Some(public(1)));
        known.went_on.is_some()
    };
    assert!(with(&|_, _| {}));
    assert!(!with(&|_, account| account.login = "elif-k".into()));
    assert!(!with(
        &|_, account| account.server = "https://other.example.org".into()
    ));
    // One that made a key and was named nobody has no list.
    assert!(!with(&|before, _| {
        let registrations = std::mem::take(&mut before.registrations);
        *before = Known {
            registrations,
            ..Known::default()
        };
    }));
}

/// Several fit: known is what every list that has it knows, each pin and each doubt of any counts.
#[test]
fn n_13_of_several_lists_the_least_trust_counts() {
    let one = |way: Way, n: usize| {
        let mut known = deniz();
        (
            known.people[0].computers[0].way,
            known.people[0].computers[0].key,
        ) = (way, (n > 0).then(|| public(n)));
        known
    };
    let both = [
        Way::Code,
        Way::Introduced,
        Way::FirstSight,
        Way::Press,
        NEW,
        Way::Gone,
    ];
    let named = team(&[person("deniz", &[("dev_d", 1)])]);
    for (i, more) in both.into_iter().enumerate() {
        for less in &both[i..] {
            for lists in [[one(more, 1), one(*less, 1)], [one(*less, 1), one(more, 1)]] {
                let mut known = Known::default();
                known.begins(&lists, &named, NOW + 9);
                assert_eq!(known.way("dev_d"), *less, "{more:?}");
            }
        }
    }
    // Two keys: nobody can tell which was the first.
    for lists in [
        [one(Way::Code, 1), one(Way::Code, 2)],
        [one(Way::Code, 2), one(Way::Code, 1)],
    ] {
        let mut known = Known::default();
        known.begins(&lists, &named, NOW + 9);
        assert!(known.reads("deniz").is_empty() && known.writer("dev_d").is_none());
    }
    // One of them has it already.
    for lists in [
        [one(Way::Code, 1), one(Way::Code, 0)],
        [one(Way::Code, 0), one(Way::Code, 1)],
    ] {
        let mut known = Known::default();
        known.begins(&lists, &team(&[person("deniz", &[("dev_d", 2)])]), NOW + 9);
        assert_eq!(known.one("dev_d").key, Some(public(1)));
    }
    // What the server does not name any more, or with another key, is so until it says otherwise.
    let mut missing = deniz();
    missing.people[0].computers[0].unnamed = Some(NOW + 2);
    let mut other = deniz();
    other.people[0].computers[0].other_key = Some(NOW + 3);
    for lists in [[missing.clone(), other.clone()], [other, missing]] {
        let mut known = Known::default();
        known.goes_on(&anew(), lists.iter(), NOW + 9);
        let one = known.one("dev_d");
        assert_eq!((one.unnamed, one.other_key), (Some(NOW + 2), Some(NOW + 3)));
    }
    // A computer of two people, and people and teams that only one has.
    let mut two = Known::default();
    let mut of_two = team(&[
        person("mert", &[("dev_d", 1)]),
        person("can", &[("dev_c", 7)]),
    ]);
    of_two.team = Some("team_two".into());
    two.takes(&of_two, first());
    for lists in [[deniz(), two.clone()], [two, deniz()]] {
        let mut known = Known::default();
        known.begins(&lists, &named, NOW + 9);
        assert_eq!(
            (known.way("dev_d"), known.way("dev_c")),
            (NEW, Way::FirstSight)
        );
        assert_eq!((known.people.len(), known.teams.len()), (3, 2));
    }
}

/// It was in the earlier account's team, before this computer was logged in to it.
#[test]
fn n_13_an_account_that_was_known_as_somebody_becomes_ones_own() {
    for (login, way) in [("new", Way::FirstSight), ("elif", SAME)] {
        let mut before = earlier();
        let mut seen = [
            person("deniz", &[("dev_d", 1)]),
            person("new", &[("dev_9", 8), ("dev_8", 7)]),
        ];
        seen[1].login = login.into();
        before.takes(&team(&seen), at(NOW + 1));
        assert_eq!(before.way("dev_8"), way);
        // A second one of the earlier account was taken out of it.
        let of_elif = before.people.iter_mut().flat_map(|p| &mut p.computers);
        let mut second = { of_elif }.find(|c| c.device.as_str() == "dev_2");
        second.as_mut().unwrap().way = Way::Gone;
        let mut own_ones = ours(&[]);
        own_ones.people = vec![person("new", &[("dev_9", 8), ("dev_8", 6)])];
        let mut known = Known::default();
        known.begins(&[before], &own_ones, NOW + 9);
        let new = known.who("new");
        assert_eq!((new.computers.len(), new.same_login), (1, false));
        assert_eq!(known.way("dev_2"), Way::Gone);
        let one = known.one("dev_8");
        assert_eq!((one.way, one.key.clone()), (NEW, Some(public(7))));
        assert!(one.other_key.is_some());
    }
}

#[test]
fn a_list_that_is_not_ours_is_never_a_first_day() {
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    assert_eq!(load(&paths).unwrap(), All::new());
    let mut all = All::new();
    all.insert(kept::id(&own()), deniz());
    save(&paths, &all).unwrap();
    assert_eq!(load(&paths).unwrap(), all);
    let good = std::fs::read_to_string(file(&paths)).unwrap();

    let changed = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        good.replacen(from, to, 1)
    };
    let whose_is_not_said = {
        let mut all = all.clone();
        all.values_mut().next().unwrap().whose = None;
        save(&paths, &all).unwrap();
        std::fs::read_to_string(file(&paths)).unwrap()
    };
    let twice = {
        let mut all = all.clone();
        let its = all.values_mut().next().unwrap();
        let mert = Person {
            account: AccountId::read("acc_mert").unwrap(),
            ..its.people[0].clone()
        };
        its.people.push(mert);
        save(&paths, &all).unwrap();
        std::fs::read_to_string(file(&paths)).unwrap()
    };
    for text in [
        String::new(),
        "{}".into(),
        "[]".into(),
        "null".into(),
        good[..good.len() / 2].into(),
        format!("\u{feff}{good}"),
        changed("\"version\": 1", "\"version\": 2"),
        changed("\"version\": 1", "\"version\": 1, \"more\": 1"),
        changed("first_sight", "by_a_friend"),
        changed("\"begun\": true", "\"begun\": false"),
        changed("\"begun\": true,", ""),
        changed("\"whose\": {", "\"whose\": null, \"was\": {"),
        whose_is_not_said,
        changed("acc_deniz", "deniz"),
        changed(&key(1), "00ff"),
        changed(&key(1), &"0".repeat(64)),
        twice,
    ] {
        std::fs::write(file(&paths), &text).unwrap();
        let error = load(&paths).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{text}");
        assert!(!error.to_string().contains("deniz"));
    }
    // Something stands there that cannot be opened.
    std::fs::remove_file(file(&paths)).unwrap();
    std::fs::create_dir(file(&paths)).unwrap();
    assert!(load(&paths).is_err());
}

#[test]
fn a_name_has_nothing_that_cannot_be_seen() {
    assert_eq!(shown_name("Lap\u{1b}[2J\u{202e}top\nof"), "Lap[2Jtop of");
    assert_eq!(shown_name(&"ş".repeat(65)), "ş".repeat(64));
}

/// 3.5: once a key of a person is known, nothing goes to them or comes from them unlocked. Whatever
/// the server names afterwards does not take that back, and a computer that it adds does not bring
/// it about.
#[test]
fn ac_19_a_key_of_somebody_stays_known_and_one_that_is_not_confirmed_is_not_theirs() {
    let mut known = Known::default();
    let first_day = team(&[
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 0)]),
        person("can", &[]),
    ]);
    known.takes(&first_day, first());
    let has = |known: &Known| ["deniz", "mert", "can"].map(|who| known.who(who).has_key());
    assert_eq!(has(&known), [true, false, false]);
    // No key, no computer, and new ones with a key. The one of can waits.
    known.people[2].same_login = true;
    let later = team(&[
        person("deniz", &[]),
        person("mert", &[("dev_m", 0), ("dev_m2", 2)]),
        person("can", &[("dev_c", 3)]),
    ]);
    known.takes(&later, at(NOW + 1));
    assert_eq!(has(&known), [true, false, false]);
    let doubted = |known: &Known| ["deniz", "mert", "can"].map(|w| known.who(w).is_doubted());
    assert_eq!(doubted(&known), [false, false, true]);
    // Its person took it out of their account.
    known.people[0].computers[0].way = Way::Gone;
    assert_eq!((has(&known)[0], doubted(&known)[0]), (true, true));

    // Beside another one without a key: the list of an own computer does not have it, or the same
    // person comes as somebody else (N-13). Nothing goes to the other one unlocked all the same.
    let mut before = Known::default();
    let both = person("deniz", &[("dev_d", 1), ("dev_o", 0)]);
    before.takes(&team(&[both]), first());
    let mut known = before.clone();
    known.takes_list(
        &own(),
        &[person("deniz", &[("dev_o", 0)])],
        None,
        at(NOW + 2),
    );
    assert_eq!(
        (known.way("dev_d"), known.way("dev_o")),
        (NEW, Way::FirstSight)
    );
    assert!(known.who("deniz").has_key() && !known.who("deniz").is_doubted());
    before.people[0].computers.remove(0);
    let mut next = Known::default();
    next.goes_on(&anew(), [before].iter(), NOW + 3);
    assert!(next.who("deniz").has_key());
}
