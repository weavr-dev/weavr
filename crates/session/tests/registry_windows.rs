//! Session registry with real processes (Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use weavr_session::{
    Alias, Description, Layout, RandomIds, SessionEvent, SessionId, SessionRegistry, SessionState,
    Store, SystemClock,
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

/// `session-14`, AC-2: whatever starts it, a new session is told, and so is what is typed in it. One
/// that runs already keeps what it has.
#[test]
fn every_new_session_is_told_and_those_that_run_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "instance-a");
    let says = |id: &SessionId, wanted: &str| {
        let process = reg.process(id).unwrap();
        process.write_input(b"cls & echo [%WEAVR_TOLD%]\r").unwrap();
        let shown = wait_until(secs(20), || process.screen_text().contains(wanted));
        assert!(shown, "{wanted}: {}", process.screen_text());
    };
    let before = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    reg.tell_new_ones(vec![("WEAVR_TOLD".into(), Some("classic".into()))]);
    let typed = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    // One that goes on runs something else than it is remembered by.
    let run = cmd_shell();
    let goes_on = reg.start_as(
        None,
        cmd_run(&["exit"]),
        Some(&run),
        size80x24(),
        Some(&before),
    );
    says(&typed, "[classic]");
    says(&goes_on.unwrap().id, "[classic]");
    says(&before, "[%WEAVR_TOLD%]");
    reg.tell_new_ones(Vec::new());
    let after = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    says(&after, "[%WEAVR_TOLD%]");
    for session in reg.list() {
        let _ = reg.terminate(&session.id);
    }
}

