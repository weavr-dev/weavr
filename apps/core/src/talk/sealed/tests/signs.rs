//! How far one's own message came, as surfaces are told (`conversation-12` 4).

use weavr_client::TalkSign;

use super::*;

fn sign(w: &World) -> Option<TalkSign> {
    let views = w.pc("dev_e").views();
    let own = views.iter().find(|v| v.mine).unwrap();
    let until = own.tries_until_ms.map(|until| until - own.at_ms);
    let is_late = own.sign == Some(TalkSign::Late);
    assert_eq!(until, is_late.then_some(14 * DAY_MS));
    own.sign
}

fn three_readers() -> World {
    let mut w = World::new(vec![
        keyed("elif", "dev_e"),
        keyed("deniz", "dev_d"),
        keyed("ada", "dev_a"),
        keyed("can", "dev_c"),
    ]);
    for device in ["dev_d", "dev_a", "dev_c"] {
        w.turns_off(device);
    }
    w
}

/// AC-12: the one who is furthest behind decides.
#[test]
fn ac_12_the_sign_is_that_of_the_reader_who_is_furthest_behind() {
    let mut w = three_readers();
    w.pc("dev_e").write(None, "hello");
    assert_eq!(sign(&w), Some(TalkSign::Here), "it has not left");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Here));
    for (device, then) in [
        ("dev_d", TalkSign::Here),
        ("dev_a", TalkSign::Here),
        ("dev_c", TalkSign::Arrived),
    ] {
        w.links(w.at(device));
        w.pump();
        assert_eq!(sign(&w), Some(then), "{device}");
    }
    // One for one person.
    let mut w = three_readers();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Here));
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

/// After three days it is yellow, and goes back if it arrives after all; a surface hears of it
/// although nothing else changed.
#[test]
fn after_three_days_the_sign_says_that_somebody_does_not_have_it() {
    let mut w = three_readers();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    let number = |w: &World| w.pc("dev_e").list(true).revision;
    let ahead = |w: &World, by: i64| w.pc("dev_e").ahead.store(by, Ordering::Relaxed);
    ahead(&w, 3 * DAY_MS - 60 * SECOND);
    let before = number(&w);
    assert_eq!((sign(&w), number(&w)), (Some(TalkSign::Here), before));
    ahead(&w, 3 * DAY_MS + 60 * SECOND);
    assert_eq!(sign(&w), Some(TalkSign::Late));
    assert!(number(&w) > before);
    w.pc("dev_d")
        .ahead
        .store(3 * DAY_MS + 60 * SECOND, Ordering::Relaxed);
    w.links(w.at("dev_d"));
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

#[test]
fn what_is_given_up_has_a_sign_and_what_is_refused_has_words() {
    let mut w = three_readers();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    for (state, then) in [
        (TalkState::GivenUp, Some(TalkSign::GivenUp)),
        (TalkState::Refused("not_available".into()), None),
    ] {
        w.pc("dev_e").talk.update(|all| {
            all[0].view.state = state.clone();
            true
        });
        assert_eq!(sign(&w), then);
    }
}

/// AC-13: a team that changes meanwhile.
#[test]
fn ac_13_who_left_does_not_count_and_who_came_later_neither() {
    let mut w = three_readers();
    w.links(w.at("dev_a"));
    w.pc("dev_e").write(None, "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Here));
    // Somebody comes, whose computer is off.
    w.pcs.push(keyed("mert", "dev_m"));
    w.team.push("mert");
    w.names_all();
    w.links(w.at("dev_d"));
    w.pump();
    w.team.retain(|login| *login != "can");
    w.names_all();
    w.pump();
    assert_eq!(
        sign(&w),
        Some(TalkSign::Arrived),
        "can left, mert came later"
    );
    // All of them left before they had it: words say so.
    let mut w = three_readers();
    w.pc("dev_e").write(Some("deniz"), "hello");
    w.pump();
    w.team.retain(|login| *login != "deniz");
    w.names_all();
    assert_eq!(sign(&w), None);
}

/// Only where it was written, and never at what somebody else wrote.
#[test]
fn a_sign_stands_only_at_the_computer_where_it_was_written() {
    let mut w = four();
    w.pc("dev_e").write(None, "hello");
    w.pump();
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
    for device in ["dev_e2", "dev_d"] {
        let view = w.pc(device).views().remove(0);
        assert_eq!((view.sign, view.tries_until_ms), (None, None), "{device}");
    }
    w.restarts("dev_e");
    assert_eq!(sign(&w), Some(TalkSign::Arrived));
}

/// B-3, AC-16: since when who has it is written down, and said to nobody.
#[test]
fn ac_16_who_has_it_is_kept_and_in_no_answer() {
    let mut w = three_readers();
    w.links(w.at("dev_a"));
    w.pc("dev_e").write(None, "hello");
    w.pump();
    let kept = held(&w.pc("dev_e").talk.store).messages[0].clone();
    let since = |login: &str| kept.readers.get(&acc(login)).and_then(|r| r.got_ms);
    assert!(since("ada").is_some_and(|at| now_ms() - at < 60 * SECOND));
    assert_eq!((since("deniz"), since("can")), (None, None));
    let file = std::fs::read_to_string(w.pc("dev_e").dir.path().join("talk.json")).unwrap();
    assert!(file.contains("got_ms"));
    let told = serde_json::to_string(&w.pc("dev_e").list(true)).unwrap();
    assert!(
        ["got_ms", "read_ms", "acc_ada"]
            .iter()
            .all(|word| !told.contains(word)),
        "{told}"
    );
    // Told again, the first time stays.
    w.links(w.at("dev_a"));
    w.pump();
    let again = held(&w.pc("dev_e").talk.store).messages[0].clone();
    assert_eq!(again.readers, kept.readers);
}
