//! What a browser lists (`remote-1` §3.8 and `remote-3`, `state`), made from what the service
//! knows. Only the fields of the contract: nothing else about a session or an agent goes out.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use weavr_adapter::{Child, Kind, plain_text};
use weavr_protocol::remote::{
    AgentState, MAX_CONTROL_DOWN, MAX_WORK, MAX_WORK_NAME, PaneState, ServerState, SessionState,
    SplitWay, StateBody, TabState, WorkKind, WorkState, WorkspaceState,
};
use weavr_session::{Layout, PaneNode, SessionInfo, SplitDir, workspace_key};

use super::work;

const MAX_WORKSPACES: usize = 200;
const MAX_SESSIONS: usize = 500;

/// What runs in a session.
#[derive(Debug, Clone, Default)]
pub struct Inside {
    pub agent: Option<AgentState>,
    /// What the agent runs in the background; `None` where that cannot be told.
    pub background: Option<Vec<Child>>,
    /// The key of the icon that its program has here.
    pub icon: Option<String>,
    /// The agent is a chat.
    pub chat: bool,
}

/// `workspaces` last used first, with the place its owner gave it; `sessions` the running ones,
/// each with what is in it.
pub fn body(
    workspaces: Vec<(PathBuf, Layout, Option<u32>)>,
    sessions: Vec<(SessionInfo, Inside)>,
) -> StateBody {
    let truncated = workspaces.len() > MAX_WORKSPACES || sessions.len() > MAX_SESSIONS;
    let running: HashSet<&str> = sessions.iter().map(|(s, _)| s.id.as_str()).collect();
    let mut keys = HashMap::new();
    let workspaces = workspaces
        .into_iter()
        .take(MAX_WORKSPACES)
        .map(|(path, layout, place)| {
            let shown = path.to_string_lossy().into_owned();
            keys.insert(workspace_key(&path), shown.clone());
            let folder = path.file_name().map(|n| n.to_string_lossy().into_owned());
            WorkspaceState {
                name: layout.title.or(folder).unwrap_or_else(|| shown.clone()),
                path: shown,
                active_tab: u32::try_from(layout.active_tab).unwrap_or(0),
                place,
                tabs: layout
                    .tabs
                    .into_iter()
                    .map(|tab| TabState {
                        name: tab.name,
                        title: tab.title,
                        root: pane(&tab.root, &running),
                    })
                    .collect(),
            }
        })
        .collect();
    let path_of = |folder: &Path| keys.get(&workspace_key(folder)).cloned();
    let sessions = &sessions[..sessions.len().min(MAX_SESSIONS)];
    let listed: HashSet<&str> = sessions.iter().map(|(s, _)| s.id.as_str()).collect();
    let sessions = sessions
        .iter()
        .map(|(info, inside)| {
            let workspace = path_of(&info.workspace);
            let home = info.home.as_deref().and_then(path_of);
            let starter = info.started_by.as_ref().map(ToString::to_string);
            let work = inside.background.as_deref();
            SessionState {
                id: info.id.to_string(),
                name: info.alias.to_string(),
                home: home.filter(|home| workspace.as_ref() != Some(home)),
                workspace,
                started_at: weavr_types::iso8601_utc(info.started_at_ms),
                agent: inside.agent.clone(),
                started_by: starter.filter(|id| listed.contains(id.as_str())),
                background: work.map(|work| {
                    let first = work.iter().take(MAX_WORK);
                    first.map(|child| piece(child, &listed)).collect()
                }),
                background_more: work.and_then(|work| number(work.len().checked_sub(MAX_WORK)?)),
                icon: inside.icon.clone(),
                chat: inside.chat,
            }
        })
        .collect();
    let body = StateBody {
        workspaces,
        sessions,
        truncated,
        servers: Vec::new(),
    };
    fit(body, MAX_CONTROL_DOWN)
}

/// Adds the servers as far as there is room beside what is here; of each, and of those, the first.
pub fn with_servers(mut body: StateBody, servers: Vec<ServerState>) -> StateBody {
    add_servers(&mut body, servers, MAX_CONTROL_DOWN);
    body
}

