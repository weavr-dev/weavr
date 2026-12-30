#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::super::known::tests::{
    NEW, NOW, TEAM, at, deniz, first, key, late, ours, own, person, public, team,
};
use super::*;

const DISPUTED: Way = Way::NotConfirmed(Doubt::Disputed);

fn dev(id: &str) -> DeviceId {
    DeviceId::read(id).unwrap()
}

fn introduced(device: &str, n: usize) -> Introduced {
    Introduced {
        device: dev(device),
        name: format!("Laptop {device}"),
        key: public(n),
    }
}

fn word(n: u64, here: &[(&str, usize)], gone: &[&str]) -> Note {
    Note::Introduction {
        n,
        here: here.iter().map(|(d, k)| introduced(d, *k)).collect(),
        gone: gone.iter().map(|d| dev(d)).collect(),
    }
}

/// deniz with these computers; the first one, `dev_d`, is known from the first day.
fn with(more: &[(&str, usize)]) -> Known {
    let mut known = deniz();
    let mut all = vec![("dev_d", 1)];
    all.extend(more);
    known.takes(&team(&[person("deniz", &all)]), at(NOW + 1));
    known
}

impl Known {
    fn told(&mut self, from: &str, note: &Note) -> Heard {
        self.hears(&own(), &dev(from), note, NOW + 50)
    }

    fn sets(&mut self, device: &str, way: Way) {
        let all = self.people.iter_mut().flat_map(|p| &mut p.computers);
        { all }.find(|c| c.device == dev(device)).unwrap().way = way;
    }

    /// The computer that the line names, `press` where one is offered, `nothing` else.
    fn waits(&self, login: &str, device: &str) -> &str {
        let person = self.who(login);
        match self.waits_for(&own(), person, self.one(device)) {
            None => "nothing",
            Some(WaitsFor::APress) => "press",
            Some(WaitsFor::Another(other)) => other.device.as_str(),
        }
    }
}

/// AC-12: the press believed the server for the key, so nothing follows from it for others.
#[test]
fn ac_12_a_computer_confirmed_by_a_press_introduces_nobody() {
    let mut known = deniz();
    known.takes(
        &team(&[person("deniz", &[("dev_x", 5), ("dev_y", 6)])]),
        at(NOW + 1),
    );
    assert_eq!(known.waits("deniz", "dev_x"), "press");
    assert!(known.press(&own(), "dev_x", NOW + 2));
    assert_eq!(
        (known.way("dev_x"), known.one("dev_x").since_ms),
        (Way::Press, NOW + 2)
    );
    assert_eq!(known.reads("deniz"), ["dev_x"]);

    let before = known.clone();
    assert_eq!(
        known.told("dev_x", &word(1, &[("dev_y", 6), ("dev_z", 7)], &["dev_d"])),
        Heard::No
    );
    assert_eq!(known, before);
    // It does not stand in the way of a press on the next one either.
    assert_eq!(known.waits("deniz", "dev_y"), "press");
}

/// AC-12 and N-4: in one place, for the line, the list and the press itself.
#[test]
fn n_4_a_press_is_offered_only_where_nobody_else_could_confirm() {
    let named = |its: &[(&str, usize)]| team(&[person("deniz", its)]);
    let mut known = with(&[("dev_x", 5)]);
    assert_eq!(known.waits("deniz", "dev_x"), "dev_d");
    assert!(!known.press(&own(), "dev_x", NOW + 2));
    assert_eq!(known.way("dev_x"), NEW);
    assert_eq!(known.waits("deniz", "dev_d"), "nothing", "it is known");

    // The server stops naming that one: then the press is offered, and N-9 says why to call.
    known.takes(&named(&[("dev_x", 5)]), at(NOW + 3));
    assert_eq!(known.waits("deniz", "dev_x"), "press");
    assert!(known.one("dev_d").unnamed.is_some());
    known.takes(&named(&[("dev_d", 1), ("dev_x", 5)]), at(NOW + 4));
    for (way, expected) in [
        (Way::Code, "dev_d"),
        (Way::Introduced, "dev_d"),
        (Way::Press, "press"),
        (NEW, "press"),
        (Way::Gone, "press"),
    ] {
        known.sets("dev_d", way);
        assert_eq!(known.waits("deniz", "dev_x"), expected, "{way:?}");
    }
    // One without a key cannot lock a word for anybody.
    let mut known = Known::default();
    known.takes(&named(&[("dev_d", 0)]), first());
    known.takes(&named(&[("dev_d", 0), ("dev_x", 5)]), at(NOW + 1));
    assert_eq!(known.waits("deniz", "dev_x"), "press");
    // Its first key came late, with another one there and without.
    let mut known = Known::default();
    known.takes(&named(&[("dev_d", 1), ("dev_x", 0)]), first());
    known.takes(&named(&[("dev_d", 1), ("dev_x", 5)]), late(NOW + 1));
    assert_eq!(known.waits("deniz", "dev_x"), "dev_d");
    known.sets("dev_d", Way::Press);
    assert_eq!(known.waits("deniz", "dev_x"), "press");

    // Not where a press would change nothing or nobody is there, and never for one's own.
    let mut known = deniz();
    known.takes(&named(&[("dev_x", 5)]), at(NOW + 1));
    let good = known.clone();
    known.takes(&named(&[("dev_x", 6)]), at(NOW + 2));
    assert_eq!(known.waits("deniz", "dev_x"), "nothing", "another key");
    let mut known = good.clone();
    known.takes(&named(&[]), at(NOW + 2));
    assert_eq!(known.waits("deniz", "dev_x"), "nothing", "not named");
    let mut known = good;
    known.sets("dev_x", DISPUTED);
    assert_eq!(known.waits("deniz", "dev_x"), "nothing", "only a code");
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 3));
    assert_eq!(known.waits("elif", "dev_2"), "nothing");
    assert!(!known.press(&own(), "dev_2", NOW + 4) && !known.press(&own(), "dev_q", NOW + 4));
}

