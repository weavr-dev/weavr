//! The question about the daily count, and its switch (`count-1`, section 4). The question is a
//! band below the panes, which give up their room for it: nothing is hidden, and no key answers
//! it. The local service keeps the answer, knows whether it may be asked, and sends.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use weavr_client::{COUNT_QUESTION, CountView, Request};

use super::app::{App, Effect, TYPING};
use super::form::{Does, Row};
use super::hits::{contains, width};
use super::keys::MouseButton;
use super::overlay::{Action, Item, Overlay, Page, wrap};
use crate::count::why_not;

/// How often the service is asked how things are; it answers from memory.
const SEEN_EVERY: Duration = Duration::from_secs(60);
/// A press on a band that has just come, or moved, was for what was there before.
const SETTLE: Duration = Duration::from_millis(500);
/// Longer rows are hard to read.
const WIDEST: u16 = 100;
/// Between the buttons.
const GAP: u16 = 2;
/// The reason for off after which it can be asked.
const NOT_ANSWERED: &str = "not_answered";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountAsk {
    /// How things are.
    See,
    /// Whether the question may be shown now. The service says yes once, to one window.
    Question,
    Answer(bool),
}

impl CountAsk {
    pub(super) fn request(self) -> Request {
        match self {
            CountAsk::See => Request::CountStatus,
            CountAsk::Question => Request::CountAsk,
            CountAsk::Answer(yes) => Request::CountAnswer {
                question: COUNT_QUESTION,
                yes,
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct Count {
    /// `None` until the service said so; one from before the count never does.
    pub view: Option<CountView>,
    /// This window has asked for the question. It does so once, whatever comes of it.
    asked: bool,
    /// The question waits for its answer here.
    open: bool,
    /// An answer is on its way.
    answering: bool,
    /// Why the last answer was not taken, by its code.
    refused: Option<String>,
    /// Where the band is, and since when.
    place: Option<(Rect, Instant)>,
    seen: Option<Instant>,
}

impl Count {
    /// Whether this program has the text of the question that the service asks (Q-7).
    fn same_question(&self) -> bool {
        let view = self.view.as_ref();
        view.is_some_and(|view| view.question == COUNT_QUESTION)
    }

    fn off_because(&self) -> Option<&str> {
        self.view.as_ref()?.off_because.as_deref()
    }
}

/// The question on the screen.
struct Band {
    outer: Rect,
    title: (Rect, String),
    lines: Vec<(Rect, String)>,
    buttons: Vec<(Rect, String, Action)>,
}

impl App {
    /// Whether it is time to ask the service again how things are.
    pub(super) fn count_look_due(&mut self, now: Instant) -> bool {
        let recent = |seen: Instant| now.saturating_duration_since(seen) < SEEN_EVERY;
        // Somebody may answer elsewhere while it is asked here.
        if !self.count.open && self.count.seen.is_some_and(recent) {
            return false;
        }
        self.count.seen = Some(now);
        true
    }

    /// Notes where the band is, and asks for the question once somebody is here and has a moment.
    pub fn count_due(&mut self, area: Rect, now: Instant) -> Option<Effect> {
        let place = self.count_band(area).map(|band| band.outer);
        if self.count.place.map(|(place, _)| place) != place {
            self.count.place = place.map(|place| (place, now));
        }
        if self.count.asked
            || self.count.off_because() != Some(NOT_ANSWERED)
            || !self.count.same_question()
            || !self.is_free_for_a_question(area, now)
        {
            return None;
        }
        // From here on no other window asks.
        self.count.asked = true;
        Some(Effect::Count(CountAsk::Question))
    }

    /// Somebody used this window, does nothing in it now, and nothing else is on it.
    fn is_free_for_a_question(&self, area: Rect, now: Instant) -> bool {
        let quiet = |since: Instant| now.saturating_duration_since(since) >= TYPING;
        let somebody = self.typed_at.is_some_and(quiet) && quiet(self.event_time);
        let at_work = self.is_within_a_line() || self.prefix_armed() || self.holds_something();
        let window = self.overlay.is_some() || self.help || self.find.is_some();
        let card = self.welcome.is_some()
            || self.card(area).is_some()
            || self.note_rect(area).is_some()
            || self.other_line();
        let free = somebody && !at_work && !window && !card;
        free && self.band_in(self.panes_with_band(area)).is_some()
    }

    /// Another line that asks or tells something stands there; the question waits.
    fn other_line(&self) -> bool {
        !self.lost.is_empty() || self.offers_something()
    }

    fn count_band(&self, area: Rect) -> Option<Band> {
        if !self.count.open || self.other_line() {
            return None;
        }
        self.band_in(self.panes_with_band(area))
    }

    /// Rows that the band takes from the panes.
    pub(super) fn count_rows_taken(&self, area: Rect) -> u16 {
        self.count_band(area).map_or(0, |band| band.outer.height)
    }

    /// The band at the bottom of `room`, with its whole text: a yes is about what was shown.
    /// Where that would take more than half of it there is none.
    fn band_in(&self, room: Rect) -> Option<Band> {
        let texts = &self.texts;
        let inner = room.width.saturating_sub(4).min(WIDEST);
        let lines = wrap(&texts.get("count.question"), inner);
        // Below its edge and its title; the row of the buttons is the last one.
        let least = u16::try_from(lines.len()).ok()?.checked_add(3)?;
        let height = least + u16::from((least + 1) * 2 <= room.height);
        if height * 2 > room.height {
            return None;
        }
        let outer = Rect::new(room.x, room.bottom() - height, room.width, height);
        let row = |y: u16| Rect::new(outer.x + 2, y, inner, 1);
        // Both answers are the same size.
        let answers = ["count.answer_yes", "count.answer_no"].map(|key| texts.get(key));
        let long = answers.iter().map(|text| text.chars().count()).max()?;
        let [yes, no] = answers.map(|text| format!("[ {text:<long$} ]"));
        let what = format!("[{}]", texts.get("count.what"));
        let mut x = outer.x + 2;
        let mut buttons = Vec::new();
        for (text, does) in [
            (yes, Action::Count(CountAsk::Answer(true))),
            (no, Action::Count(CountAsk::Answer(false))),
            (what, Action::OpenPage(Page::Count)),
        ] {
            let rect = Rect::new(x, outer.bottom() - 1, width(&text), 1);
            x = rect.right() + GAP;
            buttons.push((rect, text, does));
        }
        (x - GAP <= outer.x + 2 + inner).then(|| Band {
            outer,
            title: (row(outer.y + 1), texts.get("count.title")),
            lines: (outer.y + 2..).map(row).zip(lines).collect(),
            buttons,
        })
    }

    pub(super) fn render_count(&self, frame: &mut Frame<'_>, area: Rect) {
        let Some(band) = self.count_band(area) else {
            return;
        };
        let theme = &self.theme;
        let block = Block::new()
            .borders(Borders::TOP)
            .border_style(theme.border());
        frame.render_widget(Clear, band.outer);
        frame.render_widget(block.style(theme.raised()), band.outer);
        let (row, title) = band.title;
        let bold = theme.raised().add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(title).style(bold), row);
        for (row, line) in band.lines {
            frame.render_widget(Paragraph::new(line), row);
        }
        for (rect, text, _) in band.buttons {
            frame.render_widget(Paragraph::new(text).style(theme.accent()), rect);
        }
    }

    /// Whether a press at (`col`, `row`) was on the band, which then takes it.
    pub(super) fn press_on_count(
        &mut self,
        button: MouseButton,
        area: Rect,
        (col, row): (u16, u16),
        effects: &mut Vec<Effect>,
    ) -> bool {
        let Some(band) = self
            .count_band(area)
            .filter(|band| contains(band.outer, col, row))
        else {
            return false;
        };
        let settled = self.count.place.is_some_and(|(place, since)| {
            let long = self.event_time.saturating_duration_since(since);
            place == band.outer && long >= SETTLE
        });
        let mut buttons = band.buttons.into_iter();
        let hit = buttons.find(|(rect, ..)| contains(*rect, col, row));
        if let Some((_, _, does)) = hit.filter(|_| settled && button == MouseButton::Left) {
            self.act(does, area, effects);
        }
        true
    }

    /// Asks the service; one answer at a time.
    pub(super) fn ask_count(&mut self, ask: CountAsk, effects: &mut Vec<Effect>) {
        if let CountAsk::Answer(yes) = ask {
            if self.count.answering {
                return;
            }
            self.count.answering = true;
            self.count.refused = None;
            // A no needs nobody's word.
            self.count.open &= yes;
        }
        effects.push(Effect::Count(ask));
    }

    /// What the service answered: how things are now, or the code of a refusal.
    pub fn count_told(&mut self, ask: CountAsk, told: Result<CountView, String>) {
        match ask {
            // How it was before the answer that is on its way.
            CountAsk::See if self.count.answering => return,
            CountAsk::See | CountAsk::Question => {}
            CountAsk::Answer(_) => self.count.answering = false,
        }
        match told {
            Ok(view) => {
                let open = self.count.open || ask == CountAsk::Question && view.ask;
                self.count.open = open && view.off_because.as_deref() == Some(NOT_ANSWERED);
                self.count.view = Some(view);
                if let CountAsk::Answer(yes) = ask {
                    self.count_answered(yes);
                }
            }
            Err(code) if matches!(ask, CountAsk::Answer(_)) => {
                // Here nobody can answer that one.
                self.count.open &= code != "count_other_question";
                if self.overlay.is_none() {
                    self.say_failed(why_not(&self.texts, &code).message);
                }
                self.count.refused = Some(code);
            }
            Err(_) => {}
        }
        self.refresh_page();
    }

    /// Thanks, or says that nothing goes. In the settings the switch says it.
    fn count_answered(&mut self, yes: bool) {
        if self.overlay.is_some() {
            return;
        }
        let texts = &self.texts;
        let said = match (yes, self.count.off_because()) {
            (false, _) => texts.get("count.no"),
            (true, None) => texts.get("count.yes"),
            (true, Some(why)) => {
                let why = texts.get(&format!("count.off.{why}"));
                format!("{} {why}", texts.get("count.kept"))
            }
        };
        self.say(said);
    }

    /// The rows of the settings; none while the service does not count.
    pub(super) fn count_rows(&self) -> Vec<Row> {
        let texts = &self.texts;
        let Some(view) = &self.count.view else {
            return Vec::new();
        };
        let can_answer = matches!(self.count.off_because(), Some(NOT_ANSWERED | "said_no"));
        let can_turn = view.on || can_answer && self.count.same_question();
        let turn = (can_turn && !self.count.answering)
            .then_some(Action::Count(CountAsk::Answer(!view.on)));
        let value = texts.get(match view.on {
            true => "tui.sound.on",
            false => "tui.sound.off",
        });
        let refused = self.count.refused.as_ref();
        let refused = refused.map(|code| why_not(texts, code).message);
        let state = match self.count.same_question() {
            true => crate::count::state(texts, view),
            false => texts.get("count.other_version"),
        };
        let about = format!(
            "{} {}",
            refused.unwrap_or(state),
            texts.get("count.question")
        );
        let what = Does::Open(Action::OpenPage(Page::Count));
        let turn = Does::Turn(turn.clone(), turn);
        let switch = Row::new(texts.get("count.switch"), value, turn);
        // It stands with the updates, below their heading.
        let heading = Row::new(texts.get("tui.updates"), String::new(), Does::Heading);
        let mut rows = Vec::from_iter(self.updates.view.is_none().then_some(heading));
        rows.extend([
            // A yes is about what was shown.
            Row {
                read_first: !view.on,
                ..switch.about(about)
            },
            Row::new(texts.get("count.what"), String::new(), what)
                .about(texts.get("count.about_what")),
        ]);
        rows
    }

    /// How it is, and the exact messages.
    pub(super) fn count_lines(&self) -> Vec<String> {
        let Some(view) = &self.count.view else {
            return Vec::new();
        };
        let mut lines = vec![crate::count::state(&self.texts, view), String::new()];
        lines.extend(crate::count::messages(&self.texts, view));
        lines
    }

    pub(super) fn count_items(&self) -> Vec<Item> {
        let settings = Action::OpenPage(Page::Settings);
        vec![
            self.item("tui.page.settings", settings),
            self.item("tui.menu.close", Action::Dismiss),
        ]
    }

    /// The settings at the switch.
    pub(super) fn open_count(&mut self, effects: &mut Vec<Effect>) {
        self.open_page(Page::Settings, effects);
        let name = self.texts.get("count.switch");
        if let Some(Overlay::Form(form)) = &mut self.overlay {
            let at = form.rows.iter().position(|row| row.label == name);
            form.selected = at.unwrap_or(form.selected);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use weavr_types::Layout;

    use super::super::testing::{press, rows, sid, whole};
    use super::super::theme::{Colours, Theme};
    use super::super::view;
    use super::*;
    use crate::messages::{LANGUAGES, Messages};

    const SIZES: [(u16, u16); 2] = [(80, 24), (120, 40)];
    const LINE: &str = r#"{"format":1,"of":"weavr","version":"1.0.60","system":"windows"}"#;
    /// Longer than any window here is wide.
    const LONG: &str = r#"{"format":1,"of":"mod","mod":"deniz-has-a-rather-long-name-on-github/a-panel-that-shows-the-orders-of-the-shop-and-what-became-of-each-of-them"}"#;

    fn told(off_because: Option<&str>) -> CountView {
        CountView {
            on: off_because.is_none(),
            off_because: off_because.map(str::to_owned),
            question: COUNT_QUESTION,
            ask: false,
            messages: vec![LINE.into(), LONG.into()],
            last_day: None,
        }
    }

    /// A service that counts, and nobody has answered yet.
    fn app(language: &str) -> App {
        let layout = Layout::new(Some(sid('a')));
        let mut app = App::new("C:/code/shop".into(), layout, Vec::new());
        app.speak(Messages::for_language(language));
        app.theme = Theme::named("weavr");
        app.colours = Colours::Full;
        app.settings.welcomed = true;
        app.add_session(sid('a'), "api".into(), 70, 20);
        app.count_told(CountAsk::See, Ok(told(Some(NOT_ANSWERED))));
        app
    }

    /// Somebody presses a key, which leaves no line begun, and then nothing for a while.
    fn after_a_key(app: &mut App, area: Rect) -> Instant {
        let now = Instant::now();
        app.on_keys_at(b"\r", area, now);
        now + TYPING
    }

    /// The question is on the screen, and has been there for a moment.
    fn asked(language: &str, size: (u16, u16)) -> App {
        let mut app = app(language);
        let area = whole(size);
        let now = after_a_key(&mut app, area);
        let ask = Effect::Count(CountAsk::Question);
        assert_eq!(app.count_due(area, now), Some(ask));
        let ask = true;
        let view = told(Some(NOT_ANSWERED));
        app.count_told(CountAsk::Question, Ok(CountView { ask, ..view }));
        app.count_due(area, now - TYPING);
        app
    }

    /// Whether every word of the question is on the screen, in its order.
    fn shows_question(app: &App, size: (u16, u16)) -> bool {
        let Some(band) = app.count_band(whole(size)) else {
            return false;
        };
        let screen = rows(app, size);
        let row = |r: &Rect| {
            let cells = screen[usize::from(r.y)].chars();
            let cells = cells.skip(usize::from(r.x)).take(usize::from(r.width));
            cells.collect::<String>().trim_end().to_owned()
        };
        let said: Vec<String> = band.lines.iter().map(|(r, _)| row(r)).collect();
        said.join(" ") == app.texts.get("count.question")
            && row(&band.title.0) == app.texts.get("count.title")
    }

    fn button(app: &App, size: (u16, u16), key: &str) -> Rect {
        let name = app.texts.get(key);
        let band = app.count_band(whole(size)).expect("no question");
        let mut buttons = band.buttons.into_iter();
        buttons.find(|(_, text, _)| text.contains(&name)).unwrap().0
    }

    fn click(app: &mut App, size: (u16, u16), key: &str, at: Instant) -> Vec<Effect> {
        let place = button(app, size, key);
        app.on_mouse_at(press(place.x + 1, place.y), whole(size), at)
    }

    #[test]
    fn ac_5_the_question_comes_once() {
        for (language, _) in LANGUAGES {
            for size in SIZES {
                let area = whole(size);
                let mut one = asked(language, size);
                assert!(shows_question(&one, size), "{language} {size:?}");
                let later = Instant::now() + TYPING * 100;
                assert_eq!(one.count_due(area, later), None);
                // Another window was told that it was shown already, and does not ask again.
                let mut other = app(language);
                let now = after_a_key(&mut other, area);
                assert!(other.count_due(area, now).is_some());
                other.count_told(CountAsk::Question, Ok(told(Some(NOT_ANSWERED))));
                assert!(!shows_question(&other, size));
                assert_eq!(other.count_due(area, later), None);
                // Answered elsewhere, it goes here as well.
                assert!(one.count_look_due(Instant::now()));
                one.count_told(CountAsk::See, Ok(told(Some("said_no"))));
                assert!(!shows_question(&one, size));
            }
        }
    }

    #[test]
    fn nobody_is_asked_who_types_or_has_something_else_before_them() {
        let size = SIZES[1];
        let area = whole(size);
        let mut idle = app("en");
        let much_later = Instant::now() + TYPING * 100;
        assert_eq!(idle.count_due(area, much_later), None, "nobody is here");
        let now = after_a_key(&mut idle, area);
        assert_eq!(idle.count_due(area, now - Duration::from_millis(1)), None);
        assert!(idle.count_due(area, now).is_some());

        type Before = (&'static str, fn(&mut App, Rect));
        let before: [Before; 6] = [
            ("a window", |app, _| {
                app.open_page(Page::Team, &mut Vec::new())
            }),
            ("the help", |app, _| app.help = true),
            ("the first run", |app, _| {
                app.settings.welcomed = false;
                app.greet();
            }),
            ("the search", |app, area| app.open_find(area)),
            ("a begun line", |app, area| drop(app.on_keys(b"ls", area))),
            ("lost terminals", |app, _| app.lost = vec!["web".into()]),
        ];
        for (what, open) in before {
            let mut app = app("en");
            let now = after_a_key(&mut app, area) + TYPING;
            open(&mut app, area);
            assert_eq!(app.count_due(area, now), None, "{what}");
        }
    }

    /// AC-6, AC-8 and AC-14. That updates by themselves are off only the service knows.
    #[test]
    fn it_is_not_asked_where_nothing_would_be_sent() {
        let area = whole(SIZES[1]);
        let another = |question| CountView {
            question,
            ..told(Some(NOT_ANSWERED))
        };
        let reasons = ["not_a_release", "other_folder", "environment", "said_no"];
        let mut views: Vec<CountView> = reasons.map(|why| told(Some(why))).into();
        views.extend([told(None), another(COUNT_QUESTION + 1)]);
        for view in views {
            let mut app = app("en");
            app.count_told(CountAsk::See, Ok(view.clone()));
            let now = after_a_key(&mut app, area);
            assert_eq!(app.count_due(area, now), None, "{view:?}");
        }
        let mut older = app("en");
        older.count.view = None;
        let now = after_a_key(&mut older, area);
        assert_eq!(older.count_due(area, now), None);
        assert!(older.count_rows().is_empty());
    }

    /// A yes is about what was shown, and half of the window stays for the work.
    #[test]
    fn without_room_for_all_of_it_nobody_is_asked() {
        for size in [(39, 12), (60, 16), (120, 12)] {
            let mut app = app("tr");
            let now = after_a_key(&mut app, whole(size));
            assert_eq!(app.count_due(whole(size), now), None, "{size:?}");
        }
        for (language, _) in LANGUAGES {
            for size in SIZES {
                let app = asked(language, size);
                let (whole, left) = (whole(size), app.panes(whole(size)));
                let band = app.count_band(whole).unwrap().outer;
                assert_eq!(left.bottom(), band.y, "it hides nothing");
                assert!(left.height >= band.height, "{language} {size:?}");
            }
        }
        // It waits until there is room again.
        let app = asked("en", SIZES[0]);
        assert!(app.count_band(whole((60, 12))).is_none());
        assert!(shows_question(&app, SIZES[0]));
    }

    #[test]
    fn ac_7_no_key_answers_it() {
        let size = SIZES[0];
        let mut app = asked("en", size);
        for keys in [
            "\r", "\x1b", " ", "y", "n", "\t", "yes\r", "\x1b[A", "\x1b[C",
        ] {
            app.on_keys(keys.as_bytes(), whole(size));
            for effect in app.on_idle(whole(size)) {
                assert!(matches!(effect, Effect::Input { .. }), "{effect:?}");
            }
            assert!(shows_question(&app, size), "{keys:?}");
        }
        let typed = app.on_keys(b"y\r", whole(size));
        let bytes = |effect: &Effect| match effect {
            Effect::Input { bytes, .. } => bytes.clone(),
            other => panic!("{other:?}"),
        };
        let typed: Vec<u8> = typed.iter().flat_map(bytes).collect();
        assert_eq!(typed, b"y\r", "the terminal has them all");
    }

    #[test]
    fn ac_7_yes_and_no_look_the_same() {
        for (language, _) in LANGUAGES {
            for (colours, theme) in [
                (Colours::Full, "weavr"),
                (Colours::Full, "paper"),
                (Colours::None, "weavr"),
            ] {
                let mut app = asked(language, SIZES[0]);
                (app.colours, app.theme) = (colours, Theme::named(theme));
                let keys = ["count.answer_yes", "count.answer_no"];
                let [yes, no] = keys.map(|key| button(&app, SIZES[0], key));
                assert_eq!((yes.width, yes.y), (no.width, no.y));
                let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
                terminal.draw(|frame| view::render(&app, frame)).unwrap();
                let screen = terminal.backend().buffer();
                let style = |place: Rect| {
                    let cells = (place.x..place.right()).map(|x| screen[(x, place.y)].style());
                    cells.collect::<Vec<_>>()
                };
                assert_eq!(style(yes), style(no), "{language} {theme}");
            }
        }
    }

    #[test]
    fn a_click_answers_it_once_it_has_been_there_for_a_moment() {
        let size = SIZES[0];
        let mut app = asked("en", size);
        let since = app.count.place.unwrap().1;
        let meant = since + SETTLE;
        let early = meant - Duration::from_millis(1);
        assert_eq!(click(&mut app, size, "count.answer_yes", early), []);
        let yes = Effect::Count(CountAsk::Answer(true));
        assert_eq!(click(&mut app, size, "count.answer_yes", meant), [yes]);
        // It is on its way: another press answers nothing, and an older look changes nothing.
        let again = meant + SETTLE;
        assert_eq!(click(&mut app, size, "count.answer_no", again), []);
        app.count_told(CountAsk::See, Ok(told(Some("said_no"))));
        assert!(shows_question(&app, size));
        app.count_told(CountAsk::Answer(true), Ok(told(None)));
        assert!(!shows_question(&app, size));
        assert!(rows(&app, size).join("\n").contains("Thank you."));

        // A no takes it away without waiting for anybody.
        let mut app = asked("en", size);
        let meant = app.count.place.unwrap().1 + SETTLE;
        let no = Effect::Count(CountAsk::Answer(false));
        assert_eq!(click(&mut app, size, "count.answer_no", meant), [no]);
        assert!(!shows_question(&app, size));

        // The right button answers nothing and opens no menu.
        let mut app = asked("en", size);
        let place = button(&app, size, "count.answer_yes");
        let right = super::super::keys::MouseEvent {
            kind: super::super::keys::MouseKind::Press(MouseButton::Right),
            ..press(place.x, place.y)
        };
        assert_eq!(app.on_mouse_at(right, whole(size), meant), []);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn a_yes_that_was_not_taken_says_why() {
        let size = SIZES[1];
        for (code, stays, said) in [
            ("count_not_saved", true, "disk has room"),
            ("refused_from_session", true, "outside Weavr"),
            ("count_other_question", false, "Restart Weavr"),
        ] {
            let mut app = asked("en", size);
            app.ask_count(CountAsk::Answer(true), &mut Vec::new());
            app.count_told(CountAsk::Answer(true), Err(code.into()));
            assert_eq!(shows_question(&app, size), stays, "{code}");
            let screen = app
                .count
                .refused
                .clone()
                .map(|code| why_not(&app.texts, &code));
            assert!(screen.unwrap().message.contains(said), "{code}");
        }
        let mut app = asked("en", size);
        app.ask_count(CountAsk::Answer(true), &mut Vec::new());
        app.count_told(CountAsk::Answer(true), Ok(told(Some("environment"))));
        let screen = rows(&app, size).join("\n");
        assert!(screen.contains("WEAVR_NO_COUNT"), "{screen}");
        assert!(!screen.contains("Thank you"), "{screen}");
    }

    fn switch(app: &App) -> Row {
        let name = app.texts.get("count.switch");
        let mut rows = app.count_rows().into_iter();
        rows.find(|row| row.label == name).unwrap()
    }

    /// AC-10, AC-13: one press in the settings, and the reason in words.
    #[test]
    fn ac_10_the_switch_answers_like_the_question() {
        let area = whole(SIZES[1]);
        let turned = |yes| Effect::Count(CountAsk::Answer(yes));
        let mut app = asked("en", SIZES[1]);
        let see = Effect::Count(CountAsk::See);
        let mut effects = Vec::new();
        app.open_count(&mut effects);
        assert!(effects.contains(&see), "{effects:?}");
        app.a_while_later(area);
        assert_eq!(app.on_keys(b"\x1b[C", area), [turned(true)]);
        assert_eq!(
            app.on_keys(b"\x1b[C", area),
            [],
            "while the service is asked"
        );
        app.count_told(CountAsk::Answer(true), Ok(told(None)));
        assert_eq!(switch(&app).value, "on");
        app.a_while_later(area);
        assert_eq!(app.on_keys(b"\x1b[C", area), [turned(false)]);
        app.count_told(CountAsk::Answer(false), Ok(told(Some("said_no"))));
        assert_eq!(switch(&app).value, "off");
        app.on_keys(b"\x1b", area);
        app.on_idle(area);
        assert!(app.overlay.is_none() && !shows_question(&app, SIZES[1]));

        for (why, said) in [
            ("environment", "WEAVR_NO_COUNT"),
            ("not_a_release", "built by hand"),
            ("other_folder", "another folder"),
        ] {
            app.count_told(CountAsk::See, Ok(told(Some(why))));
            let row = switch(&app);
            assert!(row.about.contains(said), "{}", row.about);
            assert_eq!(row.does, Does::Turn(None, None), "{why}");
        }
        // With the text of another question it can only be turned off.
        for (on, does) in [
            (true, Some(Action::Count(CountAsk::Answer(false)))),
            (false, None),
        ] {
            let mut view = told((!on).then_some(NOT_ANSWERED));
            view.question += 1;
            app.count_told(CountAsk::See, Ok(view));
            let row = switch(&app);
            assert!(row.about.contains("Restart Weavr"), "{}", row.about);
            assert_eq!(row.does, Does::Turn(does.clone(), does));
        }
    }

    /// Whoever turns it on has the whole question before them, also where little room is.
    #[test]
    fn a_yes_in_the_settings_comes_after_the_text() {
        for (language, _) in LANGUAGES {
            for size in [(39, 12), SIZES[0], SIZES[1]] {
                let area = whole(size);
                let mut app = asked(language, size.max(SIZES[0]));
                app.open_page(Page::Settings, &mut Vec::new());
                let place = |app: &App| {
                    let Some(Overlay::Form(form)) = &app.overlay else {
                        panic!("no settings")
                    };
                    let named = app.texts.get("count.switch");
                    let at = form.rows.iter().position(|row| row.label == named).unwrap();
                    let spots = form.spots(app.window_area(area));
                    let name = format!("{at}");
                    let spot = |s: &super::super::meant::Spot| {
                        s.name == name || s.name == format!("{at} to read")
                    };
                    spots.into_iter().find(spot).map(|s| s.place)
                };
                let shown = |app: &App| {
                    let Some(Overlay::Form(form)) = &app.overlay else {
                        panic!("no settings")
                    };
                    let (lines, all) = form.text_on(app.window_area(area));
                    (lines.end == all).then_some(form.selected)
                };
                // Two clicks in one place, as fast as a hand does it.
                if let Some(row) = place(&app) {
                    app.a_while_later(area);
                    let click = press(row.right() - 20, row.y);
                    let now = Instant::now();
                    assert_eq!(app.on_mouse_at(click, area, now), [], "{language} {size:?}");
                    let again = app.on_mouse_at(click, area, now + Duration::from_millis(150));
                    assert_eq!(again, [], "{language} {size:?}");
                }
                app.open_count(&mut Vec::new());
                let mut presses = 0;
                loop {
                    let read = shown(&app).is_some();
                    app.a_while_later(area);
                    let effects = app.on_keys(b"\x1b[C", area);
                    presses += 1;
                    if !effects.is_empty() {
                        assert!(read, "{language} {size:?}: not all of it was shown");
                        break;
                    }
                    assert!(presses < 40, "{language} {size:?}");
                }
                assert_eq!(presses == 1, size != (39, 12), "{language} {size:?}");
            }
        }
    }

    #[test]
    fn ac_13_the_window_shows_the_messages_as_they_are() {
        for (language, _) in LANGUAGES {
            for size in SIZES {
                let mut app = asked(language, size);
                let since = app.count.place.unwrap().1;
                let seen = click(&mut app, size, "count.what", since + SETTLE);
                assert_eq!(seen, [Effect::Count(CountAsk::See)]);
                let Some(Overlay::Panel(panel)) = &app.overlay else {
                    panic!("no window")
                };
                let lines = panel.rects(app.window_area(whole(size))).lines;
                let said: Vec<String> = lines.into_iter().map(|(_, line)| line).collect();
                let whole: String = said.concat();
                assert!(whole.contains(LINE) && whole.contains(LONG), "{said:#?}");
                assert!(
                    said.join(" ").contains(&app.texts.get("count.sent")),
                    "{said:#?}"
                );
                app.overlay = None;
                assert!(shows_question(&app, size), "it still waits for its answer");
            }
        }
    }

    #[test]
    fn it_is_found_in_the_list_of_everything() {
        for (language, typed) in [("en", "privacy"), ("tr", "gizlilik")] {
            let area = whole(SIZES[1]);
            let mut app = app(language);
            app.open_commands(area);
            app.on_keys(typed.as_bytes(), area);
            app.a_while_later(area);
            app.on_keys(b"\r", area);
            let Some(Overlay::Form(form)) = &app.overlay else {
                panic!("no settings: {:?}", app.overlay)
            };
            assert_eq!(
                form.rows[form.selected].label,
                app.texts.get("count.switch")
            );
        }
    }
}