fn add_servers(body: &mut StateBody, servers: Vec<ServerState>, most: usize) {
    body.servers = servers;
    while length(body).saturating_add(TYPE) > most {
        body.truncated = true;
        let longest = body.servers.iter_mut().max_by_key(|one| one.sessions.len());
        if longest.and_then(|one| one.sessions.pop()).is_none() && body.servers.pop().is_none() {
            return;
        }
    }
}

/// So many, if there are any.
fn number(many: usize) -> Option<u32> {
    u32::try_from(many).ok().filter(|many| *many > 0)
}

/// Field by field: what a subagent does now changes all the time and stays here (`remote-3` C-4).
fn piece(child: &Child, listed: &HashSet<&str>) -> WorkState {
    let waits_for = child.waits_for.clone();
    WorkState {
        kind: kind(child.kind),
        name: child.name.as_deref().and_then(title),
        id: child.id.clone().filter(|id| work::is_id(id)),
        waits_for: waits_for.filter(|id| listed.contains(id.as_str())),
    }
}

pub(super) fn kind(kind: Kind) -> WorkKind {
    match kind {
        Kind::Subagent => WorkKind::Subagent,
        Kind::Shell => WorkKind::Shell,
        Kind::Monitor => WorkKind::Monitor,
        Kind::Task => WorkKind::Task,
    }
}

/// A title on one row, without what cannot be seen (`remote-3` P-3). Programs write titles, and
/// here they leave the computer.
pub(super) fn title(text: &str) -> Option<String> {
    let text = plain_text(text).replace('\t', " ");
    let row = text.trim().lines().next()?.trim_end();
    let row: String = row.chars().take(MAX_WORK_NAME).collect();
    (!row.is_empty()).then_some(row)
}

/// What a teammate gets of it (`remote-2` R-5): the terminal that is shared, and not the folder
/// it is in.
pub fn alone(all: StateBody, session_id: &str) -> StateBody {
    let one = all.sessions.into_iter().find(|s| s.id == session_id);
    let one = one.map(|session| {
        // Each field by its name: a new one is left out until somebody decides about it.
        let SessionState {
            id,
            name,
            workspace: _,
            started_at,
            agent,
            // `remote-3` P-1: only for the owner's own browser.
            started_by: _,
            home: _,
            background: _,
            background_more: _,
            icon: _,
            chat: _,
        } = session;
        SessionState {
            id,
            name,
            workspace: None,
            started_at,
            agent,
            started_by: None,
            home: None,
            background: None,
            background_more: None,
            icon: None,
            chat: false,
        }
    });
    StateBody {
        workspaces: Vec::new(),
        sessions: one.into_iter().collect(),
        truncated: false,
        // Nobody else is told of them.
        servers: Vec::new(),
    }
}

fn pane(node: &PaneNode, running: &HashSet<&str>) -> PaneState {
    match node {
        PaneNode::Leaf { pane, session } => PaneState::Pane {
            pane: pane.0,
            session_id: session
                .as_ref()
                .filter(|id| running.contains(id.as_str()))
                .map(ToString::to_string),
        },
        PaneNode::Split {
            dir,
            ratio_permille,
            first,
            second,
        } => PaneState::Split {
            split: match dir {
                SplitDir::SideBySide => SplitWay::Columns,
                SplitDir::Stacked => SplitWay::Rows,
            },
            ratio: *ratio_permille,
            first: Box::new(pane(first, running)),
            second: Box::new(pane(second, running)),
        },
    }
}

/// Leaves out what does not fit in one message: background work and icons first (`remote-3` C-3,
/// C-8), then the workspaces used longest ago, and if that is not enough the sessions started last.
fn fit(mut body: StateBody, most: usize) -> StateBody {
    lighten(&mut body, most, |session| {
        // Its owner still learns how much runs.
        let left_out = session.background.as_mut().map_or(0, |work| {
            let left_out = work.len();
            work.clear();
            left_out
        });
        let before = session.background_more.unwrap_or(0) as usize;
        session.background_more = number(before + left_out);
    });
    lighten(&mut body, most, |session| {
        (session.background, session.background_more) = (None, None);
        session.icon = None;
    });
    loop {
        let over = length(&body).saturating_add(TYPE).saturating_sub(most);
        if over == 0 {
            return body;
        }
        body.truncated = true;
        let mut freed = 0;
        while freed < over {
            freed += match (body.workspaces.pop(), body.sessions.is_empty()) {
                (Some(left_out), _) => {
                    for session in &mut body.sessions {
                        let not_there = |path: &mut String| *path == left_out.path;
                        session.workspace.take_if(not_there);
                        session.home.take_if(not_there);
                    }
                    length(&left_out)
                }
                (None, false) => body.sessions.pop().map_or(0, |left_out| {
                    for session in &mut body.sessions {
                        session.started_by.take_if(|id| *id == left_out.id);
                    }
                    length(&left_out)
                }),
                (None, true) => return body,
            };
        }
    }
}