#[test]
fn n_4_another_account_of_a_known_login_waits_for_a_press_too() {
    let mut known = deniz();
    let mut other = person("other", &[("dev_o", 7)]);
    other.login = "Deniz".into();
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1)]), other]),
        at(NOW + 1),
    );
    assert_eq!(known.waits("other", "dev_o"), "press");
    assert!(known.press(&own(), "dev_o", NOW + 2));
    assert_eq!(known.reads("other"), ["dev_o"]);
}

#[test]
fn n_5_a_word_confirms_a_computer_with_the_key_that_it_names() {
    let mut known = with(&[("dev_x", 5), ("dev_y", 6)]);
    let note = word(3, &[("dev_x", 5), ("dev_y", 8), ("dev_z", 9)], &[]);
    assert_eq!(known.told("dev_d", &note), Heard::Taken);
    assert_eq!(
        (known.way("dev_x"), known.one("dev_x").since_ms),
        (Way::Introduced, NOW + 50)
    );
    // It keeps the name that it came with (N-7).
    assert_eq!(known.one("dev_x").name, "PC of dev_x");
    // The server had named another key: the word counts, and nothing goes there (AC-15).
    let y = known.one("dev_y");
    assert_eq!((y.way, y.key.clone()), (Way::Introduced, Some(public(8))));
    assert!(y.other_key.is_some());
    // One that the server does not name.
    let z = known.one("dev_z");
    assert_eq!(
        (z.way, z.key.clone(), z.name.as_str()),
        (Way::Introduced, Some(public(9)), "Laptop dev_z")
    );
    assert!(z.unnamed.is_some());
    assert_eq!(known.reads("deniz"), ["dev_d", "dev_x"]);

    // Whoever was introduced may do the same.
    assert_eq!(
        known.told("dev_x", &word(1, &[("dev_w", 4)], &[])),
        Heard::Taken
    );
    assert_eq!(known.way("dev_w"), Way::Introduced);
    // One that a press confirmed is now confirmed by its person.
    let mut known = with(&[("dev_x", 5)]);
    known.sets("dev_x", Way::Press);
    known.told("dev_d", &word(1, &[("dev_x", 5)], &[]));
    assert_eq!(known.way("dev_x"), Way::Introduced);
}

/// N-10: not by a word either. And the server's word does not take back what another computer said.
#[test]
fn n_10_a_word_changes_no_key_that_is_known() {
    let mut known = Known::default();
    let named = team(&[person("deniz", &[("dev_d", 1), ("dev_e", 2)])]);
    known.takes(&named, first());
    known.told("dev_d", &word(1, &[("dev_e", 7)], &[]));
    known.takes(&named, at(NOW + 60));
    let one = known.one("dev_e");
    assert_eq!(
        (one.key.clone(), one.told_other),
        (Some(public(2)), Some(NOW + 50))
    );
    assert_eq!(known.reads("deniz"), ["dev_d"]);
    // A first key that was missing is no other one.
    let mut known = Known::default();
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 0)])]),
        first(),
    );
    known.told("dev_d", &word(1, &[("dev_e", 7)], &[]));
    assert_eq!(known.one("dev_e").key, Some(public(7)));
}

#[test]
fn n_8_only_a_newer_word_of_somebody_who_may_counts_and_for_its_own_account() {
    for way in [NEW, Way::Press, Way::Gone, DISPUTED] {
        let mut known = with(&[("dev_x", 5)]);
        known.sets("dev_d", way);
        let before = known.clone();
        assert_eq!(
            known.told("dev_d", &word(1, &[("dev_x", 5)], &[])),
            Heard::No,
            "{way:?}"
        );
        assert!(known == before, "{way:?}");
    }
    assert_eq!(
        with(&[]).told("dev_q", &word(1, &[("dev_x", 5)], &[])),
        Heard::No
    );

    // Older after newer, and the same once more, also after a restart (AC-10).
    let mut known = with(&[("dev_x", 5)]);
    assert_eq!(known.told("dev_d", &word(7, &[], &["dev_x"])), Heard::Taken);
    let mut known: Known = serde_json::from_slice(&serde_json::to_vec(&known).unwrap()).unwrap();
    let before = known.clone();
    for n in [0, 6, 7] {
        assert_eq!(
            known.told("dev_d", &word(n, &[("dev_y", 6)], &[])),
            Heard::Before
        );
        assert!(known == before);
    }

    // Of somebody else, and of this computer, it says nothing.
    let mut known = with(&[]);
    let both = [
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 3)]),
    ];
    known.takes(&team(&both), at(NOW + 2));
    known.takes(
        &team(&[
            both[0].clone(),
            person("mert", &[("dev_m", 3), ("dev_n", 4)]),
        ]),
        at(NOW + 3),
    );
    known.told(
        "dev_d",
        &word(1, &[("dev_n", 4), ("dev_1", 5)], &["dev_m", "dev_d"]),
    );
    assert_eq!(
        (known.way("dev_m"), known.way("dev_n")),
        (Way::FirstSight, NEW)
    );
    assert_eq!(
        known.way("dev_d"),
        Way::FirstSight,
        "nor does one remove itself"
    );
    assert_eq!(known.who("deniz").computers.len(), 1);

    // N-8: the server named it before, and does not any more.
    let mut known = with(&[("dev_x", 5)]);
    known.takes(&team(&[person("deniz", &[("dev_x", 5)])]), at(NOW + 2));
    assert_eq!(
        known.told("dev_d", &word(1, &[("dev_x", 5)], &[])),
        Heard::Taken
    );
    assert_eq!(known.reads("deniz"), ["dev_x"]);
}

