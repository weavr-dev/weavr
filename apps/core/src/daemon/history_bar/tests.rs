#![allow(clippy::unwrap_used, clippy::panic)]
use std::sync::Arc;

use weavr_session::{RandomIds, Store, SystemClock};

use super::*;
use crate::daemon::DaemonHandler;
use crate::ipc::{Caller, Handler, Request};

fn registry() -> SessionRegistry {
    SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    )
}

fn at(dir: &tempfile::TempDir) -> StatePaths {
    StatePaths::at(dir.path())
}

fn told(registry: &SessionRegistry) -> Vec<(String, Option<String>)> {
    registry.told_to_new_ones()
}

fn on() -> Vec<(String, Option<String>)> {
    vec![(
        "CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN".into(),
        Some("1".into()),
    )]
}

fn is(on: bool) -> Response {
    Response::HistoryBar {
        on,
        own_variable: false,
    }
}

/// AC-1, AC-4, AC-5.
#[test]
fn it_is_on_at_first_and_stays_as_it_was_set() {
    let dir = tempfile::tempdir().unwrap();
    let first = registry();
    let switch = Switch::of(&at(&dir), &first, Found::Nothing);
    assert_eq!(switch.status(), is(true));
    assert_eq!(told(&first), on());
    assert!(!file(&at(&dir)).exists(), "looking writes nothing");
    assert_eq!(switch.set(false, &first), is(false));
    assert_eq!(told(&first), []);

    // The next service has it before anything goes on.
    let next = registry();
    let switch = Switch::of(&at(&dir), &next, Found::Nothing);
    assert_eq!(switch.status(), is(false));
    assert_eq!(told(&next), []);
    assert_eq!(switch.set(true, &next), is(true));
    assert_eq!(told(&next), on());
    let last = Switch::of(&at(&dir), &registry(), Found::Nothing);
    assert_eq!(last.status(), is(true));
}

/// AC-6.
#[test]
fn what_cannot_be_saved_does_not_hold_and_what_cannot_be_read_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let registry = registry();
    let switch = Switch::of(&at(&dir), &registry, Found::Nothing);
    // A folder in the place of the file.
    std::fs::create_dir(file(&at(&dir))).unwrap();
    match switch.set(false, &registry) {
        Response::Error { code } => assert_eq!(code, "history_bar_not_saved"),
        other => panic!("{other:?}"),
    }
    assert_eq!(switch.status(), is(true));
    assert_eq!(told(&registry), on());
    std::fs::remove_dir(file(&at(&dir))).unwrap();
    std::fs::write(file(&at(&dir)), "{").unwrap();
    let switch = Switch::of(&at(&dir), &registry, Found::Nothing);
    assert_eq!(switch.status(), is(false));
    assert_eq!(told(&registry), []);
}

/// AC-8: whatever the switch says, theirs is neither replaced nor taken away.
#[test]
fn what_the_person_set_themselves_counts() {
    let dir = tempfile::tempdir().unwrap();
    let registry = registry();
    let switch = Switch::of(&at(&dir), &registry, Found::Theirs);
    for on in [true, false] {
        let own_variable = true;
        assert_eq!(
            switch.set(on, &registry),
            Response::HistoryBar { on, own_variable }
        );
        assert_eq!(told(&registry), []);
    }
}

