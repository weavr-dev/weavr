//! Tabs and panes of a workspace (§3.3). Pure data: no terminal, no process.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::SessionId;

/// Identity of a pane within one workspace layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitDir {
    /// First pane left, second right.
    SideBySide,
    /// First pane on top, second below.
    Stacked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// What is moved, or what it is put beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panes {
    /// This pane alone.
    One(PaneId),
    /// All panes of the tab that has this one: the number of a tab changes while others move.
    Tab(PaneId),
}

impl Panes {
    fn pane(self) -> PaneId {
        let (Panes::One(pane) | Panes::Tab(pane)) = self;
        pane
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaneNode {
    /// `session: None` is an empty pane (for example after a restart, D-5).
    Leaf {
        pane: PaneId,
        session: Option<SessionId>,
    },
    /// `ratio_permille` is the first child's share, kept within 100–900.
    Split {
        dir: SplitDir,
        ratio_permille: u16,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    /// The panes with what they show, the first half of a split before the second.
    pub fn leaves(&self) -> Vec<(PaneId, Option<&SessionId>)> {
        match self {
            PaneNode::Leaf { pane, session } => vec![(*pane, session.as_ref())],
            PaneNode::Split { first, second, .. } => [first.leaves(), second.leaves()].concat(),
        }
    }

    /// The sessions its panes show.
    pub fn sessions(&self) -> Vec<&SessionId> {
        self.leaves().into_iter().filter_map(|(_, s)| s).collect()
    }

    /// What `pane` shows; `None` when it is not here.
    pub fn leaf(&self, pane: PaneId) -> Option<Option<&SessionId>> {
        let mut leaves = self.leaves().into_iter();
        leaves.find_map(|(p, session)| (p == pane).then_some(session))
    }

    pub fn pane_of(&self, session: &SessionId) -> Option<PaneId> {
        let mut leaves = self.leaves().into_iter();
        leaves.find_map(|(pane, s)| (s == Some(session)).then_some(pane))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub name: String,
    /// The name its owner gave it; without one it is shown by its session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub root: PaneNode,
    pub focus: PaneId,
    /// It stands before the ones that are not, and is not closed (`session-11`). The pin belongs
    /// to the workspace, so every surface shows it. Set by [`Layout::pin_tab`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

impl Tab {
    /// Takes `pane` away from the others; its sibling takes the space.
    fn lose(&mut self, pane: PaneId) {
        remove_leaf(&mut self.root, pane);
        if self.focus == pane {
            self.focus = first_leaf(&self.root);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    /// The workspace's name, when its owner gave it one other than the folder's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    next_pane: u32,
    /// Sessions whose pane was closed while they ran on. One that is neither here nor in a
    /// pane was started elsewhere and has not been shown yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    background: Vec<SessionId>,
}

/// A rectangle in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

pub const MIN_RATIO: u16 = 100;
pub const MAX_RATIO: u16 = 900;

fn first_leaf(node: &PaneNode) -> PaneId {
    match node {
        PaneNode::Leaf { pane, .. } => *pane,
        PaneNode::Split { first, .. } => first_leaf(first),
    }
}

fn contains(node: &PaneNode, target: PaneId) -> bool {
    match node {
        PaneNode::Leaf { pane, .. } => *pane == target,
        PaneNode::Split { first, second, .. } => {
            contains(first, target) || contains(second, target)
        }
    }
}

fn for_each_leaf(node: &mut PaneNode, f: &mut impl FnMut(PaneId, &mut Option<SessionId>)) {
    match node {
        PaneNode::Leaf { pane, session } => f(*pane, session),
        PaneNode::Split { first, second, .. } => {
            for_each_leaf(first, f);
            for_each_leaf(second, f);
        }
    }
}

/// Replaces the leaf `target` by `make(leaf)`; returns whether it was found.
fn replace_leaf(
    node: &mut PaneNode,
    target: PaneId,
    make: &mut impl FnMut(PaneNode) -> PaneNode,
) -> bool {
    match node {
        PaneNode::Leaf { pane, .. } if *pane == target => {
            let leaf = std::mem::replace(
                node,
                PaneNode::Leaf {
                    pane: target,
                    session: None,
                },
            );
            *node = make(leaf);
            true
        }
        PaneNode::Leaf { .. } => false,
        PaneNode::Split { first, second, .. } => {
            replace_leaf(first, target, make) || replace_leaf(second, target, make)
        }
    }
}

/// Removes the leaf `target` from below a split; the sibling takes the split's place.
fn remove_leaf(node: &mut PaneNode, target: PaneId) -> bool {
    let PaneNode::Split { first, second, .. } = node else {
        return false;
    };
    let survivor = if matches!(**first, PaneNode::Leaf { pane, .. } if pane == target) {
        Some(std::mem::replace(
            &mut **second,
            PaneNode::Leaf {
                pane: target,
                session: None,
            },
        ))
    } else if matches!(**second, PaneNode::Leaf { pane, .. } if pane == target) {
        Some(std::mem::replace(
            &mut **first,
            PaneNode::Leaf {
                pane: target,
                session: None,
            },
        ))
    } else {
        None
    };
    match survivor {
        Some(survivor) => {
            *node = survivor;
            true
        }
        None => remove_leaf(first, target) || remove_leaf(second, target),
    }
}

/// `new` at the given side of `there`, each with half of the room.
fn halves(there: PaneNode, side: Direction, new: PaneNode) -> PaneNode {
    let (dir, first, second) = match side {
        Direction::Left => (SplitDir::SideBySide, new, there),
        Direction::Right => (SplitDir::SideBySide, there, new),
        Direction::Up => (SplitDir::Stacked, new, there),
        Direction::Down => (SplitDir::Stacked, there, new),
    };
    PaneNode::Split {
        dir,
        ratio_permille: 500,
        first: Box::new(first),
        second: Box::new(second),
    }
}

/// How panes stand to each other, without their sizes.
#[derive(PartialEq)]
enum Standing {
    Pane(PaneId),
    /// In one line, two or more. None of them is a line in the same direction.
    Line(SplitDir, Vec<Standing>),
}

fn standing(node: &PaneNode) -> Standing {
    match node {
        PaneNode::Leaf { pane, .. } => Standing::Pane(*pane),
        PaneNode::Split {
            dir, first, second, ..
        } => {
            let mut line = Vec::new();
            for half in [first, second] {
                match standing(half) {
                    Standing::Line(inner, panes) if inner == *dir => line.extend(panes),
                    other => line.push(other),
                }
            }
            Standing::Line(*dir, line)
        }
    }
}

enum Resized {
    NotFound,
    FoundLeaf,
    Applied,
}

fn clamp_ratio(value: i32) -> u16 {
    u16::try_from(value.clamp(i32::from(MIN_RATIO), i32::from(MAX_RATIO))).unwrap_or(MIN_RATIO)
}

fn resize_in(node: &mut PaneNode, target: PaneId, delta: i32) -> Resized {
    match node {
        PaneNode::Leaf { pane, .. } => {
            if *pane == target {
                Resized::FoundLeaf
            } else {
                Resized::NotFound
            }
        }
        PaneNode::Split {
            ratio_permille,
            first,
            second,
            ..
        } => match resize_in(first, target, delta) {
            Resized::Applied => Resized::Applied,
            Resized::FoundLeaf => {
                *ratio_permille = clamp_ratio(i32::from(*ratio_permille) + delta);
                Resized::Applied
            }
            Resized::NotFound => match resize_in(second, target, delta) {
                Resized::Applied => Resized::Applied,
                Resized::FoundLeaf => {
                    *ratio_permille = clamp_ratio(i32::from(*ratio_permille) - delta);
                    Resized::Applied
                }
                Resized::NotFound => Resized::NotFound,
            },
        },
    }
}

fn share(total: u16, ratio_permille: u16) -> u16 {
    u16::try_from(u32::from(total) * u32::from(ratio_permille) / 1000).unwrap_or(total)
}

fn collect_rects(node: &PaneNode, area: Rect, out: &mut Vec<(PaneId, Rect)>) {
    match node {
        PaneNode::Leaf { pane, .. } => out.push((*pane, area)),
        PaneNode::Split {
            dir,
            ratio_permille,
            first,
            second,
        } => {
            let (a, b) = child_areas(*dir, *ratio_permille, area);
            collect_rects(first, a, out);
            collect_rects(second, b, out);
        }
    }
}

fn overlap(a_start: u16, a_len: u16, b_start: u16, b_len: u16) -> u16 {
    let start = a_start.max(b_start);
    let end = (a_start + a_len).min(b_start + b_len);
    end.saturating_sub(start)
}

impl Layout {
    /// One tab with one pane.
    pub fn new(session: Option<SessionId>) -> Layout {
        let pane = PaneId(0);
        Layout {
            title: None,
            tabs: vec![Tab {
                name: "1".to_owned(),
                title: None,
                root: PaneNode::Leaf { pane, session },
                focus: pane,
                pinned: false,
            }],
            active_tab: 0,
            next_pane: 1,
            background: Vec::new(),
        }
    }

    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    fn tab_of(&self, pane: PaneId) -> Option<usize> {
        self.tabs.iter().position(|tab| contains(&tab.root, pane))
    }

    fn fresh_pane(&mut self) -> PaneId {
        let pane = PaneId(self.next_pane);
        self.next_pane += 1;
        pane
    }

    /// Splits `pane`; the new pane is empty, takes half the space and gets the focus.
    pub fn split(&mut self, pane: PaneId, dir: SplitDir) -> Option<PaneId> {
        let index = self.tab_of(pane)?;
        let fresh = self.fresh_pane();
        let tab = &mut self.tabs[index];
        replace_leaf(&mut tab.root, pane, &mut |leaf| PaneNode::Split {
            dir,
            ratio_permille: 500,
            first: Box::new(leaf),
            second: Box::new(PaneNode::Leaf {
                pane: fresh,
                session: None,
            }),
        });
        tab.focus = fresh;
        Some(fresh)
    }

    /// Removes `pane`; its sibling takes the space. A tab without panes is removed, and so the
    /// last pane of a pinned tab stays.
    pub fn close(&mut self, pane: PaneId) {
        let Some(index) = self.tab_of(pane) else {
            return;
        };
        let tab = &mut self.tabs[index];
        if matches!(tab.root, PaneNode::Leaf { .. }) {
            self.close_tab(index);
            return;
        }
        let background = &mut self.background;
        for_each_leaf(&mut tab.root, &mut |id, session| {
            if id == pane {
                background.extend(session.take());
            }
        });
        tab.lose(pane);
    }

    /// Removes the tab at `index`, unless it is pinned; the sessions its panes show keep running.
    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.get(index).is_some_and(|tab| !tab.pinned) {
            self.remove_tab(index);
        }
    }

    fn remove_tab(&mut self, index: usize) {
        let mut tab = self.tabs.remove(index);
        let background = &mut self.background;
        for_each_leaf(&mut tab.root, &mut |_, session| {
            background.extend(session.take());
        });
        if index < self.active_tab || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
    }

    /// Puts back a tab as it was before it, or a pane of it, was closed: to its place, in front.
    /// A pane of it that stayed shows what it shows by now. Where its panes are in several tabs
    /// by now, or in one with others, or one of its sessions is shown in another pane, only the
    /// panes that are missing come back, in one tab of their own. No session is there twice. A
    /// tab of which something stayed is pinned as it is by now.
    pub fn put_back(&mut self, index: usize, mut tab: Tab) {
        let closed = tab.root.clone();
        let of_it = |(pane, session): (PaneId, Option<&SessionId>)| {
            closed.leaf(pane).is_some() || session.is_some_and(|s| closed.pane_of(s).is_some())
        };
        let in_place = |(pane, session): (PaneId, Option<&SessionId>)| {
            let before = session.and_then(|s| closed.pane_of(s));
            closed.leaf(pane).is_some() && before.is_none_or(|before| before == pane)
        };
        let holds = |other: &Tab| other.root.leaves().into_iter().any(of_it);
        let mut rests = (0..self.tabs.len()).filter(|at| holds(&self.tabs[*at]));
        match (rests.next(), rests.next()) {
            (None, _) => {
                let (at, border) = (index.min(self.tabs.len()), self.border());
                let at = if tab.pinned {
                    at.min(border)
                } else {
                    at.max(border)
                };
                self.tabs.insert(at, tab);
                self.active_tab = at;
            }
            (Some(at), None) if self.tabs[at].root.leaves().into_iter().all(in_place) => {
                let rest = std::mem::replace(&mut self.tabs[at], tab);
                self.tabs[at].pinned = rest.pinned;
                for_each_leaf(&mut self.tabs[at].root, &mut |pane, slot| {
                    if let Some(session) = rest.root.leaf(pane) {
                        *slot = session.cloned();
                    }
                });
                self.active_tab = at;
            }
            _ => {
                let shown = self.sessions();
                let missing = |(pane, session): (PaneId, Option<&SessionId>)| {
                    self.tab_of(pane).is_none() && session.is_some_and(|s| !shown.contains(s))
                };
                let (back, stays): (Vec<_>, Vec<_>) =
                    closed.leaves().into_iter().partition(|leaf| missing(*leaf));
                if back.is_empty() {
                    return;
                }
                for (pane, _) in stays {
                    tab.lose(pane);
                }
                self.tabs.push(Tab {
                    name: (self.tabs.len() + 1).to_string(),
                    title: None,
                    pinned: false,
                    ..tab
                });
                self.active_tab = self.tabs.len() - 1;
            }
        }
        let shown = self.sessions();
        self.background.retain(|s| !shown.contains(s));
    }

    /// How many tabs are pinned: they are the first ones.
    fn border(&self) -> usize {
        self.tabs.iter().take_while(|tab| tab.pinned).count()
    }

    /// Pins the tab that has `pane`, behind the last pinned one, or takes its pin away, which
    /// puts it before the first that has none. The tab in front stays in front. `false`: it is so
    /// already, or the pane is not here.
    pub fn pin_tab(&mut self, pane: PaneId, pinned: bool) -> bool {
        self.change(|layout| {
            let (from, border) = (layout.tab_of(pane)?, layout.border());
            if layout.tabs[from].pinned == pinned {
                return None;
            }
            layout.tabs[from].pinned = pinned;
            layout.place_tab(
                from,
                if pinned {
                    border
                } else {
                    border.saturating_sub(1)
                },
            );
            Some(())
        })
    }

    /// Whether closing `what` leaves it as it is, because it is all of a pinned tab. A surface
    /// asks this before it ends the programs in it.
    pub fn keeps(&self, what: Panes) -> bool {
        self.tab_of(what.pane())
            .is_some_and(|at| self.tabs[at].pinned && self.is_whole_tab(what, at))
    }

    /// For tabs from a program that knows no pins: one that holds a pane of a tab pinned in
    /// `stored` is pinned, no other is, and the pinned ones are put first. The tab in front stays
    /// in front.
    pub fn keep_pins_of(&mut self, stored: &Layout) {
        let is_pinned = |pane| {
            let mut pinned = stored.tabs.iter().filter(|tab| tab.pinned);
            pinned.any(|tab| contains(&tab.root, pane))
        };
        for tab in &mut self.tabs {
            tab.pinned = tab.root.leaves().iter().any(|(pane, _)| is_pinned(*pane));
        }
        let front = self.active().map(|tab| tab.focus);
        self.tabs.sort_by_key(|tab| !tab.pinned);
        if let Some(at) = front.and_then(|pane| self.tab_of(pane)) {
            self.active_tab = at;
        }
    }

    /// Moves the tab at `from` to the place `to`; the tab in front stays in front. It stays among
    /// the pinned tabs, or among the others: a place beyond the border is the last one before it.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let border = self.border();
        let to = if from < border {
            to.min(border - 1)
        } else {
            to.max(border)
        };
        self.place_tab(from, to);
    }

    /// Moves the tab at `from` to the place `to`, wherever the border is.
    fn place_tab(&mut self, from: usize, to: usize) {
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        let front = self.active_tab;
        self.active_tab = match front {
            at if at == from => to,
            at if from < at && at <= to => at - 1,
            at if to <= at && at < from => at + 1,
            at => at,
        };
    }

    /// Puts `what` at the given side of `of`, where it takes half of that room. A tab brings
    /// all its panes as they stand; the tab it came from is gone, and the one it came into
    /// keeps its name. Where one pane goes away, its sibling takes the space, and a tab without
    /// panes is removed. Every pane keeps its number and its session, and none goes to the
    /// background. What was moved is in front with its chosen pane.
    ///
    /// `true`: it was moved. `false`: the layout is exactly as it was, sizes, chosen panes and
    /// the tab in front included. That is so when the panes stand to each other like that
    /// already (three side by side are the same whichever two were split first), when `what`
    /// would go beside itself or into its own tab as a whole, and when a pane is not here.
    pub fn move_beside(&mut self, what: Panes, side: Direction, of: Panes) -> bool {
        self.change(|layout| {
            let (from, to) = (layout.tab_of(what.pane())?, layout.tab_of(of.pane())?);
            let whole = layout.is_whole_tab(what, from);
            if what == of || (whole && from == to) {
                return None;
            }
            let moved = layout.take_out(what, from);
            let to = if whole && from < to { to - 1 } else { to };
            let tab = &mut layout.tabs[to];
            tab.focus = moved.focus;
            match of {
                Panes::One(pane) => {
                    replace_leaf(&mut tab.root, pane, &mut |leaf| {
                        halves(leaf, side, moved.root.clone())
                    });
                }
                Panes::Tab(_) => tab.root = halves(tab.root.clone(), side, moved.root),
            }
            layout.active_tab = to;
            Some(())
        })
    }

    /// Puts `what` into the row of tabs at `gap`, counted before anything moves: 0 is before the
    /// first tab, the number of tabs is behind the last one.
    ///
    /// A pane that has others beside it becomes a tab of its own, named by its place like a new
    /// one, and is in front; its sibling takes its space. A pane that is alone is its tab: like
    /// any whole tab it goes there with its name, and the tab in front stays in front. Every
    /// pane keeps its number and its session, and none goes to the background.
    ///
    /// Before a pinned tab it is pinned, and behind the first that is not pinned it is not. At
    /// the border between them a tab is what it was, and a pane that gets its own is not pinned.
    ///
    /// `true`: it was moved. `false`: the layout is exactly as it was, because the tab stands
    /// there already, or the pane or the gap is not here.
    pub fn move_to_row(&mut self, what: Panes, gap: usize) -> bool {
        self.change(|layout| {
            let from = layout.tab_of(what.pane())?;
            if gap > layout.tabs.len() {
                return None;
            }
            let border = layout.border();
            if layout.is_whole_tab(what, from) {
                let tab = &mut layout.tabs[from];
                tab.pinned = gap < border || (gap == border && tab.pinned);
                layout.place_tab(from, if from < gap { gap - 1 } else { gap });
            } else {
                let mut tab = layout.take_out(what, from);
                tab.pinned = gap < border;
                layout.tabs.insert(gap, tab);
                layout.active_tab = gap;
            }
            Some(())
        })
    }

    /// Makes a change only if the panes stand differently after it, or other tabs are pinned;
    /// whether that is so.
    fn change(&mut self, change: impl FnOnce(&mut Layout) -> Option<()>) -> bool {
        let standing = |layout: &Layout| -> Vec<(bool, Standing)> {
            let tabs = layout.tabs.iter();
            tabs.map(|tab| (tab.pinned, standing(&tab.root))).collect()
        };
        let mut after = self.clone();
        let changed = change(&mut after).is_some() && standing(&after) != standing(self);
        if changed {
            *self = after;
        }
        changed
    }

    /// Whether `what`, which is in the tab at `index`, is all of it.
    fn is_whole_tab(&self, what: Panes, index: usize) -> bool {
        matches!(what, Panes::Tab(_)) || matches!(self.tabs[index].root, PaneNode::Leaf { .. })
    }

    /// Takes `what` out of the tab at `index`, as a tab. Its sessions do not go to the background.
    fn take_out(&mut self, what: Panes, index: usize) -> Tab {
        if self.is_whole_tab(what, index) {
            return self.tabs.remove(index);
        }
        let (pane, tab) = (what.pane(), &mut self.tabs[index]);
        let session = tab.root.leaf(pane).flatten().cloned();
        tab.lose(pane);
        Tab {
            name: (self.tabs.len() + 1).to_string(),
            title: None,
            root: PaneNode::Leaf { pane, session },
            focus: pane,
            pinned: false,
        }
    }

    /// Grows `pane` by `delta_permille` of its split (negative shrinks), within 10–90 %.
    pub fn resize(&mut self, pane: PaneId, delta_permille: i16) {
        for tab in &mut self.tabs {
            if let Resized::Applied = resize_in(&mut tab.root, pane, i32::from(delta_permille)) {
                return;
            }
        }
    }

    /// Moves the split of `handle` (in the active tab) so its first child ends at `col` (side by
    /// side) or `row` (stacked), within 10–90 % (session-3 F-6).
    pub fn drag_split(&mut self, handle: &SplitHandle, col: u16, row: u16) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let mut node = &mut tab.root;
        for &second in &handle.path {
            let PaneNode::Split {
                first,
                second: other,
                ..
            } = node
            else {
                return;
            };
            node = if second { other } else { first };
        }
        let PaneNode::Split { ratio_permille, .. } = node else {
            return;
        };
        let (start, at, total) = match handle.dir {
            SplitDir::SideBySide => (handle.area.x, col, handle.area.width),
            SplitDir::Stacked => (handle.area.y, row, handle.area.height),
        };
        if total == 0 {
            return;
        }
        let wanted = u32::from(at.saturating_sub(start)) + 1;
        let total = u32::from(total);
        *ratio_permille =
            clamp_ratio(i32::try_from((wanted * 1000).div_ceil(total)).unwrap_or(i32::MAX));
    }

    /// Opens a new tab with one empty pane and makes it active.
    pub fn new_tab(&mut self, name: &str) -> PaneId {
        let pane = self.fresh_pane();
        self.tabs.push(Tab {
            name: name.to_owned(),
            title: None,
            root: PaneNode::Leaf {
                pane,
                session: None,
            },
            focus: pane,
            pinned: false,
        });
        self.active_tab = self.tabs.len() - 1;
        pane
    }

    /// Whether a pane shows the session, or its pane was closed while it went on.
    pub fn has(&self, session: &SessionId) -> bool {
        self.is_background(session)
            || self
                .tabs
                .iter()
                .any(|tab| tab.root.pane_of(session).is_some())
    }

    /// Whether `session` runs on without a pane because its pane was closed.
    pub fn is_background(&self, session: &SessionId) -> bool {
        self.background.contains(session)
    }

    pub fn assign(&mut self, pane: PaneId, session: SessionId) {
        self.background.retain(|s| *s != session);
        let mut session = Some(session);
        for tab in &mut self.tabs {
            for_each_leaf(&mut tab.root, &mut |id, slot| {
                if id == pane {
                    *slot = session.take();
                }
            });
        }
    }

    /// The sessions in the panes, tab by tab.
    pub fn sessions(&self) -> Vec<SessionId> {
        let shown = self.tabs.iter().flat_map(|tab| tab.root.sessions());
        shown.cloned().collect()
    }

    /// Empties every pane whose session is not in `alive` (D-5).
    pub fn clear_sessions_not_in(&mut self, alive: &[SessionId]) {
        self.background.retain(|s| alive.contains(s));
        for tab in &mut self.tabs {
            for_each_leaf(&mut tab.root, &mut |_, slot| {
                if slot.as_ref().is_some_and(|s| !alive.contains(s)) {
                    *slot = None;
                }
            });
        }
    }

    /// Takes away the tabs in which no pane has a session, also pinned ones. The tab in front
    /// stays in front, or the one before it comes there.
    pub fn drop_empty_tabs(&mut self) {
        for index in (0..self.tabs.len()).rev() {
            if self.tabs[index].root.sessions().is_empty() {
                self.remove_tab(index);
            }
        }
    }

    /// Moves the active tab's focus to the nearest pane in `direction`, if any.
    pub fn move_focus(&mut self, direction: Direction, area: Rect) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let rects = pane_rects(tab, area);
        let Some(&(_, cur)) = rects.iter().find(|(id, _)| *id == tab.focus) else {
            return;
        };
        let best = rects
            .iter()
            .filter(|(id, _)| *id != tab.focus)
            .filter_map(|(id, r)| {
                let (distance, shared) = match direction {
                    Direction::Right if r.x >= cur.x + cur.width => (
                        r.x - (cur.x + cur.width),
                        overlap(cur.y, cur.height, r.y, r.height),
                    ),
                    Direction::Left if r.x + r.width <= cur.x => (
                        cur.x - (r.x + r.width),
                        overlap(cur.y, cur.height, r.y, r.height),
                    ),
                    Direction::Down if r.y >= cur.y + cur.height => (
                        r.y - (cur.y + cur.height),
                        overlap(cur.x, cur.width, r.x, r.width),
                    ),
                    Direction::Up if r.y + r.height <= cur.y => (
                        cur.y - (r.y + r.height),
                        overlap(cur.x, cur.width, r.x, r.width),
                    ),
                    _ => return None,
                };
                (shared > 0).then_some((distance, std::cmp::Reverse(shared), *id))
            })
            .min_by_key(|(distance, shared, _)| (*distance, *shared));
        if let Some((_, _, id)) = best {
            tab.focus = id;
        }
    }
}

/// A split found under the mouse: its place in the tab's tree and the area it divides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitHandle {
    /// `false` = first child, `true` = second child, from the root down to the split.
    path: Vec<bool>,
    dir: SplitDir,
    area: Rect,
    /// The first child's last column (side by side) or row (stacked) when it was found.
    first_end: u16,
}

impl SplitHandle {
    pub fn dir(&self) -> SplitDir {
        self.dir
    }

    /// The first child's last column or row when the border was found; a grab one cell
    /// further (the second child's edge) is offset by one so the border follows the mouse.
    pub fn first_end(&self) -> u16 {
        self.first_end
    }
}

fn child_areas(dir: SplitDir, ratio_permille: u16, area: Rect) -> (Rect, Rect) {
    match dir {
        SplitDir::SideBySide => {
            let w = share(area.width, ratio_permille);
            (
                Rect { width: w, ..area },
                Rect {
                    x: area.x + w,
                    width: area.width - w,
                    ..area
                },
            )
        }
        SplitDir::Stacked => {
            let h = share(area.height, ratio_permille);
            (
                Rect { height: h, ..area },
                Rect {
                    y: area.y + h,
                    height: area.height - h,
                    ..area
                },
            )
        }
    }
}

fn find_border(
    node: &PaneNode,
    area: Rect,
    col: u16,
    row: u16,
    path: &mut Vec<bool>,
) -> Option<SplitHandle> {
    let PaneNode::Split {
        dir,
        ratio_permille,
        first,
        second,
    } = node
    else {
        return None;
    };
    let (a, b) = child_areas(*dir, *ratio_permille, area);
    for (child, child_area, side) in [(first, a, false), (second, b, true)] {
        path.push(side);
        if let Some(found) = find_border(child, child_area, col, row, path) {
            return Some(found);
        }
        path.pop();
    }
    let inside =
        col >= area.x && col < area.x + area.width && row >= area.y && row < area.y + area.height;
    // Each pane draws its own border, so the line between two panes is two cells wide.
    let on_border = match dir {
        SplitDir::SideBySide => col + 1 == b.x || col == b.x,
        SplitDir::Stacked => row + 1 == b.y || row == b.y,
    };
    let first_end = match dir {
        SplitDir::SideBySide => b.x.saturating_sub(1),
        SplitDir::Stacked => b.y.saturating_sub(1),
    };
    (inside && on_border).then(|| SplitHandle {
        path: path.clone(),
        dir: *dir,
        area,
        first_end,
    })
}

/// The split whose border lies under (`col`, `row`) when `tab` fills `area`; the deepest wins.
pub fn split_border_at(tab: &Tab, area: Rect, col: u16, row: u16) -> Option<SplitHandle> {
    find_border(&tab.root, area, col, row, &mut Vec::new())
}

/// Where each pane of `tab` sits inside `area`, in tree order.
pub fn pane_rects(tab: &Tab, area: Rect) -> Vec<(PaneId, Rect)> {
    let mut out = Vec::new();
    collect_rects(&tab.root, area, &mut out);
    out
}

/// The key a workspace is stored under: absolute, `/`-separated, no trailing separator,
/// lowercase on Windows where paths are case-insensitive (Review Focus 3).
pub fn workspace_key(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute.to_string_lossy().replace('\\', "/");
    let trimmed = text.trim_end_matches('/');
    let key = if trimmed.is_empty() { "/" } else { trimmed };
    if cfg!(windows) {
        key.to_lowercase()
    } else {
        key.to_owned()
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
        height: 40,
    };

    fn sid(c: char) -> SessionId {
        SessionId::parse(&format!("ses_{:032x}", u32::from(c))).unwrap()
    }

    fn leaves(node: &PaneNode) -> Vec<(PaneId, Option<SessionId>)> {
        match node {
            PaneNode::Leaf { pane, session } => vec![(*pane, session.clone())],
            PaneNode::Split { first, second, .. } => [leaves(first), leaves(second)].concat(),
        }
    }

    #[test]
    fn split_creates_pane_with_half_ratio() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        let new = layout.split(first, SplitDir::SideBySide).unwrap();
        let tab = layout.active().unwrap();
        assert_eq!(tab.focus, new);
        match &tab.root {
            PaneNode::Split {
                dir,
                ratio_permille,
                ..
            } => assert_eq!((*dir, *ratio_permille), (SplitDir::SideBySide, 500)),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            leaves(&tab.root),
            vec![(first, Some(sid('a'))), (new, None)]
        );
    }

    #[test]
    fn resize_is_clamped_between_10_and_90_percent() {
        let mut layout = Layout::new(None);
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::Stacked).unwrap();
        layout.resize(first, 1000);
        let ratio = |l: &Layout| match &l.active().unwrap().root {
            PaneNode::Split { ratio_permille, .. } => *ratio_permille,
            _ => 0,
        };
        assert_eq!(ratio(&layout), MAX_RATIO);
        layout.resize(second, 50);
        assert_eq!(ratio(&layout), MAX_RATIO - 50);
        layout.resize(first, -2000);
        assert_eq!(ratio(&layout), MIN_RATIO);
    }

