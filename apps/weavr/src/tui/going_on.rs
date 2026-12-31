//! AI tools that ended with the computer or the local service: one line says how many were open
//! here and takes up their conversations, all or one by one. That is for those that did not go
//! on by themselves (`adapter-13`), and for everybody who turned that off.
//! Once the line was put away it does not come back for the same tools.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use weavr_types::{Continues, PaneId, SessionId};

use super::app::{App, Effect};
use super::ended::Again;
use super::hits::{contains, width};
use super::overlay::{Action, Item, Overlay, Panel};
use super::toasts::Opens;
use crate::commands::start_failure;
use crate::ipc::WentOn;

/// So many that were put away are remembered; older ones are long gone.
const REMEMBERED: usize = 64;
/// Several at once are worth a line; a single one has its button in its pane.
const SEVERAL: usize = 2;
/// So many that could not go on have no message each: there is only room for a few.
const SEVERAL_FAILED: usize = 3;
/// What puts the line away, at its end.
pub(super) const CROSS: &str = " × ";

/// A part of the line, and what a press on it does.
pub(super) type Part = (String, Option<Action>);

/// The line: its parts, and what a press on each does.
struct Offer {
    row: Rect,
    pieces: Vec<(Rect, String, Option<Action>)>,
}

/// What came of a workspace whose terminals went on by themselves.
pub type WentOnIn = (PathBuf, Vec<WentOn>);

impl App {
    /// Says once how many went on by themselves in all these workspaces, and which ones could
    /// not.
    pub fn tell_went_on(&mut self, places: &[WentOnIn]) {
        let on = |(_, all): &WentOnIn| all.iter().filter(|w| w.new.is_some()).count();
        let with: Vec<&WentOnIn> = places.iter().filter(|p| on(p) > 0).collect();
        let all: usize = with.iter().map(|p| on(p)).sum();
        let count = all.to_string();
        match with[..] {
            [] => {}
            [(path, went_on)] if all == 1 => {
                let one = went_on.iter().find(|w| w.new.is_some());
                let name = self.named_in(path, one.map_or("", |w| &w.alias));
                self.say(self.texts.fmt("tui.went_on.one", &[("name", &name)]));
            }
            [(path, _)] => {
                let text = self.texts.fmt("tui.went_on.more", &[("count", &count)]);
                self.say(self.named_in(path, &text));
            }
            _ => {
                let words = [("count", &*count), ("places", &with.len().to_string())];
                self.say(self.texts.fmt("tui.went_on.places", &words));
            }
        }
        self.tell_not_gone_on(places);
    }

    fn tell_not_gone_on(&mut self, places: &[WentOnIn]) {
        let mut not = Vec::new();
        for (path, all) in places {
            for one in all {
                if let Some(code) = &one.refused {
                    let why = start_failure(&self.texts, code, &one.alias, path);
                    let name = self.named_in(path, &one.alias);
                    let words = [("name", &*name), ("why", &*why.message)];
                    not.push(self.texts.fmt("tui.went_on.not", &words));
                }
            }
        }
        if not.len() < SEVERAL_FAILED {
            not.into_iter().for_each(|text| self.say_failed(text));
        } else {
            let count = not.len().to_string();
            let text = self.texts.fmt("tui.went_on.not_more", &[("count", &count)]);
            self.say_to_open(Opens::Text(not.join("\n")), text);
        }
    }

    /// `text`, with the name of the workspace where that is not the open one.
    fn named_in(&self, path: &Path, text: &str) -> String {
        if self.is_open(path) {
            return text.to_owned();
        }
        let place = self.place_of(path).map(|at| self.workspace_name(at));
        let folder = || path.file_name().map(|n| n.to_string_lossy().into_owned());
        let place = place.or_else(folder).unwrap_or_default();
        format!("{text} · {place}")
    }

    /// Whether the conversation of the tool that ended in `pane` goes on.
    pub(super) fn goes_on(&self, pane: PaneId) -> Option<Continues> {
        let how = self.endings.continues(self.ended_in(pane)?)?;
        (how != Continues::No).then_some(how)
    }

