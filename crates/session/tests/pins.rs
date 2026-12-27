//! Pinned tabs in the stored layout (`session-11`). No program runs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use weavr_session::{
    Layout, PaneId, RandomIds, SessionId, SessionRegistry, Store, SystemClock, revision,
};

fn registry(dir: &Path, instance: &str) -> SessionRegistry {
    let store = Store::open(&dir.join("weavr.db")).unwrap();
    let (ids, clock) = (Arc::new(RandomIds), Arc::new(SystemClock));
    SessionRegistry::new(store, ids, clock, instance.to_owned())
}

fn session(n: u32) -> SessionId {
    SessionId::parse(&format!("ses_{n:032x}")).unwrap()
}

/// Three tabs, of which the first is pinned.
fn pinned() -> Layout {
    let mut layout = Layout::new(Some(session(0)));
    for n in 1..3 {
        let pane = layout.new_tab(&(n + 1).to_string());
        layout.assign(pane, session(n));
    }
    assert!(layout.pin_tab(PaneId(0), true));
    layout
}

/// The tabs by their first pane, and whether each is pinned.
fn tabs(layout: &Layout) -> Vec<(u32, bool)> {
    let tabs = layout.tabs.iter();
    tabs.map(|tab| (tab.root.leaves()[0].0.0, tab.pinned))
        .collect()
}

#[test]
fn ac_6_a_pin_stays_when_the_service_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("shop");
    let before = registry(dir.path(), "before");
    before.save_layout(&work, pinned(), None, true).unwrap();
    let after = registry(dir.path(), "after");
    let (_, layout) = after.open_workspace(&work, None, false).unwrap();
    assert_eq!(tabs(&layout), [(0, true), (1, false), (2, false)]);
    // What the service itself changes leaves it too.
    after.rename_workspace(&work, "Shop").unwrap();
    let new = [(session(0), session(9))];
    let layout = after.replace_in_layout(&work, &new).unwrap().unwrap();
    assert_eq!(tabs(&layout), [(0, true), (1, false), (2, false)]);
}

/// As the release before wrote it.
#[test]
fn ac_6_a_layout_from_before_opens_without_pins_and_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("shop");
    let reg = registry(dir.path(), "a");
    reg.save_layout(&work, Layout::new(None), None, true)
        .unwrap();
    let text = r#"{"title":"Shop","tabs":[{"name":"1","root":{"Split":{"dir":"SideBySide","ratio_permille":500,"first":{"Leaf":{"pane":0,"session":null}},"second":{"Leaf":{"pane":1,"session":null}}}},"focus":1},{"name":"2","title":"log","root":{"Leaf":{"pane":2,"session":null}},"focus":2}],"active_tab":1,"next_pane":3}"#;
    let raw = rusqlite::Connection::open(dir.path().join("weavr.db")).unwrap();
    let stored = |raw: &rusqlite::Connection| -> String {
        let row = |row: &rusqlite::Row<'_>| row.get(0);
        raw.query_row("SELECT layout_json FROM workspaces", [], row)
            .unwrap()
    };
    raw.execute("UPDATE workspaces SET layout_json = ?1", [text])
        .unwrap();
    let (_, layout) = reg.open_workspace(&work, None, false).unwrap();
    assert_eq!(tabs(&layout), [(0, false), (2, false)]);
    assert_eq!(layout.active_tab, 1);
    // Opening stores it again, to the byte as it was.
    assert_eq!(stored(&raw), text);
}

#[test]
fn ac_7_a_pinned_tab_without_a_terminal_goes_when_the_workspace_is_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("shop");
    let reg = registry(dir.path(), "a");
    reg.save_layout(&work, pinned(), None, true).unwrap();
    // None of its programs is known any more.
    let (_, layout) = reg.open_workspace(&work, None, true).unwrap();
    assert!(layout.tabs.is_empty(), "{layout:?}");
}

#[test]
fn ac_8_the_service_keeps_pins_that_a_program_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("shop");
    let reg = registry(dir.path(), "a");
    let mut sent = pinned();
    let before = reg.save_layout(&work, sent.clone(), None, true).unwrap();
    assert_eq!(before.as_ref(), Some(&sent));

    sent.tabs[0].pinned = false;
    sent.tabs.rotate_left(1);
    let first = [(0, true), (1, false), (2, false)];
    let mut known = revision(&before.unwrap());
    // Twice: the revision of what was stored is good for the next save.
    for _ in 0..2 {
        let kept = reg.save_layout(&work, sent.clone(), Some(known), false);
        let kept = kept.unwrap().expect("it is the stored one");
        assert_eq!(tabs(&kept), first);
        assert_eq!(kept.active_tab, 0, "what it had in front");
        known = revision(&kept);
        assert_eq!(reg.layout_of(&work).unwrap(), Some(kept));
    }
    let of_what_was_sent = Some(revision(&sent));
    let late = reg.save_layout(&work, sent.clone(), of_what_was_sent, false);
    assert_eq!(late.unwrap(), None);
    // Also when it names no revision.
    let kept = reg.save_layout(&work, sent.clone(), None, false).unwrap();
    assert_eq!(tabs(&kept.unwrap()), first);

    // Closed there, it is closed; and with it known, a pin can be taken away.
    let mut closed = sent.clone();
    closed.tabs.pop();
    let kept = reg.save_layout(&work, closed, None, false).unwrap();
    assert_eq!(tabs(&kept.unwrap()), [(1, false), (2, false)]);
    reg.save_layout(&work, pinned(), None, true).unwrap();
    let kept = reg.save_layout(&work, sent, None, true).unwrap();
    assert_eq!(tabs(&kept.unwrap()), [(1, false), (2, false), (0, false)]);
}