#[test]
fn n_7_one_that_was_removed_is_gone_whatever_the_server_names() {
    for way in [Way::FirstSight, Way::Code, Way::Introduced, Way::Press, NEW] {
        let mut known = with(&[("dev_x", 5)]);
        known.sets("dev_x", way);
        known.told("dev_d", &word(1, &[], &["dev_x"]));
        let mut known: Known =
            serde_json::from_slice(&serde_json::to_vec(&known).unwrap()).unwrap();
        known.takes(
            &team(&[person("deniz", &[("dev_d", 1), ("dev_x", 5)])]),
            at(NOW + 60),
        );
        assert_eq!(known.way("dev_x"), Way::Gone, "{way:?}");
        assert_eq!(
            (known.reads("deniz"), known.waits("deniz", "dev_x")),
            (vec!["dev_d".into()], "nothing")
        );
        // Nor does a word bring it back.
        known.told("dev_d", &word(2, &[("dev_x", 5)], &[]));
        assert_eq!(known.way("dev_x"), Way::Gone);
        assert!(known.has_compared(&own(), &dev("dev_x"), NOW + 70));
        assert_eq!(
            (known.way("dev_x"), known.one("dev_x").removed_by.clone()),
            (Way::Code, None)
        );
    }
    // One that nobody here had heard of, and a word of before comes after it.
    let mut known = Known::default();
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 2)])]),
        first(),
    );
    known.told("dev_d", &word(1, &[], &["dev_x"]));
    known.told("dev_e", &word(1, &[("dev_x", 5)], &[]));
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 2), ("dev_x", 5)])]),
        at(NOW + 60),
    );
    assert_eq!(known.way("dev_x"), Way::Gone);
}

/// AC-13: a computer that is gone may say nothing any more, so whose word came first would win.
#[test]
fn n_7_two_that_remove_each_other_are_both_not_confirmed_in_either_order() {
    let (one, other) = (word(4, &[], &["dev_e"]), word(9, &[], &["dev_d"]));
    let words = [("dev_d", one), ("dev_e", other)];
    for order in [[0, 1], [1, 0]] {
        let mut known = Known::default();
        let named = team(&[person("deniz", &[("dev_d", 1), ("dev_e", 2)])]);
        known.takes(&named, first());
        for n in order {
            let (from, note) = &words[n];
            known.told(from, note);
        }
        for device in ["dev_d", "dev_e"] {
            assert_eq!(known.way(device), DISPUTED, "{order:?}");
            assert_eq!(known.waits("deniz", device), "nothing");
        }
        // Nothing but a code brings one back: no word, no press, not the server.
        let before = known.clone();
        known.told("dev_d", &word(20, &[("dev_e", 2)], &[]));
        known.told("dev_e", &word(20, &[("dev_d", 1)], &[]));
        known.takes(&named, at(NOW + 60));
        assert!(!known.press(&own(), "dev_d", NOW + 61));
        assert_eq!(known, before);
        assert!(known.reads("deniz").is_empty());
        assert!(known.has_compared(&own(), &dev("dev_d"), NOW + 70));
        assert_eq!(
            (known.reads("deniz"), known.way("dev_e")),
            (vec!["dev_d".into()], DISPUTED)
        );
    }
    // Nor does a third one's word, which may introduce others.
    let mut known = Known::default();
    let three = [("dev_d", 1), ("dev_e", 2), ("dev_f", 3)];
    known.takes(&team(&[person("deniz", &three)]), first());
    known.told("dev_d", &word(1, &[], &["dev_e"]));
    known.told("dev_e", &word(1, &[], &["dev_d"]));
    let both = [("dev_d", 1), ("dev_e", 2)];
    assert_eq!(known.told("dev_f", &word(1, &both, &[])), Heard::Taken);
    assert_eq!(
        (known.way("dev_d"), known.way("dev_e")),
        (DISPUTED, DISPUTED)
    );
    // One that a third removed does not take that one with it.
    let mut known = Known::default();
    let three = [("dev_d", 1), ("dev_e", 2), ("dev_f", 3)];
    known.takes(&team(&[person("deniz", &three)]), first());
    known.told("dev_f", &word(1, &[], &["dev_d"]));
    known.told("dev_d", &word(1, &[], &["dev_e"]));
    assert_eq!(known.reads("deniz"), ["dev_e", "dev_f"]);
}