    /// The panes with a tool that ended with the service and can go on, tab by tab.
    fn left_here(&self) -> Vec<(PaneId, SessionId)> {
        let mut panes = Vec::new();
        for (pane, session) in self.layout.tabs.iter().flat_map(|t| t.root.leaves()) {
            panes.extend(session.map(|id| (pane, id.clone())));
        }
        let away = &self.settings.not_continued;
        panes.retain(|(pane, id)| {
            let put_away = away.iter().any(|one| one == id.as_str());
            self.endings.was_left(id) && self.goes_on(*pane).is_some() && !put_away
        });
        panes
    }

    /// Once a workspace is open with everything in it.
    pub fn offer_to_go_on(&mut self) {
        self.endings.offering = self.left_here().len() >= SEVERAL;
    }

    fn offered(&self) -> Vec<(PaneId, SessionId)> {
        match self.endings.offering {
            true => self.left_here(),
            false => Vec::new(),
        }
    }

    /// Whether the command list has something to take up here.
    pub(super) fn some_left(&self) -> bool {
        !self.left_here().is_empty()
    }

    fn offer(&self, area: Rect) -> Option<Offer> {
        let panes = self.panes(area);
        if self.overlay.is_some() || self.help || panes.height < 3 {
            return None;
        }
        let ways = self.ways()?;
        let long = |parts: &[Part]| parts.iter().map(|(text, _)| width(text)).sum::<u16>();
        let room = panes.width.saturating_sub(2);
        let parts = ways.into_iter().find(|parts| long(parts) <= room)?;
        let wide = long(&parts);
        let mut row = Rect::new(panes.right() - 1 - wide, panes.y + 1, wide, 1);
        let card = self.card(area).map(|c| c.outer);
        let taken = [card, self.note_rect(area), self.welcome_rect(area)];
        while let Some(over) = taken.iter().flatten().find(|r| r.intersects(row)) {
            row.y = over.bottom();
        }
        if row.y + 1 >= panes.bottom() {
            return None;
        }
        let mut x = row.x;
        let mut pieces = Vec::new();
        for (text, does) in parts {
            let rect = Rect::new(x, row.y, width(&text), 1);
            x = rect.right();
            pieces.push((rect, text, does));
        }
        Some(Offer { row, pieces })
    }

    /// One line at a time: conversations first, they were open a moment ago.
    fn ways(&self) -> Option<Vec<Vec<Part>>> {
        self.ways_to_go_on().or_else(|| self.teaching_line())
    }

    pub(super) fn offers_something(&self) -> bool {
        self.ways().is_some()
    }

    /// The parts of the line that offers to go on, if there is something to go on with.
    fn ways_to_go_on(&self) -> Option<Vec<Vec<Part>>> {
        let count = self.offered().len();
        if count == 0 {
            return None;
        }
        let texts = &self.texts;
        let said = match count {
            1 => texts.get("tui.offer.one"),
            _ => texts.fmt("tui.offer.text", &[("count", &count.to_string())]),
        };
        let all = texts.get(match count {
            1 => "tui.ended.continue",
            _ => "tui.offer.all",
        });
        let choose = (count > 1).then(|| texts.get("tui.offer.choose"));
        let say = (format!(" {said} "), None);
        let all = (all, Some(Action::ContinueAll));
        let choose = choose.map(|text| (text, Some(Action::ChooseToContinue)));
        let space = || (" ".to_owned(), None);
        let cross = (CROSS.to_owned(), Some(Action::NoneContinues));
        let mut full = vec![say.clone(), all.clone()];
        full.extend(choose.map(|c| [space(), c]).into_iter().flatten());
        full.push(cross.clone());
        // With little room the longest way to say it goes first, the sentence last.
        Some(vec![
            full,
            vec![say, all.clone(), cross.clone()],
            vec![space(), all, cross],
        ])
    }