/// A session whose process could not be marked never begins, and leaves nothing behind.
#[test]
fn a_process_is_marked_before_its_session_is_written_down() {
    use std::sync::atomic::{AtomicU32, Ordering};
    static PID: AtomicU32 = AtomicU32::new(0);
    fn refuse(pid: u32) -> bool {
        PID.store(pid, Ordering::SeqCst);
        false
    }
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i").marking(refuse);
    let mut events = reg.events();
    let refused = reg.start(None, cmd_shell(), size80x24()).unwrap_err();
    assert_eq!(refused.to_string(), "the session could not be isolated");
    assert!(reg.list().is_empty() && events.try_recv().is_err());
    let store = Store::open(&dir.path().join("weavr.db")).unwrap();
    assert!(store.load_instance("i").unwrap().is_empty());

    let pid = PID.load(Ordering::SeqCst);
    let listed = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(pid != 0 && !listed.contains("cmd.exe"), "{listed}");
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

/// Two terminals nobody named can be told apart, here and in a teammate's list.
#[test]
fn unnamed_sessions_get_names_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let start = || reg.start(None, cmd_shell(), size80x24()).unwrap();
    let (first, second, third) = (start(), start(), start());
    let names = [&first, &second, &third].map(|s| s.alias.to_string());
    assert_eq!(names, ["cmd", "cmd-2", "cmd-3"]);
    reg.terminate(&second.id).unwrap();
    let next = start();
    assert_eq!(
        next.alias.as_str(),
        "cmd-2",
        "an ended session's name is free"
    );
    for s in [&first, &third, &next] {
        reg.terminate(&s.id).unwrap();
    }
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

/// `session-5` K-5: a named terminal opened again where it was still says what it is for.
#[test]
fn a_description_follows_the_name_in_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let elsewhere = tempfile::tempdir().unwrap();
    let start = |name: Option<&str>, folder: Option<&std::path::Path>| {
        let mut spec = cmd_shell();
        if let Some(folder) = folder {
            spec.cwd = folder.to_path_buf();
        }
        let alias = name.map(|n| Alias::new(n).unwrap());
        let s = reg.start(alias, spec, size80x24()).unwrap();
        reg.terminate(&s.id).unwrap();
        (s.id, s.description.map(String::from))
    };
    let about = Description::new("Ödeme servisine bakar").unwrap();
    let (first, none) = start(Some("api"), None);
    assert_eq!(none, None);
    let told = reg.describe(&first, Some(about.clone())).unwrap();
    assert_eq!(told.description, Some(about.clone()));
    assert_eq!(reg.find(&first).unwrap().description, Some(about.clone()));
    let stored = Store::open(&dir.path().join("weavr.db")).unwrap();
    let stored = stored.load_instance("i").unwrap();
    assert_eq!(stored[0].description, Some(about));

    let (second, kept) = start(Some("api"), None);
    assert_eq!(kept.as_deref(), Some("Ödeme servisine bakar"));
    assert_eq!(start(Some("api"), Some(elsewhere.path())).1, None);
    assert_eq!(start(Some("web"), None).1, None);
    // A name nobody chose means nothing: the next plain terminal can be about anything.
    let (plain, _) = start(None, None);
    let other = Description::new("Bir seferlik").unwrap();
    reg.describe(&plain, Some(other)).unwrap();
    assert_eq!(start(None, None).1, None);

    reg.describe(&second, None).unwrap();
    assert_eq!(start(Some("api"), None).1, None, "taken back");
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
    // The record stays; the process, its pseudo terminal and its screen are released.
    assert!(reg.process(&info.id).is_none());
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

fn leaf_sessions(layout: &weavr_session::Layout) -> Vec<Option<weavr_session::SessionId>> {
    fn walk(node: &weavr_session::PaneNode, out: &mut Vec<Option<weavr_session::SessionId>>) {
        match node {
            weavr_session::PaneNode::Leaf { session, .. } => out.push(session.clone()),
            weavr_session::PaneNode::Split { first, second, .. } => {
                walk(first, out);
                walk(second, out);
            }
        }
    }
    let mut out = Vec::new();
    for tab in &layout.tabs {
        walk(&tab.root, &mut out);
    }
    out
}

/// Started without a window and over before one opened: known until a layout has had it, so
/// that closing its pane is not undone.
#[test]
fn a_session_that_ended_before_any_layout_had_it_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let run = |command| reg.start(None, command, size80x24()).unwrap().id;
    let ended = |id: &SessionId| reg.find(id).unwrap().state == SessionState::Exited;
    let short = run(cmd_run(&["exit", "3"]));
    let long = run(cmd_shell());
    assert!(wait_until(secs(10), || ended(&short)));
    assert_eq!(
        reg.unplaced(),
        std::slice::from_ref(&short),
        "the other one runs"
    );

    // Its owner ended this one and has seen it.
    reg.terminate(&long).unwrap();
    assert_eq!(reg.unplaced(), std::slice::from_ref(&short));

    let work = reg.find(&short).unwrap().workspace;
    let (_, mut layout) = reg.open_workspace(&work, None, true).unwrap();
    assert_eq!(
        reg.unplaced(),
        std::slice::from_ref(&short),
        "an empty layout has nothing"
    );
    let pane = layout.new_tab("2");
    layout.assign(pane, short.clone());
    assert!(
        reg.save_layout(&work, layout.clone(), None, true)
            .unwrap()
            .is_some()
    );
    assert!(reg.unplaced().is_empty());
    assert!(
        reg.save_layout(&work, Layout::new(None), None, true)
            .unwrap()
            .is_some()
    );
    assert!(reg.unplaced().is_empty(), "its pane was closed");
}

/// The same for one that ended: a name with the shape of an id leads to nobody.
#[test]
fn an_ended_session_is_not_found_by_a_name_that_looks_like_an_id() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let like_an_id = format!("ses_{}", "0a".repeat(16));
    for (name, found) in [("api", true), (like_an_id.as_str(), false)] {
        let alias = Some(Alias::new(name).unwrap());
        let info = reg
            .start(alias, cmd_run(&["exit", "0"]), size80x24())
            .unwrap();
        let ended = || reg.ended(info.id.as_str()).is_some();
        assert!(wait_until(secs(10), ended));
        assert_eq!(reg.ended(name).is_some(), found, "{name}");
    }
}