/// What this computer says of its own others.
#[test]
fn n_5_the_word_names_those_that_were_joined_and_never_one_from_first_sight() {
    let mut known = deniz();
    assert!(!known.has_word(&own(), false), "there is nothing to say");
    assert_eq!(known.word, Word::default());
    let mine = [
        ("dev_1", 9),
        ("dev_2", 2),
        ("dev_3", 3),
        ("dev_4", 4),
        ("dev_5", 5),
        ("dev_6", 6),
    ];
    known.takes(&ours(&mine), first());
    known.sets("dev_3", Way::Code);
    known.sets("dev_4", Way::Introduced);
    known.sets("dev_5", NEW);
    known.takes_out(&own(), &dev("dev_6"), NOW + 3);
    let says = |known: &Known| match known.note(&own(), None) {
        Note::Introduction { n, here, gone } => {
            let here = here.into_iter().map(|c| (c.device.into(), c.key));
            let gone = gone.into_iter().map(String::from);
            (
                n,
                here.collect::<Vec<(String, _)>>(),
                gone.collect::<Vec<_>>(),
            )
        }
        _ => panic!("no word"),
    };
    assert!(known.has_word(&own(), false));
    let here = vec![
        ("dev_3".to_owned(), public(3)),
        ("dev_4".to_owned(), public(4)),
    ];
    assert_eq!(says(&known), (1, here, vec!["dev_6".into()]));
    assert_eq!(known.way("dev_6"), Way::Gone);

    // The number rises with what is said, and with who says it; never by itself.
    known.takes(&ours(&mine), at(NOW + 4));
    assert!(known.has_word(&own(), false) && known.word.n == 1);
    known.takes_out(&own(), &dev("dev_4"), NOW + 5);
    known.has_word(&own(), false);
    let gone = vec!["dev_6".into(), "dev_4".into()];
    assert_eq!(says(&known), (2, vec![("dev_3".into(), public(3))], gone));
    let mut later = own();
    later.device_id = "dev_9".into();
    known.has_word(&later, true);
    assert_eq!(known.word.n, 3);
    // An earlier key says it with the new computer.
    let Note::Introduction { here, .. } = known.note(&later, Some(introduced("dev_9", 7))) else {
        panic!("no word")
    };
    assert!(here.iter().any(|c| c.device == dev("dev_9")));
    // Without anything else to say, there is still that.
    let mut alone = deniz();
    assert!(alone.has_word(&own(), true) && alone.word.n == 1);
}

#[test]
fn a_word_stays_small_enough_for_a_note() {
    let mut known = Known::default();
    let names: Vec<_> = (0..90)
        .map(|n| (format!("dev_{n}{}", "x".repeat(50)), n + 10))
        .collect();
    let its: Vec<_> = names.iter().map(|(d, k)| (d.as_str(), *k)).collect();
    known.takes(&ours(&its), first());
    for (device, _) in &names {
        known.sets(device, Way::Code);
    }
    for n in 0..80 {
        known.takes_out(&own(), &dev(&format!("dev_gone{n}{}", "x".repeat(50))), NOW);
    }
    assert!(known.has_word(&own(), false));
    let note = known.note(&own(), Some(introduced("dev_new", 7)));
    assert!(serde_json::to_vec(&note).unwrap().len() < weavr_protocol::sealed::LONGEST_NOTE);
    let Note::Introduction { gone, .. } = note else {
        panic!("no word")
    };
    assert!(
        gone.last().unwrap().as_str().starts_with("dev_gone79"),
        "the newest are said"
    );
}

/// Everybody but whoever is not known here: they get messages, so they get the word.
#[test]
fn the_word_goes_to_whoever_gets_messages() {
    let mut known = with(&[("dev_x", 5)]);
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 2));
    known.sets("dev_2", Way::Code);
    let all = |known: &Known| -> Vec<String> {
        let hearers = known.hearers(&own()).into_iter();
        hearers.map(|t| t.computer.device.into()).collect()
    };
    assert_eq!(all(&known), ["dev_d", "dev_2"]);
    known.takes(&team(&[]), at(NOW + 3));
    assert_eq!(all(&known), ["dev_2"], "nobody who shares no team any more");
}

fn list(people: &[PersonComputers]) -> Vec<PersonComputers> {
    people.to_vec()
}