/// AC-8: a service that is started in a terminal of Weavr finds there what Weavr told it.
#[test]
fn what_weavr_told_an_outer_terminal_is_not_taken_for_the_persons() {
    let found = |value: Option<&str>, inside| Found::of(value.map(Into::into), inside);
    assert_eq!(found(None, true), Found::Nothing);
    assert_eq!(found(Some("1"), true), Found::Ours);
    for (value, inside) in [("1", false), ("0", false), ("0", true), ("", true)] {
        assert_eq!(
            found(Some(value), inside),
            Found::Theirs,
            "{value} {inside}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let registry = registry();
    let switch = Switch::of(&at(&dir), &registry, Found::Ours);
    assert_eq!(told(&registry), on());
    assert_eq!(switch.set(false, &registry), is(false));
    let name = "CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN".to_owned();
    assert_eq!(told(&registry), [(name, None)]);
}

/// AC-7: a program in a terminal can see it and not change it.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_person_changes_it() {
    let dir = tempfile::tempdir().unwrap();
    let paths = at(&dir);
    paths.ensure_root().unwrap();
    let runtime = tokio::runtime::Handle::current();
    let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
    let handler = DaemonHandler::new(&paths, registry(), Arc::default(), &link, runtime);
    let ask = |request| handler.handle_from(request, Caller::default());
    let is_on = || match ask(Request::HistoryBar) {
        Response::HistoryBar { on, .. } => on,
        other => panic!("{other:?}"),
    };
    assert!(is_on());
    for on in [true, false] {
        match ask(Request::HistoryBarSet { on }) {
            Response::Error { code } => assert_eq!(code, "caller_unverified"),
            other => panic!("{other:?}"),
        }
    }
    assert!(is_on() && !file(&paths).exists());
    let set = handler.person_request(Request::HistoryBarSet { on: false });
    assert!(matches!(set, Response::HistoryBar { on: false, .. }));
    assert!(!is_on());
}

/// The same with the switch for "Tell that I read" (`conversation-12` 4.4).
#[cfg(feature = "lock-messages")]
#[tokio::test(flavor = "multi_thread")]
async fn only_a_person_changes_whether_it_is_told_that_they_read() {
    let dir = tempfile::tempdir().unwrap();
    let paths = at(&dir);
    paths.ensure_root().unwrap();
    let runtime = tokio::runtime::Handle::current();
    let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
    let handler = DaemonHandler::new(&paths, registry(), Arc::default(), &link, runtime);
    let ask = |request| handler.handle_from(request, Caller::default());
    let is_on = |on| assert_eq!(ask(Request::ReadNotes), Response::ReadNotes { on });
    is_on(true);
    let refused = ask(Request::ReadNotesSet { on: false });
    assert_eq!(refused, refusal("caller_unverified"));
    is_on(true);
    let set = handler.person_request(Request::ReadNotesSet { on: false });
    assert_eq!(set, Response::ReadNotes { on: false });
    is_on(false);
}

/// `session-15` AC-2, AC-3: Codex as the lists of the app and the interface start it, and one that a
/// person started with words of their own.
#[tokio::test(flavor = "multi_thread")]
async fn codex_from_a_list_follows_the_switch_and_a_persons_own_words_do_not() {
    // Requests are handled on a thread that may wait, as the service does it.
    tokio::task::block_in_place(codex_follows_the_switch);
}

fn codex_follows_the_switch() {
    use weavr_types::{Provider, SessionId, below_a_shell};
    let dir = tempfile::tempdir().unwrap();
    let paths = at(&dir);
    paths.ensure_root().unwrap();
    let runtime = tokio::runtime::Handle::current();
    let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
    let handler = DaemonHandler::new(&paths, registry(), Arc::default(), &link, runtime);
    // There is no such file: the shell says so and stays.
    let nowhere = dir.path().join("codex.cmd");
    let listed = below_a_shell(Provider::Codex, cfg!(windows), &nowhere, Some("/bin/sh"));
    let start = |(program, args): (String, Vec<String>)| {
        let request = Request::StartSession {
            alias: None,
            program: Some(program),
            args,
            cwd: dir.path().to_path_buf(),
            cols: 80,
            rows: 24,
        };
        let session = match handler.handle(request) {
            Response::Session { session } => session,
            other => panic!("{other:?}"),
        };
        let id = SessionId::parse(&session.id).unwrap();
        let args = handler.registry.spec(&id).unwrap().args;
        handler.registry.terminate(&id).unwrap();
        (session.id, args)
    };
    let has = |args: &[String]| args.iter().any(|word| word == "--no-alt-screen");
    let (id, args) = start(listed.clone());
    assert!(has(&args), "{args:?}");
    let own = match cfg!(windows) {
        true => ("cmd.exe", vec!["/d", "/c", "echo", "codex"]),
        false => ("/bin/sh", vec!["-c", "echo codex"]),
    };
    let own = (
        own.0.to_owned(),
        own.1.into_iter().map(str::to_owned).collect::<Vec<_>>(),
    );
    assert_eq!(start(own.clone()).1, own.1);
    handler.person_request(Request::HistoryBarSet { on: false });
    assert_eq!(start(listed.clone()).1, listed.1);
    // One that is started once more goes by the switch of now.
    let again = handler.handle(Request::StartAgain {
        session: id,
        going_on: false,
        cols: 80,
        rows: 24,
    });
    let Response::Session { session } = again else {
        panic!("{again:?}")
    };
    let id = SessionId::parse(&session.id).unwrap();
    assert!(!has(&handler.registry.spec(&id).unwrap().args));
    handler.registry.terminate(&id).unwrap();
}