    /// Where the line is, so that nothing else is put there.
    pub(super) fn offer_rect(&self, area: Rect) -> Option<Rect> {
        self.offer(area).map(|offer| offer.row)
    }

    pub(super) fn render_offer(&self, frame: &mut Frame<'_>, area: Rect) {
        let Some(offer) = self.offer(area) else {
            return;
        };
        let spans = offer.pieces.into_iter().map(|(_, text, does)| match does {
            Some(_) => Span::styled(text, self.theme.accent()),
            None => Span::raw(text),
        });
        let line = Line::from(spans.collect::<Vec<_>>());
        frame.render_widget(Clear, offer.row);
        frame.render_widget(Paragraph::new(line).style(self.theme.raised()), offer.row);
    }

    /// Whether a press at (`col`, `row`) was on the line.
    pub(super) fn press_on_offer(
        &mut self,
        area: Rect,
        (col, row): (u16, u16),
        effects: &mut Vec<Effect>,
    ) -> bool {
        let Some(offer) = self.offer(area).filter(|o| contains(o.row, col, row)) else {
            return false;
        };
        let hit = offer
            .pieces
            .into_iter()
            .find(|(r, ..)| contains(*r, col, row));
        if let Some((_, _, Some(does))) = hit {
            self.act(does, area, effects);
        }
        true
    }

    pub(super) fn continue_all(&mut self, effects: &mut Vec<Effect>) {
        for (pane, _) in self.left_here() {
            self.restart(pane, Again::GoingOn, None, effects);
        }
        self.endings.offering = false;
    }

    /// One after the other: those not chosen stay on offer.
    pub(super) fn choose_to_go_on(&mut self) {
        let named = |(pane, id): &(PaneId, SessionId)| {
            let alias = self.alias_of(id)?;
            let mut text = self.full_name(id, alias);
            if let Some(tool) = self.endings.tool(id) {
                text = format!("{text} · {}", tool.name());
            }
            Some(Item::new(text, Action::Continue(*pane)))
        };
        let items: Vec<Item> = self.left_here().iter().filter_map(named).collect();
        self.overlay = Some(Overlay::Panel(Panel {
            title: self.texts.get("tui.offer.title"),
            items,
            ..Panel::default()
        }));
    }

