//! State of the terminal interface: layout, session screens and what keys do (K-9).
//! No terminal and no I/O here; the caller carries out the returned effects.

use std::collections::HashMap;
use std::num::NonZeroU16;
use std::path::PathBuf;

use ratatui::layout::Rect;
use vt100::{MouseProtocolEncoding, MouseProtocolMode};
use weavr_session::{
    Direction, Layout, PaneId, PaneNode, SessionId, SplitDir, SplitHandle, pane_rects,
    split_border_at,
};

use super::hits::{self, Labels, Target};
use super::keys::{KeyInput, KeyParser, MouseButton, MouseEvent, MouseKind, TuiCommand};

/// Width of the left column with the workspace and its tabs.
pub const SIDEBAR_WIDTH: u16 = 22;
/// Cells a pane's resize key moves the split by, in per mille.
pub const GROW_STEP: i16 = 50;
/// How long a lone Esc waits to be told apart from the start of a split mouse report.
pub const ESCAPE_WAIT: std::time::Duration = std::time::Duration::from_millis(30);
/// Lines one wheel step scrolls a pane's history (F-8).
pub const WHEEL_LINES: usize = 3;
/// Clicks on the same cell within this time count as a double or triple click (F-16);
/// Windows' default double-click time.
pub const MULTI_CLICK: std::time::Duration = std::time::Duration::from_millis(500);
/// Characters that end a word for a double click besides spaces; `\ / : . - _` stay inside
/// words so paths and `file:line` are selected whole.
const WORD_DELIMITERS: &str = "()[]{}<>'\"`,;|│";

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
    /// Put `text` on the system clipboard (F-7).
    Copy {
        text: String,
    },
    /// Read the system clipboard and type it into `session` (F-14).
    Paste {
        session: SessionId,
    },
    /// Open a view on a session that was listed but not attached, now shown in a pane.
    Attach {
        session: SessionId,
        alias: String,
    },
    Quit,
}

/// A short message in the status bar until the next key or click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Characters copied to the clipboard.
    Copied(usize),
}

/// Text selected with the mouse inside one pane (F-7). Positions are (row, col) on the
/// pane's visible screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub session: SessionId,
    /// The pane's inner area on the whole terminal.
    pub inner: Rect,
    pub anchor: (u16, u16),
    pub head: (u16, u16),
}

impl Selection {
    /// First and last selected cell, in reading order.
    pub fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// One past the rightmost selected column, on the pane's screen.
    pub fn cols_end(&self) -> u16 {
        self.anchor.1.max(self.head.1) + 1
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        let (start, end) = self.ordered();
        (row, col) >= start && (row, col) <= end
    }
}

/// What a held mouse button is doing.
#[derive(Debug, Clone)]
enum Drag {
    /// A split's border, grabbed this many cells past the first pane's edge (0 or 1).
    Border(SplitHandle, u16),
    Select,
    /// A word or line chosen by a double or triple click; the release copies it as it is.
    Fixed,
    /// Events go to the program in the pane at `inner`, which asked for the mouse (F-9).
    Program {
        session: SessionId,
        inner: Rect,
    },
}

pub struct App {
    pub workspace: PathBuf,
    pub layout: Layout,
    pub sessions: HashMap<SessionId, PaneSession>,
    /// Aliases of sessions lost when the service stopped unexpectedly (shown as a banner).
    pub lost: Vec<String>,
    pub help: bool,
    pub confirm_terminate: Option<SessionId>,
    pub labels: Labels,
    pub selection: Option<Selection>,
    pub notice: Option<Notice>,
    /// Teammates' questions waiting for the owner (inbox, `conversation-1`).
    pub inbox_waiting: usize,
    keys: KeyParser,
    sizes: HashMap<SessionId, (u16, u16)>,
    drag: Option<Drag>,
    /// The last left click in a pane: when, where and how many in a row.
    clicks: Option<(std::time::Instant, (u16, u16), u8)>,
    /// When the mouse report being handled arrived.
    event_time: std::time::Instant,
    /// When the escape sequence waiting in the key parser started waiting.
    escape_since: Option<std::time::Instant>,
    /// Running sessions of this folder started elsewhere: listed, but attached (and so
    /// resized) only when brought into a pane.
    unattached: Vec<(SessionId, String)>,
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

/// The area inside a pane's border.
fn inner(r: Rect) -> Rect {
    Rect {
        x: r.x + 1,
        y: r.y + 1,
        width: r.width.saturating_sub(2),
        height: r.height.saturating_sub(2),
    }
}

/// (`col`, `row`) moved into `area`, relative to it, as (col, row).
fn clamp_into(area: Rect, col: u16, row: u16) -> (u16, u16) {
    let col = col.clamp(area.x, (area.x + area.width).saturating_sub(1).max(area.x));
    let row = row.clamp(area.y, (area.y + area.height).saturating_sub(1).max(area.y));
    (col - area.x, row - area.y)
}

/// Whether the cell at (`row`, `col`) ends a word for a double click.
fn is_word_break(screen: &vt100::Screen, row: u16, col: u16) -> bool {
    match screen.cell(row, col) {
        None => true,
        Some(cell) if cell.is_wide_continuation() => false,
        Some(cell) => {
            let text = cell.contents();
            text.is_empty()
                || text.chars().all(char::is_whitespace)
                || text.chars().all(|c| WORD_DELIMITERS.contains(c))
        }
    }
}

/// The word around `at` (row, col) on a screen `width` columns wide (F-16).
fn word_bounds(screen: &vt100::Screen, at: (u16, u16), width: u16) -> ((u16, u16), (u16, u16)) {
    let (row, col) = at;
    if is_word_break(screen, row, col) {
        return (at, at);
    }
    let mut start = col;
    while start > 0 && !is_word_break(screen, row, start - 1) {
        start -= 1;
    }
    let mut end = col;
    while end + 1 < width && !is_word_break(screen, row, end + 1) {
        end += 1;
    }
    ((row, start), (row, end))
}

/// The whole of `row`, up to its last character (F-16).
fn line_bounds(screen: &vt100::Screen, row: u16, width: u16) -> ((u16, u16), (u16, u16)) {
    let last = (0..width)
        .rev()
        .find(|&col| {
            screen
                .cell(row, col)
                .is_some_and(|c| !c.contents().trim().is_empty())
        })
        .unwrap_or(0);
    ((row, 0), (row, last))
}

/// Encodes a mouse report for a program, or `None` when its mode does not want this event.
fn encode_mouse(
    event: MouseEvent,
    col: u16,
    row: u16,
    mode: MouseProtocolMode,
    encoding: MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    let wanted = match event.kind {
        MouseKind::Press(_) => true,
        // X10 mode (`?9`) knows only button presses.
        MouseKind::WheelUp | MouseKind::WheelDown => mode != MouseProtocolMode::Press,
        MouseKind::Release(_) => mode != MouseProtocolMode::Press,
        MouseKind::Drag(_) => matches!(
            mode,
            MouseProtocolMode::ButtonMotion | MouseProtocolMode::AnyMotion
        ),
    };
    if !wanted || mode == MouseProtocolMode::None {
        return None;
    }
    let base = |b: MouseButton| match b {
        MouseButton::Left => 0u16,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
    };
    let mods = u16::from(event.mods);
    let (code, release) = match event.kind {
        MouseKind::Press(b) => (base(b), false),
        MouseKind::Release(b) => (base(b), true),
        MouseKind::Drag(b) => (base(b) + 32, false),
        MouseKind::WheelUp => (64, false),
        MouseKind::WheelDown => (65, false),
    };
    let (x, y) = (col + 1, row + 1);
    if encoding == MouseProtocolEncoding::Sgr {
        let end = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{};{x};{y}{end}", code + mods).into_bytes());
    }
    // The original encoding: release as button 3, no modifiers in X10 mode, each value + 32
    // as one byte (up to 223) or, in the UTF-8 encoding (`?1005`), as one UTF-8 character.
    let mods = if mode == MouseProtocolMode::Press {
        0
    } else {
        mods
    };
    let code = if release { 3 } else { code } + mods;
    let mut out = b"\x1b[M".to_vec();
    for value in [code, x, y] {
        let value = u32::from(value) + 32;
        if encoding == MouseProtocolEncoding::Utf8 {
            let c = char::from_u32(value).filter(|_| value < 2048)?;
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        } else {
            out.push(u8::try_from(value).ok()?);
        }
    }
    Some(out)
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
            labels: Labels::default(),
            selection: None,
            notice: None,
            inbox_waiting: 0,
            keys: KeyParser::default(),
            sizes: HashMap::new(),
            drag: None,
            clicks: None,
            event_time: std::time::Instant::now(),
            escape_since: None,
            unattached: Vec::new(),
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
        self.on_keys_at(bytes, area, std::time::Instant::now())
    }