/// So many are kept, the newest; and none of a workspace that was taken off the list.
#[test]
fn last_screens_are_few_and_go_with_their_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let mut ids = Vec::new();
    for _ in 0..34 {
        let run = cmd_run(&["exit", "0"]);
        let info = reg.start(None, run, size80x24()).unwrap();
        let ended = || reg.find(&info.id).unwrap().state == SessionState::Exited;
        assert!(wait_until(secs(10), ended));
        ids.push((info.id, info.workspace));
    }
    let kept = |reg: &SessionRegistry| {
        let kept = ids
            .iter()
            .filter(|(id, _)| reg.ended(id.as_str()).is_some());
        kept.count()
    };
    assert_eq!(kept(&reg), 32);
    assert!(reg.ended(ids[1].0.as_str()).is_none());
    assert!(reg.ended(ids[33].0.as_str()).is_some());
    assert_eq!(reg.forget_workspace(&ids[0].1).unwrap(), 0);
    assert_eq!(kept(&reg), 0);
}

/// After a crash or a stop of the service, a pane keeps what was in it, with every word it was
/// started with, and how it ended; not what its owner ended.
#[test]
fn a_pane_keeps_what_ended_with_the_service() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("shop-api");
    std::fs::create_dir_all(&work).unwrap();
    let before = registry(&dir, "before");
    let run = |last: &[&str]| {
        let mut spec = cmd_shell();
        let args = ["/d", "/q"].iter().chain(last);
        spec.args = args.map(|a| (*a).to_owned()).collect();
        spec.cwd.clone_from(&work);
        before.start(None, spec, size80x24()).unwrap().id
    };
    let stays = ["/k", "rem", "in words"];
    let (crashed, stopped, ended) = (run(&stays), run(&stays), run(&stays));
    let failed = run(&["/c", "exit", "3"]);
    let state = |id| before.find(id).unwrap().state;
    assert!(wait_until(secs(10), || state(&failed) == SessionState::Exited));
    let mut layout = weavr_session::Layout::new(Some(crashed.clone()));
    for id in [&stopped, &ended, &failed] {
        let pane = layout.new_tab("x");
        layout.assign(pane, id.clone());
    }
    before
        .save_layout(&work, layout.clone(), None, true)
        .unwrap();
    assert!(before.remembered(&crashed).is_none(), "it runs");
    assert_eq!(before.stop(&stopped).unwrap().exit_code, None);
    before.terminate(&ended).unwrap();

    let after = registry(&dir, "after");
    after.mark_lost_from_previous_instances().unwrap();
    let (_, kept) = after.open_workspace(&work, None, true).unwrap();
    let left = [crashed.clone(), stopped.clone(), failed.clone()];
    assert_eq!(kept.sessions(), left);
    let (info, spec) = after.remembered(&crashed).unwrap();
    assert_eq!(info.state, SessionState::Lost);
    assert_eq!(spec.program.as_deref(), Some("cmd.exe"));
    assert_eq!(spec.args, ["/d", "/q", "/k", "rem", "in words"]);
    let (info, _) = after.remembered(&stopped).unwrap();
    assert_eq!((info.state, info.exit_code), (SessionState::Exited, None));
    let (info, _) = after.remembered(&failed).unwrap();
    assert_eq!(info.exit_code, Some(3));
    // The one its owner ended is not known any more; the other can be told apart from them.
    assert!(after.remembered(&ended).is_none());
    // Whoever does not ask for ended ones gets empty panes, as before.
    let (_, emptied) = after.open_workspace(&work, None, false).unwrap();
    assert!(emptied.sessions().is_empty());
    before.terminate(&crashed).unwrap();
}

#[test]
fn opening_a_new_folder_starts_a_shell_and_stores_the_layout() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("ön-yüz");
    std::fs::create_dir_all(&work).unwrap();
    let reg = registry(&dir, "i");
    let (path, layout) = reg.open_workspace(&work, Some(size80x24()), false).unwrap();
    assert_eq!(path, work);
    let sessions = leaf_sessions(&layout);
    assert_eq!(sessions.len(), 1);
    let id = sessions[0].clone().unwrap();
    let info = reg.find(&id).unwrap();
    assert_eq!(
        (info.state, info.workspace.clone()),
        (SessionState::Running, work.clone())
    );
    assert_eq!(reg.workspaces().unwrap().len(), 1);
    reg.terminate(&id).unwrap();
}