    /// Puts the line away for good; the buttons in the panes stay.
    pub(super) fn none_goes_on(&mut self, effects: &mut Vec<Effect>) {
        let away = self.left_here().into_iter().map(|(_, id)| id.to_string());
        let mut all: Vec<String> = away.collect();
        all.append(&mut self.settings.not_continued);
        all.truncate(REMEMBERED);
        self.settings.not_continued = all;
        self.endings.offering = false;
        effects.push(Effect::SaveSettings);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use crate::tui::testing::{rows as screen, sid};
    use std::time::Instant;

    use weavr_types::{Layout, SessionState};

    use super::super::keys::{MouseButton, MouseEvent, MouseKind};

    use super::*;
    use crate::ipc::SessionView;
    use crate::messages::Messages;

    const AREA: Rect = Rect::new(0, 0, 100, 24);

    /// As after a restart of the computer: a tool in each of the tabs, none of them runs.
    fn app(tools: &[(char, Continues)]) -> App {
        let mut app = App::new(
            "C:/code/shop-api".into(),
            Layout::new(Some(sid(tools[0].0))),
            Vec::new(),
        );
        app.speak(Messages::for_language("en"));
        for (at, (id, continues)) in tools.iter().enumerate() {
            let (id, alias) = (sid(*id), format!("agent-{at}"));
            if at == 0 {
                app.add_session(id.clone(), alias.clone(), 80, 24);
            } else {
                let pane = app.layout.new_tab(&(at + 1).to_string());
                app.assign(pane, id.clone(), alias.clone(), 80, 24);
            }
            let told = SessionView {
                id: id.to_string(),
                alias,
                workspace: "C:/code/shop-api".into(),
                state: SessionState::Lost,
                started_at_ms: 0,
                exit_code: None,
                ended_at_ms: None,
                pid: None,
                unplaced: false,
                chat: false,
                description: None,
                program: Some("claude".into()),
                args: Vec::new(),
                continues: Some(*continues),
                left: true,
                started_by: None,
                home: None,
            };
            app.started_with(id.clone(), &told);
            app.on_ended(&id, None);
        }
        app.layout.active_tab = 0;
        app.offer_to_go_on();
        app
    }

    fn click(app: &mut App, text: &str) -> Vec<Effect> {
        click_at(app, text, Instant::now())
    }

    fn click_at(app: &mut App, text: &str, at: Instant) -> Vec<Effect> {
        let rows = screen(app, (AREA.width, AREA.height));
        let row = rows.iter().position(|l| l.contains(text)).unwrap();
        let col = rows[row][..rows[row].find(text).unwrap()].chars().count();
        let event = MouseEvent {
            kind: MouseKind::Press(MouseButton::Left),
            col: u16::try_from(col).unwrap() + 1,
            row: u16::try_from(row).unwrap(),
            mods: 0,
        };
        app.on_mouse_at(event, AREA, at)
    }

    fn started(effects: &[Effect]) -> Vec<(SessionId, Again)> {
        let one = |e: &Effect| match e {
            Effect::StartAgain { session, how, .. } => Some((session.clone(), *how)),
            _ => None,
        };
        effects.iter().filter_map(one).collect()
    }

    const LINE: &str = " 2 agents were open here. [Continue all] [Choose] × ";
    const TWO: [(char, Continues); 3] = [
        ('a', Continues::Yes),
        ('b', Continues::Choose),
        ('c', Continues::No),
    ];

    #[test]
    fn several_that_ended_with_the_service_go_on_with_one_click() {
        let mut app = app(&TWO);
        let shown = screen(&app, (100, 24));
        assert!(shown[2].contains(LINE), "{shown:#?}");
        assert!(
            shown[22].contains(" Stopped with Weavr  [Continue] [Start again] "),
            "{}",
            shown[22]
        );
        // What has nothing to go on with is left alone.
        let effects = click(&mut app, "[Continue all]");
        let both = [sid('a'), sid('b')].map(|id| (id, Again::GoingOn));
        assert_eq!(started(&effects), both);
        assert!(!screen(&app, (100, 24)).concat().contains("were open here"));
    }

    #[test]
    fn they_can_be_chosen_one_by_one() {
        let mut app = app(&TWO);
        click(&mut app, "[Choose]");
        let shown = screen(&app, (100, 24)).concat();
        assert!(shown.contains("Continue which one?"), "{shown}");
        assert!(shown.contains("› agent-0 · Claude Code"), "{shown}");
        let effects = app.on_keys(b"\x1b[B\r", AREA);
        assert_eq!(started(&effects), [(sid('b'), Again::GoingOn)]);
        // It runs now; the other one is still on offer.
        app.layout.active_tab = 1;
        let pane = app.focused_pane().unwrap();
        app.assign(pane, sid('d'), "agent-1".into(), 80, 24);
        app.layout.active_tab = 0;
        let shown = screen(&app, (100, 24));
        let one = " 1 agent was open here. [Continue] × ";
        assert!(shown[2].contains(one), "{shown:#?}");
    }

    #[test]
    fn put_away_it_is_not_asked_again() {
        let mut app = app(&TWO);
        assert_eq!(click(&mut app, " × "), [Effect::SaveSettings]);
        let away = [sid('a'), sid('b')].map(|id| id.to_string());
        assert_eq!(app.settings.not_continued, away);
        app.offer_to_go_on();
        let shown = screen(&app, (100, 24));
        assert!(!shown.concat().contains("were open here"));
        assert!(shown[22].contains("[Continue]"), "its own button stays");
    }

    #[test]
    fn a_single_one_or_nothing_to_go_on_with_is_not_worth_a_line() {
        let single = app(&[('a', Continues::Yes), ('b', Continues::No)]);
        assert!(!screen(&single, (100, 24)).concat().contains("open here"));
        assert!(single.some_left(), "the command list has it");
    }

    #[test]
    fn what_went_on_by_itself_is_said_once_and_what_could_not_with_its_reason() {
        let went = |alias: &str, refused: Option<&str>| WentOn {
            old: sid('a').to_string(),
            alias: alias.into(),
            new: refused.is_none().then(|| sid('b').to_string()),
            refused: refused.map(Into::into),
        };
        let told = |places: &[(&str, &[WentOn])]| {
            let mut app = app(&[('a', Continues::No)]);
            let places: Vec<WentOnIn> = places
                .iter()
                .map(|(name, all)| (Path::new("C:/code").join(name), all.to_vec()))
                .collect();
            app.tell_went_on(&places);
            app
        };
        let said = |places: &[(&str, &[WentOn])]| screen(&told(places), (100, 24)).join("\n");
        let api = went("api", None);
        assert!(!said(&[("shop-api", &[])]).contains("went on"));
        let shown = said(&[("shop-api", std::slice::from_ref(&api))]);
        assert!(shown.contains(" api went on where it was × "), "{shown}");
        let gone = went("web", Some("program_missing"));
        let shown = said(&[("shop-api", &[api.clone(), went("log", None), gone.clone()])]);
        let two = " 2 terminals went on where they were × ";
        assert!(shown.contains(two), "{shown}");
        assert!(shown.contains("web did not go on"), "{shown}");
        assert!(!shown.contains("program_missing"), "{shown}");

        // Of other workspaces, with their names: nobody sees those here.
        let shown = said(&[("shop-api", &[]), ("shop-web", std::slice::from_ref(&api))]);
        let one = " api · shop-web went on where it was × ";
        assert!(shown.contains(one), "{shown}");
        let both = [api.clone(), api.clone()];
        let shown = said(&[("shop-api", &[]), ("shop-web", &both)]);
        let two = " 2 terminals went on where they were · shop-web × ";
        assert!(shown.contains(two), "{shown}");
        let shown = said(&[("shop-api", &both), ("shop-web", &both[..1]), ("docs", &[])]);
        let all = " 3 terminals went on where they were, in 2 workspaces × ";
        assert!(shown.contains(all), "{shown}");

        // No folder of the open workspace is named for a terminal of another one.
        let lost = went("web", Some("folder_missing"));
        let shown = said(&[("shop-api", &[]), ("shop-web", std::slice::from_ref(&lost))]);
        assert!(shown.contains("web · shop-web did not go on"), "{shown}");
        assert!(shown.contains("shop-web."), "{shown}");
        // Many have one line, and a click says each with its reason.
        let many = [lost.clone(), gone, lost];
        let mut app = told(&[("shop-api", &both), ("shop-web", &many)]);
        let shown = screen(&app, (100, 24)).join("\n");
        assert!(shown.contains("2 terminals went on"), "{shown}");
        app.age_toasts(Instant::now());
        let later = Instant::now() + std::time::Duration::from_secs(1);
        click_at(&mut app, "3 terminals did not go on", later);
        let shown = screen(&app, (100, 24)).join("\n");
        assert!(shown.contains("There is no folder"), "{shown}");
        assert!(shown.contains("No program called"), "{shown}");
    }

    #[test]
    fn it_fits_or_is_not_there() {
        let app = app(&TWO);
        let shown = screen(&app, (48, 20));
        assert!(shown.concat().contains("[Continue all] × "), "{shown:#?}");
        assert!(shown[1].contains(" ended ━"), "no code: {shown:#?}");
        let shown = screen(&app, (30, 10));
        assert!(shown.concat().contains(" [Continue all] × "), "{shown:#?}");
        for size in [(1, 1), (18, 5), (30, 4), (40, 16)] {
            screen(&app, size);
        }
    }
}
