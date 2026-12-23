//! Whether a press or an Enter was meant for what is under it now. A window that has just opened
//! or changed has other buttons in the same place: a click or key on its way was for the old ones.
//!
//! What changed by itself (a draft came, a list was loaded) takes no press for a moment. After the
//! person's own press only its second half waits: a double click on one place. Whoever is quick
//! and presses something else is not held up.

use std::time::{Duration, Instant};

use ratatui::layout::Rect;

use super::app::App;
use super::hits::{Target, contains};
use super::keys::KeyInput;
use super::overlay::{Key, Outcome, Overlay};

/// As long as the card and the messages wait.
const SETTLE: Duration = Duration::from_millis(500);
/// A key that is held repeats after up to a second, and then several times a second. The first
/// repeat looks like a second press, so an Enter that opened a window waits for longer.
const FIRST_REPEAT: Duration = Duration::from_millis(1100);
const NEXT_REPEAT: Duration = Duration::from_millis(450);

/// Something in a window that does something when it is pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Spot {
    pub place: Rect,
    /// What it is, also when its value changed: `‹ ›` can be pressed again and again.
    pub name: String,
    /// What it does now.
    pub does: String,
}

/// The open window as a press finds it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    window: String,
    spots: Vec<Spot>,
}

#[derive(Debug, Default)]
pub struct Meant {
    seen: Seen,
    /// When the window last changed by itself.
    turned: Option<Instant>,
    /// What the press that is being handled is on.
    hit: String,
    /// The last press that changed the window: when, where and on what.
    pressed: Option<(Instant, (u16, u16), String)>,
    /// The Enter that opened the window, and the last one that did nothing.
    entered: Option<Instant>,
    held: Option<Instant>,
    now: Option<Instant>,
}

fn within(limit: Duration, since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|since| now.saturating_duration_since(since) < limit)
}

impl Overlay {
    /// Which window it is, whatever it shows.
    fn name(&self) -> String {
        match self {
            Overlay::Panel(panel) => match panel.page {
                Some(page) => format!("{page:?}"),
                None => format!("menu {}", panel.title),
            },
            Overlay::Input(input) => format!("{:?}", input.purpose),
            Overlay::Form(form) => format!("{:?}", form.page),
            Overlay::Palette(_) => "commands".to_owned(),
            Overlay::Launcher(_) => "launcher".to_owned(),
        }
    }

    fn spots(&self, area: Rect) -> Vec<Spot> {
        match self {
            Overlay::Panel(panel) => {
                let items = panel.rects(area).items.into_iter();
                let spot = |(place, index): (Rect, usize)| {
                    let does = format!("{:?}", panel.items[index].action);
                    let name = does.clone();
                    Spot { place, name, does }
                };
                items.map(spot).collect()
            }
            Overlay::Input(input) => input.spots(area),
            Overlay::Form(form) => form.spots(area),
            Overlay::Palette(palette) => palette.spots(area),
            Overlay::Launcher(launcher) => launcher.spots(area),
        }
    }

    /// Whether the key chooses something. Text that was typed is sent as it stands.
    fn chooses(&self, key: Key) -> bool {
        match (self, key) {
            (Overlay::Input(input), Key::Enter) => input.has_picked(),
            (_, Key::Enter)
            | (Overlay::Form(_), Key::Left | Key::Right)
            | (Overlay::Launcher(_), Key::Char('1'..='9')) => true,
            _ => false,
        }
    }
}

impl App {
    /// `now` for the input that is handled next.
    pub(super) fn input_at(&mut self, area: Rect, now: Instant) {
        self.look_at_window(area, now);
        self.meant.now = Some(now);
    }

    fn seen(&self, area: Rect) -> Seen {
        let windows = self.window_area(area);
        match &self.overlay {
            Some(open) => Seen {
                window: open.name(),
                spots: open.spots(windows),
            },
            None if self.help => Seen {
                window: "help".to_owned(),
                spots: Vec::new(),
            },
            None => Seen::default(),
        }
    }

    /// Notices what changed since the last input: that was not the person.
    pub fn look_at_window(&mut self, area: Rect, now: Instant) {
        let seen = self.seen(area);
        if seen != self.meant.seen {
            self.meant.seen = seen;
            self.meant.turned = Some(now);
        }
    }