#[test]
fn reopening_returns_the_stored_layout_without_new_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let (_, first) = reg
        .open_workspace(dir.path(), Some(size80x24()), false)
        .unwrap();
    let upper = std::path::PathBuf::from(dir.path().to_string_lossy().to_uppercase());
    let (_, second) = reg
        .open_workspace(&upper, Some(size80x24()), false)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(reg.list().len(), 1);
    reg.terminate(&reg.list()[0].id).unwrap();
}

#[test]
fn ac8_restart_keeps_layout_and_empties_panes() {
    let dir = tempfile::tempdir().unwrap();
    let before = registry(&dir, "before");
    let (path, mut layout) = before
        .open_workspace(dir.path(), Some(size80x24()), false)
        .unwrap();
    let focus = layout.active().unwrap().focus;
    let second = layout
        .split(focus, weavr_session::SplitDir::SideBySide)
        .unwrap();
    let other = before
        .start(
            Some(Alias::new("ikinci").unwrap()),
            cmd_shell(),
            size80x24(),
        )
        .unwrap();
    layout.assign(second, other.id.clone());
    before
        .save_layout(&path, layout.clone(), None, true)
        .unwrap();

    let after = registry(&dir, "after");
    assert_eq!(after.mark_lost_from_previous_instances().unwrap().len(), 2);
    let (_, restored) = after
        .open_workspace(dir.path(), Some(size80x24()), false)
        .unwrap();
    assert_eq!(restored.tabs.len(), 1);
    assert_eq!(leaf_sessions(&restored), vec![None, None]);
    assert!(
        after.list().is_empty(),
        "restoring must not start processes (D-5)"
    );
    for s in before.list() {
        before.terminate(&s.id).unwrap();
    }
}

/// Whether `word` is in one of the files of the database, in use or not.
fn on_disk(dir: &tempfile::TempDir, word: &str) -> bool {
    let files = std::fs::read_dir(dir.path()).unwrap().flatten();
    let files = files.filter(|f| f.file_name().to_string_lossy().starts_with("weavr.db"));
    files
        .map(|f| std::fs::read(f.path()).unwrap())
        .any(|bytes| bytes.windows(word.len()).any(|w| w == word.as_bytes()))
}

/// A command line is kept while the session runs, while a pane of any workspace has it, and
/// while it ended unseen; then no file of the database holds it.
#[test]
fn a_command_line_is_kept_only_while_something_can_show_it() {
    let dir = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let folder = dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (shop, web) = (folder("shop-api"), folder("web-shop"));
    let reg = registry(&dir, "before");
    let run = |how: &str, word: &str| {
        let mut spec = cmd_shell();
        spec.args = ["/d", "/q", how, "rem", word].map(str::to_owned).to_vec();
        spec.cwd.clone_from(&shop);
        reg.start(None, spec, size80x24()).unwrap().id
    };
    let (closed, elsewhere) = (run("/c", "zebra-17"), run("/c", "otter-29"));
    let (hidden, runs) = (run("/c", "heron-31"), run("/k", "lemur-43"));
    let over = |id| reg.find(id).unwrap().state == SessionState::Exited;
    for id in [&closed, &elsewhere, &hidden] {
        assert!(wait_until(secs(10), || over(id)));
    }
    let save = |folder, id: Option<&SessionId>| {
        let layout = Layout::new(id.cloned());
        assert!(
            reg.save_layout(folder, layout, None, true)
                .unwrap()
                .is_some()
        );
    };
    let kept = || ["zebra-17", "otter-29", "heron-31", "lemur-43"].map(|w| on_disk(&dir, w));
    save(&web, Some(&elsewhere));
    save(&shop, Some(&closed));
    assert_eq!(kept(), [true; 4]);
    save(&shop, None);
    assert_eq!(kept(), [false, true, true, true]);
    assert_eq!(reg.forget_workspace(&web).unwrap(), 0);
    assert_eq!(kept(), [false, false, true, true]);
    reg.stop(&runs).unwrap();

    // Nothing shows them after the service was gone.
    let after = registry(&dir, "after");
    after.mark_lost_from_previous_instances().unwrap();
    assert_eq!(kept(), [false; 4]);
}

/// A clock that the test moves.
struct ByHand(std::sync::atomic::AtomicI64);

