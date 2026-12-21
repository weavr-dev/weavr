//! Session registry with real processes (Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use weavr_session::{
    Alias, RandomIds, SessionEvent, SessionRegistry, SessionState, Store, SystemClock,
};

fn registry(dir: &tempfile::TempDir, instance: &str) -> SessionRegistry {
    let store = Store::open(&dir.path().join("weavr.db")).unwrap();
    SessionRegistry::new(
        store,
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        instance.to_owned(),
    )
}

#[test]
fn exit_without_client_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "instance-a");
    let mut events = reg.events();
    let started = reg
        .start(
            Some(Alias::new("kisa").unwrap()),
            cmd_run(&["exit", "3"]),
            size80x24(),
        )
        .unwrap();
    assert!(wait_until(secs(10), || reg
        .find(&started.id)
        .unwrap()
        .state
        == SessionState::Exited));
    let ended = reg.find(&started.id).unwrap();
    assert_eq!(ended.exit_code, Some(3));
    assert!(ended.ended_at_ms.is_some());
    let mut seen = Vec::new();
    assert!(wait_until(secs(5), || {
        while let Ok(e) = events.try_recv() {
            seen.push(e);
        }
        seen.len() >= 2
    }));
    assert_eq!(
        seen,
        vec![
            SessionEvent::Started(started.id.clone()),
            SessionEvent::Ended {
                id: started.id.clone(),
                code: Some(3)
            },
        ]
    );
    let stored = Store::open(&dir.path().join("weavr.db"))
        .unwrap()
        .load_instance("instance-a")
        .unwrap();
    assert_eq!(stored, vec![ended]);
}

#[test]
fn default_alias_is_program_name() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let info = reg.start(None, cmd_shell(), size80x24()).unwrap();
    assert_eq!(info.alias.as_str(), "cmd");
    assert_eq!(info.state, SessionState::Running);
    reg.terminate(&info.id).unwrap();
}

#[test]
fn rename_keeps_id() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let info = reg
        .start(Some(Alias::new("api").unwrap()), cmd_shell(), size80x24())
        .unwrap();
    let renamed = reg
        .rename(&info.id, Alias::new("backend").unwrap())
        .unwrap();
    assert_eq!(
        (renamed.id.clone(), renamed.alias.as_str()),
        (info.id.clone(), "backend")
    );
    assert_eq!(reg.find(&info.id).unwrap().alias.as_str(), "backend");
    reg.terminate(&info.id).unwrap();
}

#[test]
fn terminate_ends_the_process_and_keeps_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let info = reg
        .start(Some(Alias::new("api").unwrap()), cmd_shell(), size80x24())
        .unwrap();
    let ended = reg.terminate(&info.id).unwrap();
    assert_eq!(ended.state, SessionState::Exited);
    assert_eq!(reg.list(), vec![ended]);
    assert!(reg.process(&info.id).is_some());
}

#[test]
fn sessions_of_a_crashed_instance_are_reported_lost_once() {
    let dir = tempfile::tempdir().unwrap();
    let crashed = registry(&dir, "old");
    let info = crashed
        .start(Some(Alias::new("api").unwrap()), cmd_shell(), size80x24())
        .unwrap();
    let fresh = registry(&dir, "new");
    let lost = fresh.mark_lost_from_previous_instances().unwrap();
    assert_eq!(
        lost.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        vec![info.id.clone()]
    );
    assert_eq!(fresh.take_unreported_lost().unwrap().len(), 1);
    assert!(fresh.take_unreported_lost().unwrap().is_empty());
    assert!(fresh.list().is_empty());
    crashed.terminate(&info.id).unwrap();
}
