//! State of the terminal interface: layout, session screens and what keys do (K-9).
//! No terminal and no I/O here; the caller carries out the returned effects.

use std::collections::HashMap;
use std::num::NonZeroU16;
use std::path::PathBuf;

use ratatui::layout::Rect;
use weavr_session::{Direction, Layout, PaneId, PaneNode, SessionId, SplitDir, pane_rects};

use super::keys::{KeyInput, KeyParser, TuiCommand};

/// Width of the left column with the workspace and its tabs.
pub const SIDEBAR_WIDTH: u16 = 22;
/// Cells a pane's resize key moves the split by, in per mille.
pub const GROW_STEP: i16 = 50;

/// A session shown in a pane.
pub struct PaneSession {
    pub alias: String,
    pub parser: vt100::Parser,
    /// `Some(code)` once the process ended.
    pub ended: Option<Option<i32>>,
}

/// What the interface asks its caller to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Input {
        session: SessionId,
        bytes: Vec<u8>,
    },
    /// Start the default shell in the workspace folder and show it in `pane`.
    StartShell {
        pane: PaneId,
    },
    Terminate {
        session: SessionId,
    },
    Resize {
        session: SessionId,
        cols: u16,
        rows: u16,
    },
    SaveLayout,
    Quit,
}

pub struct App {
    pub workspace: PathBuf,
    pub layout: Layout,
    pub sessions: HashMap<SessionId, PaneSession>,
    /// Aliases of sessions lost when the service stopped unexpectedly (shown as a banner).
    pub lost: Vec<String>,
    pub help: bool,
    pub confirm_terminate: Option<SessionId>,
    keys: KeyParser,
    sizes: HashMap<SessionId, (u16, u16)>,
}

