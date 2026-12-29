//! What the relay is told about the switch of remote access (`remote-5`), by the service's own
//! handler. Turning it on needs a login, so these tests stand with those of the account.

use tokio::sync::mpsc::UnboundedReceiver;
use weavr_protocol::remote::SWITCH_FEATURE;
use weavr_protocol::{Kind, RemoteSwitchBody};

use super::*;

const ELIF: &str = "acc_elif";

/// The words about the switch that left since the last look.
fn told(link: &mut UnboundedReceiver<String>) -> Vec<bool> {
    let mut words = Vec::new();
    while let Ok(text) = link.try_recv() {
        let envelope = weavr_protocol::parse(&text).unwrap();
        if envelope.kind == Kind::RemoteSwitch {
            let body: RemoteSwitchBody = serde_json::from_value(envelope.body).unwrap();
            words.push(body.on);
        }
    }
    words
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_2_every_turn_of_the_switch_is_told_over_the_same_link() {
    let Some(computer) =
        elifs_computer("told::ac_2_every_turn_of_the_switch_is_told_over_the_same_link").await
    else {
        return;
    };
    let h = &computer.handler;
    let mut link = h.link.stand_in_with(ELIF, &["talk", SWITCH_FEATURE]);
    h.tell_switch();
    assert_eq!(told(&mut link), [true]);
    h.remote_set(false);
    assert_eq!(told(&mut link), [false]);
    assert_eq!(h.remote_set(true), Response::Saved);
    assert_eq!(told(&mut link), [true]);
    // Two at once: whatever their order was, the last word is how it is now.
    std::thread::scope(|threads| {
        for turn in 0..20 {
            threads.spawn(move || h.remote_set(turn % 2 == 0));
        }
    });
    assert_eq!(told(&mut link).last(), Some(&h.remote.is_on()));
    // A new link knows nothing of what the one before was told.
    let mut next = h.link.stand_in_with(ELIF, &[SWITCH_FEATURE]);
    h.tell_switch();
    assert_eq!(told(&mut next), [h.remote.is_on()]);
    assert!(told(&mut link).is_empty());
}

/// It would answer with an error.
#[tokio::test(flavor = "multi_thread")]
async fn ac_1_a_relay_that_does_not_know_the_word_is_told_nothing() {
    let Some(computer) =
        elifs_computer("told::ac_1_a_relay_that_does_not_know_the_word_is_told_nothing").await
    else {
        return;
    };
    let h = &computer.handler;
    let mut link = h.link.stand_in_with(ELIF, &["talk"]);
    h.tell_switch();
    h.remote_set(false);
    h.remote_set(true);
    assert!(told(&mut link).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_3_the_link_of_another_account_is_told_nothing() {
    let Some(computer) =
        elifs_computer("told::ac_3_the_link_of_another_account_is_told_nothing").await
    else {
        return;
    };
    let h = &computer.handler;
    let mut link = h.link.stand_in_with("acc_somebody_else", &[SWITCH_FEATURE]);
    h.tell_switch();
    h.remote_set(false);
    assert!(told(&mut link).is_empty());
}

/// It was not saved, so after a restart it would be on again; but it is off now (WR-SEC-04).
#[tokio::test(flavor = "multi_thread")]
async fn what_holds_is_told_and_not_what_was_saved() {
    let Some(computer) = elifs_computer("told::what_holds_is_told_and_not_what_was_saved").await
    else {
        return;
    };
    let h = &computer.handler;
    let mut link = h.link.stand_in_with(ELIF, &[SWITCH_FEATURE]);
    let file = computer.dir.path().join("remote.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    h.remote_set(false);
    assert_eq!(told(&mut link), [false]);
    assert_ne!(h.remote_set(true), Response::Saved);
    assert_eq!(told(&mut link), [false], "it could not be turned on");
}