impl weavr_session::Clock for ByHand {
    fn now_ms(&self) -> i64 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// The tool in a shell is noted without a word of its command line. For a moment without it the
/// computer may be shutting down, however many windows look; then the person has left it.
#[test]
fn a_tool_in_a_shell_is_noted_until_it_is_gone_for_certain() {
    use weavr_session::OpenTool;
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(ByHand(1_000.into()));
    let later = |ms| clock.0.fetch_add(ms, std::sync::atomic::Ordering::Relaxed);
    let reg = SessionRegistry::new(
        Store::open(&dir.path().join("weavr.db")).unwrap(),
        Arc::new(RandomIds),
        clock.clone(),
        "i".into(),
    );
    let id = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    let tool = |name: &str| OpenTool {
        provider: weavr_types::Provider::ClaudeCode,
        conversation: Some(name.to_owned()),
        folder: Some("C:/shop-api".into()),
        config: None,
        job: None,
    };
    assert_eq!(reg.open_tool(&id), None);
    for name in ["one", "two"] {
        reg.saw_tool(&id, Some(tool(name)), false);
        assert_eq!(reg.open_tool(&id), Some(tool(name)));
    }
    let had = reg.conversations(&id);
    assert_eq!(had.last.as_deref(), Some("two"));
    let other = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    let beside = reg.conversations(&other);
    assert_eq!(beside.others, ["one", "two"]);
    assert_eq!(beside.open, ["two"]);

    reg.saw_tool(&id, None, false);
    reg.saw_tool(&id, None, false);
    assert_eq!(reg.open_tool(&id), Some(tool("two")), "two windows");
    later(10_000);
    reg.saw_tool(&id, Some(tool("two")), false);
    reg.saw_tool(&id, None, false);
    later(4_000);
    reg.saw_tool(&id, None, false);
    assert_eq!(reg.open_tool(&id), Some(tool("two")), "it was back");
    later(1_000);
    reg.saw_tool(&id, None, false);
    assert_eq!(reg.open_tool(&id), None);
    assert!(reg.conversations(&other).open.is_empty());
    reg.saw_tool(&id, Some(tool("two")), false);
    reg.saw_tool(&id, None, true);
    assert_eq!(reg.open_tool(&id), None, "the sessions end now");

    reg.saw_tool(&id, Some(tool("two")), false);
    reg.terminate(&id).unwrap();
    assert_eq!(reg.open_tool(&id), None, "its owner ended it");
    assert_eq!(reg.conversations(&id).last.as_deref(), Some("two"));
    reg.terminate(&other).unwrap();
}

/// Everything is being stopped: the tool is still among the processes and says no longer which
/// conversation it has, because it is ending. That is no news (`adapter-13` L-4).
#[test]
fn a_known_conversation_is_not_replaced_by_none_while_the_tool_ends() {
    use weavr_session::OpenTool;
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(ByHand(1_000.into()));
    let later = |ms| clock.0.fetch_add(ms, std::sync::atomic::Ordering::Relaxed);
    let reg = SessionRegistry::new(
        Store::open(&dir.path().join("weavr.db")).unwrap(),
        Arc::new(RandomIds),
        clock.clone(),
        "i".into(),
    );
    let id = reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    let tool = |name: Option<&str>| OpenTool {
        provider: weavr_types::Provider::ClaudeCode,
        conversation: name.map(str::to_owned),
        folder: name.map(|_| "C:/shop-api".into()),
        config: None,
        job: None,
    };
    // It has not said anything yet.
    reg.saw_tool(&id, Some(tool(None)), false);
    assert_eq!(reg.open_tool(&id), Some(tool(None)));
    reg.saw_tool(&id, Some(tool(Some("one"))), false);
    for sure in [false, true] {
        reg.saw_tool(&id, Some(tool(None)), sure);
        assert_eq!(reg.open_tool(&id), Some(tool(Some("one"))), "{sure}");
    }
    // Another conversation is news at once.
    reg.saw_tool(&id, Some(tool(Some("two"))), false);
    assert_eq!(reg.open_tool(&id), Some(tool(Some("two"))));
    // One that runs on without saying it was started anew in the same shell.
    reg.saw_tool(&id, Some(tool(None)), false);
    later(5_000);
    reg.saw_tool(&id, Some(tool(None)), false);
    assert_eq!(reg.open_tool(&id), Some(tool(None)));
    reg.terminate(&id).unwrap();
}

/// A terminal its owner ended takes its tab along, whoever ended it (`session-10`, E-1).
#[test]
fn a_tab_without_any_terminal_goes_when_its_workspace_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let reg = registry(&dir, "i");
    let run = || reg.start(None, cmd_shell(), size80x24()).unwrap().id;
    let (first, closed, split, last) = (run(), run(), run(), run());
    let mut layout = Layout::new(Some(first.clone()));
    for id in [&closed, &split, &last] {
        let pane = layout.new_tab("x");
        layout.assign(pane, id.clone());
    }
    layout.active_tab = 2;
    let beside = layout.tabs[2].focus;
    layout
        .split(beside, weavr_session::SplitDir::SideBySide)
        .unwrap();
    layout.active_tab = 3;
    reg.save_layout(dir.path(), layout.clone(), None, true)
        .unwrap();
    reg.terminate(&closed).unwrap();

