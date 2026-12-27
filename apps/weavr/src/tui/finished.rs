//! Helpers that finished leave the list by themselves, each with its pane (`session-10`, H-9);
//! the rule is the one of every surface. The service still has their last screens, so "Undo
//! closing" brings them back.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use weavr_types::{Finished, Leaving, Panes, SessionId, workspace_key};

use super::app::{App, Effect};
use crate::ipc::SessionView;

/// So many can come back: the service keeps no more last screens.
const REMEMBERED: usize = 32;

/// One that left.
#[derive(Debug)]
struct Gone {
    id: SessionId,
    alias: String,
    /// The key of its workspace.
    workspace: String,
}

/// What the service says of one that ended when it is attached to.
#[derive(Debug)]
struct Told {
    starter: Option<SessionId>,
    ended_ms: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Helpers {
    leaving: Leaving,
    /// A person typed in these or started them.
    by_hand: HashSet<SessionId>,
    told: HashMap<SessionId, Told>,
    /// The last one at the end.
    gone: Vec<Gone>,
}

impl Helpers {
    /// It is the person's own from now on and leaves only by their hand.
    pub fn by_hand(&mut self, id: &SessionId) {
        if !self.by_hand.contains(id) {
            self.by_hand.insert(id.clone());
        }
    }

    pub fn told(&mut self, id: &SessionId, session: &SessionView) {
        let starter = session.started_by.as_deref();
        let told = Told {
            starter: starter.and_then(|starter| SessionId::parse(starter).ok()),
            ended_ms: session.ended_at_ms,
        };
        self.told.insert(id.clone(), told);
    }
}

impl App {
    /// The terminal that started it, or the one that goes on in that one's place. The list of the
    /// service has none that ended before the service itself began; of those is known what it
    /// said when they were shown.
    fn starter_of(&self, id: &SessionId) -> Option<&SessionId> {
        match self.places.get(id) {
            Some(listed) => listed.starter.as_ref(),
            None => self.helpers.told.get(id)?.starter.as_ref(),
        }
    }

    /// Those in the panes of this workspace whose programs ended, without the person's own.
    fn finished(&self) -> Vec<(SessionId, Finished)> {
        let one = |id: &SessionId, kept: bool| {
            let code = self.sessions.get(id)?.ended?;
            let told = self.helpers.told.get(id);
            let finished = Finished {
                id: id.to_string(),
                starter: self.starter_of(id).map(SessionId::to_string),
                code,
                left: self.endings.was_left(id),
                ended_ms: told.and_then(|told| told.ended_ms),
                kept,
            };
            Some((id.clone(), finished))
        };
        let tabs = self.layout.tabs.iter().enumerate();
        let all = tabs.flat_map(|(at, tab)| {
            let front = at == self.layout.active_tab;
            tab.root.sessions().into_iter().map(move |id| (id, front))
        });
        all.filter(|(id, _)| !self.helpers.by_hand.contains(id))
            .filter_map(|(id, front)| one(id, front))
            .collect()
    }

    /// Takes the helpers whose time is over out of their panes; `true` when there were any, for
    /// the tabs to be stored. To be asked with every look at the screen, so that it is known since
    /// when nobody looks at one.
    pub fn finished_leave(&mut self, now: Instant, clock_ms: i64) -> bool {
        let (ids, all): (Vec<_>, Vec<_>) = self.finished().into_iter().unzip();
        self.helpers.leaving.see(now, clock_ms, &all);
        // The entries of a menu and the key behind the prefix name a tab by its place.
        let open = self.overlay.is_some() || self.help || self.prefix_armed();
        if open || self.holds_something() {
            return false;
        }
        let is_over = |one: &Finished| self.helpers.leaving.at(&one.id).is_some_and(|at| at <= now);
        let over = ids.into_iter().zip(&all).filter(|(_, one)| is_over(one));
        let mut over: Vec<(SessionId, &Finished)> = over.collect();
        if over.is_empty() {
            return false;
        }
        let listed = self.terminals();
        let starters = listed.iter().filter_map(|t| self.starter_of(&t.id));
        let starters: Vec<&str> = starters.map(SessionId::as_str).collect();
        over.retain(|(_, one)| one.may_leave(starters.iter().copied()));
        let mut any = false;
        for id in over.into_iter().map(|(id, _)| id).collect::<Vec<_>>() {
            any |= self.leaves(id);
        }
        any
    }