    /// `on_keys` for bytes read at `now`: mouse reports in them are timed by their arrival, so
    /// a slow effect does not turn a double click into two single clicks (F-16).
    pub fn on_keys_at(&mut self, bytes: &[u8], area: Rect, now: std::time::Instant) -> Vec<Effect> {
        let inputs = self.keys.feed(bytes);
        self.escape_since = if self.keys.has_pending() {
            self.escape_since.or(Some(now))
        } else {
            None
        };
        let mut effects = Vec::new();
        let mut typed = Vec::new();
        for input in inputs {
            match input {
                KeyInput::Mouse(event) => {
                    if !typed.is_empty() {
                        effects.extend(self.on_typed(&std::mem::take(&mut typed), area));
                    }
                    effects.extend(self.on_mouse_at(event, area, now));
                }
                other => typed.push(other),
            }
        }
        if !typed.is_empty() {
            effects.extend(self.on_typed(&typed, area));
        }
        effects
    }

    /// When a waiting escape sequence must be sent on as a key (see `on_idle`). Fixed when it
    /// starts waiting, so other activity cannot postpone a lone Esc.
    pub fn escape_due(&self) -> Option<std::time::Instant> {
        self.escape_since.map(|since| since + ESCAPE_WAIT)
    }

    /// Keyboard input (bytes and prefix commands), already split from mouse reports.
    fn on_typed(&mut self, inputs: &[KeyInput], area: Rect) -> Vec<Effect> {
        self.selection = None;
        self.notice = None;
        if self.help {
            self.help = false;
            return Vec::new();
        }
        if let Some(id) = self.confirm_terminate.take() {
            let yes = matches!(
                inputs.first(),
                Some(KeyInput::Forward(bytes)) if matches!(bytes.first(), Some(b'y' | b'Y' | b'e' | b'E'))
            );
            return if yes {
                vec![Effect::Terminate { session: id }]
            } else {
                Vec::new()
            };
        }
        let mut effects = Vec::new();
        for input in inputs.iter().cloned() {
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
                                // Typing returns a scrolled pane to its live screen (F-8).
                                if let Some(s) = self.sessions.get_mut(&session) {
                                    s.parser.screen_mut().set_scrollback(0);
                                }
                                effects.push(Effect::Input { session, bytes });
                            }
                        }
                    }
                }
                KeyInput::Command(command) => self.command(command, area, &mut effects),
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

    /// Clipboard `text` as `session` should receive it: line breaks as Enter, and wrapped as
    /// a bracketed paste when the program asked for that, so it is not run line by line (F-14).
    pub fn paste_bytes(&self, session: &SessionId, text: &str) -> Vec<u8> {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let bracketed = self
            .sessions
            .get(session)
            .is_some_and(|s| s.parser.screen().bracketed_paste());
        if !bracketed {
            return text.into_bytes();
        }
        // A pasted end marker must not end the paste early.
        let text = text.replace("\x1b[201~", "[201~");
        [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~"].concat()
    }

    /// Prepares a paste into `session`: back to the live screen, then the bytes to send.
    pub fn paste(&mut self, session: &SessionId, text: &str) -> Vec<u8> {
        if let Some(s) = self.sessions.get_mut(session) {
            s.parser.screen_mut().set_scrollback(0);
        }
        self.paste_bytes(session, text)
    }

    /// Whether typed bytes wait to be told apart from a mouse report (see `on_idle`).
    pub fn pending_input(&self) -> bool {
        self.keys.has_pending()
    }

    /// Called when no input followed a waiting escape sequence: it was a key, send it on.
    pub fn on_idle(&mut self, area: Rect) -> Vec<Effect> {
        self.escape_since = None;
        let inputs = self.keys.flush_pending();
        if inputs.is_empty() {
            Vec::new()
        } else {
            self.on_typed(&inputs, area)
        }
    }

    /// Whether `Ctrl+B` was pressed and the next key is read as a command.
    pub fn prefix_armed(&self) -> bool {
        self.keys.armed()
    }

    /// The sidebar text of tab `index`: its number and the session it shows (F-10).
    pub fn tab_label(&self, index: usize) -> String {
        let Some(tab) = self.layout.tabs.get(index) else {
            return String::new();
        };
        let mut shown = Vec::new();
        collect_sessions(&tab.root, &mut shown);
        let focused = leaf_session(&tab.root, tab.focus).flatten();
        let alias = focused
            .or_else(|| shown.first().copied())
            .and_then(|id| self.sessions.get(id))
            .map(|s| s.alias.clone());
        format!(
            "{} {}",
            index + 1,
            alias.unwrap_or_else(|| tab.name.clone())
        )
    }

    /// Running sessions of this view that no pane shows (for example after `[x]`), by name.
    pub fn hidden_sessions(&self) -> Vec<SessionId> {
        let mut shown = Vec::new();
        for tab in &self.layout.tabs {
            collect_sessions(&tab.root, &mut shown);
        }
        let mut hidden: Vec<(&String, &SessionId)> = self
            .sessions
            .iter()
            .filter(|(id, s)| s.ended.is_none() && !shown.contains(id))
            .map(|(id, s)| (&s.alias, id))
            .chain(
                self.unattached
                    .iter()
                    .filter(|(id, _)| !shown.contains(&id))
                    .map(|(id, alias)| (alias, id)),
            )
            .collect();
        hidden.sort_by(|a, b| {
            a.0.cmp(b.0)
                .then_with(|| a.1.to_string().cmp(&b.1.to_string()))
        });
        hidden.into_iter().map(|(_, id)| id.clone()).collect()
    }

    /// Shows a background session next to the focused pane (or in a new tab) and focuses it.
    fn bring_back(&mut self, id: SessionId, effects: &mut Vec<Effect>) {
        let pane = match self
            .focused_pane()
            .and_then(|focus| self.layout.split(focus, SplitDir::SideBySide))
        {
            Some(pane) => pane,
            None => {
                let name = (self.layout.tabs.len() + 1).to_string();
                self.layout.new_tab(&name)
            }
        };
        self.layout.assign(pane, id.clone());
        self.focus(pane);
        effects.push(Effect::SaveLayout);
        if let Some(at) = self.unattached.iter().position(|(other, _)| *other == id) {
            let (session, alias) = self.unattached.remove(at);
            effects.push(Effect::Attach { session, alias });
        }
    }

    /// The name of a session this view knows, attached or only listed.
    pub fn alias_of(&self, id: &SessionId) -> Option<&str> {
        self.sessions.get(id).map(|s| s.alias.as_str()).or_else(|| {
            self.unattached
                .iter()
                .find(|(other, _)| other == id)
                .map(|(_, alias)| alias.as_str())
        })
    }

    /// Replaces the listed-but-unattached sessions with the service's current running ones
    /// (attached sessions are left out): new ones appear, ended ones leave.
    pub fn sync_unattached(&mut self, running: Vec<(SessionId, String)>) {
        self.unattached = running
            .into_iter()
            .filter(|(id, _)| !self.sessions.contains_key(id))
            .collect();
    }

    /// Lists a running session of this folder that no pane shows, without attaching to it.
    pub fn add_unattached(&mut self, id: SessionId, alias: String) {
        if !self.sessions.contains_key(&id) && !self.unattached.iter().any(|(o, _)| *o == id) {
            self.unattached.push((id, alias));
        }
    }

    /// The size the pane showing `id` (in any tab) gives it, remembered as already fitted:
    /// a view attached at this size replays the session's snapshot exactly.
    pub fn view_size(&mut self, id: &SessionId, area: Rect) -> Option<(u16, u16)> {
        let panes = panes_area(area, !self.lost.is_empty());
        let size = self.layout.tabs.iter().find_map(|tab| {
            pane_rects(tab, model_rect(panes))
                .into_iter()
                .find(|(pane, _)| leaf_session(&tab.root, *pane) == Some(Some(id)))
                .map(|(_, r)| {
                    (
                        r.width.saturating_sub(2).max(1),
                        r.height.saturating_sub(2).max(1),
                    )
                })
        })?;
        self.sizes.insert(id.clone(), size);
        Some(size)
    }

    /// Where the sidebar is, if the terminal is wide enough to show it.
    pub fn sidebar_area(&self, area: Rect) -> Option<Rect> {
        let panes = panes_area(area, !self.lost.is_empty());
        (panes.x > area.x).then(|| Rect {
            width: SIDEBAR_WIDTH,
            height: area.height.saturating_sub(1),
            ..area
        })
    }

    /// The pane under (`col`, `row`) and its inner area, in the active tab.
    fn pane_at(&self, area: Rect, col: u16, row: u16) -> Option<(PaneId, Rect, Rect)> {
        let tab = self.layout.active()?;
        let panes = panes_area(area, !self.lost.is_empty());
        pane_rects(tab, model_rect(panes))
            .into_iter()
            .map(|(pane, r)| (pane, view_rect(r)))
            .find(|(_, r)| hits::contains(*r, col, row))
            .map(|(pane, r)| (pane, r, inner(r)))
    }

    /// The button, tab or status-bar target under (`col`, `row`).
    fn target_at(&self, area: Rect, col: u16, row: u16) -> Option<Target> {
        let mut targets = hits::status_button_rects(area, &self.labels);
        if let Some(sidebar) = self.sidebar_area(area) {
            targets.extend(hits::sidebar_targets(
                sidebar,
                self.layout.tabs.len(),
                self.hidden_sessions().len(),
            ));
        }
        if let Some((pane, rect, _)) = self.pane_at(area, col, row) {
            targets.extend(hits::pane_buttons(rect, pane, &self.labels));
        }
        targets
            .into_iter()
            .find(|(r, _)| hits::contains(*r, col, row))
            .map(|(_, t)| t)
    }

    fn shown_in_active_tab(&self, id: &SessionId) -> bool {
        let mut shown = Vec::new();
        if let Some(tab) = self.layout.active() {
            collect_sessions(&tab.root, &mut shown);
        }
        shown.contains(&id)
    }

    fn running(&self, id: &SessionId) -> Option<&PaneSession> {
        self.sessions.get(id).filter(|s| s.ended.is_none())
    }

    fn wants_mouse(&self, id: &SessionId) -> bool {
        self.running(id)
            .is_some_and(|s| s.parser.screen().mouse_protocol_mode() != MouseProtocolMode::None)
    }

    fn focus(&mut self, pane: PaneId) {
        if let Some(tab) = self.layout.tabs.get_mut(self.layout.active_tab) {
            tab.focus = pane;
        }
    }

    /// Handles one mouse report; `area` is the whole terminal (session-3 F-3–F-9).
    pub fn on_mouse(&mut self, event: MouseEvent, area: Rect) -> Vec<Effect> {
        self.on_mouse_at(event, area, std::time::Instant::now())
    }

    /// `on_mouse` for a report that arrived at `now` (double clicks are told by time).
    pub fn on_mouse_at(
        &mut self,
        event: MouseEvent,
        area: Rect,
        now: std::time::Instant,
    ) -> Vec<Effect> {
        self.event_time = now;
        let mut effects = Vec::new();
        let press = matches!(event.kind, MouseKind::Press(_));
        if press && (self.help || self.confirm_terminate.is_some()) {
            self.help = false;
            self.confirm_terminate = None;
            return effects;
        }
        match event.kind {
            MouseKind::Press(button) => self.on_press(button, event, area, &mut effects),
            MouseKind::Drag(button) => self.on_drag(button, event, &mut effects),
            MouseKind::Release(button) => self.on_release(button, event, &mut effects),
            MouseKind::WheelUp | MouseKind::WheelDown => self.on_wheel(event, area, &mut effects),
        }
        effects
    }

    fn on_press(
        &mut self,
        button: MouseButton,
        event: MouseEvent,
        area: Rect,
        effects: &mut Vec<Effect>,
    ) {
        let (col, row) = (event.col, event.row);
        // Right click copies a selection, like Windows Terminal does (F-14).
        if button == MouseButton::Right
            && self
                .selection
                .as_ref()
                .is_some_and(|s| self.shown_in_active_tab(&s.session))
            && let Some(text) = self.selected_text()
        {
            self.selection = None;
            self.notice = Some(Notice::Copied(text.chars().count()));
            effects.push(Effect::Copy { text });
            return;
        }
        if button == MouseButton::Left {
            self.selection = None;
            self.notice = None;
            self.drag = None;
            if let Some(target) = self.target_at(area, col, row) {
                self.on_target(target, area, effects);
                return;
            }
            if let Some(tab) = self.layout.active() {
                let panes = panes_area(area, !self.lost.is_empty());
                if let Some(handle) = split_border_at(tab, model_rect(panes), col, row) {
                    let at = match handle.dir() {
                        SplitDir::SideBySide => col,
                        SplitDir::Stacked => row,
                    };
                    let offset = at.saturating_sub(handle.first_end()).min(1);
                    self.drag = Some(Drag::Border(handle, offset));
                    return;
                }
            }
        }
        let Some((pane, _, inner)) = self.pane_at(area, col, row) else {
            return;
        };
        if button == MouseButton::Left {
            self.focus(pane);
        }
        let Some(session) = self.session_in(pane).cloned() else {
            // An empty pane (for example after a restart) starts its shell on a click.
            if button == MouseButton::Left {
                effects.push(Effect::StartShell { pane });
            }
            return;
        };
        if self.wants_mouse(&session) {
            self.forward(&session, inner, event, effects);
            self.drag = Some(Drag::Program { session, inner });
        } else if button == MouseButton::Right {
            self.focus(pane);
            if self.running(&session).is_some() {
                effects.push(Effect::Paste { session });
            }
        } else if button == MouseButton::Left
            && self.sessions.contains_key(&session)
            && hits::contains(inner, col, row)
        {
            let at = (row - inner.y, col - inner.x);
            let now = self.event_time;
            let count = match self.clicks {
                Some((when, cell, n))
                    if cell == (col, row)
                        && n < 3
                        && now.saturating_duration_since(when) <= MULTI_CLICK =>
                {
                    n + 1
                }
                _ => 1,
            };
            self.clicks = Some((now, (col, row), count));
            let (anchor, head) = match (count, self.sessions.get(&session)) {
                (2, Some(s)) => word_bounds(s.parser.screen(), at, inner.width),
                (3, Some(s)) => line_bounds(s.parser.screen(), at.0, inner.width),
                _ => (at, at),
            };
            self.selection = Some(Selection {
                session,
                inner,
                anchor,
                head,
            });
            self.drag = Some(if count == 1 {
                Drag::Select
            } else {
                Drag::Fixed
            });
        }
    }

    fn on_target(&mut self, target: Target, area: Rect, effects: &mut Vec<Effect>) {
        let pane_command = |pane, command| (Some(pane), command);
        let (pane, command) = match target {
            Target::Tab(index) => {
                if index != self.layout.active_tab {
                    self.layout.active_tab = index;
                    effects.push(Effect::SaveLayout);
                }
                return;
            }
            Target::Hidden(index) => {
                if let Some(id) = self.hidden_sessions().into_iter().nth(index) {
                    self.bring_back(id, effects);
                }
                return;
            }
            Target::NewTab => (None, TuiCommand::NewTab),
            Target::Help => (None, TuiCommand::Help),
            Target::Quit => (None, TuiCommand::Detach),
            Target::SplitSide(pane) => pane_command(pane, TuiCommand::SplitSideBySide),
            Target::SplitStacked(pane) => pane_command(pane, TuiCommand::SplitStacked),
            Target::ClosePane(pane) => pane_command(pane, TuiCommand::ClosePane),
        };
        if let Some(pane) = pane {
            self.focus(pane);
        }
        self.command(command, area, effects);
    }

    fn on_drag(&mut self, button: MouseButton, event: MouseEvent, effects: &mut Vec<Effect>) {
        match self.drag.clone() {
            Some(Drag::Border(handle, offset)) if button == MouseButton::Left => {
                self.layout.drag_split(
                    &handle,
                    event.col.saturating_sub(offset),
                    event.row.saturating_sub(offset),
                );
            }
            Some(Drag::Select) if button == MouseButton::Left => {
                if let Some(selection) = &mut self.selection {
                    let (col, row) = clamp_into(selection.inner, event.col, event.row);
                    selection.head = (row, col);
                }
            }
            Some(Drag::Program { session, inner }) => self.forward(&session, inner, event, effects),
            _ => {}
        }
    }

    fn on_release(&mut self, button: MouseButton, event: MouseEvent, effects: &mut Vec<Effect>) {
        match self.drag.take() {
            Some(Drag::Border(..)) => effects.push(Effect::SaveLayout),
            Some(Drag::Select) => {
                if let Some(selection) = &mut self.selection {
                    let (col, row) = clamp_into(selection.inner, event.col, event.row);
                    selection.head = (row, col);
                }
                let text = self.selected_text();
                if text.is_some() {
                    // A drag is not the first click of a double click.
                    self.clicks = None;
                }
                match text {
                    Some(text) if !text.is_empty() => {
                        self.notice = Some(Notice::Copied(text.chars().count()));
                        effects.push(Effect::Copy { text });
                    }
                    _ => self.selection = None,
                }
            }
            Some(Drag::Fixed) => match self.selection_text() {
                // A double click on blank space must not empty the clipboard.
                Some(text) if !text.is_empty() => {
                    self.notice = Some(Notice::Copied(text.chars().count()));
                    effects.push(Effect::Copy { text });
                }
                _ => self.selection = None,
            },
            Some(Drag::Program { session, inner }) => {
                self.forward(&session, inner, event, effects);
            }
            None => {
                let _ = button;
            }
        }
    }

    /// The text of the current selection; `None` when it is a single click.
    fn selected_text(&self) -> Option<String> {
        let selection = self.selection.as_ref()?;
        if selection.anchor == selection.head {
            return None;
        }
        self.selection_text()
    }

    /// The text of the current selection, also when it is one cell (a one-letter word).
    fn selection_text(&self) -> Option<String> {
        let selection = self.selection.as_ref()?;
        let session = self.sessions.get(&selection.session)?;
        let ((r1, c1), (r2, c2)) = selection.ordered();
        let screen = session.parser.screen();
        // The selection may be older than the screen's size: never read outside it.
        let (rows, cols) = screen.size();
        let (last_row, last_col) = (rows.get() - 1, cols.get() - 1);
        let (r1, r2) = (r1.min(last_row), r2.min(last_row));
        let (mut c1, c2) = (c1.min(last_col), c2.min(last_col));
        // Starting on the right half of a wide character still copies that character.
        if c1 > 0
            && screen
                .cell(r1, c1)
                .is_some_and(vt100::Cell::is_wide_continuation)
        {
            c1 -= 1;
        }
        let text = screen.contents_between(r1, c1, r2, c2 + 1);
        // Like terminals do, spaces at line ends are not copied (programs often paint them).
        let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches(' ')).collect();
        Some(lines.join("\n").trim_end_matches('\n').to_owned())
    }

    fn on_wheel(&mut self, event: MouseEvent, area: Rect, effects: &mut Vec<Effect>) {
        let Some((pane, _, inner)) = self.pane_at(area, event.col, event.row) else {
            return;
        };
        let Some(id) = self.session_in(pane).cloned() else {
            return;
        };
        if self.wants_mouse(&id) {
            self.forward(&id, inner, event, effects);
            return;
        }
        let up = event.kind == MouseKind::WheelUp;
        let Some(session) = self.sessions.get_mut(&id) else {
            return;
        };
        let screen = session.parser.screen();
        if screen.alternate_screen() {
            if session.ended.is_none() {
                let key: &[u8] = match (screen.application_cursor(), up) {
                    (true, true) => b"\x1bOA",
                    (true, false) => b"\x1bOB",
                    (false, true) => b"\x1b[A",
                    (false, false) => b"\x1b[B",
                };
                effects.push(Effect::Input {
                    session: id,
                    bytes: key.repeat(WHEEL_LINES),
                });
            }
            return;
        }
        let now = screen.scrollback();
        let next = if up {
            now + WHEEL_LINES
        } else {
            now.saturating_sub(WHEEL_LINES)
        };
        session.parser.screen_mut().set_scrollback(next);
        self.selection = None;
    }

    /// Sends `event` to the program in a pane, in the pane's coordinates and the encoding and
    /// mode the program asked for (F-9).
    fn forward(&self, id: &SessionId, inner: Rect, event: MouseEvent, effects: &mut Vec<Effect>) {
        let Some(session) = self.running(id) else {
            return;
        };
        let screen = session.parser.screen();
        let (col, row) = clamp_into(inner, event.col, event.row);
        if let Some(bytes) = encode_mouse(
            event,
            col,
            row,
            screen.mouse_protocol_mode(),
            screen.mouse_protocol_encoding(),
        ) {
            effects.push(Effect::Input {
                session: id.clone(),
                bytes,
            });
        }
    }

    /// Fits each visible session to its pane (inside the border); returns the resizes to send.
    pub fn fit_sessions(&mut self, area: Rect) -> Vec<Effect> {
        // While a border is dragged, sessions are fitted once on release, not on every step.
        if matches!(self.drag, Some(Drag::Border(..))) {
            return Vec::new();
        }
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
            if self.selection.as_ref().is_some_and(|s| s.session == id) {
                self.selection = None;
            }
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

    // --- mouse (session-3) ---

    use super::super::hits::{Labels, Target, pane_buttons, status_button_rects};
    use super::super::keys::{MouseButton, MouseEvent, MouseKind};
    use crate::messages::Messages;

    fn ev(kind: MouseKind, col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            col,
            row,
            mods: 0,
        }
    }
    fn press(col: u16, row: u16) -> MouseEvent {
        ev(MouseKind::Press(MouseButton::Left), col, row)
    }
    fn drag(col: u16, row: u16) -> MouseEvent {
        ev(MouseKind::Drag(MouseButton::Left), col, row)
    }
    fn release(col: u16, row: u16) -> MouseEvent {
        ev(MouseKind::Release(MouseButton::Left), col, row)
    }

    /// One session in a pane split side by side with an empty pane: left (22,0,39,29), right (61,0,39,29).
    fn split_app() -> (App, PaneId, PaneId) {
        let mut app = app_with_one_session();
        app.labels = Labels::from_messages(&Messages::for_language("en"));
        let left = app.focused_pane().unwrap();
        let right = app.layout.split(left, SplitDir::SideBySide).unwrap();
        app.fit_sessions(AREA);
        (app, left, right)
    }

    fn click(app: &mut App, col: u16, row: u16) -> Vec<Effect> {
        let mut effects = app.on_mouse(press(col, row), AREA);
        effects.extend(app.on_mouse(release(col, row), AREA));
        effects
    }

    fn center(r: Rect) -> (u16, u16) {
        (r.x + r.width / 2, r.y + r.height / 2)
    }

    #[test]
    fn click_on_a_pane_moves_the_focus() {
        let (mut app, left, right) = split_app();
        assert_eq!(app.focused_pane(), Some(right));
        click(&mut app, 30, 10);
        assert_eq!(app.focused_pane(), Some(left));
        click(&mut app, 80, 10);
        assert_eq!(app.focused_pane(), Some(right));
    }

    #[test]
    fn click_on_a_tab_switches_and_the_new_tab_button_opens_one() {
        let (mut app, _, _) = split_app();
        let effects = click(&mut app, 5, 2);
        assert_eq!(
            app.layout.tabs.len(),
            2,
            "row 2 of the sidebar is the new-tab button"
        );
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartShell { .. }))
        );
        assert_eq!(app.layout.active_tab, 1);
        click(&mut app, 5, 1);
        assert_eq!(app.layout.active_tab, 0);
    }

    #[test]
    fn pane_buttons_split_and_close_that_pane() {
        let (mut app, left, _) = split_app();
        let rect = |app: &App, i: usize| {
            view_rect(
                pane_rects(
                    app.layout.active().unwrap(),
                    model_rect(panes_area(AREA, false)),
                )[i]
                    .1,
            )
        };
        let buttons = pane_buttons(rect(&app, 0), left, &app.labels);
        assert_eq!(
            buttons.iter().map(|(_, t)| *t).collect::<Vec<_>>(),
            vec![
                Target::SplitSide(left),
                Target::SplitStacked(left),
                Target::ClosePane(left)
            ]
        );
        let (col, row) = center(buttons[1].0);
        let effects = click(&mut app, col, row);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartShell { .. })),
            "split stacked starts a shell"
        );
        assert_eq!(count(&app), 3);
        // The left pane is now the top half; its close button closes it, its session lives on.
        let close = pane_buttons(rect(&app, 0), left, &app.labels)[2].0;
        let (col, row) = center(close);
        click(&mut app, col, row);
        assert_eq!(count(&app), 2);
        assert!(
            app.sessions.contains_key(&sid('a')),
            "closing a pane keeps its session"
        );
    }

    fn count(app: &App) -> usize {
        pane_rects(
            app.layout.active().unwrap(),
            model_rect(panes_area(AREA, false)),
        )
        .len()
    }

    #[test]
    fn status_buttons_open_help_and_leave() {
        let (mut app, _, _) = split_app();
        let buttons = status_button_rects(AREA, &app.labels);
        let help = buttons.iter().find(|(_, t)| *t == Target::Help).unwrap().0;
        let quit = buttons.iter().find(|(_, t)| *t == Target::Quit).unwrap().0;
        click(&mut app, help.x, help.y);
        assert!(app.help);
        click(&mut app, 50, 10);
        assert!(!app.help, "any click closes the shortcut list");
        assert_eq!(click(&mut app, quit.x, quit.y), vec![Effect::Quit]);
    }

    #[test]
    fn dragging_a_border_resizes_and_saves_on_release() {
        let (mut app, _, _) = split_app();
        assert!(app.on_mouse(press(60, 10), AREA).is_empty());
        app.on_mouse(drag(75, 10), AREA);
        let rects = pane_rects(
            app.layout.active().unwrap(),
            model_rect(panes_area(AREA, false)),
        );
        assert_eq!(
            rects[0].1.x + rects[0].1.width - 1,
            75,
            "the left pane now ends at the mouse"
        );
        assert_eq!(
            app.on_mouse(release(75, 10), AREA),
            vec![Effect::SaveLayout]
        );
    }

    fn write_lines(app: &mut App, id: &SessionId, lines: &[&str]) {
        let text = lines.join("\r\n");
        app.on_output(id, text.as_bytes());
    }

    #[test]
    fn drag_selects_only_inside_the_pane_and_copies_its_text() {
        let (mut app, left, _) = split_app();
        write_lines(
            &mut app,
            &sid('a'),
            &["birinci satir", "ikinci satir", "ucuncu"],
        );
        // Inner area of the left pane starts at (23, 1). Drag from "birinci" past the right pane.
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(95, 2), AREA);
        let effects = app.on_mouse(release(95, 2), AREA);
        assert_eq!(
            effects,
            vec![Effect::Copy {
                text: "birinci satir\nikinci satir".into()
            }]
        );
        assert_eq!(app.focused_pane(), Some(left));
        let selection = app.selection.as_ref().unwrap();
        assert!(
            selection.cols_end() <= 37,
            "selection stays inside the pane"
        );
        assert!(matches!(app.notice, Some(Notice::Copied(26))));
        app.on_keys(b"x", AREA);
        assert!(
            app.selection.is_none() && app.notice.is_none(),
            "typing clears the selection"
        );
    }

    #[test]
    fn click_without_drag_does_not_copy() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["metin"]);
        let effects = click(&mut app, 24, 1);
        assert!(effects.is_empty(), "{effects:?}");
        assert!(app.selection.is_none());
    }

    #[test]
    fn wheel_scrolls_history_and_typing_returns_to_live() {
        let (mut app, left, _) = split_app();
        let lines: Vec<String> = (0..100).map(|i| format!("satir {i}")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        write_lines(&mut app, &sid('a'), &refs);
        app.on_mouse(ev(MouseKind::WheelUp, 30, 10), AREA);
        app.on_mouse(ev(MouseKind::WheelUp, 30, 10), AREA);
        assert_eq!(app.sessions[&sid('a')].parser.screen().scrollback(), 6);
        app.on_mouse(ev(MouseKind::WheelDown, 30, 10), AREA);
        assert_eq!(app.sessions[&sid('a')].parser.screen().scrollback(), 3);
        app.layout.tabs[0].focus = left;
        let effects = app.on_keys(b"l", AREA);
        assert_eq!(app.sessions[&sid('a')].parser.screen().scrollback(), 0);
        assert_eq!(
            effects,
            vec![Effect::Input {
                session: sid('a'),
                bytes: b"l".to_vec()
            }]
        );
    }

    #[test]
    fn wheel_in_a_full_screen_program_sends_arrow_keys() {
        let (mut app, _, _) = split_app();
        app.on_output(&sid('a'), b"\x1b[?1049h");
        let effects = app.on_mouse(ev(MouseKind::WheelDown, 30, 10), AREA);
        assert_eq!(
            effects,
            vec![Effect::Input {
                session: sid('a'),
                bytes: b"\x1b[B\x1b[B\x1b[B".to_vec()
            }]
        );
    }

    #[test]
    fn a_program_that_wants_the_mouse_gets_it_in_pane_coordinates() {
        let (mut app, _, _) = split_app();
        app.on_output(&sid('a'), b"\x1b[?1002h\x1b[?1006h");
        // Inner area starts at (23, 1): screen (30, 5) is pane cell (7, 4), reported 1-based.
        let effects = app.on_mouse(press(30, 5), AREA);
        assert_eq!(
            effects,
            vec![Effect::Input {
                session: sid('a'),
                bytes: b"\x1b[<0;8;5M".to_vec()
            }]
        );
        let effects = app.on_mouse(drag(31, 5), AREA);
        assert_eq!(
            effects,
            vec![Effect::Input {
                session: sid('a'),
                bytes: b"\x1b[<32;9;5M".to_vec()
            }]
        );
        let effects = app.on_mouse(release(31, 5), AREA);
        assert_eq!(
            effects,
            vec![Effect::Input {
                session: sid('a'),
                bytes: b"\x1b[<0;9;5m".to_vec()
            }]
        );
        assert!(
            app.selection.is_none(),
            "no selection in a pane whose program owns the mouse"
        );
    }

    #[test]
    fn default_mouse_encoding_and_press_only_mode() {
        let (mut app, _, _) = split_app();
        app.on_output(&sid('a'), b"\x1b[?9h");
        assert_eq!(
            app.on_mouse(press(30, 5), AREA),
            vec![Effect::Input {
                session: sid('a'),
                bytes: vec![0x1b, b'[', b'M', 32, 32 + 8, 32 + 5]
            }]
        );
        assert!(
            app.on_mouse(release(30, 5), AREA).is_empty(),
            "press-only mode drops releases"
        );
    }

    #[test]
    fn tab_label_is_its_number_and_the_focused_session() {
        let (app, _, _) = split_app();
        assert_eq!(app.tab_label(0), "1 api");
        let (mut app, left, _) = split_app();
        app.layout.tabs[0].focus = left;
        assert_eq!(app.tab_label(0), "1 api");
    }

    #[test]
    fn click_in_an_empty_pane_starts_a_shell_there() {
        let (mut app, _, right) = split_app();
        let effects = click(&mut app, 80, 10);
        assert_eq!(effects, vec![Effect::StartShell { pane: right }]);
    }

    #[test]
    fn prefix_key_is_shown_as_waiting_for_a_command() {
        let (mut app, _, _) = split_app();
        assert!(!app.prefix_armed());
        app.on_keys(b"\x02", AREA);
        assert!(app.prefix_armed());
        app.on_keys(b"?", AREA);
        assert!(!app.prefix_armed() && app.help);
    }

    #[test]
    fn a_lone_escape_reaches_the_session_when_flushed() {
        let (mut app, left, _) = split_app();
        app.layout.tabs[0].focus = left;
        assert!(app.on_keys(b"\x1b", AREA).is_empty());
        assert!(app.pending_input());
        assert_eq!(
            app.on_idle(AREA),
            vec![Effect::Input {
                session: sid('a'),
                bytes: vec![0x1b]
            }]
        );
        assert!(!app.pending_input());
    }

    #[test]
    fn sessions_are_fitted_once_after_a_border_drag() {
        let (mut app, _, _) = split_app();
        app.on_mouse(press(60, 10), AREA);
        app.on_mouse(drag(75, 10), AREA);
        assert!(
            app.fit_sessions(AREA).is_empty(),
            "no resize while dragging"
        );
        app.on_mouse(release(75, 10), AREA);
        assert!(
            app.fit_sessions(AREA).iter().any(
                |e| matches!(e, Effect::Resize { session, cols: 52, .. } if *session == sid('a'))
            ),
            "the session gets its new width on release"
        );
    }

    #[test]
    fn the_output_of_an_ended_session_can_be_selected_and_copied() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["hata: dosya yok"]);
        app.on_ended(&sid('a'), Some(1));
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(27, 1), AREA);
        assert_eq!(
            app.on_mouse(release(27, 1), AREA),
            vec![Effect::Copy {
                text: "hata:".into()
            }]
        );
    }

    #[test]
    fn copied_lines_have_no_trailing_spaces() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["kisa", "iki  ", "son"]);
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(50, 1), AREA);
        assert_eq!(
            app.on_mouse(release(50, 1), AREA),
            vec![Effect::Copy {
                text: "kisa".into()
            }],
            "one row selected past its end"
        );
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(50, 2), AREA);
        assert_eq!(
            app.on_mouse(release(50, 2), AREA),
            vec![Effect::Copy {
                text: "kisa\niki".into()
            }]
        );
    }

    fn right(col: u16, row: u16) -> MouseEvent {
        ev(MouseKind::Press(MouseButton::Right), col, row)
    }

    #[test]
    fn right_click_pastes_into_that_pane_and_focuses_it() {
        let (mut app, left, _) = split_app();
        assert_eq!(
            app.on_mouse(right(30, 5), AREA),
            vec![Effect::Paste { session: sid('a') }]
        );
        assert_eq!(app.focused_pane(), Some(left));
    }

    #[test]
    fn right_click_with_a_selection_copies_it_instead() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["kopya metni"]);
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(27, 1), AREA);
        app.on_mouse(release(27, 1), AREA);
        assert_eq!(
            app.on_mouse(right(30, 5), AREA),
            vec![Effect::Copy {
                text: "kopya".into()
            }]
        );
        assert!(
            app.selection.is_none(),
            "the selection is cleared after copying"
        );
    }

    #[test]
    fn pasted_text_uses_enter_for_line_breaks_and_bracketed_paste_when_asked() {
        let (mut app, _, _) = split_app();
        assert_eq!(
            app.paste_bytes(&sid('a'), "bir\r\niki\nüç"),
            "bir\riki\rüç".as_bytes().to_vec()
        );
        app.on_output(&sid('a'), b"\x1b[?2004h");
        assert_eq!(
            app.paste_bytes(&sid('a'), "a\nb"),
            b"\x1b[200~a\rb\x1b[201~".to_vec()
        );
        assert_eq!(
            app.paste_bytes(&sid('a'), "x\x1b[201~y"),
            b"\x1b[200~x[201~y\x1b[201~".to_vec(),
            "a pasted end marker cannot end the paste early"
        );
    }

    #[test]
    fn a_closed_panes_session_is_listed_and_a_click_brings_it_back() {
        let (mut app, left, right) = split_app();
        app.layout.tabs[0].focus = left;
        app.on_keys(b"\x02x", AREA);
        assert_eq!(app.hidden_sessions(), vec![sid('a')]);
        let sidebar = app.sidebar_area(AREA).unwrap();
        let (rect, target) = super::super::hits::sidebar_targets(sidebar, 1, 1)
            .into_iter()
            .last()
            .unwrap();
        assert_eq!(target, Target::Hidden(0));
        let effects = click(&mut app, rect.x + 1, rect.y);
        assert!(effects.contains(&Effect::SaveLayout));
        assert!(app.hidden_sessions().is_empty());
        let shown = app.focused_pane().unwrap();
        assert_ne!(shown, right);
        assert_eq!(app.session_in(shown), Some(&sid('a')));
    }

    #[test]
    fn ended_sessions_are_not_listed_as_background() {
        let (mut app, left, _) = split_app();
        app.layout.tabs[0].focus = left;
        app.on_keys(b"\x02x", AREA);
        app.on_ended(&sid('a'), Some(0));
        assert!(app.hidden_sessions().is_empty());
    }

    fn click_at_time(app: &mut App, col: u16, row: u16, at: std::time::Instant) -> Vec<Effect> {
        let mut effects = app.on_mouse_at(press(col, row), AREA, at);
        effects.extend(app.on_mouse_at(release(col, row), AREA, at));
        effects
    }

    #[test]
    fn double_click_copies_a_word_and_triple_click_the_line() {
        let (mut app, _, _) = split_app();
        write_lines(
            &mut app,
            &sid('a'),
            &["cd C:\\proje\\ön-yüz && ls", "(src/main.rs:12) tamam"],
        );
        let t0 = std::time::Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        // Inner area starts at (23, 1); column 23 + 6 is inside "C:\proje\ön-yüz".
        assert!(click_at_time(&mut app, 29, 1, ms(0)).is_empty());
        assert_eq!(
            click_at_time(&mut app, 29, 1, ms(200)),
            vec![Effect::Copy {
                text: "C:\\proje\\ön-yüz".into()
            }]
        );
        assert_eq!(
            click_at_time(&mut app, 29, 1, ms(350)),
            vec![Effect::Copy {
                text: "cd C:\\proje\\ön-yüz && ls".into()
            }]
        );
        // Inside the parentheses the word stops at them.
        assert!(click_at_time(&mut app, 26, 2, ms(2000)).is_empty());
        assert_eq!(
            click_at_time(&mut app, 26, 2, ms(2100)),
            vec![Effect::Copy {
                text: "src/main.rs:12".into()
            }]
        );
    }

    #[test]
    fn a_slow_second_click_is_a_new_single_click() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["kelime"]);
        let t0 = std::time::Instant::now();
        assert!(click_at_time(&mut app, 24, 1, t0).is_empty());
        assert!(
            click_at_time(&mut app, 24, 1, t0 + std::time::Duration::from_millis(900)).is_empty()
        );
        assert!(app.selection.is_none());
    }

    // --- review fixes (session-3) ---

    #[test]
    fn a_selection_does_not_survive_its_pane_shrinking() {
        let (mut app, _, _) = split_app();
        write_lines(
            &mut app,
            &sid('a'),
            &["uzun bir satir burada", "ikinci", "ucuncu"],
        );
        app.on_mouse(press(50, 1), AREA);
        app.on_mouse(drag(55, 3), AREA);
        app.on_mouse(release(55, 3), AREA);
        assert!(app.selection.is_some());
        let narrow = Rect { width: 60, ..AREA };
        app.fit_sessions(narrow);
        assert!(
            app.selection.is_none(),
            "a resize drops the selection of that session"
        );
        let effects = app.on_mouse(right(30, 5), narrow);
        assert!(matches!(effects.as_slice(), [Effect::Paste { .. }]));
    }

    #[test]
    fn selection_text_never_reads_outside_the_screen() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["metin"]);
        app.selection = Some(Selection {
            session: sid('a'),
            inner: Rect::new(23, 1, 80, 40),
            anchor: (0, 60),
            head: (35, 70),
        });
        let _ = app.selection_text();
    }

    #[test]
    fn a_double_click_on_blank_space_leaves_the_clipboard_alone() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["a"]);
        let t0 = std::time::Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        click_at_time(&mut app, 40, 10, ms(0));
        assert!(click_at_time(&mut app, 40, 10, ms(100)).is_empty());
        assert!(
            click_at_time(&mut app, 40, 10, ms(200)).is_empty(),
            "triple click on an empty line"
        );
        assert!(app.notice.is_none());
    }

    #[test]
    fn clicks_are_timed_when_they_arrive_not_when_handled() {
        let (mut app, _, _) = split_app();
        write_lines(&mut app, &sid('a'), &["kelime"]);
        let t0 = std::time::Instant::now();
        app.on_keys_at(b"\x1b[<0;25;2M\x1b[<0;25;2m", AREA, t0);
        let effects = app.on_keys_at(
            b"\x1b[<0;25;2M\x1b[<0;25;2m",
            AREA,
            t0 + std::time::Duration::from_millis(150),
        );
        assert_eq!(
            effects,
            vec![Effect::Copy {
                text: "kelime".into()
            }]
        );
    }

    #[test]
    fn a_waiting_escape_has_a_fixed_deadline() {
        let (mut app, _, _) = split_app();
        let t0 = std::time::Instant::now();
        assert!(app.escape_due().is_none());
        app.on_keys_at(b"\x1b", AREA, t0);
        let due = app.escape_due().unwrap();
        assert_eq!(due, t0 + ESCAPE_WAIT);
        app.on_output(&sid('a'), b"busy output");
        app.on_keys_at(b"", AREA, t0 + std::time::Duration::from_millis(10));
        assert_eq!(
            app.escape_due(),
            Some(due),
            "other activity does not move the deadline"
        );
        app.on_idle(AREA);
        assert!(app.escape_due().is_none());
    }

    #[test]
    fn a_border_grabbed_on_either_side_follows_the_mouse_exactly() {
        for grab in [60, 61] {
            let (mut app, _, _) = split_app();
            app.on_mouse(press(grab, 10), AREA);
            app.on_mouse(drag(grab + 10, 10), AREA);
            app.on_mouse(release(grab + 10, 10), AREA);
            let rects = pane_rects(
                app.layout.active().unwrap(),
                model_rect(panes_area(AREA, false)),
            );
            assert_eq!(
                rects[1].1.x, 71,
                "grabbed at {grab}: the border moved 10 cells"
            );
        }
    }

    #[test]
    fn a_selection_starting_on_the_right_half_of_a_wide_character_keeps_it() {
        let (mut app, _, _) = split_app();
        app.on_output(&sid('a'), "ab\u{4e2d}\u{6587}cd".as_bytes());
        // Columns: a=0 b=1, the first wide character takes 2-3, the second 4-5, c=6.
        app.on_mouse(press(23 + 3, 1), AREA);
        app.on_mouse(drag(23 + 6, 1), AREA);
        assert_eq!(
            app.on_mouse(release(23 + 6, 1), AREA),
            vec![Effect::Copy {
                text: "\u{4e2d}\u{6587}c".into()
            }]
        );
    }

    #[test]
    fn right_click_does_not_copy_a_selection_that_is_no_longer_shown() {
        let (mut app, left, _) = split_app();
        write_lines(&mut app, &sid('a'), &["gizli metin"]);
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(27, 1), AREA);
        app.on_mouse(release(27, 1), AREA);
        app.layout.tabs[0].focus = left;
        app.on_mouse(press(23, 1), AREA);
        app.on_mouse(drag(27, 1), AREA);
        app.on_mouse(release(27, 1), AREA);
        app.command(TuiCommand::ClosePane, AREA, &mut Vec::new());
        let effects = app.on_mouse(right(80, 10), AREA);
        assert!(
            !effects.iter().any(|e| matches!(e, Effect::Copy { .. })),
            "{effects:?}"
        );
    }

    #[test]
    fn utf8_mouse_encoding_sends_large_coordinates_as_utf8() {
        let (mut app, _, _) = split_app();
        app.on_output(&sid('a'), b"\x1b[?1000h\x1b[?1005h");
        let narrow = MouseEvent {
            kind: MouseKind::Press(MouseButton::Left),
            col: 30,
            row: 5,
            mods: 0,
        };
        let bytes = encode_mouse(
            narrow,
            120,
            5,
            MouseProtocolMode::PressRelease,
            MouseProtocolEncoding::Utf8,
        )
        .unwrap();
        let text = String::from_utf8(bytes).expect("valid UTF-8");
        assert_eq!(
            text,
            format!(
                "\x1b[M{}{}{}",
                char::from(32),
                char::from_u32(32 + 121).unwrap(),
                char::from(32 + 6)
            )
        );
    }

    #[test]
    fn x10_mode_gets_plain_presses_only() {
        let press = |kind, mods| MouseEvent {
            kind,
            col: 1,
            row: 1,
            mods,
        };
        let enc = |e| {
            encode_mouse(
                e,
                1,
                1,
                MouseProtocolMode::Press,
                MouseProtocolEncoding::Default,
            )
        };
        assert!(
            enc(press(MouseKind::WheelUp, 0)).is_none(),
            "X10 has no wheel"
        );
        assert_eq!(
            enc(press(MouseKind::Press(MouseButton::Left), 4)),
            Some(vec![0x1b, b'[', b'M', 32, 34, 34]),
            "X10 reports no modifiers"
        );
    }

    #[test]
    fn a_session_is_attached_at_the_size_of_its_pane_in_any_tab() {
        let (mut app, _, _) = split_app();
        // The left pane (22,0,39,29) shows 37x27 inside its border.
        assert_eq!(app.view_size(&sid('a'), AREA), Some((37, 27)));
        let tab = app.layout.new_tab("2");
        app.layout.assign(tab, sid('b'));
        app.layout.active_tab = 0;
        assert_eq!(
            app.view_size(&sid('b'), AREA),
            Some((76, 27)),
            "a pane in another tab"
        );
        assert!(
            app.fit_sessions(AREA)
                .iter()
                .all(|e| !matches!(e, Effect::Resize { session, .. } if *session == sid('a'))),
            "no second resize for a session attached at its pane size"
        );
    }

    #[test]
    fn sessions_from_elsewhere_are_listed_but_attached_only_when_brought_back() {
        let (mut app, _, _) = split_app();
        app.add_unattached(sid('c'), "disari".into());
        assert_eq!(app.hidden_sessions(), vec![sid('c')]);
        assert!(
            !app.sessions.contains_key(&sid('c')),
            "not attached, so not resized"
        );
        assert_eq!(
            app.alias_of(&sid('c')),
            Some("disari"),
            "its name is known for the list"
        );
        let sidebar = app.sidebar_area(AREA).unwrap();
        let (rect, _) = super::super::hits::sidebar_targets(sidebar, 1, 1)
            .into_iter()
            .last()
            .unwrap();
        let effects = click(&mut app, rect.x + 1, rect.y);
        assert!(
            effects.contains(&Effect::Attach {
                session: sid('c'),
                alias: "disari".into()
            }),
            "{effects:?}"
        );
        assert!(app.hidden_sessions().is_empty());
        assert_eq!(app.session_in(app.focused_pane().unwrap()), Some(&sid('c')));
    }

    #[test]
    fn the_background_list_follows_the_service() {
        let (mut app, _, _) = split_app();
        app.sync_unattached(vec![(sid('c'), "yeni".into()), (sid('a'), "api".into())]);
        assert_eq!(
            app.hidden_sessions(),
            vec![sid('c')],
            "attached sessions are not listed twice"
        );
        app.sync_unattached(vec![(sid('d'), "diger".into())]);
        assert_eq!(
            app.hidden_sessions(),
            vec![sid('d')],
            "ended ones leave the list"
        );
    }
}
