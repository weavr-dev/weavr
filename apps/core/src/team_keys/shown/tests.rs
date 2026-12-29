#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::super::known::tests::{NEW, NOW, at, deniz, first, late, ours, own, person, team};
use super::super::who::DeviceId;
use super::*;

const LATER: i64 = NOW + 100_000;

fn dev(id: &str) -> DeviceId {
    DeviceId::read(id).unwrap()
}

impl Known {
    fn has(&mut self, device: &str, change: impl FnOnce(&mut KnownComputer)) {
        let all = self.people.iter_mut().flat_map(|p| &mut p.computers);
        change({ all }.find(|c| c.device == dev(device)).unwrap());
    }

    /// Each line: its case, its room, the computer and the other name.
    fn said(&self, now: i64) -> Vec<(LineCase, String, String, String)> {
        let text = |text: Option<String>| text.unwrap_or_default();
        let lines = self.lines(&own(), None, now).into_iter();
        lines
            .map(|l| (l.case, text(l.room), text(l.device), text(l.other)))
            .collect()
    }
}

fn line(case: LineCase, room: &str, device: &str) -> (LineCase, String, String, String) {
    (case, room.into(), device.into(), String::new())
}

fn deniz_with(more: &[(&str, usize)]) -> Known {
    let mut known = deniz();
    let mut all = vec![("dev_d", 1)];
    all.extend(more);
    known.takes(&team(&[person("deniz", &all)]), at(NOW + 1));
    known
}

#[test]
fn nothing_is_said_of_what_is_as_it_should_be() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9)]), first());
    assert_eq!(known.said(LATER), []);
}

/// N-1: whom the server alone brought into one's own account, for a fortnight and once.
#[test]
fn n_1_ones_own_others_from_first_sight_are_said() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2), ("dev_3", 0)]), first());
    let all = [
        line(LineCase::OwnFirstSeen, "", "dev_2"),
        line(LineCase::OwnFirstSeen, "", "dev_3"),
    ];
    assert_eq!(known.said(LATER), all);
    assert_eq!(known.lines(&own(), None, LATER)[0].at_ms, NOW);
    known.has("dev_3", |c| c.unnamed = Some(NOW));
    assert_eq!(
        known.said(LATER),
        all[..1],
        "one that is not named gets nothing"
    );
    assert_eq!(known.said(NOW + FORTNIGHT_MS), []);
    known.has("dev_2", |c| c.way = Way::Gone);
    assert_eq!(known.said(LATER), []);
}

/// N-5: the one that is new itself is not asked whether the others are.
#[test]
fn n_5_a_computer_that_joins_asks_for_nobody_elses_code() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9)]), first());
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 1));
    assert_eq!(
        known.said(LATER),
        [line(LineCase::OwnNewComputer, "", "dev_2")]
    );
    (known.joins, known.joins_since) = (Some(dev("dev_1")), NOW);
    assert_eq!(known.said(LATER), [line(LineCase::OwnNotJoined, "", "")]);
}

/// N-4: the line, the button and the press go by one rule.
#[test]
fn a_computer_that_is_not_confirmed_has_the_line_of_its_case() {
    let room = "acc_deniz";
    let mut known = deniz_with(&[("dev_x", 5)]);
    let mut other = line(LineCase::NewComputer, room, "dev_x");
    other.3 = "PC of dev_d".into();
    assert_eq!(known.said(LATER), [other]);
    known.has("dev_d", |c| c.way = Way::Press);
    assert_eq!(
        known.said(LATER),
        [line(LineCase::NewComputerAlone, room, "dev_x")]
    );
    known.has("dev_x", |c| c.way = Way::NotConfirmed(Doubt::LateKey));
    assert_eq!(
        known.said(LATER),
        [line(LineCase::FirstKeyLate, room, "dev_x")]
    );
    known.has("dev_x", |c| c.way = Way::NotConfirmed(Doubt::SameLogin));
    assert_eq!(
        known.said(LATER),
        [line(LineCase::OtherAccount, room, "dev_x")]
    );
    // Its time, its names, and that nobody else is named by it.
    let all = known.lines(&own(), None, LATER);
    let of = |text: &Option<String>| text.clone().unwrap();
    assert_eq!(
        (of(&all[0].account).as_str(), of(&all[0].login).as_str()),
        (room, "deniz")
    );
    assert_eq!(
        (of(&all[0].computer).as_str(), all[0].at_ms),
        ("PC of dev_x", NOW + 1)
    );

    // Whoever shares no team with this account any more has no room to say it in.
    known.takes(&team(&[]), at(NOW + 2));
    assert_eq!(known.said(LATER), []);
}