/// N-5: where the earlier computer knows something else than the server named to the new one, nothing
/// goes there. Neither of the two keys can be told to be the right one.
#[test]
fn n_5_nothing_goes_to_whom_the_list_of_the_earlier_computer_contradicts() {
    // The new computer, on its first day with a server that lies.
    let mut new = Known::default();
    let mut lies = [
        person("deniz", &[("dev_d", 7), ("dev_fake", 8)]),
        person("mert", &[("dev_m", 3), ("dev_p", 4)]),
        person("made-up", &[("dev_u", 6)]),
    ];
    lies[2].login = "ada".into();
    new.takes(&team(&lies), first());
    new.takes(
        &ours(&[("dev_1", 9), ("dev_a", 11), ("dev_c", 12)]),
        first(),
    );
    assert!(new.has_compared(&own(), &dev("dev_a"), NOW + 2));

    // The earlier one knows mert's second computer only by a press, and says nothing of it.
    let known = list(&[
        person("elif", &[("dev_c", 12)]),
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 3)]),
        person("can", &[("dev_q", 13)]),
    ]);
    new.takes_list(&own(), &known, None, at(NOW + 9));
    let d = new.one("dev_d");
    assert_eq!(
        (d.way, d.key.clone(), d.told_other),
        (Way::FirstSight, Some(public(7)), Some(NOW + 9))
    );
    assert_eq!((new.way("dev_fake"), new.way("dev_p")), (NEW, NEW));
    assert_eq!(new.reads("deniz"), Vec::<String>::new());
    assert_eq!(new.reads("mert"), ["dev_m"]);
    assert!(new.one("dev_q").unnamed.is_some());
    // Of one's own: those it knew, and never told as joined here.
    assert_eq!(
        (new.way("dev_a"), new.way("dev_c")),
        (Way::Code, Way::FirstSight)
    );
    // Whom it does not know is new in the team here.
    assert_eq!(new.who("made-up").teams[TEAM], Some(NOW + 9));
    assert_eq!(new.who("mert").teams[TEAM], None);
}

#[test]
fn n_5_the_list_takes_nothing_back_that_was_earned_here() {
    let mut known = with(&[("dev_x", 5), ("dev_y", 6)]);
    for (way, after) in [
        (Way::Code, Way::Code),
        (Way::Introduced, Way::Introduced),
        (Way::Press, Way::Press),
        (Way::Gone, Way::Gone),
        (DISPUTED, DISPUTED),
        (NEW, NEW),
    ] {
        known.sets("dev_x", way);
        let mut now = known.clone();
        now.takes_list(
            &own(),
            &[person("deniz", &[("dev_d", 1), ("dev_x", 5)])],
            None,
            at(NOW + 9),
        );
        assert_eq!(now.way("dev_x"), after, "{way:?}");
        // Another key takes the place of none.
        let mut now = known.clone();
        now.takes_list(
            &own(),
            &[person("deniz", &[("dev_d", 1), ("dev_x", 7)])],
            None,
            at(NOW + 9),
        );
        assert_eq!(now.one("dev_x").key, Some(public(5)), "{way:?}");
        assert_eq!(now.way("dev_x"), after, "{way:?}");
        assert_eq!(now.reads("deniz"), ["dev_d"]);
    }
    // Neither this computer nor one of somebody else's.
    let mut now = with(&[]);
    now.takes_list(
        &own(),
        &[person("mert", &[("dev_d", 1), ("dev_1", 9)])],
        None,
        at(NOW + 9),
    );
    assert!(now.who("mert").computers.is_empty());
    assert_eq!(now.who("deniz").computers.len(), 1);
}

/// N-5, N-11: a list says nothing better of somebody than what stands here.
#[test]
fn n_5_a_list_makes_nobody_known_who_is_here_and_renames_nobody() {
    let takes = |known: &mut Known, people: &[PersonComputers], at: At| {
        known.takes_list(&own(), people, None, at);
        assert_eq!(known.who("deniz").login, "deniz");
    };
    // Another computer of somebody who is on the list waits, as if the server had named it.
    let mut known = deniz();
    let more = [person("deniz", &[("dev_d", 1), ("dev_n", 5)])];
    takes(&mut known, &more, at(NOW + 9));
    let new = known.one("dev_n");
    assert_eq!((new.way, new.key.clone()), (NEW, Some(public(5))));
    assert_eq!(known.reads("deniz"), ["dev_d"]);

    // The first key of one that had none, as long as the server's would be taken, too.
    for (when, way) in [
        (at(NOW + 9), Way::FirstSight),
        (late(NOW + 9), Way::NotConfirmed(Doubt::LateKey)),
    ] {
        let mut known = Known::default();
        known.takes(&team(&[person("deniz", &[("dev_d", 0)])]), first());
        takes(&mut known, &[person("deniz", &[("dev_d", 1)])], when);
        assert_eq!(known.way("dev_d"), way);
    }

    // Two lists that call an account by two names: which is right only its person can say.
    let mut known = with(&[("dev_x", 5)]);
    known.sets("dev_x", Way::Code);
    let mut renamed = person("deniz", &[("dev_d", 1), ("dev_x", 5)]);
    renamed.login = "can".into();
    takes(&mut known, &[renamed], at(NOW + 9));
    assert_eq!(known.who("deniz").called.as_deref(), Some("can"));
    assert_eq!(known.way("dev_d"), Way::NotConfirmed(Doubt::SameLogin));
    assert_eq!(known.way("dev_x"), Way::Code, "that was compared here");
}