    /// `false`: it is alone in a pinned tab and stays.
    fn leaves(&mut self, id: SessionId) -> bool {
        if let Some((_, pane)) = self.pane_of(&id) {
            if self.layout.keeps(Panes::One(pane)) {
                return false;
            }
            self.layout.close(pane);
        }
        let gone = Gone {
            alias: self.alias_of(&id).unwrap_or_default().to_owned(),
            workspace: workspace_key(&self.workspace),
            id,
        };
        let all = &mut self.helpers.gone;
        all.retain(|before| before.id != gone.id);
        all.push(gone);
        let older = all.len().saturating_sub(REMEMBERED);
        all.drain(..older);
        true
    }

    /// Shows the last one that left this workspace, and that is still known, in a tab in front;
    /// `false` when there is none.
    pub(super) fn helper_comes_back(&mut self, effects: &mut Vec<Effect>) -> bool {
        let here = workspace_key(&self.workspace);
        let comes_back = |gone: &&Gone| {
            let known = self.sessions.contains_key(&gone.id) || self.places.contains_key(&gone.id);
            known && gone.workspace == here && self.pane_of(&gone.id).is_none()
        };
        let Some(last) = self.helpers.gone.iter().rev().find(comes_back) else {
            return false;
        };
        let (id, alias) = (last.id.clone(), last.alias.clone());
        self.bring_back(id.clone(), effects);
        if !self.sessions.contains_key(&id) {
            // Its screen went with the tabs from before. This holds until the service sends it,
            // and for good where it has none any more.
            self.add_session(id.clone(), alias.clone(), 80, 24);
            self.expect_last_screen(&id, Some(0));
            if let Some(shown) = self.sessions.get_mut(&id) {
                shown.screen_gone = true;
            }
            effects.push(Effect::Attach { session: id, alias });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::time::Duration;

    use ratatui::layout::Rect;
    use weavr_types::{HELPER_STAYS, Layout, SplitDir};

    use super::super::hits::Target;
    use super::super::overlay::Action;
    use super::super::testing::{press, rows, sid};
    use super::super::tree::Listed;
    use super::*;
    use crate::messages::Messages;

    const AREA: Rect = Rect::new(0, 0, 120, 30);
    const HERE: &str = "C:/code/shop-api";
    const SECOND: Duration = Duration::from_secs(1);

    fn listed(starter: Option<char>) -> Listed {
        Listed {
            starter: starter.map(sid),
            home: HERE.into(),
            folder: HERE.into(),
        }
    }

    /// `lead` is in front. It started `review` and `tests`, and `review` started `lint`. A person
    /// started `logs`, which is beside `tests`.
    fn app() -> App {
        let mut app = App::new(HERE.into(), Layout::new(Some(sid('a'))), Vec::new());
        app.speak(Messages::for_language("en"));
        app.add_session(sid('a'), "lead".into(), 80, 24);
        for (id, name) in [('b', "review"), ('c', "tests"), ('d', "lint")] {
            let pane = app.layout.new_tab(name);
            app.assign(pane, sid(id), name.into(), 80, 24);
        }
        let (_, tests) = app.pane_of(&sid('c')).unwrap();
        let logs = app.layout.split(tests, SplitDir::SideBySide).unwrap();
        app.assign(logs, sid('e'), "logs".into(), 80, 24);
        app.layout.active_tab = 0;
        for (id, starter) in [
            ('a', None),
            ('b', Some('a')),
            ('c', Some('a')),
            ('d', Some('b')),
            ('e', None),
        ] {
            app.places.insert(sid(id), listed(starter));
        }
        app
    }

    /// Those that are in the list, by their names.
    fn list(app: &App) -> Vec<String> {
        app.terminals().into_iter().map(|t| t.name).collect()
    }

    fn view(id: char, starter: Option<char>, ended_at_ms: Option<i64>) -> SessionView {
        let said = serde_json::json!({"id": sid(id), "alias": "x", "workspace": HERE,
            "state": "exited", "started_at_ms": 0, "exit_code": 0,
            "started_by": starter.map(sid), "ended_at_ms": ended_at_ms});
        serde_json::from_value(said).unwrap()
    }

    #[test]
    fn helpers_that_finished_leave_and_what_is_beside_them_stays() {
        let (mut app, begin) = (app(), Instant::now());
        for id in ['c', 'd'] {
            app.on_ended(&sid(id), Some(0));
        }
        assert!(!app.finished_leave(begin, 0));
        assert!(!app.finished_leave(begin + HELPER_STAYS - SECOND, 0));
        let all = ["lead", "review", "lint", "tests", "logs"];
        assert_eq!(list(&app), all, "a person still sees that they are done");
        assert!(app.finished_leave(begin + HELPER_STAYS, 0));
        assert_eq!(list(&app), ["lead", "review", "logs"]);
        assert_eq!(app.layout.tabs.len(), 3, "`logs` has its tab for itself");
        assert_eq!(app.terminal_in_focus(), Some(&sid('a')));
        assert!(app.running(&sid('e')).is_some(), "nothing that runs ends");
        // The keys go where they went before, also when a tab before that one goes.
        let (tab, logs) = app.pane_of(&sid('e')).unwrap();
        app.layout.active_tab = tab;
        app.focus(logs);
        app.on_ended(&sid('b'), Some(0));
        app.finished_leave(begin, 0);
        assert!(app.finished_leave(begin + HELPER_STAYS, 0));
        assert_eq!(app.terminal_in_focus(), Some(&sid('e')));
        assert_eq!(app.layout.tabs.len(), 2);
        assert!(!app.finished_leave(begin + 2 * HELPER_STAYS, 0), "once");
        assert!(app.notice.is_none(), "nobody has to know");
    }

    #[test]
    fn what_a_person_started_or_typed_in_or_what_failed_stays() {
        let (mut app, begin) = (app(), Instant::now());
        let (tab, tests) = app.pane_of(&sid('c')).unwrap();
        app.layout.active_tab = tab;
        app.focus(tests);
        app.on_keys(b"y", AREA);
        app.layout.active_tab = 0;
        app.on_ended(&sid('b'), Some(3));
        for id in ['c', 'e'] {
            app.on_ended(&sid(id), Some(0));
        }
        app.on_ended(&sid('d'), None);
        let all = list(&app);
        app.finished_leave(begin, 0);
        assert!(!app.finished_leave(begin + 10 * HELPER_STAYS, 0));
        assert_eq!(list(&app), all);

        // What this interface started again is the person's, though its starter is the old one.
        let mut app = self::app();
        app.on_ended(&sid('d'), Some(0));
        let (_, pane) = app.pane_of(&sid('d')).unwrap();
        app.assign(pane, sid('f'), "lint".into(), 80, 24);
        app.typed_early(pane, &sid('f'));
        app.places.insert(sid('f'), listed(Some('b')));
        for id in ['c', 'f'] {
            app.on_ended(&sid(id), Some(0));
        }
        app.finished_leave(begin, 0);
        assert!(app.finished_leave(begin + 10 * HELPER_STAYS, 0));
        assert_eq!(list(&app), ["lead", "review", "lint", "logs"]);
    }

    /// `session-11` P-3 and P-4: alone in a pinned tab it stays; beside another one it goes.
    #[test]
    fn one_in_a_pinned_tab_leaves_only_what_is_beside_it() {
        let (mut app, begin) = (app(), Instant::now());
        for id in ['c', 'd'] {
            let (_, pane) = app.pane_of(&sid(id)).unwrap();
            app.layout.pin_tab(pane, true);
            app.on_ended(&sid(id), Some(0));
        }
        app.finished_leave(begin, 0);
        assert!(app.finished_leave(begin + HELPER_STAYS, 0));
        assert_eq!(list(&app), ["logs", "lead", "review", "lint"]);
        let later = begin + 2 * HELPER_STAYS;
        assert!(!app.finished_leave(later, 0), "nothing to store again");
        app.on_keys(b"\x02u", AREA);
        assert!(app.pane_of(&sid('c')).is_some(), "the one that left");
        app.on_keys(b"\x02u", AREA);
        assert!(rows(&app, (120, 30)).concat().contains("Nothing to undo"));
    }

    /// Its time begins when the person goes to another tab.
    #[test]
    fn one_that_a_person_looks_at_stays_as_long() {
        let (mut app, begin) = (app(), Instant::now());
        app.on_ended(&sid('d'), Some(0));
        app.finished_leave(begin, 0);
        app.layout.active_tab = 3;
        assert!(!app.finished_leave(begin + HELPER_STAYS, 0));
        assert!(!app.finished_leave(begin + 10 * HELPER_STAYS, 0));
        app.layout.active_tab = 0;
        let left = begin + 11 * HELPER_STAYS;
        assert!(!app.finished_leave(left, 0));
        assert!(!app.finished_leave(left + HELPER_STAYS - SECOND, 0));
        assert!(app.finished_leave(left + HELPER_STAYS, 0));
        assert_eq!(list(&app), ["lead", "review", "tests", "logs"]);
    }

    #[test]
    fn one_whose_own_helper_is_in_the_list_stays_until_that_goes() {
        let (mut app, begin) = (app(), Instant::now());
        app.on_ended(&sid('b'), Some(0));
        app.finished_leave(begin, 0);
        let over = begin + HELPER_STAYS;
        assert!(!app.finished_leave(over, 0), "`lint` runs");
        app.on_ended(&sid('d'), Some(3));
        assert!(!app.finished_leave(over, 0), "it failed and is still there");
        app.layout.active_tab = 3;
        app.look_at_ended(over);
        app.on_keys(b"\x02x", AREA);
        app.layout.active_tab = 0;
        assert!(app.finished_leave(over, 0), "its time was over");
        assert_eq!(list(&app), ["lead", "tests", "logs"]);
    }

    /// Entries of a menu and the keys behind the prefix name a tab by its place.
    #[test]
    fn nothing_leaves_under_a_window_or_while_something_is_held() {
        let (mut app, begin) = (app(), Instant::now());
        app.on_ended(&sid('c'), Some(0));
        app.finished_leave(begin, 0);
        let over = begin + HELPER_STAYS;
        app.on_keys(b"\x02m", AREA);
        assert!(app.overlay.is_some() && !app.finished_leave(over, 0));
        app.overlay = None;
        app.help = true;
        assert!(!app.finished_leave(over, 0));
        app.help = false;
        app.on_keys(b"\x02", AREA);
        assert!(!app.finished_leave(over, 0), "a key is still to come");
        app.on_keys(b"1", AREA);
        app.a_while_later(AREA);
        let targets = app.targets(AREA);
        let (tab, _) = targets.iter().find(|(_, t)| *t == Target::Tab(0)).unwrap();
        app.on_mouse(press(tab.x + 1, tab.y), AREA);
        assert!(!app.finished_leave(over, 0), "the mouse holds a tab");
        app.let_go();
        assert!(app.finished_leave(over, 0));
    }

    /// AC-10: a workspace is opened an hour later. The service that ran then may be gone, so its
    /// list does not say who started it.
    #[test]
    fn one_that_finished_long_ago_leaves_as_the_workspace_is_opened() {
        let hour = 3_600_000;
        let (mut app, now) = (app(), Instant::now());
        for (id, starter, ended_at_ms) in [
            ('b', Some('a'), Some(0)),
            ('c', Some('a'), None),
            ('d', Some('b'), Some(0)),
            ('e', None, Some(0)),
        ] {
            app.places.remove(&sid(id));
            app.started_with(sid(id), &view(id, starter, ended_at_ms));
            app.on_ended(&sid(id), Some(0));
        }
        assert!(app.finished_leave(now, hour));
        assert_eq!(list(&app), ["lead", "review", "logs", "tests"]);
        assert!(app.finished_leave(now, hour), "its helper is gone too");
        assert_eq!(list(&app), ["lead", "logs", "tests"]);
        // An older service does not say when: its time begins now.
        assert!(!app.finished_leave(now + HELPER_STAYS - SECOND, hour));
        assert!(app.finished_leave(now + HELPER_STAYS, hour));
        assert_eq!(list(&app), ["lead", "logs"]);
    }

    /// AC-11.
    #[test]
    fn undo_closing_brings_the_last_one_back_first() {
        let (mut app, begin) = (app(), Instant::now());
        app.on_output(&sid('c'), b"all green");
        for id in ['c', 'd'] {
            app.on_ended(&sid(id), Some(0));
        }
        app.finished_leave(begin, 0);
        assert!(app.finished_leave(begin + HELPER_STAYS, 0));
        for id in ['d', 'c'] {
            assert_eq!(app.on_keys(b"\x02u", AREA), [Effect::SaveLayout]);
            assert_eq!(app.terminal_in_focus(), Some(&sid(id)));
            assert!(!app.finished_leave(begin + HELPER_STAYS, 0));
        }
        assert!(rows(&app, (120, 30)).concat().contains("all green"));
        app.on_keys(b"\x02u", AREA);
        let nothing = "Nothing to undo";
        assert!(rows(&app, (120, 30)).concat().contains(nothing));
        // Each has its time once more when nobody looks at it: `lint` since `tests` is in front.
        let back = begin + HELPER_STAYS;
        assert!(!app.finished_leave(back + HELPER_STAYS - SECOND, 0));
        app.act(Action::GoToTab(0), AREA, &mut Vec::new());
        assert!(app.finished_leave(back + HELPER_STAYS, 0));
        assert_eq!(list(&app), ["lead", "review", "tests", "logs"]);
        assert!(!app.finished_leave(back + 2 * HELPER_STAYS - SECOND, 0));
        assert!(app.finished_leave(back + 2 * HELPER_STAYS, 0));
        assert_eq!(list(&app), ["lead", "review", "logs"]);
    }

    /// Its screen went with the views of the tabs from before, and the service still has it.
    #[test]
    fn one_comes_back_after_the_tabs_were_changed_elsewhere() {
        let (mut app, begin) = (app(), Instant::now());
        app.on_ended(&sid('d'), Some(0));
        app.finished_leave(begin, 0);
        assert!(app.finished_leave(begin + HELPER_STAYS, 0));
        app.follow(app.layout.clone());
        app.places.insert(sid('d'), listed(Some('b')));
        let attach = Effect::Attach {
            session: sid('d'),
            alias: "lint".into(),
        };
        let mut other = App::new("C:/code/shop-web".into(), Layout::new(None), Vec::new());
        std::mem::swap(&mut other.helpers, &mut app.helpers);
        assert_eq!(other.on_keys(b"\x02u", AREA), [], "it was not here");
        std::mem::swap(&mut other.helpers, &mut app.helpers);
        assert_eq!(app.on_keys(b"\x02u", AREA), [Effect::SaveLayout, attach]);
        // Until the service has answered, and also where it has no last screen of it any more.
        let shown = rows(&app, (120, 30)).concat();
        assert!(shown.contains("Ended, exit code 0"), "{shown}");
        // One that the service does not know any more is not offered.
        app.follow(app.layout.clone());
        app.layout.close_tab(app.layout.tabs.len() - 1);
        app.places.remove(&sid('d'));
        assert_eq!(app.on_keys(b"\x02u", AREA), []);
    }
}