    let (_, opened) = reg.open_workspace(dir.path(), None, true).unwrap();
    assert_eq!(
        opened.sessions(),
        [first.clone(), split.clone(), last.clone()]
    );
    assert_eq!(opened.tabs.len(), 3);
    assert_eq!(opened.active_tab, 2, "the same tab is in front");
    assert_eq!(
        leaf_sessions(&opened).len(),
        4,
        "a split tab keeps its free pane"
    );
    for id in [&first, &split, &last] {
        reg.terminate(id).unwrap();
    }
    let (_, opened) = reg.open_workspace(dir.path(), None, true).unwrap();
    assert!(opened.tabs.is_empty());
}

/// `session-10`, H-1, H-3 and H-6.
#[test]
fn a_helper_stands_where_its_starter_does() {
    let dir = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let folder = dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (shop, web, docs) = (folder("shop-api"), folder("web-shop"), folder("docs"));
    let reg = registry(&dir, "before");
    let run = |cwd: &std::path::Path, by: Option<&SessionId>| {
        let mut spec = cmd_shell();
        spec.cwd = cwd.to_path_buf();
        reg.start_as(None, spec, None, size80x24(), by).unwrap()
    };
    let agent = run(&shop, None);
    let near = run(&shop, Some(&agent.id));
    let helper = run(&web, Some(&agent.id));
    let below = run(&docs, Some(&helper.id));
    assert_eq!((&agent.started_by, &agent.home), (&None, &None));
    assert_eq!(
        (&near.started_by, &near.home),
        (&Some(agent.id.clone()), &None)
    );
    assert_eq!(helper.started_by, Some(agent.id.clone()));
    assert_eq!(helper.home.as_deref(), Some(shop.as_path()));
    assert_eq!(helper.workspace, web, "what it works in is not hidden");
    assert_eq!(below.home.as_deref(), Some(shop.as_path()));

    // The starter goes on in a new session.
    let again = run(&shop, None);
    reg.goes_on_as(&agent.id, &again.id).unwrap();
    assert_eq!(
        reg.find(&helper.id).unwrap().started_by,
        Some(again.id.clone())
    );
    for id in [&agent.id, &near.id, &again.id] {
        reg.terminate(id).unwrap();
    }
    let left = reg.find(&helper.id).unwrap();
    assert_eq!(left.home.as_deref(), Some(shop.as_path()), "it stays there");
    let layout = Layout::new(Some(helper.id.clone()));
    reg.save_layout(&shop, layout.clone(), None, true).unwrap();
    assert_eq!(reg.forget_workspace(&shop).unwrap(), 2);

    // Also for a later service.
    reg.stop(&helper.id).unwrap();
    let after = registry(&dir, "after");
    let (told, _) = after.remembered(&helper.id).unwrap();
    assert_eq!(told.started_by, Some(again.id));
    assert_eq!(told.home.as_deref(), Some(shop.as_path()));
    reg.terminate(&below.id).unwrap();
}