/// N-5, N-11: a name in the list of another computer counts where this one is new itself. Whoever
/// was there before has its own for them, and somebody may have changed their login since.
#[test]
fn n_5_another_name_counts_only_where_this_computer_is_new() {
    const DAY: i64 = 24 * 3600 * 1000;
    let mut renamed = person("deniz", &[("dev_d", 1)]);
    renamed.login = "deniz-k".into();
    for (after_ms, waits) in [(13 * DAY, true), (14 * DAY, false)] {
        let mut known = deniz();
        known.joins_since = NOW;
        known.compares_list(&own(), std::slice::from_ref(&renamed), at(NOW + after_ms));
        let doubt = Way::NotConfirmed(Doubt::SameLogin);
        assert_eq!(known.way("dev_d") == doubt, waits);
        let deniz = known.who("deniz");
        assert!(deniz.login == "deniz" && deniz.has_key());
        assert_eq!(deniz.called.is_some(), waits);
    }
    // Another key: of one that is there it is noted, and of one that is gone nothing is said.
    for (way, is_said) in [(Way::Press, true), (NEW, true), (Way::Gone, false)] {
        let mut known = deniz();
        known.sets("dev_d", way);
        known.compares_list(&own(), &[person("deniz", &[("dev_d", 7)])], at(NOW + 9));
        let one = known.one("dev_d");
        assert_eq!((one.told_other.is_some(), one.way), (is_said, way));
        assert_eq!(one.key, Some(public(1)));
    }
}

/// N-5: what a room says of somebody new goes only where this very list marked them.
#[test]
fn n_5_a_list_does_not_take_back_that_somebody_was_new() {
    let mut known = deniz();
    let both = [
        person("deniz", &[("dev_d", 1)]),
        person("mert", &[("dev_m", 3)]),
    ];
    known.takes(&team(&both), at(NOW + 1));
    known.takes_list(&own(), &both[..1], None, at(NOW + 9));
    known.takes_list(&own(), &both[1..], Some(NOW + 9), at(NOW + 10));
    assert_eq!(known.who("deniz").teams[TEAM], None);
    assert_eq!(known.who("mert").teams[TEAM], Some(NOW + 1));
}

/// Words with this many computers, `dev_<from>` and on.
fn many(from: usize, count: usize) -> Vec<String> {
    (from..from + count).map(|n| format!("dev_{n}z")).collect()
}

fn says(known: &mut Known, from: &str, n: u64, here: &[String], gone: &[String]) -> Heard {
    let here: Vec<_> = here.iter().map(|d| (d.as_str(), 5)).collect();
    let gone: Vec<_> = gone.iter().map(String::as_str).collect();
    known.told(from, &word(n, &here, &gone))
}

/// One person has room for so many computers of each kind. What goes beyond concerns them alone, and
/// never keeps out that a computer is gone.
#[test]
fn n_8_a_word_fills_no_more_than_the_room_of_its_person() {
    let mut known = with(&[("dev_e", 6), ("dev_l", 7)]);
    known.sets("dev_e", Way::Introduced);
    known.told("dev_e", &word(1, &[], &["dev_l"]));
    // More than anybody has: nothing of it is taken, and a word of the usual size still is.
    let before = known.clone();
    for (here, gone) in [(many(0, 101), many(0, 0)), (many(0, 1), many(200, 101))] {
        assert_eq!(says(&mut known, "dev_d", 9, &here, &gone), Heard::No);
        assert!(known == before);
    }
    for n in 1..=9 {
        let from = usize::try_from(n).unwrap() * 1000;
        let (here, gone) = (many(from, 40), many(from + 500, 60));
        assert_eq!(says(&mut known, "dev_d", n, &here, &gone), Heard::Taken);
    }
    let count = |known: &Known, its: fn(Way) -> bool| {
        let computers = known.who("deniz").computers.iter();
        computers.filter(|c| its(c.way)).count()
    };
    assert_eq!(count(&known, Way::is_known), 100);
    assert_eq!(count(&known, |way| way == Way::Gone), 100);
    // Those that were here before them are, and one of them can still take out the other.
    assert_eq!(known.way("dev_l"), Way::Gone);
    assert_eq!(known.reads("deniz"), ["dev_d", "dev_e"]);
    let word = word(2, &[("dev_new", 8)], &["dev_l", "dev_d"]);
    assert_eq!(known.told("dev_e", &word), Heard::Taken);
    assert_eq!(known.way("dev_d"), Way::Gone);
    assert_eq!(known.way("dev_new"), Way::Introduced);
}

/// Those that the server names now make no room for others: then the word is refused as a whole.
#[test]
fn n_8_a_word_takes_no_place_of_a_computer_that_is_there() {
    let its = many(0, 80);
    let its: Vec<_> = its.iter().map(|d| (d.as_str(), 5)).collect();
    let mut known = Known::default();
    known.takes(&team(&[person("deniz", &its)]), first());
    let before = known.clone();
    let gone = many(900, 1);
    assert_eq!(
        says(&mut known, "dev_0z", 1, &many(200, 21), &gone),
        Heard::No
    );
    assert!(known == before);
    assert_eq!(
        says(&mut known, "dev_0z", 1, &many(200, 20), &gone),
        Heard::Taken
    );
    assert_eq!(known.reads("deniz").len(), 80);
    assert_eq!(known.way("dev_219z"), Way::Introduced);
}

