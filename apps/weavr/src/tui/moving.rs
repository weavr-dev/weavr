//! Tabs and workspaces are put in another place by dragging them, from their menus, and tabs
//! also with the keyboard (`session-8`).

use std::path::Path;

use ratatui::layout::Rect;
use weavr_types::{Layout, PaneId, Panes, workspace_key};

use super::app::{App, Drag, Effect};
use super::hits::Target;
use super::overlay::{Action, Item};

impl App {
    /// What a press on `target` takes hold of besides what it does; asked before it does it.
    pub(super) fn takes_hold_of(&self, target: Target) -> Option<Drag> {
        let tab = match target {
            Target::Tab(index) => index,
            Target::Terminal(index) => self.terminals().get(index)?.tab?,
            _ => return None,
        };
        Some(Drag::Tab(self.layout.tabs.get(tab)?.focus))
    }

    /// The tab `pane` is in: a tab that is held keeps its panes, not its place.
    fn tab_with(&self, pane: PaneId) -> Option<usize> {
        let holds = |tab: &weavr_types::Tab| tab.root.leaf(pane).is_some();
        self.layout.tabs.iter().position(holds)
    }

    /// The held tab follows the mouse: along the tab row, and along the rows of the terminals.
    pub(super) fn drag_tab(
        &mut self,
        pane: PaneId,
        area: Rect,
        (col, row): (u16, u16),
        effects: &mut Vec<Effect>,
    ) {
        let (Some(from), Some(over)) = (self.tab_with(pane), self.target_at(area, col, row)) else {
            return;
        };
        let to = match over {
            Target::Tab(index) => Some(index),
            Target::EarlierTab => from.checked_sub(1),
            Target::LaterTab => Some(from + 1),
            Target::Terminal(index) => {
                // Only past all rows of the other tab, or the two would change places at every
                // step of the mouse.
                let all = self.terminals();
                let tab = all.get(index).and_then(|t| t.tab);
                let beside = match tab {
                    Some(tab) if tab > from => all.get(index + 1),
                    _ => index.checked_sub(1).and_then(|i| all.get(i)),
                };
                tab.filter(|_| beside.is_none_or(|t| t.tab != tab))
            }
            _ => None,
        };
        // Put there, not one step on: past the border of the pinned ones it is pinned or not.
        let gap = to.map(|to| if to > from { to + 1 } else { to });
        if gap.is_some_and(|gap| self.layout.move_to_row(Panes::Tab(pane), gap)) {
            effects.push(Effect::SaveLayout);
        }
    }

    /// The tabs after that step; `None` when it changes nothing.
    fn moved(&self, from: usize, to: usize) -> Option<Layout> {
        let mut after = self.layout.clone();
        after.move_tab(from, to);
        (after != self.layout).then_some(after)
    }

    pub(super) fn move_tab(&mut self, from: usize, to: usize, effects: &mut Vec<Effect>) {
        if let Some(after) = self.moved(from, to) {
            self.layout = after;
            effects.push(Effect::SaveLayout);
        }
    }

    /// Pins the tab that has `pane`, or takes its pin away (`session-11` P-1).
    pub(super) fn pin_tab(&mut self, pane: PaneId, pinned: bool, effects: &mut Vec<Effect>) {
        if !self.keeps_pins {
            self.tell(self.texts.get("error.older_service"));
        } else if self.layout.pin_tab(pane, pinned) {
            effects.push(Effect::SaveLayout);
        }
    }

    pub(super) fn pin_tab_item(&self, index: usize) -> Option<Item> {
        let tab = self.layout.tabs.get(index).filter(|_| self.keeps_pins)?;
        let key = match tab.pinned {
            true => "tui.menu.unpin_tab",
            false => "tui.cmd.pin_tab",
        };
        Some(self.item(key, Action::PinTab(tab.focus, !tab.pinned)))
    }

    /// The held workspace takes the place of the one whose name the mouse is on.
    pub(super) fn drag_workspace(
        &mut self,
        path: &Path,
        area: Rect,
        (col, row): (u16, u16),
        effects: &mut Vec<Effect>,
    ) -> bool {
        let Some(Target::Workspace(to)) = self.target_at(area, col, row) else {
            return false;
        };
        self.move_workspace(path, to, effects)
    }

    /// Whether the workspace of `path` got another place.
    pub(super) fn move_workspace(
        &mut self,
        path: &Path,
        to: usize,
        effects: &mut Vec<Effect>,
    ) -> bool {
        let from = self.place_of(path);
        let Some(from) = from.filter(|from| *from != to && to < self.workspaces().len()) else {
            return false;
        };
        let paths = self.reorder_workspaces(from, to);
        effects.push(Effect::OrderWorkspaces { paths });
        true
    }