pub(crate) fn nonzero(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

/// Where the panes go inside the whole terminal `area`.
pub fn panes_area(area: Rect, banner: bool) -> Rect {
    let sidebar = if area.width >= SIDEBAR_WIDTH + 20 {
        SIDEBAR_WIDTH
    } else {
        0
    };
    let top = u16::from(banner);
    Rect {
        x: area.x + sidebar,
        y: area.y + top,
        width: area.width - sidebar,
        height: area.height.saturating_sub(1 + top),
    }
}

/// The same rectangle in the layout model's type.
pub(crate) fn model_rect(r: Rect) -> weavr_session::Rect {
    weavr_session::Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

pub(crate) fn view_rect(r: weavr_session::Rect) -> Rect {
    Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

fn leaf_session(node: &PaneNode, target: PaneId) -> Option<Option<&SessionId>> {
    match node {
        PaneNode::Leaf { pane, session } => (*pane == target).then_some(session.as_ref()),
        PaneNode::Split { first, second, .. } => {
            leaf_session(first, target).or_else(|| leaf_session(second, target))
        }
    }
}

fn collect_sessions<'a>(node: &'a PaneNode, out: &mut Vec<&'a SessionId>) {
    match node {
        PaneNode::Leaf { session, .. } => out.extend(session.iter()),
        PaneNode::Split { first, second, .. } => {
            collect_sessions(first, out);
            collect_sessions(second, out);
        }
    }
}

impl App {
    pub fn new(workspace: PathBuf, layout: Layout, lost: Vec<String>) -> App {
        App {
            workspace,
            layout,
            sessions: HashMap::new(),
            lost,
            help: false,
            confirm_terminate: None,
            keys: KeyParser::default(),
            sizes: HashMap::new(),
        }
    }

    pub fn add_session(&mut self, id: SessionId, alias: String, cols: u16, rows: u16) {
        let parser = vt100::Parser::new(nonzero(rows), nonzero(cols), 1000);
        self.sessions.insert(
            id,
            PaneSession {
                alias,
                parser,
                ended: None,
            },
        );
    }

    /// Puts a newly started session in `pane`.
    pub fn assign(&mut self, pane: PaneId, id: SessionId, alias: String, cols: u16, rows: u16) {
        self.layout.assign(pane, id.clone());
        self.add_session(id, alias, cols, rows);
    }

    pub fn on_snapshot(&mut self, id: &SessionId, bytes: &[u8]) {
        if let Some(session) = self.sessions.get_mut(id) {
            let (rows, cols) = session.parser.screen().size();
            session.parser = vt100::Parser::new(rows, cols, 1000);
            session.parser.process(bytes);
        }
    }

    pub fn on_output(&mut self, id: &SessionId, bytes: &[u8]) {
        if let Some(session) = self.sessions.get_mut(id) {
            session.parser.process(bytes);
        }
    }

    pub fn on_ended(&mut self, id: &SessionId, code: Option<i32>) {
        if let Some(session) = self.sessions.get_mut(id) {
            session.ended = Some(code);
        }
    }

    /// Running sessions shown in the workspace's panes.
    pub fn running_count(&self) -> usize {
        let mut shown = Vec::new();
        for tab in &self.layout.tabs {
            collect_sessions(&tab.root, &mut shown);
        }
        shown
            .iter()
            .filter(|id| self.sessions.get(**id).is_some_and(|s| s.ended.is_none()))
            .count()
    }

    fn running_session_in_focus(&self) -> Option<SessionId> {
        let id = self.session_in(self.focused_pane()?)?;
        self.sessions
            .get(id)
            .filter(|s| s.ended.is_none())
            .map(|_| id.clone())
    }

    pub fn focused_pane(&self) -> Option<PaneId> {
        self.layout.active().map(|t| t.focus)
    }

    pub fn session_in(&self, pane: PaneId) -> Option<&SessionId> {
        self.layout
            .tabs
            .iter()
            .find_map(|t| leaf_session(&t.root, pane))
            .flatten()
    }

    /// Handles keyboard bytes; `area` is the whole terminal.
    pub fn on_keys(&mut self, bytes: &[u8], area: Rect) -> Vec<Effect> {
        if self.help {
            self.help = false;
            return Vec::new();
        }
        if let Some(id) = self.confirm_terminate.take() {
            let yes = matches!(bytes.first(), Some(b'y' | b'Y' | b'e' | b'E'));
            return if yes {
                vec![Effect::Terminate { session: id }]
            } else {
                Vec::new()
            };
        }
        let mut effects = Vec::new();
        for input in self.keys.feed(bytes) {
            match input {
                KeyInput::Forward(bytes) => {
                    let Some(pane) = self.focused_pane() else {
                        continue;
                    };
                    match self.session_in(pane) {
                        None if bytes.contains(&b'\r') => effects.push(Effect::StartShell { pane }),
                        None => {}
                        Some(_) => {
                            if let Some(session) = self.running_session_in_focus() {
                                effects.push(Effect::Input { session, bytes });
                            }
                        }
                    }
                }
                KeyInput::Command(command) => self.command(command, area, &mut effects),
                // Handled in the next task (session-3 task 3).
                KeyInput::Mouse(_) => {}
            }
        }
        effects
    }

    fn command(&mut self, command: TuiCommand, area: Rect, effects: &mut Vec<Effect>) {
        let focus = self.focused_pane();
        match command {
            TuiCommand::Detach => effects.push(Effect::Quit),
            TuiCommand::SplitSideBySide | TuiCommand::SplitStacked => {
                let dir = if command == TuiCommand::SplitSideBySide {
                    SplitDir::SideBySide
                } else {
                    SplitDir::Stacked
                };
                if let Some(pane) = focus.and_then(|f| self.layout.split(f, dir)) {
                    effects.push(Effect::SaveLayout);
                    effects.push(Effect::StartShell { pane });
                }
            }
            TuiCommand::Focus(dir) => {
                let panes = panes_area(area, !self.lost.is_empty());
                self.layout.move_focus(dir, model_rect(panes));
            }
            TuiCommand::Grow(dir) => {
                if let Some(pane) = focus {
                    let delta = match dir {
                        Direction::Right | Direction::Down => GROW_STEP,
                        Direction::Left | Direction::Up => -GROW_STEP,
                    };
                    self.layout.resize(pane, delta);
                    effects.push(Effect::SaveLayout);
                }
            }
            TuiCommand::NewTab => {
                let name = (self.layout.tabs.len() + 1).to_string();
                let pane = self.layout.new_tab(&name);
                effects.push(Effect::SaveLayout);
                effects.push(Effect::StartShell { pane });
            }
            TuiCommand::NextTab | TuiCommand::PreviousTab => {
                let count = self.layout.tabs.len();
                if count > 0 {
                    let step = if command == TuiCommand::NextTab {
                        1
                    } else {
                        count - 1
                    };
                    self.layout.active_tab = (self.layout.active_tab + step) % count;
                    effects.push(Effect::SaveLayout);
                }
            }
            TuiCommand::ClosePane => {
                if let Some(pane) = focus {
                    self.layout.close(pane);
                    effects.push(Effect::SaveLayout);
                }
            }
            TuiCommand::TerminatePane => self.confirm_terminate = self.running_session_in_focus(),
            TuiCommand::Help => self.help = true,
        }
    }

    /// Fits each visible session to its pane (inside the border); returns the resizes to send.
    pub fn fit_sessions(&mut self, area: Rect) -> Vec<Effect> {
        let Some(tab) = self.layout.active() else {
            return Vec::new();
        };
        let panes = panes_area(area, !self.lost.is_empty());
        let mut effects = Vec::new();
        for (pane, rect) in pane_rects(tab, model_rect(panes)) {
            let Some(id) = self.session_in(pane).cloned() else {
                continue;
            };
            let size = (
                rect.width.saturating_sub(2).max(1),
                rect.height.saturating_sub(2).max(1),
            );
            if self.sizes.get(&id) == Some(&size) {
                continue;
            }
            self.sizes.insert(id.clone(), size);
            if let Some(session) = self.sessions.get_mut(&id) {
                session.parser.set_size(nonzero(size.1), nonzero(size.0));
            }
            effects.push(Effect::Resize {
                session: id,
                cols: size.0,
                rows: size.1,
            });
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 30,
    };

    fn sid(c: char) -> SessionId {
        SessionId::parse(&format!("ses_{}", c.to_string().repeat(32))).unwrap()
    }

    fn app_with_one_session() -> App {
        let mut app = App::new(
            PathBuf::from("C:/proje"),
            Layout::new(Some(sid('a'))),
            Vec::new(),
        );
        app.add_session(sid('a'), "api".into(), 80, 24);
        app
    }

    #[test]
    fn typed_bytes_go_to_the_focused_session() {
        let mut app = app_with_one_session();
        assert_eq!(
            app.on_keys("ls çğ\r".as_bytes(), AREA),
            vec![Effect::Input {
                session: sid('a'),
                bytes: "ls çğ\r".as_bytes().to_vec()
            }]
        );
    }

    #[test]
    fn prefix_percent_splits_focused_pane() {
        let mut app = app_with_one_session();
        let effects = app.on_keys(b"\x02%", AREA);
        let new = app.focused_pane().unwrap();
        assert_ne!(Some(new), Some(PaneId(0)));
        assert_eq!(
            effects,
            vec![Effect::SaveLayout, Effect::StartShell { pane: new }]
        );
        assert!(app.session_in(new).is_none());
        assert_eq!(app.session_in(PaneId(0)), Some(&sid('a')));
    }

    #[test]
    fn prefix_x_closes_view_but_not_session() {
        let mut app = app_with_one_session();
        app.layout.split(PaneId(0), SplitDir::SideBySide).unwrap();
        app.layout.move_focus(
            weavr_session::Direction::Left,
            weavr_session::Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 30,
            },
        );
        let effects = app.on_keys(b"\x02x", AREA);
        assert_eq!(effects, vec![Effect::SaveLayout]);
        assert!(app.sessions.contains_key(&sid('a')));
        assert!(app.session_in(PaneId(0)).is_none());
    }

    #[test]
    fn enter_in_an_empty_pane_starts_a_shell() {
        let mut app = App::new(PathBuf::from("C:/proje"), Layout::new(None), Vec::new());
        assert_eq!(app.on_keys(b"x", AREA), vec![]);
        assert_eq!(
            app.on_keys(b"\r", AREA),
            vec![Effect::StartShell { pane: PaneId(0) }]
        );
    }

    #[test]
    fn terminate_asks_for_confirmation() {
        let mut app = app_with_one_session();
        assert_eq!(app.on_keys(b"\x02X", AREA), vec![]);
        assert_eq!(app.confirm_terminate, Some(sid('a')));
        assert_eq!(app.on_keys(b"n", AREA), vec![]);
        assert_eq!(app.confirm_terminate, None);
        app.on_keys(b"\x02X", AREA);
        assert_eq!(
            app.on_keys(b"y", AREA),
            vec![Effect::Terminate { session: sid('a') }]
        );
    }

    #[test]
    fn detach_quits_and_help_toggles() {
        let mut app = app_with_one_session();
        assert_eq!(app.on_keys(b"\x02?", AREA), vec![]);
        assert!(app.help);
        assert_eq!(app.on_keys(b"q", AREA), vec![]);
        assert!(!app.help);
        assert_eq!(app.on_keys(b"\x02d", AREA), vec![Effect::Quit]);
    }

    #[test]
    fn ended_sessions_get_no_input_and_are_not_counted() {
        let mut app = app_with_one_session();
        assert_eq!(app.running_count(), 1);
        app.on_ended(&sid('a'), Some(3));
        assert_eq!(app.running_count(), 0);
        assert_eq!(app.on_keys(b"ls\r", AREA), vec![]);
    }

    #[test]
    fn sessions_are_fitted_to_their_panes_once() {
        let mut app = app_with_one_session();
        let first = app.fit_sessions(AREA);
        assert!(
            matches!(first.as_slice(), [Effect::Resize { .. }]),
            "{first:?}"
        );
        assert!(app.fit_sessions(AREA).is_empty());
    }

    #[test]
    fn snapshot_replaces_the_screen() {
        let mut app = app_with_one_session();
        app.on_output(&sid('a'), b"eski");
        app.on_snapshot(&sid('a'), b"\x1b[H\x1b[Jyeni");
        let text = app.sessions[&sid('a')].parser.screen().contents();
        assert!(text.contains("yeni") && !text.contains("eski"), "{text}");
    }
}