    #[test]
    fn closing_a_pane_gives_its_space_to_the_sibling() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::SideBySide).unwrap();
        layout.close(second);
        let tab = layout.active().unwrap();
        assert_eq!(
            tab.root,
            PaneNode::Leaf {
                pane: first,
                session: Some(sid('a'))
            }
        );
        assert_eq!(tab.focus, first);
    }

    #[test]
    fn close_last_pane_in_tab_removes_tab() {
        let mut layout = Layout::new(None);
        let only = layout.active().unwrap().focus;
        let second_tab_pane = layout.new_tab("2");
        assert_eq!((layout.tabs.len(), layout.active_tab), (2, 1));
        layout.close(second_tab_pane);
        assert_eq!((layout.tabs.len(), layout.active_tab), (1, 0));
        assert_eq!(layout.active().unwrap().focus, only);
    }

    #[test]
    fn a_closed_pane_s_session_is_put_in_the_background_until_it_is_shown_again() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::SideBySide).unwrap();
        layout.assign(second, sid('b'));
        assert!(!layout.is_background(&sid('b')));
        layout.close(second);
        assert!(layout.is_background(&sid('b')));
        layout.close_tab(0);
        assert!(layout.is_background(&sid('a')));
        let pane = layout.new_tab("1");
        layout.assign(pane, sid('b'));
        assert!(!layout.is_background(&sid('b')));
        layout.clear_sessions_not_in(&[sid('b')]);
        assert!(!layout.is_background(&sid('a')), "it has ended");
        // A layout stored by an earlier version has no such list.
        let old = serde_json::to_string(&Layout::new(None)).unwrap();
        assert!(!old.contains("background"));
        assert_eq!(
            serde_json::from_str::<Layout>(&old).unwrap(),
            Layout::new(None)
        );
    }

    #[test]
    fn clear_sessions_not_in_keeps_panes_empty() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::Stacked).unwrap();
        layout.assign(second, sid('b'));
        layout.clear_sessions_not_in(&[sid('b')]);
        assert_eq!(
            leaves(&layout.active().unwrap().root),
            vec![(first, None), (second, Some(sid('b')))]
        );
    }

    #[test]
    fn a_layout_saved_before_titles_existed_still_opens() {
        let old = r#"{"tabs":[{"name":"1","root":{"Leaf":{"pane":0,"session":null}},"focus":0}],"active_tab":0,"next_pane":1}"#;
        let layout: Layout = serde_json::from_str(old).unwrap();
        assert_eq!(layout, Layout::new(None));
        assert_eq!(
            serde_json::to_string(&layout).unwrap(),
            old,
            "and an older service can read what is written without a title"
        );
    }

    #[test]
    fn a_moved_tab_keeps_the_same_one_in_front() {
        for front in 0..4 {
            for from in 0..5 {
                for to in 0..5 {
                    let mut layout = Layout::new(None);
                    for name in ["2", "3", "4"] {
                        layout.new_tab(name);
                    }
                    layout.active_tab = front;
                    let names = |l: &Layout| -> Vec<String> {
                        l.tabs.iter().map(|t| t.name.clone()).collect()
                    };
                    let (before, shown) = (names(&layout), layout.tabs[front].name.clone());
                    layout.move_tab(from, to);
                    let mut wanted = before.clone();
                    if from < 4 && to < 4 {
                        let moved = wanted.remove(from);
                        wanted.insert(to, moved);
                    }
                    assert_eq!(names(&layout), wanted, "{from} to {to}");
                    assert_eq!(layout.tabs[layout.active_tab].name, shown);
                }
            }
        }
    }

    #[test]
    fn closing_a_tab_keeps_the_right_one_active() {
        let mut layout = Layout::new(Some(sid('a')));
        layout.new_tab("2");
        layout.new_tab("3");
        layout.active_tab = 1;
        layout.close_tab(0);
        assert_eq!((layout.tabs.len(), layout.active_tab), (2, 0));
        assert_eq!(layout.active().unwrap().name, "2");
        layout.close_tab(0);
        layout.close_tab(0);
        assert!(layout.active().is_none());
        layout.close_tab(5);
    }

    #[test]
    fn layout_json_round_trips() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        layout.split(first, SplitDir::Stacked).unwrap();
        layout.new_tab("ikinci sekme");
        let json = serde_json::to_string(&layout).unwrap();
        let back: Layout = serde_json::from_str(&json).unwrap();
        assert_eq!(back, layout);
        // Ids stay unique after a round trip.
        let mut back = back;
        let p = back.active().unwrap().focus;
        let fresh = back.split(p, SplitDir::SideBySide).unwrap();
        assert!(
            back.tabs
                .iter()
                .flat_map(|t| leaves(&t.root))
                .filter(|(id, _)| *id == fresh)
                .count()
                == 1
        );
    }

    #[test]
    fn pane_rects_cover_the_area_without_overlap() {
        let mut layout = Layout::new(None);
        let first = layout.active().unwrap().focus;
        let right = layout.split(first, SplitDir::SideBySide).unwrap();
        let bottom_right = layout.split(right, SplitDir::Stacked).unwrap();
        let rects = pane_rects(layout.active().unwrap(), AREA);
        assert_eq!(
            rects,
            vec![
                (
                    first,
                    Rect {
                        x: 0,
                        y: 0,
                        width: 50,
                        height: 40
                    }
                ),
                (
                    right,
                    Rect {
                        x: 50,
                        y: 0,
                        width: 50,
                        height: 20
                    }
                ),
                (
                    bottom_right,
                    Rect {
                        x: 50,
                        y: 20,
                        width: 50,
                        height: 20
                    }
                ),
            ]
        );
    }

    #[test]
    fn focus_moves_to_the_nearest_pane_in_the_direction() {
        let mut layout = Layout::new(None);
        let left = layout.active().unwrap().focus;
        let right = layout.split(left, SplitDir::SideBySide).unwrap();
        let bottom_right = layout.split(right, SplitDir::Stacked).unwrap();
        layout.move_focus(Direction::Up, AREA);
        assert_eq!(layout.active().unwrap().focus, right);
        layout.move_focus(Direction::Left, AREA);
        assert_eq!(layout.active().unwrap().focus, left);
        layout.move_focus(Direction::Left, AREA);
        assert_eq!(layout.active().unwrap().focus, left);
        layout.move_focus(Direction::Right, AREA);
        assert!([right, bottom_right].contains(&layout.active().unwrap().focus));
    }

    #[cfg(windows)]
    #[test]
    fn wr_ac8_turkish_and_differently_cased_paths_map_to_same_workspace() {
        assert_eq!(
            workspace_key(Path::new(r"C:\Projeler\Ön-Yüz")),
            workspace_key(Path::new(r"c:\projeler\ön-yüz\"))
        );
        assert_eq!(
            workspace_key(Path::new(r"C:\Projeler\Ön-Yüz")),
            "c:/projeler/ön-yüz"
        );
    }

    #[test]
    fn workspace_key_has_no_trailing_separator() {
        let key = workspace_key(Path::new("/tmp/proje/"));
        assert!(!key.ends_with('/'), "{key}");
    }

    #[test]
    fn split_border_is_found_at_its_column() {
        let mut layout = Layout::new(None);
        let first = layout.active().unwrap().focus;
        let right = layout.split(first, SplitDir::SideBySide).unwrap();
        layout.split(right, SplitDir::Stacked).unwrap();
        let tab = layout.active().unwrap();
        // The side-by-side border: the left pane's right edge (49) and the right pane's left edge (50).
        for col in [49, 50] {
            let handle = split_border_at(tab, AREA, col, 10).unwrap();
            assert_eq!(handle.dir(), SplitDir::SideBySide, "col {col}");
        }
        // The stacked border inside the right half: rows 19 and 20.
        assert_eq!(
            split_border_at(tab, AREA, 70, 20).unwrap().dir(),
            SplitDir::Stacked
        );
        assert!(split_border_at(tab, AREA, 20, 10).is_none());
        assert!(
            split_border_at(tab, AREA, 20, 20).is_none(),
            "the left pane has no stacked border"
        );
    }

    #[test]
    fn dragging_a_border_moves_the_split_within_limits() {
        let mut layout = Layout::new(None);
        let first = layout.active().unwrap().focus;
        let right = layout.split(first, SplitDir::SideBySide).unwrap();
        let handle = split_border_at(layout.active().unwrap(), AREA, 49, 5).unwrap();
        layout.drag_split(&handle, 69, 5);
        let rects = pane_rects(layout.active().unwrap(), AREA);
        assert_eq!(
            rects[0].1.width, 70,
            "the left pane now ends at the dragged column"
        );
        assert_eq!(
            rects[1],
            (
                right,
                Rect {
                    x: 70,
                    y: 0,
                    width: 30,
                    height: 40
                }
            )
        );
        layout.drag_split(&handle, 0, 5);
        assert_eq!(ratio(&layout), MIN_RATIO);
        layout.drag_split(&handle, 99, 5);
        assert_eq!(ratio(&layout), MAX_RATIO);
    }

    fn ratio(layout: &Layout) -> u16 {
        match &layout.active().unwrap().root {
            PaneNode::Split { ratio_permille, .. } => *ratio_permille,
            PaneNode::Leaf { .. } => panic!("no split"),
        }
    }

    #[test]
    fn a_closed_tab_or_pane_comes_back_to_its_place() {
        let mut layout = Layout::new(Some(sid('a')));
        let first = layout.active().unwrap().focus;
        let second = layout.split(first, SplitDir::SideBySide).unwrap();
        layout.assign(second, sid('b'));
        let third = layout.new_tab("2");
        layout.assign(third, sid('c'));
        layout.active_tab = 0;
        let before = layout.clone();
        let tab = layout.tabs[0].clone();
        layout.close_tab(0);
        layout.put_back(0, tab.clone());
        assert_eq!(layout, before);
        layout.close(second);
        layout.put_back(0, tab.clone());
        assert_eq!(layout, before);
        // Beside the rest of it something new was opened meanwhile: that stays.
        layout.close(second);
        let new = layout.split(first, SplitDir::Stacked).unwrap();
        layout.assign(new, sid('d'));
        layout.put_back(0, tab);
        let all = [sid('a'), sid('d'), sid('c'), sid('b')];
        assert_eq!(layout.sessions(), all);
        assert_eq!(layout.active_tab, 2);
        assert!(!layout.is_background(&sid('b')));
    }

    /// The pane that shows `sid(c)` in the pictures below.
    fn pane(c: char) -> PaneId {
        PaneId(u32::from(c) - u32::from('a'))
    }

    /// A layout from its picture. `(a|b)` are side by side and `(a/b)` one above the other, in
    /// halves; in `(a|7b)` the first has 70 %. `*` stands before the tab in front, `!` before a
    /// pinned one, and the chosen pane of a tab is a capital letter.
    fn drawn(picture: &str) -> Layout {
        fn node(rest: &mut std::iter::Peekable<std::str::Chars>, chosen: &mut PaneId) -> PaneNode {
            let c = rest.next().unwrap();
            if c != '(' {
                let id = c.to_ascii_lowercase();
                if c.is_ascii_uppercase() {
                    *chosen = pane(id);
                }
                return PaneNode::Leaf {
                    pane: pane(id),
                    session: Some(sid(id)),
                };
            }
            let first = Box::new(node(rest, chosen));
            let dir = match rest.next().unwrap() {
                '|' => SplitDir::SideBySide,
                _ => SplitDir::Stacked,
            };
            let tenths = rest.next_if(char::is_ascii_digit);
            let tenths = tenths.and_then(|c| c.to_digit(10)).unwrap_or(5);
            let second = Box::new(node(rest, chosen));
            assert_eq!(rest.next(), Some(')'));
            PaneNode::Split {
                dir,
                ratio_permille: u16::try_from(tenths * 100).unwrap(),
                first,
                second,
            }
        }
        let mut layout = Layout::new(None);
        layout.next_pane = 26;
        layout.tabs.clear();
        for (at, tab) in picture.split(' ').enumerate() {
            if tab.starts_with('*') {
                layout.active_tab = at;
            }
            let mut focus = PaneId(u32::MAX);
            let mut rest = tab.trim_start_matches(['*', '!']).chars().peekable();
            let root = node(&mut rest, &mut focus);
            layout.tabs.push(Tab {
                name: (at + 1).to_string(),
                title: None,
                root,
                focus,
                pinned: tab.contains('!'),
            });
        }
        layout
    }

    fn picture(layout: &Layout) -> String {
        fn node(from: &PaneNode, chosen: PaneId) -> String {
            match from {
                PaneNode::Leaf { pane: id, session } => {
                    let c = char::from(b'a' + u8::try_from(id.0).unwrap());
                    assert_eq!(*session, Some(sid(c)), "it keeps its pane");
                    let shown = if *id == chosen {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    };
                    shown.to_string()
                }
                PaneNode::Split {
                    dir,
                    ratio_permille,
                    first,
                    second,
                } => {
                    let line = match dir {
                        SplitDir::SideBySide => '|',
                        SplitDir::Stacked => '/',
                    };
                    let tenths = match ratio_permille {
                        500 => String::new(),
                        other => (other / 100).to_string(),
                    };
                    let (first, second) = (node(first, chosen), node(second, chosen));
                    format!("({first}{line}{tenths}{second})")
                }
            }
        }
        let tabs = layout.tabs.iter().enumerate().map(|(at, tab)| {
            let front = if at == layout.active_tab { "*" } else { "" };
            let pin = if tab.pinned { "!" } else { "" };
            format!("{front}{pin}{}", node(&tab.root, tab.focus))
        });
        tabs.collect::<Vec<_>>().join(" ")
    }

    const SIDES: [Direction; 4] = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];

    fn one(c: char) -> Panes {
        Panes::One(pane(c))
    }

    fn tab(c: char) -> Panes {
        Panes::Tab(pane(c))
    }

    /// Moves in the layout of `before` and says that something changed.
    fn beside(before: &str, what: Panes, side: Direction, of: Panes) -> String {
        let mut layout = drawn(before);
        assert!(
            layout.move_beside(what, side, of),
            "{before}: {what:?} {side:?} {of:?}"
        );
        picture(&layout)
    }

    #[test]
    fn ac_1_a_pane_and_a_tab_go_to_each_side_of_a_pane_and_of_all_panes() {
        let before = "*(A|7b) (c/3D)";
        let cases = [
            (
                one('b'),
                one('c'),
                [
                    "A *((B|c)/3d)",
                    "A *((c|B)/3d)",
                    "A *((B/c)/3d)",
                    "A *((c/B)/3d)",
                ],
            ),
            (
                one('b'),
                tab('c'),
                [
                    "A *(B|(c/3d))",
                    "A *((c/3d)|B)",
                    "A *(B/(c/3d))",
                    "A *((c/3d)/B)",
                ],
            ),
            (
                tab('b'),
                one('c'),
                [
                    "*(((A|7b)|c)/3d)",
                    "*((c|(A|7b))/3d)",
                    "*(((A|7b)/c)/3d)",
                    "*((c/(A|7b))/3d)",
                ],
            ),
            (
                tab('b'),
                tab('c'),
                [
                    "*((A|7b)|(c/3d))",
                    "*((c/3d)|(A|7b))",
                    "*((A|7b)/(c/3d))",
                    "*((c/3d)/(A|7b))",
                ],
            ),
        ];
        for (what, of, after) in cases {
            for (side, after) in SIDES.into_iter().zip(after) {
                assert_eq!(beside(before, what, side, of), after, "{what:?} {of:?}");
            }
        }
    }

    #[test]
    fn ac_1_what_goes_away_leaves_its_room_and_an_empty_tab_goes() {
        use Direction::{Down, Left, Right};
        // Three panes into a tab with two.
        let three = beside("*(a|(B/3c)) (d|E)", tab('a'), Right, one('d'));
        assert_eq!(three, "*((d|(a|(B/3c)))|e)");
        // The last pane of a tab, before and behind the other tab.
        assert_eq!(beside("*A (b|C)", one('a'), Down, one('b')), "*((b/A)|c)");
        assert_eq!(
            beside("(b|C) *A D", one('a'), Down, one('b')),
            "*((b/A)|c) D"
        );
        // Inside one tab, beside all panes and beside one.
        assert_eq!(
            beside("*(a|7(B/c))", one('c'), Left, tab('c')),
            "*(C|(a|7b))"
        );
        assert_eq!(
            beside("*(a|7(B/3c))", one('a'), Down, one('b')),
            "*((b/A)/3c)"
        );
    }

    #[test]
    fn ac_1_what_was_moved_is_in_front_wherever_that_was() {
        for front in 0..3 {
            for (what, of, after) in [
                ('a', 'c', "B *(c|A)"),
                ('c', 'a', "*(a|C) B"),
                ('b', 'c', "A *(c|B)"),
            ] {
                for what in [one(what), tab(what)] {
                    let mut layout = drawn("A B C");
                    layout.active_tab = front;
                    layout.tabs[2].title = Some("Shop".to_owned());
                    let title = layout.tabs[usize::from(of == 'c') * 2].title.clone();
                    assert!(layout.move_beside(what, Direction::Right, one(of)));
                    assert_eq!(picture(&layout), after);
                    let front = layout.active().unwrap();
                    assert_eq!(front.title, title, "the tab it came into keeps its name");
                }
            }
        }
    }

    #[test]
    fn ac_2_a_pane_becomes_a_tab_and_one_that_is_alone_takes_its_tab_along() {
        let named = |before: &str| {
            let mut layout = drawn(before);
            for (tab, title) in layout.tabs.iter_mut().zip(["Shop", "Log", "Api"]) {
                tab.title = Some(title.to_owned());
            }
            layout
        };
        for (gap, after) in ["*B A C D", "A *B C D", "A C *B D", "A C D *B"]
            .into_iter()
            .enumerate()
        {
            let mut layout = named("(a|B) *C D");
            assert!(layout.move_to_row(one('b'), gap));
            assert_eq!(picture(&layout), after);
            let new = layout.active().unwrap();
            assert_eq!((new.name.as_str(), &new.title), ("4", &None));
        }
        // Alone, and with others as a whole tab: the one in front stays there.
        for (what, gap, after) in [
            (one('d'), 0, "D (a|B) *C"),
            (one('d'), 1, "(a|B) D *C"),
            (one('c'), 3, "(a|B) D *C"),
            (tab('a'), 2, "*C (a|B) D"),
            (tab('a'), 3, "*C D (a|B)"),
        ] {
            let mut layout = named("(a|B) *C D");
            let (Panes::One(moved) | Panes::Tab(moved)) = what;
            let before = layout.tabs[layout.tab_of(moved).unwrap()].clone();
            assert!(layout.move_to_row(what, gap), "{what:?} {gap}");
            assert_eq!(picture(&layout), after);
            assert_eq!(layout.tabs[layout.tab_of(moved).unwrap()], before);
        }
    }

    #[test]
    fn ac_3_what_stands_there_already_or_is_not_there_changes_nothing() {
        use Direction::{Down, Left, Right, Up};
        let before = "(a|7(b|3C)) *D (e/2(F|g))";
        let mut cases = vec![
            // Three in a row are three in a row, whichever two of them were split first.
            (one('b'), Right, one('a')),
            (one('a'), Left, one('b')),
            (one('c'), Right, one('b')),
            (one('c'), Right, tab('a')),
            (one('a'), Left, tab('c')),
            (one('e'), Up, tab('f')),
            (one('g'), Right, one('f')),
        ];
        let nobody = 'z';
        for side in SIDES {
            cases.extend([
                (one('a'), side, one('a')),
                (one('d'), side, tab('d')),
                (tab('d'), side, one('d')),
                (tab('a'), side, one('b')),
                (tab('a'), side, tab('c')),
                (one(nobody), side, one('a')),
                (tab(nobody), side, tab('a')),
                (one('a'), side, one(nobody)),
                (tab('a'), side, tab(nobody)),
            ]);
        }
        let layout = drawn(before);
        let bytes = serde_json::to_string(&layout).unwrap();
        for (what, side, of) in cases {
            let mut after = layout.clone();
            let case = format!("{what:?} {side:?} {of:?}");
            assert!(!after.move_beside(what, side, of), "{case}");
            assert_eq!(serde_json::to_string(&after).unwrap(), bytes, "{case}");
        }
        for (what, gap) in [
            (one('d'), 1),
            (one('d'), 2),
            (tab('a'), 0),
            (tab('b'), 1),
            (tab('e'), 3),
            (tab('a'), 4),
            (one('a'), 4),
            (one(nobody), 0),
            (tab(nobody), 0),
        ] {
            let mut after = layout.clone();
            assert!(!after.move_to_row(what, gap), "{what:?} {gap}");
            assert_eq!(serde_json::to_string(&after).unwrap(), bytes);
        }
        // Not the same: there it would stand above one of the two only.
        assert_eq!(
            beside(before, one('e'), Up, one('f')),
            "(a|7(b|3C)) D *((E/f)|g)"
        );
        assert_eq!(
            beside(before, one('b'), Down, one('a')),
            "*((a/B)|7c) D (e/2(F|g))"
        );
    }

    #[test]
    fn ac_4_what_was_taken_back_is_never_there_twice() {
        use Direction::Down;
        type Moves = fn(&mut Layout) -> bool;
        let cases: [(Moves, &str); 6] = [
            // The rest is in two tabs: each alone, or one of them with another terminal.
            (|l| l.move_to_row(one('b'), 1), "A B D *C"),
            (|l| l.move_beside(one('b'), Down, one('d')), "A (d/B) *C"),
            (|l| l.move_beside(one('a'), Down, one('d')), "B (d/A) *C"),
            // It is in one tab, with another terminal.
            (|l| l.move_beside(tab('a'), Down, one('d')), "(d/(A|b)) *C"),
            (|l| l.move_beside(tab('d'), Down, one('b')), "(a|(b/D)) *C"),
            // It is by itself: everything is as before the closing.
            (|l| l.move_beside(one('a'), Down, one('b')), "*(a|(b|C)) D"),
        ];
        for (moves, after) in cases {
            let mut layout = drawn("*(a|(b|C)) D");
            let closed = layout.tabs[0].clone();
            layout.close(pane('c'));
            assert!(layout.is_background(&sid('c')));
            assert!(moves(&mut layout));
            layout.put_back(0, closed);
            assert_eq!(picture(&layout), after);
            assert!(!layout.is_background(&sid('c')));
        }
    }

    #[test]
    fn ac_4_several_that_are_missing_come_back_together() {
        let mut layout = drawn("*((a|b)/3(C|7d)) E");
        let closed = layout.tabs[0].clone();
        layout.close(pane('c'));
        layout.close(pane('d'));
        assert!(layout.move_to_row(one('b'), 2));
        layout.put_back(0, closed);
        assert_eq!(picture(&layout), "A E B *(C|7d)");
    }

    #[test]
    fn ac_4_a_terminal_that_another_pane_shows_by_now_stays_there() {
        // `a` was put in the background and shown again, which gives it another pane.
        let mut layout = drawn("*(a|B)");
        let closed = layout.tabs[0].clone();
        layout.close(pane('b'));
        layout.close(pane('a'));
        let anew = layout.new_tab("1");
        layout.assign(anew, sid('a'));
        layout.put_back(0, closed.clone());
        assert_eq!(layout.sessions(), [sid('a'), sid('b')]);
        assert_eq!(layout.tabs[0].focus, anew);
        // Once more: nothing is missing, so nothing comes.
        let before = layout.clone();
        layout.put_back(0, closed.clone());
        assert_eq!(layout, before);
        // A pane that stayed goes on with what was started in it meanwhile.
        let mut layout = drawn("*(a|B)");
        layout.close(pane('b'));
        layout.assign(pane('a'), sid('f'));
        layout.put_back(0, closed.clone());
        assert_eq!(layout.sessions(), [sid('f'), sid('b')]);
        // Also when that is the terminal of the pane that was closed.
        layout.close(pane('b'));
        layout.assign(pane('a'), sid('b'));
        layout.put_back(0, closed);
        assert_eq!(layout.sessions(), [sid('b')]);
    }

    /// The picture of a layout after a change to the one of `before`.
    fn after(before: &str, change: impl FnOnce(&mut Layout)) -> String {
        let mut layout = drawn(before);
        change(&mut layout);
        picture(&layout)
    }

    #[test]
    fn ac_5_pinning_puts_a_tab_behind_the_last_pinned_one() {
        for (before, c, pinned, wanted) in [
            ("A *B C", 'c', true, "!C A *B"),
            ("A *B C", 'b', true, "*!B A C"),
            ("!A B *C D", 'd', true, "!A !D B *C"),
            // Where it stands already.
            ("!A *B C", 'b', true, "!A *!B C"),
            ("!A !B *!C D", 'a', false, "!B *!C A D"),
            ("*!A !B C", 'b', false, "*!A B C"),
            ("*!A !B", 'a', false, "!B *A"),
            // Any pane names its tab.
            ("A *(b|C)", 'b', true, "*!(b|C) A"),
        ] {
            let mut layout = drawn(before);
            assert!(layout.pin_tab(pane(c), pinned), "{before}: {c}");
            assert_eq!(picture(&layout), wanted, "{before}: {c}");
        }
        // It is so already, or it is not here.
        for (c, pinned) in [('a', true), ('b', false), ('z', true), ('z', false)] {
            let mut layout = drawn("!A *B");
            assert!(!layout.pin_tab(pane(c), pinned), "{c}");
            assert_eq!(layout, drawn("!A *B"));
        }
    }

    #[test]
    fn ac_5_one_step_stays_inside_its_part() {
        for (from, to, wanted) in [
            (0, 1, "!B !A *C D"),
            (1, 0, "!B !A *C D"),
            (2, 3, "!A !B D *C"),
            (3, 2, "!A !B D *C"),
            // At the border, and farther than the part goes.
            (1, 2, "!A !B *C D"),
            (2, 1, "!A !B *C D"),
            (0, 3, "!B !A *C D"),
            (3, 0, "!A !B D *C"),
        ] {
            let after = after("!A !B *C D", |l| l.move_tab(from, to));
            assert_eq!(after, wanted, "{from} to {to}");
        }
    }

    #[test]
    fn ac_5_a_gap_among_the_pinned_ones_pins_and_one_behind_the_others_unpins() {
        let before = "!A !(b|C) *D E";
        for (what, gap, wanted) in [
            // One that is not pinned, before each pinned one, and at the border.
            (tab('e'), 0, "!E !A !(b|C) *D"),
            (tab('d'), 1, "!A *!D !(b|C) E"),
            (one('d'), 1, "!A *!D !(b|C) E"),
            (tab('e'), 2, "!A !(b|C) E *D"),
            // A pinned one: inside, at the border, and behind the first of the others.
            (tab('b'), 0, "!(b|C) !A *D E"),
            (tab('a'), 2, "!(b|C) !A *D E"),
            (tab('a'), 3, "!(b|C) *D A E"),
            (one('a'), 4, "!(b|C) *D E A"),
            (tab('b'), 3, "!A *D (b|C) E"),
            // A pane that gets a tab of its own; the one it leaves stays pinned (P-4).
            (one('c'), 0, "*!C !A !B D E"),
            (one('c'), 1, "!A *!C !B D E"),
            (one('c'), 2, "!A !B *C D E"),
            (one('c'), 4, "!A !B D E *C"),
        ] {
            let mut layout = drawn(before);
            assert!(layout.move_to_row(what, gap), "{what:?} {gap}");
            assert_eq!(picture(&layout), wanted, "{what:?} {gap}");
        }
        // Where it stands already. A tab beside the border is not pinned by staying there.
        for (what, gap) in [
            (tab('a'), 0),
            (tab('a'), 1),
            (tab('b'), 1),
            (tab('b'), 2),
            (tab('d'), 2),
            (tab('d'), 3),
        ] {
            let mut layout = drawn(before);
            assert!(!layout.move_to_row(what, gap), "{what:?} {gap}");
            assert_eq!(layout, drawn(before));
        }
    }

    #[test]
    fn ac_5_what_goes_into_another_tab_has_the_pin_of_that_one() {
        use Direction::Right;
        for (before, what, of, wanted) in [
            // P-6.
            ("!A !B *C", tab('a'), one('c'), "!B *(c|A)"),
            ("!A !B *C", tab('a'), tab('b'), "*!(b|A) C"),
            ("!A *C D", tab('d'), one('a'), "*!(a|D) C"),
            // P-4.
            ("!(a|B) *C", one('b'), one('c'), "!A *(c|B)"),
        ] {
            assert_eq!(beside(before, what, Right, of), wanted, "{before}");
        }
    }

    #[test]
    fn ac_7_a_pinned_tab_is_not_closed() {
        let before = "!A *!(b|C) (d|E) F";
        let tab_at = |index: usize| move |l: &mut Layout| l.close_tab(index);
        let pane_of = |c: char| move |l: &mut Layout| l.close(pane(c));
        assert_eq!(after(before, tab_at(0)), before);
        assert_eq!(after(before, tab_at(1)), before);
        assert_eq!(after(before, pane_of('a')), before);
        // P-4: one of several goes, and then the last one stays.
        let less = after(before, pane_of('c'));
        assert_eq!(less, "!A *!B (d|E) F");
        assert_eq!(after(&less, pane_of('b')), less);
        // The others as before.
        assert_eq!(after(before, tab_at(2)), "!A *!(b|C) F");
        assert_eq!(after(before, pane_of('f')), "!A *!(b|C) (d|E)");

        // What a surface asks before it ends the programs in it.
        let layout = drawn(before);
        for (what, kept) in [
            (one('a'), true),
            (tab('a'), true),
            (one('b'), false),
            (tab('b'), true),
            (one('d'), false),
            (tab('d'), false),
            (tab('z'), false),
        ] {
            assert_eq!(layout.keeps(what), kept, "{what:?}");
        }
    }

    #[test]
    fn ac_7_a_pinned_tab_goes_when_no_pane_of_it_has_a_terminal() {
        let mut layout = drawn("!A !(b|C) !D *E");
        layout.clear_sessions_not_in(&[sid('c'), sid('d')]);
        // P-5: until the workspace is opened again it stays.
        assert_eq!(layout.tabs.len(), 4);
        layout.drop_empty_tabs();
        let left: Vec<_> = layout.tabs.iter().map(|t| (t.focus, t.pinned)).collect();
        assert_eq!(left, [(pane('c'), true), (pane('d'), true)]);
    }

    #[test]
    fn ac_7_what_is_taken_back_stands_in_its_part() {
        // A pane of a pinned tab, which is pinned as it is by now.
        let closed = drawn("*!(a|B) C").tabs[0].clone();
        let mut layout = drawn("*!A C");
        layout.background.push(sid('b'));
        layout.put_back(0, closed.clone());
        assert_eq!(picture(&layout), "*!(a|B) C");
        layout.close(pane('b'));
        layout.pin_tab(pane('a'), false);
        layout.put_back(0, closed.clone());
        assert_eq!(picture(&layout), "*(a|B) C");
        // The rest of it is in two tabs: what is missing gets one that is not pinned.
        let closed = drawn("*!(a|(b|C)) D").tabs[0].clone();
        let mut layout = drawn("!A !B *D");
        layout.put_back(0, closed.clone());
        assert_eq!(picture(&layout), "!A !B D *C");
        // Others were pinned, or unpinned, since the whole tab was closed.
        let whole = drawn("A").tabs[0].clone();
        assert_eq!(after("!B !C *D", |l| l.put_back(0, whole)), "!B !C *A D");
        assert_eq!(after("*D", |l| l.put_back(1, closed)), "*!(a|(b|C)) D");
    }

    /// An older program saved it: its tabs have no pins, and stand as it put them.
    #[test]
    fn ac_8_the_pins_of_the_stored_layout_are_kept() {
        let stored = "!A !(b|C) *D E";
        for (sent, wanted) in [
            ("A (b|C) *D E", "!A !(b|C) *D E"),
            ("D *E A (b|C)", "!A !(b|C) D *E"),
            ("*(b|C) D A E", "*!(b|C) !A D E"),
            // It closed one of them, closed a pane, and opened something new.
            ("*B D E F", "*!B D E F"),
            // It put a pinned one into another, or a pane of one into a tab of its own.
            ("(d|A) *(b|C) E", "!(d|A) *!(b|C) E"),
            ("*C D B E A", "*!C !B !A D E"),
        ] {
            let kept = after(sent, |l| l.keep_pins_of(&drawn(stored)));
            assert_eq!(kept, wanted, "{sent}");
        }
        // Nothing was pinned: it is stored as it came.
        assert_eq!(after("B *A", |l| l.keep_pins_of(&drawn("*A B"))), "B *A");
        // Who does not know pins cannot set one.
        assert_eq!(after("!B *A", |l| l.keep_pins_of(&drawn("*A B"))), "B *A");
    }

    #[test]
    fn ac_6_a_pin_is_written_only_where_there_is_one() {
        let json = |picture: &str| serde_json::to_string(&drawn(picture)).unwrap();
        assert!(!json("*A B").contains("pinned"));
        assert_eq!(json("*!A B").matches(r#""pinned":true"#).count(), 1);
        for picture in ["*A B", "!A *!(b|C) D"] {
            let read: Layout = serde_json::from_str(&json(picture)).unwrap();
            assert_eq!(read, drawn(picture));
        }
    }

    /// Always the same numbers, so that a failure can be repeated.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, end: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % u64::try_from(end).unwrap()).unwrap()
        }
    }

    fn valid_sizes(node: &PaneNode) -> bool {
        match node {
            PaneNode::Leaf { .. } => true,
            PaneNode::Split {
                ratio_permille,
                first,
                second,
                ..
            } => {
                (MIN_RATIO..=MAX_RATIO).contains(ratio_permille)
                    && valid_sizes(first)
                    && valid_sizes(second)
            }
        }
    }

    /// The smallest rectangle around these panes of the tab in front.
    fn room(layout: &Layout, panes: &[PaneId]) -> (u16, u16, u16, u16) {
        let area = Rect {
            x: 0,
            y: 0,
            width: 60_000,
            height: 60_000,
        };
        let rects = pane_rects(layout.active().unwrap(), area);
        let mine = rects.iter().filter(|(id, _)| panes.contains(id));
        mine.fold((u16::MAX, u16::MAX, 0, 0), |(l, t, r, b), (_, rect)| {
            (
                l.min(rect.x),
                t.min(rect.y),
                r.max(rect.x + rect.width),
                b.max(rect.y + rect.height),
            )
        })
    }

    /// `session-11` M-1, M-2, M-3, M-5, M-8 and P-1, over many layouts.
    #[test]
    fn whatever_is_moved_every_session_is_there_once_with_its_pane() {
        let ids = |root: &PaneNode| -> Vec<PaneId> { root.leaves().iter().map(|l| l.0).collect() };
        let (mut moved, mut stayed, mut back, mut pins) = (0, 0, 0, 0);
        for seed in 1..=400 {
            let mut by = Numbers(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
            let mut layout = drawn("*A");
            let mut closed: Vec<(usize, Tab)> = Vec::new();
            // Which pane each session has got, and which of them are shown.
            let mut home = vec![(pane('a'), sid('a'))];
            let mut shown = vec![sid('a')];
            for step in 0..60 {
                let case = format!("seed {seed}, step {step}");
                let all: Vec<PaneId> = layout.tabs.iter().flat_map(|t| ids(&t.root)).collect();
                // Now and then one that is not there.
                let mut any = || all.get(by.below(all.len() + 1)).copied();
                let (a, b) = (any(), any());
                let (a, b) = (a.unwrap_or(PaneId(999)), b.unwrap_or(PaneId(999)));
                let kind = |tab: bool, id| if tab { Panes::Tab(id) } else { Panes::One(id) };
                let what = kind(by.below(3) == 0, a);
                let before = layout.clone();
                let new = |layout: &mut Layout, id: PaneId, home: &mut Vec<_>| {
                    let name = format!("ses_{:032x}", id.0);
                    let session = SessionId::parse(&name).unwrap();
                    layout.assign(id, session.clone());
                    home.push((id, session.clone()));
                    session
                };
                match by.below(9) {
                    0 | 1 if all.len() < 12 => {
                        let dir = [SplitDir::SideBySide, SplitDir::Stacked][by.below(2)];
                        let fresh = match layout.split(a, dir) {
                            Some(fresh) => fresh,
                            None => layout.new_tab("new"),
                        };
                        shown.push(new(&mut layout, fresh, &mut home));
                    }
                    2 => {
                        let by_how_much = i16::try_from(by.below(900)).unwrap() - 450;
                        layout.resize(a, by_how_much);
                    }
                    3 => {
                        if let Some(at) = layout.tab_of(a) {
                            closed.push((at, layout.tabs[at].clone()));
                            match what {
                                Panes::One(_) => layout.close(a),
                                Panes::Tab(_) => layout.close_tab(at),
                            }
                            shown = layout.sessions();
                        }
                    }
                    4 => {
                        if let Some((at, tab)) = closed.pop() {
                            let of_it = tab.root.sessions().into_iter();
                            let missing = of_it.filter(|s| !shown.contains(s)).cloned();
                            let missing: Vec<_> = missing.collect();
                            shown.extend(missing);
                            layout.put_back(at, tab);
                            back += 1;
                        }
                    }
                    8 => {
                        let pinned = by.below(3) > 0;
                        let changed = layout.pin_tab(a, pinned);
                        assert_eq!(changed, layout != before, "{case}: {a:?} {pinned}");
                        let now = layout.tab_of(a).map(|at| layout.tabs[at].pinned);
                        assert!(now.is_none_or(|now| now == pinned), "{case}");
                        let front = |l: &Layout| l.active().map(|tab| tab.focus);
                        assert_eq!(front(&layout), front(&before), "{case}");
                        pins += usize::from(changed);
                    }
                    5 => {
                        let gap = by.below(layout.tabs.len() + 2);
                        let changed = layout.move_to_row(what, gap);
                        assert_eq!(changed, layout != before, "{case}: {what:?} {gap}");
                        if changed {
                            moved += 1;
                        } else {
                            stayed += 1;
                        }
                        assert_eq!(layout.next_pane, before.next_pane, "{case}");
                        assert_eq!(layout.background, before.background, "{case}");
                    }
                    _ => {
                        let of = kind(by.below(3) == 0, b);
                        let side = SIDES[by.below(4)];
                        let changed = layout.move_beside(what, side, of);
                        assert_eq!(
                            changed,
                            layout != before,
                            "{case}: {what:?} {side:?} {of:?}"
                        );
                        assert_eq!(layout.next_pane, before.next_pane, "{case}");
                        assert_eq!(layout.background, before.background, "{case}");
                        if changed {
                            moved += 1;
                            let came = match what {
                                Panes::One(id) => vec![id],
                                Panes::Tab(id) => {
                                    ids(&before.tabs[before.tab_of(id).unwrap()].root)
                                }
                            };
                            let front = layout.active().unwrap();
                            assert!(came.contains(&front.focus), "{case}");
                            let beside = match of {
                                Panes::One(id) => vec![id],
                                Panes::Tab(_) => ids(&front.root)
                                    .into_iter()
                                    .filter(|id| !came.contains(id))
                                    .collect(),
                            };
                            // Edge to edge at that side, in two halves.
                            let (new, old) = (room(&layout, &came), room(&layout, &beside));
                            let (first, second) = match side {
                                Direction::Left | Direction::Up => (new, old),
                                Direction::Right | Direction::Down => (old, new),
                            };
                            let (along, across) = match side {
                                Direction::Left | Direction::Right => (
                                    [first.0, first.2, second.0, second.2],
                                    [first.1, first.3, second.1, second.3],
                                ),
                                Direction::Up | Direction::Down => (
                                    [first.1, first.3, second.1, second.3],
                                    [first.0, first.2, second.0, second.2],
                                ),
                            };
                            assert_eq!(along[1], along[2], "{case}");
                            assert!((along[1] - along[0]).abs_diff(along[3] - along[2]) <= 1);
                            assert_eq!(across[..2], across[2..], "{case}");
                        } else {
                            stayed += 1;
                        }
                    }
                }
                let leaves = layout.tabs.iter().flat_map(|t| t.root.leaves());
                let mut found: Vec<_> = leaves.map(|(p, s)| (p, s.unwrap().clone())).collect();
                let mut wanted = home.clone();
                wanted.retain(|(_, session)| shown.contains(session));
                found.sort_by_key(|(id, _)| id.0);
                wanted.sort_by_key(|(id, _)| id.0);
                assert_eq!(found, wanted, "{case}");
                assert!(
                    layout.tabs.is_empty() || layout.active().is_some(),
                    "{case}"
                );
                let first = |tab: &Tab| !tab.pinned;
                assert!(layout.tabs.iter().is_sorted_by_key(first), "{case}");
                for tab in &layout.tabs {
                    assert!(valid_sizes(&tab.root), "{case}");
                    assert!(contains(&tab.root, tab.focus), "{case}");
                }
            }
        }
        // It looked at enough of each.
        assert!(
            moved > 3000 && stayed > 1000 && back > 500 && pins > 1000,
            "{moved} {stayed} {back} {pins}"
        );
    }
}