    /// What is at `at`: a button by its name, or beside all of them, in or out of the window.
    fn part_at(&self, area: Rect, (col, row): (u16, u16)) -> String {
        let window = &self.meant.seen.window;
        if let Some(key) = self.hint_at(area, (col, row)) {
            return format!("{window}: {key:?}");
        }
        let mut spots = self.meant.seen.spots.iter();
        if let Some(spot) = spots.find(|s| contains(s.place, col, row)) {
            return format!("{window}: {}", spot.name);
        }
        let windows = self.window_area(area);
        let mut open = self.overlay.clone();
        let closes = open.as_mut().map(|open| open.click(windows, col, row));
        let part = match closes {
            Some(Outcome::Close) => "outside",
            _ => "",
        };
        format!("{window}: {part}")
    }

    /// Whether a press does anything; asked before each.
    pub(super) fn press_is_meant(&mut self, area: Rect, at: (u16, u16)) -> bool {
        let Some(now) = self.meant.now else {
            return true;
        };
        self.meant.hit = self.part_at(area, at);
        // The button that opened this window, once more: that starts a shell, and says so.
        let outside = self.meant.hit == "launcher: outside";
        if outside && self.target_at(area, at.0, at.1) == Some(Target::NewTab) {
            return true;
        }
        if within(SETTLE, self.meant.turned, now) {
            return false;
        }
        // A menu opens beside the mouse: its first row is one row further.
        let again = |(since, (col, row), hit): &(Instant, (u16, u16), String)| {
            within(SETTLE, Some(*since), now)
                && at.1 == *row
                && at.0.abs_diff(*col) <= 1
                && self.meant.hit != *hit
        };
        !self.meant.pressed.as_ref().is_some_and(again)
    }

    /// After input, which changed what it changed on purpose. `press`: where it was.
    pub(super) fn input_done(&mut self, area: Rect, press: Option<(u16, u16)>) {
        let seen = self.seen(area);
        if seen == self.meant.seen {
            return;
        }
        self.meant.seen = seen;
        // Whoever changed it saw what was there before.
        self.meant.turned = None;
        if let (Some(at), Some(now)) = (press, self.meant.now) {
            let hit = std::mem::take(&mut self.meant.hit);
            self.meant.pressed = Some((now, at, hit));
            // Whoever clicks does not hold a key.
            (self.meant.entered, self.meant.held) = (None, None);
        }
    }

    /// Whether a key does anything in the open window; asked before each.
    pub(super) fn key_is_meant(&mut self, key: Key) -> bool {
        let (Some(open), Some(now)) = (&self.overlay, self.meant.now) else {
            return true;
        };
        let meant = &mut self.meant;
        if key != Key::Enter {
            // Nobody holds two keys.
            (meant.entered, meant.held) = (None, None);
        }
        if within(SETTLE, meant.turned, now) && open.chooses(key) {
            meant.held = (key == Key::Enter).then_some(now);
            return false;
        }
        let repeats = key == Key::Enter
            && (within(FIRST_REPEAT, meant.entered, now) || within(NEXT_REPEAT, meant.held, now));
        if repeats {
            meant.held = Some(now);
        }
        !repeats
    }

    /// Whether a window has just closed by itself, as after sharing: an Enter was for that.
    pub(super) fn enter_is_late(&self) -> bool {
        let meant = &self.meant;
        let closed = meant.seen.window.is_empty();
        closed
            && meant
                .now
                .is_some_and(|now| within(SETTLE, meant.turned, now))
    }

    /// The window before a key, for [`App::key_done`].
    pub(super) fn open_window(&self) -> Option<String> {
        self.overlay.as_ref().map(Overlay::name)
    }

    /// After a key in the window `before`: an Enter that opened another does not answer that.
    pub(super) fn key_done(&mut self, key: Key, before: Option<&str>) {
        let now = self.open_window();
        if key == Key::Enter && now.is_some() && now.as_deref() != before {
            (self.meant.entered, self.meant.held) = (self.meant.now, None);
        }
    }

    /// A click on a hint stands for its key and is no key that is held.
    pub(super) fn press_hint(&mut self, key: Key) -> [KeyInput; 1] {
        (self.meant.entered, self.meant.held) = (None, None);
        [key.typed()]
    }
}