/// Takes from the sessions with `less`, from the last one on, until the message fits.
fn lighten(body: &mut StateBody, most: usize, less: impl Fn(&mut SessionState)) {
    let mut over = length(body).saturating_add(TYPE).saturating_sub(most);
    for session in body.sessions.iter_mut().rev() {
        if over == 0 {
            return;
        }
        let before = length(session);
        less(session);
        let freed = before.saturating_sub(length(session));
        over = over.saturating_sub(freed);
        body.truncated |= freed > 0;
    }
}

/// What the message's `type` adds to its body.
const TYPE: usize = r#""type":"state","#.len();

pub(super) fn length(part: &impl Serialize) -> usize {
    serde_json::to_vec(part).map_or(usize::MAX, |json| json.len())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::Path;

    use serde_json::json;
    use weavr_protocol::remote::{AgentStage, ServerSessionState, ToBrowser};
    use weavr_session::{Alias, SessionId};

    use super::*;

    fn body(
        workspaces: Vec<(PathBuf, Layout)>,
        sessions: Vec<(SessionInfo, Option<AgentState>)>,
    ) -> StateBody {
        let inside = |agent| Inside {
            agent,
            ..Inside::default()
        };
        let sessions = sessions.into_iter().map(|(s, agent)| (s, inside(agent)));
        with_work(workspaces, sessions.collect())
    }

    fn with_work(
        workspaces: Vec<(PathBuf, Layout)>,
        sessions: Vec<(SessionInfo, Inside)>,
    ) -> StateBody {
        let workspaces = workspaces.into_iter().map(|(p, l)| (p, l, None));
        super::body(workspaces.collect(), sessions)
    }

    /// An idle agent that left this running.
    fn leaves(work: Vec<Child>) -> Inside {
        let agent = AgentState {
            name: "example-agent".into(),
            stage: Some(AgentStage::Idle),
        };
        Inside {
            agent: Some(agent),
            background: Some(work),
            icon: Some("0c".repeat(16)),
            chat: false,
        }
    }

    fn shell(name: &str) -> Child {
        Child::new(Kind::Shell, Some(name.into()))
    }

    fn session(digit: char, name: &str, workspace: &Path) -> SessionInfo {
        SessionInfo {
            id: SessionId::parse(&format!("ses_{}", digit.to_string().repeat(32))).unwrap(),
            alias: Alias::new(name).unwrap(),
            workspace: workspace.to_path_buf(),
            state: weavr_session::SessionState::Running,
            started_at_ms: 1_798_795_800_000,
            ended_at_ms: None,
            exit_code: None,
            description: None,
            started_by: None,
            home: None,
        }
    }

    fn sent(body: StateBody) -> serde_json::Value {
        serde_json::to_value(ToBrowser::State(body)).unwrap()
    }

    #[test]
    fn ac_13_the_state_shows_layout_sessions_and_agents() {
        let shop = PathBuf::from("/projeler/magaza");
        let (a, b) = (
            session('a', "asistan-1", &shop),
            session('b', "kabuk", Path::new("/tmp")),
        );
        let mut layout = Layout::new(Some(a.id.clone()));
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::SideBySide).unwrap();
        let gone = SessionId::parse(&format!("ses_{}", "c".repeat(32))).unwrap();
        let mut stored = serde_json::to_value(&layout).unwrap();
        stored["tabs"][0]["title"] = json!("frontend");
        stored["tabs"][0]["root"]["Split"]["ratio_permille"] = json!(600);
        stored["tabs"][0]["root"]["Split"]["second"]["Leaf"]["session"] = json!(gone);
        let layout: Layout = serde_json::from_value(stored).unwrap();
        let agent = AgentState {
            name: "ornek-ajan".into(),
            stage: Some(AgentStage::Waiting),
        };
        let state = body(
            vec![(shop, layout)],
            vec![(a.clone(), Some(agent)), (b.clone(), None)],
        );
        assert_eq!(
            sent(state),
            json!({
                "type": "state",
                "workspaces": [{
                    "path": "/projeler/magaza",
                    "name": "magaza",
                    "active_tab": 0,
                    "tabs": [{
                        "name": "1",
                        "title": "frontend",
                        "root": {
                            "split": "columns",
                            "ratio": 600,
                            "first": {"pane": first.0, "session_id": a.id},
                            // A session that ended is an empty pane.
                            "second": {"pane": second.0, "session_id": null},
                        },
                    }],
                }],
                "sessions": [
                    {
                        "id": a.id,
                        "name": "asistan-1",
                        "workspace": "/projeler/magaza",
                        "started_at": "2027-01-01T09:30:00Z",
                        "agent": {"name": "ornek-ajan", "stage": "waiting"},
                    },
                    {
                        "id": b.id,
                        "name": "kabuk",
                        "workspace": null,
                        "started_at": "2027-01-01T09:30:00Z",
                        "agent": null,
                    },
                ],
                "truncated": false,
            })
        );
    }

    /// `session-11` AC-11: that a tab is pinned leaves the computer neither to a teammate nor, for
    /// now, to a browser of the owner.
    #[test]
    fn ac_11_a_pin_is_told_to_nobody() {
        let shop = PathBuf::from("/projeler/magaza");
        let a = session('a', "server", &shop);
        let said = |pinned: bool| {
            let mut layout = Layout::new(Some(a.id.clone()));
            let pane = layout.active().unwrap().focus;
            assert_eq!(layout.pin_tab(pane, pinned), pinned);
            let all = body(vec![(shop.clone(), layout)], vec![(a.clone(), None)]);
            (sent(all.clone()), sent(alone(all, a.id.as_str())))
        };
        assert_eq!(said(true), said(false));
        assert!(!said(true).1.to_string().contains("magaza"));
    }

    /// Whoever runs a program decides when it ends. That must not move anything in the list: a
    /// browser would otherwise show, and type into, another terminal in its place.
    #[test]
    fn an_ended_session_leaves_an_empty_pane_and_moves_nothing() {
        let work = PathBuf::from("/is/weavr");
        let all = ['a', 'b', 'c'].map(|d| session(d, "x", &work));
        let mut layout = Layout::new(Some(all[0].id.clone()));
        for s in &all[1..] {
            let pane = layout.new_tab("sekme");
            layout.assign(pane, s.id.clone());
        }
        layout.active_tab = 1;
        let list = |left: &[&SessionInfo]| {
            let sessions = left.iter().map(|s| ((*s).clone(), None)).collect();
            sent(body(vec![(work.clone(), layout.clone())], sessions))
        };
        let before = list(&[&all[0], &all[1], &all[2]]);
        let after = list(&[&all[0], &all[2]]);
        let mut expected = before.clone();
        expected["sessions"].as_array_mut().unwrap().remove(1);
        let pane = expected["workspaces"][0]["tabs"][1]["root"].as_object_mut();
        let shown = pane.unwrap().insert("session_id".into(), json!(null));
        assert_eq!(shown, Some(json!(all[1].id.to_string())));
        assert_eq!(after, expected);
        assert_eq!(after["workspaces"][0]["active_tab"], 1);
    }

    #[test]
    fn a_workspace_is_called_by_its_title_or_its_folder() {
        let mut named = Layout::new(None);
        named.title = Some("Mağaza".into());
        let state = body(
            vec![
                (PathBuf::from("/is/site"), named),
                (PathBuf::from("/is/site2"), Layout::new(None)),
            ],
            vec![],
        );
        let names: Vec<_> = state.workspaces.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Mağaza", "site2"]);
    }

    /// `session-8`: a browser can show the owner's order, and still knows what was used last.
    #[test]
    fn the_place_the_owner_gave_goes_along() {
        let used = [("/is/top", Some(1)), ("/is/ada", None)];
        let used = used.map(|(p, place)| (PathBuf::from(p), Layout::new(None), place));
        let said = serde_json::to_value(super::body(used.to_vec(), vec![])).unwrap();
        assert_eq!(said["workspaces"][0]["place"], 1);
        assert_eq!(said["workspaces"][1]["path"], "/is/ada");
        assert!(said["workspaces"][1].get("place").is_none());
    }

    #[test]
    fn what_does_not_fit_is_left_out_and_said() {
        let many = |n: usize| -> Vec<(PathBuf, Layout)> {
            (0..n)
                .map(|i| (PathBuf::from(format!("/is/{i}")), Layout::new(None)))
                .collect()
        };
        assert!(!body(many(MAX_WORKSPACES), vec![]).truncated);
        let state = body(many(MAX_WORKSPACES + 1), vec![]);
        assert!(state.truncated);
        assert_eq!(state.workspaces.len(), MAX_WORKSPACES);
        assert_eq!(state.workspaces[0].path, "/is/0", "the last used stay");
        let one = (session('a', "x", Path::new("/is/0")), None);
        let state = body(many(1), vec![one.clone(); MAX_SESSIONS + 1]);
        assert_eq!(
            (state.sessions.len(), state.truncated),
            (MAX_SESSIONS, true)
        );

        // Long paths: the message itself has a limit.
        let long: Vec<_> = (0..MAX_WORKSPACES)
            .map(|i| {
                let path = format!("/{i}/{}", "ş".repeat(1500));
                (PathBuf::from(path), Layout::new(None))
            })
            .collect();
        let last = (session('b', "y", &long[MAX_WORKSPACES - 1].0), None);
        let state = body(long, vec![one, last]);
        assert!(state.truncated && state.workspaces.len() > 10);
        assert_eq!(state.sessions.len(), 2);
        assert_eq!(
            state.sessions[1].workspace, None,
            "its workspace is not listed"
        );
        let length = |s: &StateBody| {
            serde_json::to_vec(&ToBrowser::State(s.clone()))
                .unwrap()
                .len()
        };
        assert!(length(&state) <= MAX_CONTROL_DOWN);
        // Down to nothing if it must be.
        let none = fit(state.clone(), 80);
        assert!(none.sessions.is_empty() && none.workspaces.is_empty());
        for most in [1_000, 10_000, 100_000] {
            assert!(length(&fit(state.clone(), most)) <= most, "{most}");
        }
    }

    /// `remote-3` AC-12: from what the service knows to the example both sides read.
    #[test]
    fn ac_12_helpers_and_background_work_are_told_as_in_the_example() {
        let [shop, docs] = ["C:\\projects\\shop", "C:\\projects\\docs"].map(PathBuf::from);
        let example: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../crates/protocol/contract/remote-3/messages.json"
        ))
        .unwrap();
        let example = &example["to_browser"][0];
        let id = |n: usize| {
            let id = example["sessions"][n]["id"].as_str().unwrap();
            SessionId::parse(id).unwrap()
        };
        let mut starter = session('a', "frontend", &shop);
        let mut helper = session('b', "review-1", &docs);
        (starter.id, helper.id) = (id(0), id(1));
        helper.started_at_ms += 60_000;
        (helper.started_by, helper.home) = (Some(id(0)), Some(shop.clone()));
        let mut asks = Child::new(Kind::Subagent, Some("Check the cart".into()));
        asks.id = Some("conv-1/task_2".into());
        // It changes every few seconds, and the state is always sent whole (C-4).
        asks.doing = Some("Read: cart.rs".into());
        let mut build = shell("npm run build");
        build.id = Some("b1".into());
        let mut watches = Child::new(Kind::Monitor, Some("Errors in the log".into()));
        // The page could not ask for it.
        watches.id = Some("not an id".into());
        let mut waits = shell("Wait for review-1");
        waits.id = Some("b2".into());
        waits.waits_for = Some(id(1).to_string());
        let work = vec![asks, build, watches, waits, Child::new(Kind::Task, None)];
        let mut works = leaves(vec![]);
        works.agent.as_mut().unwrap().stage = Some(AgentStage::Working);
        works.icon = None;
        let mut idle = leaves(work);
        idle.icon = example["sessions"][0]["icon"].as_str().map(String::from);
        let layout = Layout::new(Some(id(0)));
        let sessions = vec![(starter, idle), (helper, works)];
        let said = sent(with_work(vec![(shop, layout.clone())], sessions.clone()));
        for (n, session) in example["sessions"].as_array().unwrap()[..2]
            .iter()
            .enumerate()
        {
            let mut told = session.clone();
            told.as_object_mut().unwrap().remove("background_more");
            if n == 1 {
                // The workspace of its own folder is not in this list.
                told["workspace"] = json!(null);
            }
            assert_eq!(said["sessions"][n], told);
        }

        // The home is told only where it is another one that is listed.
        let homes = |listed: &[&Path]| {
            let listed = listed.iter().map(|p| (p.to_path_buf(), layout.clone()));
            let mut sessions = sessions.clone();
            sessions[0].0.home = Some(sessions[0].0.workspace.clone());
            let said = with_work(listed.collect(), sessions);
            said.sessions
                .into_iter()
                .map(|s| s.home)
                .collect::<Vec<_>>()
        };
        let [shop, docs] = [&sessions[0].0.workspace, &sessions[1].0.workspace];
        let there = Some(shop.to_string_lossy().into_owned());
        assert_eq!(homes(&[shop, docs]), [None, there]);
        assert_eq!(homes(&[docs]), [None, None]);
    }

    /// `remote-3` AC-1: the page may rely on it that whoever is named is in the list.
    #[test]
    fn a_session_that_is_not_listed_is_not_named() {
        let work = PathBuf::from("/is/shop");
        let gone = session('9', "gone", &work).id;
        let mut helper = session('b', "review-1", &work);
        helper.started_by = Some(gone.clone());
        let mut waits = shell("Wait for gone");
        waits.waits_for = Some(gone.to_string());
        let state = with_work(vec![], vec![(helper, leaves(vec![waits]))]);
        let told = &state.sessions[0];
        assert_eq!(told.started_by, None);
        assert_eq!(told.background.as_ref().unwrap()[0].waits_for, None);
    }

    /// `remote-3` AC-8: at the limit and one above.
    #[test]
    fn twenty_pieces_are_told_and_the_others_counted() {
        for (runs, told, more) in [(0, 0, None), (20, 20, None), (21, 20, Some(1))] {
            let work = (0..runs).map(|n| shell(&format!("job {n}"))).collect();
            let state = with_work(
                vec![],
                vec![(session('a', "x", Path::new("/is")), leaves(work))],
            );
            let said = &state.sessions[0];
            assert_eq!(said.background.as_ref().unwrap().len(), told);
            assert_eq!(said.background_more, more);
            assert!(!state.truncated);
        }
        let agent = session('a', "x", Path::new("/is"));
        let state = with_work(vec![], vec![(agent, Inside::default())]);
        assert_eq!(state.sessions[0].background, None, "it cannot be told");
    }

    /// `remote-3` AC-7, AC-8: whatever a program calls its work.
    #[test]
    fn a_title_is_one_plain_row_of_80_characters() {
        let colours = "\u{1b}[31mBuild\u{1b}[0m\t\u{202e}the\u{200b} shop\u{7}\r\nand more";
        assert_eq!(title(colours).as_deref(), Some("Build the shop"));
        let link = "\u{1b}]8;;https://shop.example\u{7}Deploy\u{1b}]8;;\u{7}";
        assert_eq!(title(link).as_deref(), Some("Deploy"));
        let markup = "<img src=x onerror=alert(1)>";
        assert_eq!(title(markup).as_deref(), Some(markup), "it is text");
        assert_eq!(title(" \u{1b}[0m\u{200b} "), None);
        for (long, kept) in [(80, 80), (81, 80)] {
            assert_eq!(title(&"ş".repeat(long)).unwrap().chars().count(), kept);
        }
    }

    /// `remote-3` C-3, AC-8.
    #[test]
    fn background_work_goes_before_any_workspace_or_terminal() {
        let work = PathBuf::from("/is/shop");
        let many = || {
            (0..20)
                .map(|n| shell(&format!("{n} {}", "ş".repeat(70))))
                .collect()
        };
        let sessions: Vec<_> = (0..MAX_SESSIONS)
            .map(|_| (session('a', "x", &work), leaves(many())))
            .collect();
        let state = with_work(vec![(work.clone(), Layout::new(None))], sessions);
        let length = |s: &StateBody| {
            let message = ToBrowser::State(s.clone());
            serde_json::to_vec(&message).unwrap().len()
        };
        assert!(length(&state) <= MAX_CONTROL_DOWN);
        assert!(state.truncated);
        let there = (state.workspaces.len(), state.sessions.len());
        assert_eq!(there, (1, MAX_SESSIONS));
        // Those further up keep theirs, and of the others is said how many there are.
        let first = &state.sessions[0];
        assert_eq!(first.background.as_ref().unwrap().len(), 20);
        let last = &state.sessions[MAX_SESSIONS - 1];
        assert_eq!(last.background.as_deref(), Some(&[][..]));
        assert_eq!(last.background_more, Some(20));

        // The numbers go too before anything else does, and nothing more than has to.
        let bare = |s: &StateBody| {
            let mut bare = s.clone();
            for session in &mut bare.sessions {
                (session.background, session.background_more) = (None, None);
                session.icon = None;
            }
            bare
        };
        let least = length(&bare(&state));
        for (most, whole) in [(least, true), (least - 1, false)] {
            let state = fit(state.clone(), most);
            assert!(length(&state) <= most);
            assert_eq!(state.sessions.len(), MAX_SESSIONS);
            assert_eq!(state.workspaces.len(), usize::from(whole), "{most}");
        }
    }

    /// What is left out is not named by what stays.
    #[test]
    fn a_state_that_is_cut_names_nothing_that_is_not_in_it() {
        let [shop, docs] = ["/is/shop", "/is/docs"].map(PathBuf::from);
        let starter = session('a', "x", &docs);
        let mut helper = session('b', "y", &docs);
        (helper.started_by, helper.home) = (Some(starter.id.clone()), Some(shop.clone()));
        let sessions = vec![(helper, Inside::default()), (starter, Inside::default())];
        let state = with_work(vec![(shop, Layout::new(None))], sessions);
        assert!(state.sessions[0].home.is_some() && state.sessions[0].started_by.is_some());
        let whole = |s: &StateBody| s.sessions.len();
        let mut most = 1_000;
        let mut seen = HashSet::new();
        while most > 100 {
            let state = fit(state.clone(), most);
            seen.insert((state.workspaces.len(), whole(&state)));
            for session in &state.sessions {
                assert!(session.home.is_none() || !state.workspaces.is_empty());
                assert!(session.started_by.is_none() || whole(&state) == 2);
            }
            most -= 10;
        }
        for cut in [(1, 2), (0, 2), (0, 1), (0, 0)] {
            assert!(seen.contains(&cut), "{cut:?}");
        }
    }

    /// `session-21`: servers take only the room that is left, and a teammate hears of none.
    #[test]
    fn servers_stand_beside_what_is_here() {
        let one = |n: usize| ServerSessionState {
            id: format!("ses_{n:032x}"),
            name: format!("iş-{n}"),
            workspace: "mağaza".into(),
            agent: None,
            shown_by: None,
        };
        let server = |many: usize| ServerState {
            name: "web".into(),
            here: true,
            trouble: None,
            sessions: (0..many).map(one).collect(),
        };
        let few = with_servers(StateBody::default(), vec![server(2)]);
        assert_eq!((few.servers[0].sessions.len(), few.truncated), (2, false));
        assert!(alone(few, "ses_1").servers.is_empty());
        let mut body = StateBody::default();
        add_servers(&mut body, vec![server(50), server(3)], 2_000);
        let kept: Vec<usize> = body.servers.iter().map(|one| one.sessions.len()).collect();
        assert!(
            body.truncated && kept[1] == 3 && (4..50).contains(&kept[0]),
            "{kept:?}"
        );
        assert!(length(&body) + TYPE <= 2_000);
    }
}