    pub(super) fn place_of(&self, path: &Path) -> Option<usize> {
        let key = workspace_key(path);
        let mut all = self.workspaces().iter();
        all.position(|w| workspace_key(&w.path) == key)
    }

    pub(super) fn move_tab_items(&self, index: usize) -> Vec<Item> {
        let left = index.checked_sub(1).map(|to| ("tui.menu.move_left", to));
        let right = ("tui.menu.move_right", index + 1);
        let both = left.into_iter().chain([right]);
        both.filter(|(_, to)| self.moved(index, *to).is_some())
            .map(|(key, to)| self.item(key, Action::MoveTab(index, to)))
            .collect()
    }

    pub(super) fn move_workspace_items(&self, index: usize) -> Vec<Item> {
        let Some(workspace) = self.workspaces().get(index) else {
            return Vec::new();
        };
        let up = index.checked_sub(1).map(|to| ("tui.menu.move_up", to));
        let down = Some(index + 1).filter(|to| *to < self.workspaces().len());
        let down = down.map(|to| ("tui.menu.move_down", to));
        let both = up.into_iter().chain(down);
        both.map(|(key, to)| self.item(key, Action::MoveWorkspace(workspace.path.clone(), to)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use crate::messages::Messages;
    use crate::tui::testing::{rows, sid};
    use std::path::PathBuf;

    use weavr_types::{Layout, SplitDir};

    use super::super::app::Workspace;
    use super::super::keys::{MouseButton, MouseEvent, MouseKind};
    use super::super::overlay::Overlay;
    use super::super::theme::{Colours, Theme};
    use super::*;

    const AREA: Rect = Rect::new(0, 0, 120, 30);

    fn workspace(name: &str, place: Option<u32>) -> Workspace {
        Workspace {
            path: PathBuf::from(format!("C:/code/{name}")),
            title: None,
            place,
        }
    }

    /// Tabs `api`, `web`, `db` in the workspace `mid`, which stands between `alt` and `top`.
    fn app() -> App {
        let layout = Layout::new(Some(sid('a')));
        let mut app = App::new("C:/code/mid".into(), layout, Vec::new());
        app.add_session(sid('a'), "api".into(), 70, 20);
        for (c, name) in [('b', "web"), ('c', "db")] {
            let pane = app.layout.new_tab(name);
            app.assign(pane, sid(c), name.into(), 70, 20);
        }
        app.layout.active_tab = 0;
        app.set_workspaces(["top", "mid", "alt"].map(|n| workspace(n, None)).to_vec());
        app
    }

    fn tabs(app: &App) -> Vec<String> {
        let all = 0..app.layout.tabs.len();
        all.map(|i| app.tab_label(i)).collect()
    }

    fn places(app: &App) -> Vec<String> {
        let all = 0..app.workspaces().len();
        all.map(|i| app.workspace_name(i)).collect()
    }

    fn at(app: &App, target: Target) -> (u16, u16) {
        let targets = app.targets(AREA);
        let found = targets.iter().find(|(_, t)| *t == target);
        let (rect, _) = found.unwrap_or_else(|| panic!("no {target:?}"));
        (rect.x + rect.width / 2, rect.y)
    }

    fn mouse(app: &mut App, kind: MouseKind, (col, row): (u16, u16)) -> Vec<Effect> {
        let mods = 0;
        app.on_mouse(
            MouseEvent {
                kind,
                col,
                row,
                mods,
            },
            AREA,
        )
    }

    fn hold(app: &mut App, target: Target) -> Vec<Effect> {
        app.a_while_later(AREA);
        let at = at(app, target);
        mouse(app, MouseKind::Press(MouseButton::Left), at)
    }

    fn drag(app: &mut App, to: (u16, u16)) -> Vec<Effect> {
        mouse(app, MouseKind::Drag(MouseButton::Left), to)
    }

    fn drop(app: &mut App, to: (u16, u16)) -> Vec<Effect> {
        mouse(app, MouseKind::Release(MouseButton::Left), to)
    }

    #[test]
    fn a_tab_is_dragged_to_another_place_and_stays_there() {
        let mut app = app();
        assert_eq!(hold(&mut app, Target::Tab(2)), [Effect::SaveLayout]);
        let first = at(&app, Target::Tab(0));
        assert_eq!(drag(&mut app, first), [Effect::SaveLayout]);
        assert_eq!(tabs(&app), ["db", "api", "web"]);
        assert_eq!(app.layout.active_tab, 0, "the one that is held is open");
        // The mouse is on it now: nothing more to do, wherever on it.
        assert_eq!(drag(&mut app, (first.0 + 1, first.1)), []);
        assert_eq!(drop(&mut app, first), []);
        // Without a button nothing is held.
        let last = at(&app, Target::Tab(2));
        assert_eq!(drag(&mut app, last), []);
        assert_eq!(tabs(&app), ["db", "api", "web"]);
    }

    #[test]
    fn a_click_on_a_tab_moves_nothing() {
        let mut app = app();
        hold(&mut app, Target::Tab(1));
        let there = at(&app, Target::Tab(1));
        assert_eq!(drag(&mut app, (there.0 + 1, there.1)), []);
        assert_eq!(drop(&mut app, there), []);
        assert_eq!(tabs(&app), ["api", "web", "db"]);
        assert_eq!(app.layout.active_tab, 1);
    }

    #[test]
    fn a_terminals_row_takes_its_tab_along() {
        let mut app = app();
        // `web` gets a second pane, so its tab has two rows.
        let pane = app.layout.tabs[1].focus;
        let more = app.layout.split(pane, SplitDir::SideBySide).unwrap();
        app.assign(more, sid('d'), "zoo".into(), 70, 20);
        hold(&mut app, Target::Terminal(0));
        let below = at(&app, Target::Terminal(1));
        assert_eq!(drag(&mut app, below), [], "not past the whole tab yet");
        let last = at(&app, Target::Terminal(2));
        assert_eq!(drag(&mut app, last), [Effect::SaveLayout]);
        let names =
            |app: &App| -> Vec<String> { app.terminals().iter().map(|t| t.name.clone()).collect() };
        assert_eq!(names(&app), ["web", "zoo", "api", "db"]);
        // The mouse rests on the row it holds: no jumping to and fro.
        assert_eq!(drag(&mut app, (last.0 + 1, last.1)), []);
        let first = at(&app, Target::Terminal(0));
        assert_eq!(drag(&mut app, first), [Effect::SaveLayout]);
        assert_eq!(names(&app), ["api", "web", "zoo", "db"]);
    }

    #[test]
    fn a_workspace_opens_when_it_is_let_go_and_not_when_it_was_moved() {
        let mut app = app();
        assert_eq!(places(&app), ["alt", "mid", "top"], "by name at first");
        assert_eq!(hold(&mut app, Target::Workspace(2)), []);
        let there = at(&app, Target::Workspace(2));
        let opened = drop(&mut app, there);
        assert!(
            matches!(opened[..], [Effect::OpenWorkspace { .. }]),
            "{opened:?}"
        );

        assert_eq!(hold(&mut app, Target::Workspace(2)), []);
        let first = at(&app, Target::Workspace(0));
        let paths = ["top", "alt", "mid"].map(|n| PathBuf::from(format!("C:/code/{n}")));
        let paths = paths.to_vec();
        assert_eq!(drag(&mut app, first), [Effect::OrderWorkspaces { paths }]);
        assert_eq!(places(&app), ["top", "alt", "mid"]);
        assert_eq!(drop(&mut app, first), [], "moved, not opened");

        // Let go somewhere else, it was not meant.
        hold(&mut app, Target::Workspace(0));
        assert_eq!(drop(&mut app, (80, 15)), []);
    }

    #[test]
    fn the_place_the_owner_gave_comes_before_the_name() {
        let mut app = app();
        let list = [
            ("top", Some(1)),
            ("alt", None),
            ("mid", Some(0)),
            ("ada", None),
        ];
        app.set_workspaces(list.map(|(n, p)| workspace(n, p)).to_vec());
        assert_eq!(places(&app), ["mid", "top", "ada", "alt"]);
        // Opening another one changes nothing about it.
        app.switch("C:/code/alt".into(), Layout::new(None));
        assert_eq!(places(&app), ["mid", "top", "ada", "alt"]);
    }

    fn choose(app: &mut App, target: Target, text: &str) -> Vec<Effect> {
        app.a_while_later(AREA);
        let place = at(app, target);
        mouse(app, MouseKind::Press(MouseButton::Right), place);
        let Some(Overlay::Panel(menu)) = &app.overlay else {
            panic!("no menu")
        };
        let item = menu.items.iter().find(|i| i.label == text);
        let action = item.unwrap_or_else(|| panic!("no {text}")).action.clone();
        app.overlay = None;
        let mut effects = Vec::new();
        app.act(action, AREA, &mut effects);
        effects
    }

    #[test]
    fn menus_and_keys_move_too() {
        let mut app = app();
        assert_eq!(
            choose(&mut app, Target::Tab(0), "Move right"),
            [Effect::SaveLayout]
        );
        assert_eq!(tabs(&app), ["web", "api", "db"]);
        app.layout.active_tab = 2;
        assert_eq!(app.on_keys(b"\x02<", AREA), [Effect::SaveLayout]);
        assert_eq!(tabs(&app), ["web", "db", "api"]);
        assert_eq!(app.on_keys(b"\x02>", AREA), [Effect::SaveLayout]);
        assert_eq!(app.on_keys(b"\x02>", AREA), [], "it is the last one");
        assert_eq!(tabs(&app), ["web", "api", "db"]);
        let moved = choose(&mut app, Target::Workspace(0), "Move down");
        assert!(matches!(moved[..], [Effect::OrderWorkspaces { .. }]));
        assert_eq!(places(&app), ["mid", "alt", "top"]);
        // The open one, `mid`.
        let moved = app.on_keys(b"\x02}", AREA);
        assert!(matches!(moved[..], [Effect::OrderWorkspaces { .. }]));
        assert_eq!(places(&app), ["alt", "mid", "top"]);
        app.on_keys(b"\x02{", AREA);
        assert_eq!(app.on_keys(b"\x02{", AREA), [], "it is the first one");
        assert_eq!(places(&app), ["mid", "alt", "top"]);
    }

    fn pinned(app: &App) -> usize {
        app.layout.tabs.iter().filter(|tab| tab.pinned).count()
    }

    /// `session-11` P-1 and AC-9.
    #[test]
    fn a_tab_is_pinned_and_unpinned_from_its_menu_and_with_its_key() {
        for (language, pin, unpin) in [
            ("en", "Pin the tab", "Unpin the tab"),
            ("tr", "Sekmeyi sabitle", "Sabitlemeyi kaldır"),
        ] {
            let mut app = app();
            app.speak(Messages::for_language(language));
            assert_eq!(choose(&mut app, Target::Tab(2), pin), [Effect::SaveLayout]);
            assert_eq!(
                (tabs(&app).join(" "), pinned(&app)),
                ("db api web".into(), 1)
            );
            assert_eq!(app.layout.active_tab, 1, "`api` is still in front");
            assert_eq!(app.on_keys(b"\x02P", AREA), [Effect::SaveLayout]);
            assert_eq!(
                (tabs(&app).join(" "), pinned(&app)),
                ("db api web".into(), 2)
            );
            assert_eq!(
                choose(&mut app, Target::Tab(0), unpin),
                [Effect::SaveLayout]
            );
            assert_eq!(
                (tabs(&app).join(" "), pinned(&app)),
                ("api db web".into(), 1)
            );
            assert_eq!(app.on_keys(b"\x02P", AREA), [Effect::SaveLayout]);
            assert_eq!(pinned(&app), 0);
            // The list of commands says which of the two it is.
            for text in [pin, unpin] {
                app.on_keys(b"\x02 ", AREA);
                app.on_keys(text.as_bytes(), AREA);
                assert_eq!(app.on_keys(b"\r", AREA), [Effect::SaveLayout], "{text}");
            }
            assert_eq!(pinned(&app), 0);
        }
    }

    /// `session-11` P-2: one step stays inside its part. Where it would do nothing, it is not
    /// offered, and nothing is stored.
    #[test]
    fn one_step_does_not_cross_the_border_of_the_pinned_tabs() {
        let mut app = app();
        app.on_keys(b"\x02P", AREA);
        assert_eq!(app.on_keys(b"\x02>", AREA), []);
        app.layout.active_tab = 1;
        assert_eq!(app.on_keys(b"\x02<", AREA), []);
        assert_eq!(tabs(&app), ["api", "web", "db"]);
        let moves = |app: &App, index| app.move_tab_items(index).len();
        assert_eq!([0, 1, 2].map(|i| moves(&app, i)), [0, 1, 1]);
    }

    /// `session-11` P-2: what is put between pinned ones is pinned, what goes behind the first
    /// that is not pinned is unpinned, and at the border it keeps what it was.
    #[test]
    fn a_tab_that_is_dragged_past_the_border_is_pinned_or_unpinned() {
        let mut app = app();
        for _ in 0..2 {
            app.on_keys(b"\x02P", AREA);
            app.layout.active_tab = 1;
        }
        assert_eq!(
            (tabs(&app).join(" "), pinned(&app)),
            ("api web db".into(), 2)
        );
        hold(&mut app, Target::Tab(2));
        let middle = at(&app, Target::Tab(1));
        assert_eq!(drag(&mut app, middle), [Effect::SaveLayout]);
        assert_eq!(
            (tabs(&app).join(" "), pinned(&app)),
            ("api db web".into(), 3)
        );
        assert_eq!(drag(&mut app, middle), [], "the mouse is on it");
        drop(&mut app, middle);
        // `web` is unpinned: `db` changes places with it and stands behind the border.
        choose(&mut app, Target::Tab(2), "Unpin the tab");
        hold(&mut app, Target::Tab(1));
        let last = at(&app, Target::Tab(2));
        assert_eq!(drag(&mut app, last), [Effect::SaveLayout]);
        assert_eq!(
            (tabs(&app).join(" "), pinned(&app)),
            ("api web db".into(), 1)
        );
        // Back to the place behind the pinned one: it stays as it is.
        let middle = at(&app, Target::Tab(1));
        assert_eq!(drag(&mut app, middle), [Effect::SaveLayout]);
        assert_eq!(
            (tabs(&app).join(" "), pinned(&app)),
            ("api db web".into(), 1)
        );
    }

    /// `session-11` AC-9: before the name, also without colours, where it has a plain form. The
    /// tab is as wide as the others.
    #[test]
    fn a_pinned_tab_has_a_sign_before_its_name() {
        let mut app = app();
        app.layout.tabs[0].title = Some("a very long name for one tab".into());
        app.on_keys(b"\x02P", AREA);
        for (theme, colours, sign) in [
            ("weavr", Colours::Full, "▲"),
            ("weavr", Colours::None, "^"),
            ("auto", Colours::Few, "^"),
        ] {
            app.theme = Theme::named(theme);
            app.colours = colours;
            let row = rows(&app, (120, 30)).remove(0);
            assert!(row.contains(&format!("{sign} a very long n…")), "{row}");
            assert_eq!(row.matches(sign).count(), 1, "{row}");
            for index in [0, 1] {
                assert_eq!(app.tab_text(index, 16).chars().count(), 16);
            }
            assert_eq!(app.tab_label(0), "a very long name for one tab");
        }
    }

    /// `session-11` AC-10.
    #[test]
    fn with_a_service_from_before_pins_none_is_offered() {
        let mut app = app();
        app.keeps_pins = false;
        let place = at(&app, Target::Tab(0));
        app.a_while_later(AREA);
        mouse(&mut app, MouseKind::Press(MouseButton::Right), place);
        let shown = rows(&app, (120, 30)).concat();
        assert!(shown.contains("Close the tab") && !shown.contains("Pin the tab"));
        app.overlay = None;
        app.on_keys(b"\x02 ", AREA);
        app.on_keys(b"pin the", AREA);
        assert!(!rows(&app, (120, 30)).concat().contains("Pin the tab"));
        app.overlay = None;
        app.open_help();
        let help = rows(&app, (120, 30)).concat();
        assert!(help.contains("< >  move ") && !help.contains("move, pin"));
        app.help = false;
        assert_eq!(app.on_keys(b"\x02P", AREA), []);
        assert_eq!(pinned(&app), 0);
        let shown = rows(&app, (120, 30)).concat();
        assert!(shown.contains("older Weavr"), "{shown}");
    }

    #[test]
    fn every_tab_is_as_wide_as_the_others() {
        let mut app = app();
        app.layout.tabs[1].title = Some("a very long name for one tab".into());
        for more in [0, 4, 20] {
            for _ in 0..more {
                app.layout.new_tab("x");
            }
            for cols in [60, 80, 120, 200] {
                let area = Rect::new(0, 0, cols, 30);
                let bar = app.tab_bar(area);
                let tabs = bar.iter().filter(|(_, t)| matches!(t, Target::Tab(_)));
                let widths: Vec<u16> = tabs.map(|(r, _)| r.width).collect();
                assert!(widths.iter().all(|w| *w == widths[0]), "{cols}: {widths:?}");
                assert!((10..=18).contains(&widths[0]), "{cols}: {widths:?}");
                let open = Target::Tab(app.layout.active_tab);
                assert!(bar.iter().any(|(_, t)| *t == open));
            }
        }
        assert!(app.tab_text(1, 16).starts_with("a very long nam…"));
    }
}