/// A computer without a key: its messages are held back too, so somebody has to say why (N-3).
#[test]
fn a_new_computer_without_a_key_has_a_line_but_ones_own_has_none() {
    let mut known = deniz_with(&[("dev_x", 0)]);
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 0)]), at(NOW + 2));
    let said: Vec<_> = known.said(LATER).into_iter().map(|l| (l.0, l.2)).collect();
    assert_eq!(said, [(LineCase::NewComputer, "dev_x".into())]);
}

#[test]
fn what_happened_once_is_said_for_a_fortnight() {
    let mut known = deniz_with(&[("dev_x", 5), ("dev_y", 6)]);
    known.has("dev_x", |c| (c.way, c.since_ms) = (Way::Gone, NOW));
    known.has("dev_y", |c| (c.way, c.since_ms) = (Way::Code, NOW));
    known.went_on = Some(NOW);
    let all = vec![
        line(LineCase::ComputerRemoved, "acc_deniz", "dev_x"),
        line(LineCase::Compared, "acc_deniz", "dev_y"),
        line(LineCase::WentOn, "", ""),
    ];
    assert_eq!(known.said(NOW + FORTNIGHT_MS - 1), all);
    assert_eq!(known.said(NOW + FORTNIGHT_MS), []);
    // One that nobody here had seen has no name to say.
    known.has("dev_x", |c| c.name.clear());
    assert_eq!(known.said(NOW + 1), all[1..]);
}

#[test]
fn two_that_removed_each_other_are_said_until_somebody_compares() {
    let mut known = deniz_with(&[("dev_x", 5)]);
    for device in ["dev_d", "dev_x"] {
        known.has(device, |c| c.way = Way::NotConfirmed(Doubt::Disputed));
    }
    let both = ["dev_d", "dev_x"].map(|d| line(LineCase::ComputerRemoved, "acc_deniz", d));
    assert_eq!(known.said(NOW + 9 * FORTNIGHT_MS), both);
}

#[test]
fn a_key_that_another_computer_named_is_said_like_the_servers() {
    let mut known = deniz_with(&[]);
    known.has("dev_d", |c| c.told_other = Some(NOW + 3));
    assert_eq!(
        known.said(LATER),
        [line(LineCase::OtherKey, "acc_deniz", "dev_d")]
    );
}

#[test]
fn ones_own_computers_are_said_in_no_room() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9)]), first());
    known.takes(
        &ours(&[("dev_1", 9), ("dev_2", 2), ("dev_3", 3)]),
        at(NOW + 1),
    );
    known.has("dev_3", |c| {
        (c.way, c.removed_by) = (Way::Gone, Some(dev("dev_4")));
    });
    let mut all = vec![
        line(LineCase::OwnNewComputer, "", "dev_2"),
        line(LineCase::ComputerRemoved, "", "dev_3"),
    ];
    assert_eq!(known.said(LATER), all);
    // What was taken out here, its person knows.
    known.has("dev_3", |c| c.removed_by = None);
    all.pop();
    assert_eq!(known.said(LATER), all);
    // The code that was shown here was taken: the line that a surface waits for.
    known.has("dev_2", |c| (c.way, c.since_ms) = (Way::Code, NOW + 7));
    assert_eq!(known.said(LATER), [line(LineCase::Compared, "", "dev_2")]);
    assert_eq!(known.lines(&own(), None, LATER)[0].at_ms, NOW + 7);
}

