//! What a browser lists (`remote-1` §3.8, `state`), made from what the service knows. Only the
//! fields of the contract: nothing else about a session or an agent goes out.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;
use weavr_protocol::remote::{
    AgentState, MAX_CONTROL_DOWN, PaneState, SessionState, SplitWay, StateBody, TabState,
    WorkspaceState,
};
use weavr_session::{Layout, PaneNode, SessionInfo, SplitDir, workspace_key};

const MAX_WORKSPACES: usize = 200;
const MAX_SESSIONS: usize = 500;

/// `workspaces` last used first, with the place its owner gave it; `sessions` the running ones,
/// each with its agent.
pub fn body(
    workspaces: Vec<(PathBuf, Layout, Option<u32>)>,
    sessions: Vec<(SessionInfo, Option<AgentState>)>,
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
    let sessions = sessions
        .iter()
        .take(MAX_SESSIONS)
        .map(|(info, agent)| SessionState {
            id: info.id.to_string(),
            name: info.alias.to_string(),
            workspace: keys.get(&workspace_key(&info.workspace)).cloned(),
            started_at: weavr_types::iso8601_utc(info.started_at_ms),
            agent: agent.clone(),
        })
        .collect();
    let body = StateBody {
        workspaces,
        sessions,
        truncated,
    };
    fit(body, MAX_CONTROL_DOWN)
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
        } = session;
        SessionState {
            id,
            name,
            workspace: None,
            started_at,
            agent,
        }
    });
    StateBody {
        workspaces: Vec::new(),
        sessions: one.into_iter().collect(),
        truncated: false,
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

/// Leaves out what does not fit in one message: the workspaces used longest ago, and if that
/// is not enough the sessions started last.
fn fit(mut body: StateBody, most: usize) -> StateBody {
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
                    let at = |s: &&mut SessionState| s.workspace.as_ref() == Some(&left_out.path);
                    for session in body.sessions.iter_mut().filter(at) {
                        session.workspace = None;
                    }
                    length(&left_out)
                }
                (None, false) => body.sessions.pop().map_or(0, |s| length(&s)),
                (None, true) => return body,
            };
        }
    }
}

/// What the message's `type` adds to its body.
const TYPE: usize = r#""type":"state","#.len();

fn length(part: &impl Serialize) -> usize {
    serde_json::to_vec(part).map_or(usize::MAX, |json| json.len())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::Path;

    use serde_json::json;
    use weavr_protocol::remote::{AgentStage, ToBrowser};
    use weavr_session::{Alias, SessionId};

    use super::*;

    fn body(
        workspaces: Vec<(PathBuf, Layout)>,
        sessions: Vec<(SessionInfo, Option<AgentState>)>,
    ) -> StateBody {
        let workspaces = workspaces.into_iter().map(|(p, l)| (p, l, None));
        super::body(workspaces.collect(), sessions)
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
}