#[cfg(test)]
impl App {
    /// The person has looked at what is open for a while.
    pub(super) fn a_while_later(&mut self, area: Rect) {
        self.meant = Meant {
            seen: self.seen(area),
            ..Meant::default()
        };
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;
    use weavr_types::{Layout, SessionId, SplitDir};

    use super::super::app::Effect;
    use super::super::keys::{MouseButton, MouseEvent, MouseKind};
    use super::super::overlay::{Action, Page};
    use super::super::questions::Decision;
    use super::super::watching::question_in;
    use super::*;
    use crate::output::now_ms;
    use crate::team::Overview;

    const AREA: Rect = Rect::new(0, 0, 100, 30);

    fn sid() -> SessionId {
        SessionId::parse(&format!("ses_{}", "a".repeat(32))).unwrap()
    }

    fn app() -> App {
        let layout = Layout::new(Some(sid()));
        let mut app = App::new("C:/code/shop-api".into(), layout, Vec::new());
        app.add_session(sid(), "api".into(), 70, 20);
        app.team.account = Some(("deniz".into(), "https://ornek.test".into()));
        let member = |login: &str| (login.to_owned(), "member".to_owned());
        app.team.overview = Some(Overview::Team {
            id: "team_1".into(),
            name: "Atlas".into(),
            invites: true,
            members: vec![member("deniz"), member("elif"), member("can")],
            others: Vec::new(),
        });
        app.fit_sessions(AREA);
        app
    }

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn press(
        app: &mut App,
        button: MouseButton,
        (col, row): (u16, u16),
        now: Instant,
    ) -> Vec<Effect> {
        let event = MouseEvent {
            kind: MouseKind::Press(button),
            col,
            row,
            mods: 0,
        };
        app.on_mouse_at(event, AREA, now)
    }

    fn left(app: &mut App, at: (u16, u16), now: Instant) -> Vec<Effect> {
        press(app, MouseButton::Left, at, now)
    }

    /// The first cell of what does `wanted` in the open window.
    fn on(app: &App, wanted: impl Fn(&str) -> bool) -> (u16, u16) {
        let seen = app.seen(AREA);
        let spot = seen.spots.iter().find(|s| wanted(&s.name));
        let place = spot.unwrap_or_else(|| panic!("{seen:?}")).place;
        (place.x + 3, place.y)
    }

    /// Everywhere the menu can open: a second click on "End the program…" or on "Share…" would
    /// often be on a button of the window that has just opened.
    #[test]
    fn a_double_click_in_a_menu_ends_and_shares_nothing() {
        type Of = (&'static str, fn(&Effect) -> bool);
        let kinds: [Of; 2] = [
            ("AskTerminate", |e| matches!(e, Effect::Terminate { .. })),
            ("OpenShare", |e| matches!(e, Effect::Share { .. })),
        ];
        let start = Instant::now();
        for (item, fault) in kinds {
            let mut would = 0;
            for (col, row) in (2..28).flat_map(|row| (24..98).step_by(9).map(move |c| (c, row))) {
                let mut app = app();
                press(&mut app, MouseButton::Right, (col, row), start);
                if app.overlay.is_none() {
                    continue;
                }
                let (x, y) = on(&app, |name| name.starts_with(item));
                for x in [x, x + 8] {
                    let mut app = self::app();
                    press(&mut app, MouseButton::Right, (col, row), start);
                    // Quick, but elsewhere: a person knows the menu.
                    left(&mut app, (x, y), after(start, 150));
                    let asked = app.open_window();
                    assert!(asked.as_ref().is_some_and(|w| !w.is_empty()), "{x},{y}");
                    for ms in [270, 390] {
                        let effects = left(&mut app, (x, y), after(start, ms));
                        assert!(!effects.iter().any(fault), "{x},{y}: {effects:?}");
                    }
                    assert_eq!(app.open_window(), asked, "it is still there to read");
                    let effects = left(&mut app, (x, y), after(start, 900));
                    would += usize::from(effects.iter().any(fault));
                }
            }
            assert!(
                would > 0 || item == "OpenShare",
                "no place tried is one that counts"
            );
        }
    }

    #[test]
    fn a_quick_click_somewhere_else_is_not_held_up() {
        let (mut app, start) = (app(), Instant::now());
        press(&mut app, MouseButton::Right, (30, 10), start);
        let first = app.seen(AREA).spots[0].place;
        assert_eq!((first.x, first.y), (31, 11), "right beside the mouse");
        let effects = left(&mut app, (first.x, first.y), after(start, 60));
        assert_eq!(effects, [Effect::Paste { session: sid() }]);

        // Again and again on one arrow, and on the button that starts a shell the second time.
        app.act(Action::OpenPage(Page::Settings), AREA, &mut Vec::new());
        app.a_while_later(AREA);
        let settings = app.seen(AREA).spots;
        let sound = settings.iter().find(|s| s.does.contains("ToggleSound"));
        let row = sound.unwrap().place;
        let mut saved = 0;
        for step in 0..3 {
            let effects = left(
                &mut app,
                (row.x + 40, row.y),
                after(start, 1000 + step * 90),
            );
            saved += usize::from(effects.contains(&Effect::SaveSettings));
        }
        assert_eq!(saved, 3);
        app.overlay = None;
        app.a_while_later(AREA);
        let new = app.tab_bar(AREA);
        let new = new.iter().find(|(_, t)| *t == Target::NewTab).unwrap().0;
        left(&mut app, (new.x, new.y), after(start, 3000));
        // The tools were looked for meanwhile.
        app.tools_found(Vec::new());
        let effects = left(&mut app, (new.x, new.y), after(start, 3120));
        assert!(
            effects.iter().any(|e| matches!(e, Effect::Start { .. })),
            "{effects:?}"
        );
    }

    fn give(app: &mut App, status: &str, now: Instant) {
        let question = json!({
            "request_id": "r1", "from": "elif", "from_device": "elif-pc", "alias": "api",
            "question": "Which port?", "status": status, "stage": null, "draft": "8080",
            "detail": null, "expires_ms": now_ms() + 23 * 3_600_000,
        });
        let list: Vec<_> = question_in(&question).into_iter().collect();
        app.questions.update(&list, now);
        app.refresh_page();
    }

    /// The draft comes while a click or Enter is on its way, drawn already or not.
    #[test]
    fn what_changed_by_itself_takes_no_press_for_a_moment() {
        let decides = |e: &Effect| matches!(e, Effect::Decide { .. });
        for before in ["running", "delivered"] {
            for drawn in [false, true] {
                let (mut app, start) = (app(), Instant::now());
                give(&mut app, before, start);
                app.on_keys_at(b"\x02q", AREA, start);
                give(&mut app, "draft", after(start, 900));
                if drawn {
                    app.look_at_window(AREA, after(start, 900));
                }
                let places: Vec<Rect> = app.seen(AREA).spots.iter().map(|s| s.place).collect();
                for place in places {
                    let effects = left(&mut app, (place.x + 2, place.y), after(start, 1000));
                    assert_eq!(effects, []);
                }
                assert_eq!(app.on_keys_at(b"\x1b[B\r", AREA, after(start, 1100)), []);
                assert_eq!(app.open_window().as_deref(), Some("Question"));
                // The same again changes nothing, and nobody has to wait for it.
                give(&mut app, "draft", after(start, 1650));
                app.look_at_window(AREA, after(start, 1650));
                let send = on(&app, |name| name.contains("Release"));
                let effects = left(&mut app, send, after(start, 1700));
                assert!(effects.iter().any(decides), "{effects:?}");
                let sent = Decision::Release(None);
                assert!(
                    matches!(&effects[0], Effect::Decide { decision, .. } if *decision == sent)
                );
            }
        }
    }

    /// The first repeat comes after half a second to a second, the next ones fast.
    #[test]
    fn a_held_enter_does_not_answer_the_window_it_opened() {
        for first in [250, 500, 1000] {
            let (mut app, start) = (app(), Instant::now());
            app.on_keys_at(b"\x02 ", AREA, start);
            app.on_keys_at(b"end the program", AREA, after(start, 500));
            let enter = |app: &mut App, ms| app.on_keys_at(b"\r", AREA, after(start, ms));
            assert_eq!(enter(&mut app, 1000), []);
            let asked = app.open_window();
            assert!(asked.is_some());
            let repeats = (0..60).map(|i| 1000 + first + i * 33);
            for ms in repeats {
                assert_eq!(enter(&mut app, ms), []);
                assert_eq!(app.open_window(), asked, "{first}: {ms}");
            }
            // Let go and pressed again.
            enter(&mut app, 1000 + first + 59 * 33 + 500);
            assert_eq!(app.open_window(), None);
        }
    }

    #[test]
    fn enter_after_another_key_is_meant_at_once() {
        let (mut app, start) = (app(), Instant::now());
        app.on_keys_at(b"\x02 ", AREA, start);
        app.on_keys_at(b"rename this terminal", AREA, after(start, 100));
        app.on_keys_at(b"\r", AREA, after(start, 200));
        let effects = app.on_keys_at(b"web", AREA, after(start, 300));
        assert_eq!(effects, []);
        let effects = app.on_keys_at(b"\r", AREA, after(start, 400));
        let named = |e: &Effect| matches!(e, Effect::RenameSession { alias, .. } if alias == "web");
        assert!(effects.iter().any(named), "{effects:?} {:?}", app.overlay);
    }

    /// Sharing takes a moment, and the window closes when it is done.
    #[test]
    fn a_second_enter_for_a_window_that_closed_is_not_typed() {
        let (mut app, start) = (app(), Instant::now());
        app.act(Action::OpenPage(Page::Settings), AREA, &mut Vec::new());
        app.a_while_later(AREA);
        app.overlay = None;
        app.look_at_window(AREA, start);
        assert_eq!(app.on_keys_at(b"\r", AREA, after(start, 100)), []);
        let typed = |e: &[Effect]| matches!(e, [Effect::Input { .. }]);
        assert!(typed(&app.on_keys_at(b"l", AREA, after(start, 200))));
        assert!(typed(&app.on_keys_at(b"\r", AREA, after(start, 700))));
    }

    /// The window changed by itself and was then closed with Esc: the next Enter is the shell's.
    #[test]
    fn enter_after_the_person_closed_the_window_is_typed() {
        let (mut app, start) = (app(), Instant::now());
        app.act(Action::OpenPage(Page::Settings), AREA, &mut Vec::new());
        app.look_at_window(AREA, start);
        app.on_keys_at(b"\x1b", AREA, after(start, 50));
        app.on_idle(AREA);
        assert!(app.overlay.is_none());
        let effects = app.on_keys_at(b"\r", AREA, after(start, 350));
        assert!(matches!(effects[..], [Effect::Input { .. }]), "{effects:?}");
    }

    /// The press that closed the window is not half a press for the program behind it.
    #[test]
    fn a_double_click_on_close_does_not_reach_the_terminal() {
        let (mut app, start) = (app(), Instant::now());
        app.on_output(&sid(), b"\x1b[?1000h\x1b[?1006h");
        app.act(Action::AskTerminate(sid()), AREA, &mut Vec::new());
        app.a_while_later(AREA);
        let close = on(&app, |name| name == "Dismiss");
        assert_eq!(left(&mut app, close, start), []);
        assert!(app.overlay.is_none());
        assert_eq!(left(&mut app, close, after(start, 120)), []);
        assert!(!left(&mut app, close, after(start, 700)).is_empty());
    }

    /// Another window changed the tabs: the half-written answer is not typed into a terminal.
    #[test]
    fn a_layout_from_elsewhere_leaves_the_open_field_and_closes_a_menu() {
        let mut app = app();
        app.act(Action::OwnAnswer("r1".into()), AREA, &mut Vec::new());
        app.on_keys(b"Port 80", AREA);
        let mut layout = Layout::new(Some(sid()));
        let pane = layout.active().unwrap().focus;
        layout.split(pane, SplitDir::SideBySide).unwrap();
        app.follow(layout.clone());
        app.on_keys(b"80", AREA);
        let Some(Overlay::Input(input)) = &app.overlay else {
            panic!("{:?}", app.overlay)
        };
        assert_eq!(input.value(), "Port 8080");
        app.act(Action::AskTerminate(sid()), AREA, &mut Vec::new());
        app.follow(layout.clone());
        assert!(app.overlay.is_none());
        app.act(Action::OpenPage(Page::Settings), AREA, &mut Vec::new());
        app.follow(layout);
        assert!(app.overlay.is_some());
    }
}