#[test]
fn a_new_computer_asks_for_its_code_when_nobody_has_answered() {
    let mut known = deniz();
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), first());
    (known.joins, known.joins_since) = (Some(dev("dev_1")), NOW);
    let asks = |known: &Known, now: i64| {
        let said = known.said(now);
        said.iter()
            .any(|l| l.0 == LineCase::OwnNotJoined && l.1.is_empty())
    };
    assert!(!asks(&known, NOW + ANSWER_WITHIN_MS - 1) && asks(&known, NOW + ANSWER_WITHIN_MS));
    // Not where nobody could take the code: no key there, not named, gone.
    for change in [
        (|c| c.key = None) as fn(&mut KnownComputer),
        |c| c.unnamed = Some(1),
        |c| c.way = Way::Gone,
    ] {
        let mut known = known.clone();
        known.has("dev_2", change);
        assert!(!asks(&known, LATER));
    }
    known.joins = Some(dev("dev_0"));
    assert!(!asks(&known, LATER), "of an earlier login");
    known.joins = None;
    assert!(!asks(&known, LATER));
}

#[test]
fn a_code_that_is_used_up_is_said() {
    let lines = deniz().lines(&own(), Some(NOW + 5), LATER);
    assert_eq!(
        (lines[0].case, lines[0].at_ms),
        (LineCase::CodeUsedUp, NOW + 5)
    );
}

/// AC-12 and AC-26: the list says what the press does.
#[test]
fn the_list_shows_how_each_is_known_and_where_a_press_is_offered() {
    let mut known = deniz_with(&[("dev_x", 5), ("dev_y", 0)]);
    known.takes(&ours(&[("dev_1", 9), ("dev_2", 2)]), at(NOW + 1));
    let list = |known: &Known, team: Option<&str>| -> Vec<(String, String, KnownBy, bool, bool)> {
        let people = known.shown(&own(), team).into_iter();
        let all = people.flat_map(|p| {
            let login = p.login;
            let its = p.computers.into_iter();
            its.map(move |c| (login.clone(), c.device, c.known, c.has_key, c.by_press))
        });
        all.collect()
    };
    let one = |login: &str, device: &str, known, has_key, by_press| {
        (
            login.to_owned(),
            device.to_owned(),
            known,
            has_key,
            by_press,
        )
    };
    let team_1 = Some(super::super::known::tests::TEAM);
    let now = [
        one("deniz", "dev_d", KnownBy::FirstSight, true, false),
        one("deniz", "dev_x", KnownBy::NotConfirmed, true, false),
        one("deniz", "dev_y", KnownBy::NotConfirmed, false, false),
    ];
    assert_eq!(list(&known, team_1), now);
    let mine = [one("elif", "dev_2", KnownBy::NotConfirmed, true, false)];
    assert_eq!(list(&known, None), mine);
    assert_eq!(list(&known, Some("team_other")), []);
    known.has("dev_d", |c| c.way = Way::Press);
    let presses: Vec<_> = list(&known, team_1).iter().map(|c| c.4).collect();
    assert_eq!(presses, [false, true, true]);
    for (way, by) in [
        (Way::Code, KnownBy::Code),
        (Way::Introduced, KnownBy::Introduced),
        (Way::Press, KnownBy::Press),
        (Way::Gone, KnownBy::Gone),
        (NEW, KnownBy::NotConfirmed),
        (Way::NotConfirmed(Doubt::Disputed), KnownBy::NotConfirmed),
    ] {
        known.has("dev_x", |c| c.way = way);
        assert_eq!(list(&known, team_1)[1].2, by);
    }
    // One that was only ever said to be gone has no name, and is nothing to look at.
    known.has("dev_x", |c| c.name.clear());
    assert_eq!(list(&known, team_1).len(), 2);
    // Late keys are offered the same way.
    let mut known = Known::default();
    known.takes(&team(&[person("deniz", &[("dev_d", 0)])]), first());
    known.takes(&team(&[person("deniz", &[("dev_d", 1)])]), late(NOW + 1));
    assert!(list(&known, team_1)[0].4);
    // The person of this computer is there also without another one.
    let mut alone = Known::default();
    alone.takes(&ours(&[("dev_1", 9)]), first());
    assert_eq!(alone.shown(&own(), None).len(), 1);
}