/// Nobody runs out of room by logging in anew: those that nobody names any more make room, the oldest
/// first, and that they had a key is not forgotten (3.5).
#[test]
fn n_8_computers_of_long_ago_make_room_for_new_ones() {
    let mut known = deniz();
    for n in 1..=150 {
        let device = format!("dev_{n}a");
        let now = [person("deniz", &[(&device, 5)])];
        known.takes(&team(&now), at(NOW + n));
        assert_eq!(known.way(&device), NEW, "{n}");
        assert!(known.press(&own(), &device, NOW + n));
    }
    let deniz = known.who("deniz");
    assert!(deniz.computers.len() <= 101 && deniz.has_key());
    assert!(deniz.computers.iter().all(|c| c.device != dev("dev_d")));
    assert_eq!(known.reads("deniz"), ["dev_150a"]);
}

/// N-2, N-3: whose a computer is, the server's first word of it says, not a teammate's.
#[test]
fn n_8_a_computer_that_only_a_word_gave_to_somebody_gives_way() {
    let claims = [
        word(1, &[("dev_m", 7), ("dev_2", 8)], &[]),
        word(1, &[], &["dev_m", "dev_2"]),
    ];
    for claim in &claims {
        let mut known = deniz();
        assert_eq!(known.told("dev_d", claim), Heard::Taken);
        let all = [
            person("deniz", &[("dev_d", 1)]),
            person("mert", &[("dev_m", 3)]),
        ];
        known.takes(&team(&all), at(NOW + 60));
        known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 60));
        assert_eq!(known.reads("mert"), ["dev_m"]);
        assert_eq!(known.one("dev_m").key, Some(public(3)));
        assert_eq!(known.way("dev_2"), NEW);
        assert_eq!(known.who("deniz").computers.len(), 1);

        // Once the server has named it for somebody it stays theirs.
        let other = [person("deniz", &[("dev_d", 1), ("dev_m", 3)])];
        known.takes(&team(&other), at(NOW + 70));
        assert_eq!(known.who("mert").computers.len(), 1);
        assert_eq!(known.who("deniz").computers.len(), 1);
    }
    // Also where a word had named it for them before.
    let mut known = deniz();
    known.told("dev_d", &word(1, &[("dev_x", 7)], &[]));
    for login in ["deniz", "mert"] {
        let whole = team(&[person(login, &[("dev_x", 7)])]);
        known.takes(&whole, at(NOW + 80));
        assert_eq!(known.who("deniz").computers.len(), 2, "{login}");
    }
    assert!(known.who("mert").computers.is_empty());
}

#[test]
fn n_5_the_list_for_a_new_computer_has_whom_this_one_knows() {
    let mut known = Known::default();
    let mut like = person("other", &[("dev_o", 7)]);
    like.login = "deniz".into();
    known.takes(
        &team(&[person("deniz", &[("dev_d", 1), ("dev_e", 2)])]),
        first(),
    );
    known.takes(
        &team(&[
            person("deniz", &[("dev_d", 1), ("dev_e", 2), ("dev_x", 5)]),
            like,
        ]),
        at(NOW),
    );
    known.takes(
        &ours(&[("dev_1", 9), ("dev_2", 2 + 20), ("dev_new", 30)]),
        at(NOW),
    );
    known.sets("dev_e", Way::Press);
    known.sets("dev_2", Way::FirstSight);
    known.sets("dev_new", Way::Code);
    let parts = known.list_for(&dev("dev_new"));
    let all: Vec<_> = parts.concat();
    let has: Vec<_> = all
        .iter()
        .map(|p| (p.login.as_str(), p.computers.len()))
        .collect();
    assert_eq!(has, [("deniz", 1), ("elif", 1)]);
    assert_eq!(all[0].computers[0].key.as_deref(), Some(key(1).as_str()));

    // A longer one goes in several, and nobody is in two of them.
    let many: Vec<_> = (0..300)
        .map(|n| (format!("p{n}"), format!("dev_p{n}")))
        .collect();
    let many: Vec<_> = many
        .iter()
        .map(|(p, d)| person(p, &[(d.as_str(), 5)]))
        .collect();
    let mut known = Known::default();
    known.takes(&team(&many), first());
    let parts = known.list_for(&dev("dev_new"));
    assert!(parts.len() > 1 && parts.concat().len() == 300);
    for part in parts {
        let note = Note::Known { people: part };
        assert!(serde_json::to_vec(&note).unwrap().len() <= weavr_protocol::sealed::LONGEST_NOTE);
    }
}

/// The key of the list is what the two compare, however a computer is known; and a wrong one is said.
#[test]
fn n_6_whoever_is_compared_has_a_key_and_is_there() {
    let mut known = with(&[("dev_x", 5), ("dev_y", 0)]);
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 2));
    let who = |known: &Known, account: Option<&str>| -> Vec<String> {
        let all = known.to_compare(&own(), account).into_iter();
        all.map(|t| t.computer.device.into()).collect()
    };
    assert_eq!(who(&known, Some("acc_deniz")), ["dev_d", "dev_x"]);
    assert_eq!(who(&known, None), ["dev_2"], "one's own others");
    known.takes(&team(&[person("deniz", &[("dev_x", 5)])]), at(NOW + 3));
    assert_eq!(who(&known, Some("acc_deniz")), ["dev_x"]);

    known.has_another_key(&dev("dev_x"), NOW + 4);
    known.takes(&team(&[person("deniz", &[("dev_x", 5)])]), at(NOW + 5));
    assert_eq!(known.one("dev_x").told_other, Some(NOW + 4));
    assert_eq!(known.waits("deniz", "dev_x"), "nothing");
    assert!(known.has_compared(&own(), &dev("dev_x"), NOW + 6));
    assert_eq!(
        (known.one("dev_x").told_other, known.one("dev_x").since_ms),
        (None, NOW + 6)
    );
}

/// What was removed here is said until it is compared again, also where the list does not have it.
#[test]
fn n_7_what_is_taken_out_here_is_said_to_others() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    for device in ["dev_2", "dev_unknown", "dev_2"] {
        known.takes_out(&own(), &dev(device), NOW + 1);
    }
    assert_eq!(known.removed, [dev("dev_unknown"), dev("dev_2")]);
    assert_eq!(
        (known.way("dev_2"), known.way("dev_unknown")),
        (Way::Gone, Way::Gone)
    );
    assert!(known.has_compared(&own(), &dev("dev_2"), NOW + 2));
    assert_eq!(known.removed, [dev("dev_unknown")]);
    // Neither this computer nor one of somebody else's.
    for device in ["dev_1", "dev_d"] {
        known.takes_out(&own(), &dev(device), NOW + 3);
    }
    assert_eq!(known.removed, [dev("dev_unknown")]);
    assert_eq!(known.reads("deniz"), ["dev_d"]);
}

/// N-8: in one's own account a word gives no more than its writer has. So nobody that only the
/// server named gets to teammates by a step in between, and whoever was joined by a code does.
#[test]
fn n_8_a_word_gives_no_more_than_its_writer_has() {
    let says = |known: &mut Known| -> Vec<String> {
        known.has_word(&own(), false);
        let Note::Introduction { here, .. } = known.note(&own(), None) else {
            panic!("no word")
        };
        here.into_iter().map(|c| c.device.into()).collect()
    };
    let mut before = deniz();
    before.takes(&ours(&[("dev_1", 9), ("dev_x", 2), ("dev_c", 3)]), first());
    let more = [("dev_1", 9), ("dev_x", 2), ("dev_c", 3), ("dev_y", 4)];
    before.takes(&ours(&more), at(NOW + 1));
    assert_eq!(
        (before.way("dev_x"), before.way("dev_y")),
        (Way::FirstSight, NEW)
    );

    // From first sight, over two steps: one that waited for a confirmation, and one never seen.
    let mut known = before.clone();
    assert_eq!(
        known.told("dev_x", &word(1, &[("dev_y", 4)], &[])),
        Heard::Taken
    );
    assert_eq!(
        known.told("dev_y", &word(1, &[("dev_z", 5)], &[])),
        Heard::Taken
    );
    for device in ["dev_y", "dev_z"] {
        assert_eq!(known.way(device), Way::FirstSight, "{device}");
    }
    // It reads along, and teammates hear nothing of it.
    assert_eq!(known.reads("elif"), ["dev_x", "dev_c", "dev_y"]);
    assert_eq!(says(&mut known), Vec::<String>::new());
    // Later somebody joined by a code says the same: then it is introduced.
    known.sets("dev_c", Way::Code);
    known.told("dev_c", &word(1, &[("dev_y", 4)], &[]));
    assert_eq!(
        (known.way("dev_y"), known.way("dev_z")),
        (Way::Introduced, Way::FirstSight)
    );
    assert_eq!(says(&mut known), ["dev_c", "dev_y"]);
    // And what that one introduces from then on. A weaker word takes nothing back.
    known.told("dev_y", &word(2, &[("dev_z", 5)], &[]));
    known.told("dev_x", &word(2, &[("dev_y", 4), ("dev_z", 5)], &[]));
    assert_eq!(
        (known.way("dev_y"), known.way("dev_z")),
        (Way::Introduced, Way::Introduced)
    );

    // That one from first sight says that others are gone is not passed on as this one's word.
    let mut known = before.clone();
    known.sets("dev_c", Way::Code);
    known.told("dev_x", &word(1, &[], &["dev_c"]));
    assert_eq!(known.way("dev_c"), Way::Gone);
    says(&mut known);
    assert!(!known.says_something());

    // Of teammates this computer says nothing to others, so there it is as before.
    let mut known = with(&[("dev_x", 5)]);
    known.told("dev_d", &word(1, &[("dev_x", 5)], &[]));
    assert_eq!(known.way("dev_x"), Way::Introduced);
    assert!(!known.has_word(&own(), false));

    // The list for a new computer has them, and there they are known from first sight (N-5).
    let mut known = before;
    known.told("dev_x", &word(1, &[("dev_y", 4)], &[]));
    let mut new = Known::default();
    new.takes(&ours(&more), first());
    for part in known.list_for(&dev("dev_n")) {
        new.takes_list(&own(), &part, None, at(NOW + 9));
    }
    assert_eq!(new.way("dev_y"), Way::FirstSight);
    assert!(!new.has_word(&own(), false));
}
