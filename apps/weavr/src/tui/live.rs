//! Sharing one terminal live from the share window (`remote-2` R-1, R-2): what the other person
//! may do, the warning that has to have been on the screen, and their code.

use std::time::{Duration, Instant};

use ratatui::layout::Rect;
use weavr_types::Capability;

use super::app::{App, Effect};
use super::form::{Form, Said};
use super::overlay::{Action, Item, Key, Overlay, Page};
use super::shown::LEAST_ROWS;
use crate::commands::printable;
use crate::ipc::{PairCode, PairState, RemoteShared};
use crate::messages::Messages;
use crate::output::now_ms;

/// Offered lengths, the first one chosen: no longer than the catalogue allows.
pub(super) const LENGTHS: &[(Option<i64>, &str)] = &[
    (Some(crate::access::LIVE_SECS), "tui.share.quarter"),
    (Some(3600), "tui.share.hour"),
];

/// What the other person may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum May {
    See,
    Ask,
    /// Live, without and with typing.
    Watch,
    Type,
}

impl May {
    pub(super) fn is_live(self) -> bool {
        matches!(self, May::Watch | May::Type)
    }

    pub(super) fn capabilities(self) -> Vec<Capability> {
        let bundle = match self {
            May::See => return vec![Capability::Discover, Capability::Status],
            May::Ask => "ask",
            May::Watch => "view",
            May::Type => "control",
        };
        weavr_types::bundle(bundle).unwrap_or_default()
    }
}

/// The code of a terminal that was just shared live, for the window that shows it once.
#[derive(Debug, Clone)]
pub struct LiveCode {
    pub grant: String,
    /// `@login`, and the terminal, as they are written.
    pub who: String,
    pub terminal: String,
    pub until: String,
    pub server: String,
    pub code: PairCode,
    /// Until when it works.
    pub ends: Instant,
    /// The other person's browser was seen: it works once.
    used: bool,
    /// What the service said of this sharing last; it forgets it a while after the end.
    came: Option<RemoteShared>,
    /// Its window was open.
    shown: bool,
}

impl LiveCode {
    /// `grant` and the rest as the service answered.
    pub(super) fn new(
        texts: &Messages,
        server: &str,
        (grant, code, secs): (&serde_json::Value, PairCode, u32),
    ) -> LiveCode {
        let field = |key: &str| printable(grant[key].as_str().unwrap_or_default());
        LiveCode {
            grant: grant["id"].as_str().unwrap_or_default().to_owned(),
            who: format!("@{}", field("grantee")),
            terminal: field("session_alias"),
            until: crate::access::until(texts, grant),
            server: printable(server),
            code,
            ends: Instant::now() + Duration::from_secs(secs.into()),
            used: false,
            came: None,
            shown: false,
        }
    }

    /// Its grant, and what it is about, while the sharing stands.
    pub(super) fn to_end(&self) -> Option<(String, String)> {
        let over = self.came.as_ref().is_some_and(|one| one.ended);
        (!over).then(|| {
            let about = format!("{} ({})", self.terminal, self.who);
            (self.grant.clone(), about)
        })
    }

    /// How long it still works; `None` when it does not.
    fn left(&self) -> Option<Duration> {
        let left = self.ends.checked_duration_since(Instant::now());
        let waits = |one: &RemoteShared| matches!(one.code, PairState::Waiting { .. });
        let over = self.used || self.came.as_ref().is_some_and(|one| !waits(one));
        left.filter(|left| !over && !left.is_zero())
    }

    /// What came of it, once it does not work any more.
    fn fate(&self, texts: &Messages) -> String {
        let used = self.came.as_ref().and_then(|one| one.used_at_ms);
        let ago = used.map(|at| crate::browsers::ago(texts, now_ms() - at));
        let ended = self.came.as_ref().is_some_and(|one| one.ended);
        let key = match (self.came.as_ref().map(|one| &one.code), &ago) {
            (_, Some(_)) if ended => "tui.live.used_over",
            (_, Some(_)) => "tui.live.used_at",
            (Some(PairState::UsedUp), None) => "tui.live.mistyped",
            (Some(PairState::Expired), None) => "tui.live.too_old",
            (Some(PairState::Withdrawn), None) if ended => "tui.live.ended_unused",
            _ if self.used => "tui.live.used",
            // A service that does not say what came of a code.
            _ => "tui.live.over",
        };
        let named = [
            ("who", self.who.as_str()),
            ("terminal", &self.terminal),
            ("ago", ago.as_deref().unwrap_or_default()),
        ];
        texts.fmt(key, &named)
    }
}

/// How much of the text of the share window was on the screen, as it is written now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Drawn {
    said: Vec<Said>,
    area: Rect,
    /// So many lines from the first one on, with none left out.
    lines: usize,
    all: bool,
}

impl Drawn {
    fn saw(&mut self, window: &Form, area: Rect) {
        if self.said != window.said || self.area != area {
            *self = Drawn {
                said: window.said.clone(),
                area,
                ..Drawn::default()
            };
        }
        let (there, all) = window.text_on(area);
        if there.start <= self.lines {
            self.lines = self.lines.max(there.end);
        }
        self.all = self.lines >= all;
    }

    /// Whether every line of exactly this text was there.
    pub(super) fn whole(&self, said: &[Said]) -> bool {
        self.all && !said.is_empty() && self.said == said
    }
}

impl App {
    /// The screen is `area` large and shows what the interface is now. What has to be read
    /// before a terminal is shared live counts from here on (AC-4).
    pub fn was_drawn(&mut self, area: Rect) {
        let windows = self.window_area(area);
        if let (Some(Overlay::Form(window)), Some(form)) = (&self.overlay, &mut self.share)
            && window.page == Page::Share
            && area.height >= LEAST_ROWS
        {
            form.drawn.saw(window, windows);
        }
    }

    /// Whoever scrolls the text reads on: why they have to makes room for it, which on a small
    /// screen is all there is.
    pub(super) fn reads_on(&mut self, key: Key) {
        if matches!(key, Key::PageUp | Key::PageDown)
            && let Some(Overlay::Form(window)) = &mut self.overlay
            && window.page == Page::Share
            && let Some(form) = self.share.as_mut().filter(|f| f.may.is_live())
        {
            form.error = None;
            window.error = None;
        }
    }

    /// The window with the code opens once no other one is open: what is typed there is not
    /// meant for it.
    pub(super) fn show_code(&mut self) {
        if self.overlay.is_some() || self.help {
            return;
        }
        if let Some(code) = self.live_code.as_mut().filter(|c| !c.shown) {
            code.shown = true;
            self.open_page(Page::LiveCode, &mut Vec::new());
        }
    }

    /// The service's word on who is there came: the code may be used, or its window closed.
    pub(super) fn look_at_code(&mut self) {
        let open = self.page().is_some_and(|(page, _)| page == Page::LiveCode);
        self.live_code.take_if(|code| code.shown && !open);
        if let (Some(code), Some(status)) = (&mut self.live_code, &self.browsers.status) {
            let its = |id: &str| id == code.grant;
            let there = status.watching.iter().any(|w| its(&w.grant_id));
            let came = status.shared.iter().find(|s| its(&s.grant_id)).cloned();
            code.used |= there;
            code.came = came.or(code.came.take());
        }
        self.show_code();
    }

    pub(super) fn code_title(&self) -> String {
        let who = self.live_code.as_ref().map_or("", |code| &code.who);
        self.texts.fmt("tui.live.title", &[("who", who)])
    }

    pub(super) fn code_lines(&self) -> Vec<String> {
        let (texts, Some(code)) = (&self.texts, &self.live_code) else {
            return Vec::new();
        };
        let Some(left) = code.left() else {
            return vec![code.fate(texts)];
        };
        let secs = left.as_secs();
        let clock = format!("{}:{:02}", secs / 60, secs % 60);
        let minutes = secs.div_ceil(60).to_string();
        let named = [
            ("alias", code.terminal.as_str()),
            ("login", &code.who),
            ("until", &code.until),
            ("server", &code.server),
            ("minutes", &minutes),
            ("left", &clock),
        ];
        vec![
            texts.fmt("grant.live_saved", &named),
            String::new(),
            code.code.0.clone(),
            String::new(),
            texts.fmt("grant.live_code", &named),
            texts.fmt("tui.live.left", &named),
            String::new(),
            texts.get("tui.live.window"),
        ]
    }

    pub(super) fn code_items(&self) -> Vec<Item> {
        let works = self.live_code.as_ref().is_some_and(|c| c.left().is_some());
        let copy = works.then(|| self.item("tui.pair.copy", Action::CopyLiveCode));
        let close = self.item("tui.menu.close", Action::Dismiss);
        copy.into_iter().chain([close]).collect()
    }

    pub(super) fn copy_code(&mut self, effects: &mut Vec<Effect>) {
        if let Some(code) = &self.live_code {
            self.notice = Some(super::app::Notice::Copied(code.code.0.chars().count()));
            effects.push(Effect::CopyLiveCode);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use weavr_types::Layout;

    use super::super::overlay::{Action, Overlay};
    use super::super::sharing::Choice;
    use super::*;
    use crate::ipc::ShareWhat;
    use crate::messages::Messages;
    use crate::team::Overview;
    use crate::tui::app::Effect;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 80,
        height: 24,
    };

    /// The share window for the terminal `api`, with `deniz` chosen.
    fn app(language: &str) -> App {
        let mut app = App::new("C:/code/shop".into(), Layout::new(None), Vec::new());
        app.speak(Messages::for_language(language));
        app.team.account = Some(("elif".into(), "https://ornek.test".into()));
        let member = |login: &str| (login.to_owned(), "member".to_owned());
        app.team.overview = Some(Overview::Team {
            id: "team_1".into(),
            name: "Site".into(),
            invites: true,
            members: vec![member("elif"), member("deniz"), member("can")],
            called: Vec::new(),
            others: Vec::new(),
        });
        let places = vec![
            (ShareWhat::Session("ses_1".into()), "api".into()),
            (ShareWhat::Workspace("C:/code/shop".into()), "shop".into()),
            (ShareWhat::Device, "this computer".into()),
        ];
        act(&mut app, Action::OpenShare(places));
        app
    }

    fn act(app: &mut App, action: Action) -> Vec<Effect> {
        let mut effects = Vec::new();
        app.run(action, AREA, &mut effects);
        effects
    }

    fn choose(app: &mut App, choice: Choice) {
        assert_eq!(act(app, Action::Choose(choice)), []);
    }

    /// The rows of the window as `label: value`.
    fn window(app: &App) -> Vec<String> {
        let Some(Overlay::Form(form)) = &app.overlay else {
            panic!("no window")
        };
        let rows = form.rows.iter();
        rows.map(|r| format!("{}: {}", r.label, r.value)).collect()
    }

    fn has(app: &App, row: &str) -> bool {
        window(app).contains(&row.to_owned())
    }

    /// What this build opens of the two choices.
    const OFFERED: [(May, &str, bool); 2] = [
        (
            May::Watch,
            "watch the whole terminal live, without typing",
            true,
        ),
        (
            May::Type,
            "watch live and type",
            cfg!(feature = "share-to-type"),
        ),
    ];

    /// AC-12: a program neither offers nor takes what it does not open. Where that is only
    /// watching, nothing in the window speaks of typing as something they could do.
    #[test]
    fn ac_12_the_window_has_only_the_choices_that_this_build_opens() {
        let mut app = app("en");
        app.a_while_later(AREA);
        app.on_keys(b"\x1b[B\x1b[B\x1b[B", AREA);
        for (_, value, offered) in OFFERED {
            app.on_keys(b"\x1b[C", AREA);
            assert_eq!(has(&app, &format!("May: {value}")), offered, "{value}");
        }
        for (may, _, offered) in OFFERED {
            let mut app = self::app("en");
            choose(&mut app, Choice::May(may));
            assert_eq!(has(&app, "For: 15 minutes"), offered, "{may:?}");
            app.was_drawn(AREA);
            let effects = act(&mut app, Action::ShareNow);
            let asks_for = |e: &Effect| format!("{e:?}").contains("View");
            assert_eq!(effects.iter().any(asks_for), offered, "{effects:?}");
            let types = |e: &Effect| format!("{e:?}").contains("Control");
            let may_type = offered && may == May::Type;
            assert_eq!(effects.iter().any(types), may_type, "{effects:?}");
        }
    }

    /// AC-9: with the words of `weavr grants`, in every version.
    #[test]
    fn the_list_of_what_one_shares_names_the_choice() {
        let held = |alias: &str, capabilities: &[&str]| -> weavr_client::Held {
            let grant = serde_json::json!({
                "id": "grt_1", "session_id": "ses_1", "session_alias": alias, "grantee": "deniz",
                "expires_at": "2027-01-01T10:15:00Z", "capabilities": capabilities,
            });
            serde_json::from_value(grant).unwrap()
        };
        let mut app = app("en");
        let grants = [
            held("api", &["discover", "status", "view"]),
            held("web", &["discover", "status", "view", "control"]),
            held("docs", &["discover", "status", "ask"]),
        ];
        app.shares = crate::tui::shares::Shares::new(&grants, &[], "2027-01-01T10:00:00Z");
        assert_eq!(
            app.team_shares_lines()[1..4],
            [
                "  api → @deniz · watch live, without typing",
                "  web → @deniz · watch live and type",
                "  docs → @deniz",
            ]
        );
    }

    mod trial {
        use std::time::Duration;

        use super::*;
        use crate::ipc::{PairState, RemoteShared, RemoteStatus, RemoteWatching, Request};
        use crate::output::now_ms;
        use crate::tui::overlay::Page;
        use crate::tui::testing::{rows, whole};
        use weavr_types::ApprovalMode;

        const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";

        /// The live choices of this build, the widest one last.
        fn open() -> impl Iterator<Item = May> {
            OFFERED.into_iter().filter(|o| o.2).map(|(may, ..)| may)
        }

        /// What a person sees, without the frame and as one line.
        fn seen(app: &App, size: (u16, u16)) -> String {
            let rows = rows(app, size);
            let inside = |row: &String| match (row.find('│'), row.rfind('│')) {
                (Some(from), Some(to)) if from < to => row[from + '│'.len_utf8()..to].to_owned(),
                _ => row.clone(),
            };
            let all: Vec<String> = rows.iter().map(inside).collect();
            all.join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        }

        fn asks(effects: &[Effect]) -> Option<&Request> {
            match effects {
                [Effect::Share { request, .. }] => Some(request),
                [] => None,
                _ => panic!("{effects:?}"),
            }
        }

        /// AC-4, AC-9: in the words of the command, for each choice and person anew, and only
        /// when it was really drawn.
        #[test]
        fn ac_4_a_terminal_cannot_be_shared_before_its_warning_was_shown() {
            for (may, says, only) in [
                (May::Watch, "They cannot type.", "grant.warns.view"),
                (
                    May::Type,
                    "They can do everything you can do",
                    "grant.warns.control",
                ),
            ] {
                if !open().any(|open| open == may) {
                    continue;
                }
                let mut app = app("en");
                choose(&mut app, Choice::Who(Some("deniz".into())));
                app.was_drawn(AREA);
                choose(&mut app, Choice::May(may));
                assert_eq!(asks(&act(&mut app, Action::ShareNow)), None, "{may:?}");
                assert!(seen(&app, (80, 24)).contains("Read to the end first"));

                let screen = seen(&app, (80, 24));
                app.was_drawn(AREA);
                let texts = Messages::for_language("en");
                let named = [("login", "@deniz")];
                for text in [texts.fmt("grant.warns.seen", &named), texts.get(only)] {
                    assert!(screen.contains(&text), "{text}\n{screen}");
                }
                assert!(screen.contains(says) && screen.contains("in 15 minutes"));
                let mut parts = screen.split("@deniz will not be able to");
                let can = parts.next().unwrap();
                assert_eq!(can.contains("type in it"), may == May::Type, "{can}");
                // For whoever may type the window lists nothing that they cannot do.
                assert_eq!(parts.next().is_some(), may == May::Watch, "{screen}");
                for text in ["your other terminals", "may go on running"] {
                    let warned = texts.get(only).contains(text);
                    assert_eq!(warned, may == May::Type, "{text}");
                }
                // For somebody else it is said again, and once more on the way back.
                for who in ["can", "deniz"] {
                    choose(&mut app, Choice::Who(Some(who.into())));
                    assert_eq!(asks(&act(&mut app, Action::ShareNow)), None, "{who}");
                    app.was_drawn(AREA);
                }
                let effects = act(&mut app, Action::ShareNow);
                let wanted = Request::Grant {
                    grantee: Some("deniz".into()),
                    what: ShareWhat::Session("ses_1".into()),
                    capabilities: may.capabilities(),
                    duration_secs: Some(900),
                    mode: ApprovalMode::Manual,
                    team: Some("team_1".into()),
                };
                assert_eq!(asks(&effects), Some(&wanted));
                assert!(may.capabilities().contains(&Capability::View));
                assert_eq!(
                    may.capabilities().contains(&Capability::Control),
                    may == May::Type
                );
            }
        }

        /// Where not all of it fits, every line has to have been there.
        #[test]
        fn ac_4_on_a_small_screen_the_warning_is_read_to_its_end() {
            for size in [(80, 14), (40, 14), (60, 11)] {
                let area = whole(size);
                let mut app = app("en");
                choose(&mut app, Choice::May(open().last().unwrap()));
                let mut pages = 0;
                let mut words = String::new();
                loop {
                    words += &seen(&app, size);
                    app.was_drawn(area);
                    let mut effects = Vec::new();
                    app.run(Action::ShareNow, area, &mut effects);
                    if asks(&effects).is_some() {
                        break;
                    }
                    pages += 1;
                    assert!(pages < 60, "{size:?}: {words}");
                    app.a_while_later(area);
                    app.on_keys(b"\x1b[6~", area);
                }
                assert!(pages > 0, "{size:?}");
                let last = match cfg!(feature = "share-to-type") {
                    true => "sit at your",
                    false => "They cannot",
                };
                assert!(words.contains(last), "{size:?}: {words}");
            }
            // Where nothing of it is to be seen nothing is shared.
            let area = whole((80, 7));
            let mut app = app("en");
            choose(&mut app, Choice::May(May::Watch));
            for _ in 0..40 {
                app.was_drawn(area);
                assert_eq!(asks(&act(&mut app, Action::ShareNow)), None);
                app.on_keys(b"\x1b[6~", area);
            }
        }

        /// AC-4: what counts as read was seen: no note lies over this window.
        #[test]
        fn ac_4_no_note_covers_the_warning() {
            let waiting = PairState::Waiting {
                expires_in_secs: 290,
            };
            let mut app = app("en");
            let _ = app.browsers_told(Some(RemoteStatus::default()));
            let _ = app.browsers_told(Some(known(waiting, false, false)));
            let texts = Messages::for_language("en");
            let named = [("login", "@deniz")];
            choose(&mut app, Choice::May(May::Watch));
            for cut in [None, Some("What it had started may go on. ".repeat(4))] {
                if let Some(text) = &cut {
                    app.browsers_cut(text.clone());
                }
                let screen = seen(&app, (80, 24));
                for text in [
                    texts.fmt("grant.warns.seen", &named),
                    texts.get("grant.warns.view"),
                ] {
                    assert!(screen.contains(&text), "{text}\n{screen}");
                }
                let window = app.overlay.take();
                let below = rows(&app, (80, 24)).join(" ");
                let note = if cut.is_some() {
                    "may go on"
                } else {
                    "Shared live from this computer"
                };
                assert!(below.contains(note), "{below}");
                app.overlay = window;
            }
        }

        /// In either language it is all there at once on a screen of the usual size.
        #[test]
        fn the_whole_window_fits_the_usual_screen() {
            for (language, _) in crate::messages::LANGUAGES {
                for may in open() {
                    let mut app = app(language);
                    choose(&mut app, Choice::May(may));
                    let screen = seen(&app, (80, 24));
                    assert!(!screen.contains('↓'), "{language} {may:?}:\n{screen}");
                    app.was_drawn(AREA);
                    assert!(asks(&act(&mut app, Action::ShareNow)).is_some());
                }
            }
        }

        /// AC-8, R-1: neither goes along when the window turns to more than one terminal or
        /// person, and it falls back to the narrowest choice.
        #[test]
        fn ac_8_live_is_for_one_terminal_and_one_person() {
            for (wide, back) in [
                (Choice::Place(1), Choice::Place(0)),
                (Choice::Place(2), Choice::Place(0)),
                (Choice::Who(None), Choice::Who(Some("deniz".into()))),
            ] {
                for may in open() {
                    let mut app = app("en");
                    choose(&mut app, Choice::Who(Some("deniz".into())));
                    choose(&mut app, Choice::May(may));
                    choose(&mut app, wide.clone());
                    assert!(
                        has(&app, "May: only see it and its state"),
                        "{:?}",
                        window(&app)
                    );
                    choose(&mut app, Choice::May(may));
                    assert!(has(&app, "May: only see it and its state"));
                    choose(&mut app, back.clone());
                    assert!(has(&app, "May: only see it and its state"));
                }
            }
        }

        /// R-1: 15 minutes or an hour, and no approvals (D-3).
        #[test]
        fn it_starts_at_fifteen_minutes_and_lasts_an_hour_at_most() {
            let mut app = app("en");
            assert!(has(&app, "For: 1 hour"));
            choose(&mut app, Choice::Length(4));
            assert!(has(&app, "For: until I take it back"));
            choose(&mut app, Choice::May(May::Watch));
            assert!(has(&app, "For: 15 minutes"), "{:?}", window(&app));
            assert!(!window(&app).iter().any(|r| r.starts_with("You approve")));
            app.a_while_later(AREA);
            // To the length, and further than there is.
            app.on_keys(b"\x1b[B\x1b[B\x1b[C\x1b[C\x1b[C", AREA);
            assert!(has(&app, "For: 1 hour"), "{:?}", window(&app));
            // From the one to the other the time stays; from the others it begins anew.
            let widest = open().last().unwrap();
            choose(&mut app, Choice::May(widest));
            assert!(has(&app, "For: 1 hour"));
            choose(&mut app, Choice::May(May::Ask));
            assert!(has(&app, "For: until I take it back"));
            choose(&mut app, Choice::May(widest));
            assert!(has(&app, "For: 15 minutes"));
        }

        fn code(secs: u64) -> LiveCode {
            LiveCode {
                grant: "grt_1".into(),
                who: "@deniz".into(),
                terminal: "api".into(),
                until: "until 2027-01-01T10:15:00Z".into(),
                server: "https://ornek.test".into(),
                code: PairCode(CODE.into()),
                ends: Instant::now() + Duration::from_secs(secs),
                used: false,
                came: None,
                shown: false,
            }
        }

        fn shares(app: &mut App) -> String {
            choose(app, Choice::May(May::Watch));
            app.was_drawn(AREA);
            let effects = act(app, Action::ShareNow);
            let [Effect::Share { about, .. }] = &effects[..] else {
                panic!("{effects:?}")
            };
            about.clone()
        }

        fn status(there: bool) -> RemoteStatus {
            let deniz = RemoteWatching {
                grant_id: "grt_1".into(),
                login: "deniz".into(),
                session_id: "ses_1".into(),
                alias: "api".into(),
                types: false,
                since_ms: 0,
                expires_at: "2027-01-01T10:15:00Z".into(),
            };
            RemoteStatus {
                watching: Vec::from_iter(there.then_some(deniz)),
                ..RemoteStatus::default()
            }
        }

        #[test]
        fn the_code_is_there_until_it_was_used_or_is_too_old() {
            let mut app = app("en");
            let about = shares(&mut app);
            app.shared(&about, Ok(Some(code(290))));
            let _ = app.browsers_told(Some(status(false)));
            app.refresh_page();
            let screen = seen(&app, (80, 24));
            for part in [
                CODE,
                "https://ornek.test",
                "With me",
                "@deniz",
                "Time left: 4:",
                "Copy the code",
                "nobody can connect without it",
                // The sign is there only once somebody is connected.
                "right-click the terminal",
            ] {
                assert!(screen.contains(part), "{part}: {screen}");
            }
            assert!(!format!("{:?}", app.live_code).contains(CODE), "in no log");
            app.a_while_later(AREA);
            assert_eq!(app.on_keys(b"\r", AREA), [Effect::CopyLiveCode]);
            assert!(seen(&app, (80, 24)).contains(CODE), "it stays open");
            // Also when they are gone again: it works once.
            for there in [true, false] {
                let _ = app.browsers_told(Some(status(there)));
                app.refresh_page();
                let screen = seen(&app, (80, 24));
                assert!(screen.contains("@deniz used the code"), "{screen}");
                assert!(
                    !screen.contains(CODE) && !screen.contains("Copy"),
                    "{screen}"
                );
            }

            let mut app = self::app("en");
            let about = shares(&mut app);
            app.shared(&about, Ok(Some(code(0))));
            let screen = seen(&app, (80, 24));
            assert!(screen.contains("does not work any more"), "{screen}");
            assert!(!screen.contains(CODE), "{screen}");
            // Closed, it is not kept.
            app.a_while_later(AREA);
            app.on_keys(b"\x1b", AREA);
            let _ = app.on_idle(AREA);
            app.overlay = None;
            let _ = app.browsers_told(Some(status(false)));
            assert!(app.live_code.is_none());
        }

        fn known(code: PairState, used: bool, ended: bool) -> RemoteStatus {
            let shared = RemoteShared {
                grant_id: "grt_1".into(),
                login: "deniz".into(),
                session_id: "ses_1".into(),
                alias: "api".into(),
                types: false,
                since_ms: now_ms() - 5 * 60_000,
                expires_at: "2027-01-01T10:15:00Z".into(),
                code,
                used_at_ms: used.then(|| now_ms() - 3 * 60_000),
                visits: u32::from(used),
                here: false,
                last_here_ms: used.then(|| now_ms() - 60_000),
                typed: false,
                on_sign: false,
                ended,
            };
            RemoteStatus {
                shared: vec![shared],
                ..RemoteStatus::default()
            }
        }

        /// AC-14, D-4: what came of the code, also when the visit was short, when it was mistyped
        /// too often, and after the service has forgotten the sharing.
        #[test]
        fn ac_14_the_code_window_says_what_came_of_the_code() {
            let paired = || PairState::Paired {
                browser_id: "rbr_1".into(),
                label: "Firefox".into(),
            };
            let nothing = "Nothing is shared";
            for (code, used, ended, says) in [
                (
                    paired(),
                    true,
                    false,
                    "@deniz used the code 3 min ago and can open api",
                ),
                (
                    paired(),
                    true,
                    true,
                    "@deniz used the code 3 min ago. The sharing is over",
                ),
                (PairState::UsedUp, false, false, "mistyped too often"),
                (PairState::UsedUp, false, true, nothing),
                (PairState::Expired, false, true, nothing),
                (PairState::Withdrawn, false, true, nothing),
            ] {
                let mut app = app("en");
                let about = shares(&mut app);
                app.shared(&about, Ok(Some(self::code(290))));
                let waiting = PairState::Waiting {
                    expires_in_secs: 290,
                };
                let _ = app.browsers_told(Some(known(waiting, false, false)));
                app.refresh_page();
                assert!(seen(&app, (80, 24)).contains(CODE));
                let last = known(code.clone(), used, ended);
                for status in [last, RemoteStatus::default()] {
                    let _ = app.browsers_told(Some(status));
                    app.refresh_page();
                    let screen = seen(&app, (80, 24));
                    assert!(screen.contains(says), "{code:?} {ended}: {screen}");
                    assert!(!screen.contains(CODE), "{screen}");
                    assert!(!screen.contains("If nobody used it"), "{screen}");
                }
            }
        }

        /// AC-15: the window that started a sharing says so by its code. The service may tell of
        /// it before the answer is there.
        #[test]
        fn ac_15_a_window_does_not_warn_of_its_own_sharing() {
            let waiting = || PairState::Waiting {
                expires_in_secs: 290,
            };
            let warns = |app: &App| seen(app, (80, 24)).contains("[End sharing]");
            for answered in [true, false] {
                let mut app = app("en");
                let _ = app.browsers_told(Some(RemoteStatus::default()));
                let about = shares(&mut app);
                assert!(!app.browsers_told(Some(known(waiting(), false, false))));
                let result = match answered {
                    true => Ok(Some(code(290))),
                    false => Err("timeout".to_owned()),
                };
                app.shared(&about, result);
                // Without an answer it is not known whose it is: then it is said like any other.
                let rang = app.browsers_told(Some(known(waiting(), false, false)));
                assert_eq!(rang, !answered);
                app.overlay = None;
                assert_eq!(warns(&app), !answered);
            }
        }

        /// AC-5, R-8: the key ends it while its code is on the screen or waits behind another
        /// window, also before the service has told of it.
        #[test]
        fn ac_5_the_key_ends_a_sharing_whose_code_was_just_made() {
            for (other, told) in [(false, false), (true, false), (false, true)] {
                let mut app = app("en");
                let about = shares(&mut app);
                if other {
                    app.overlay = None;
                    app.open_page(Page::Settings, &mut Vec::new());
                }
                app.shared(&about, Ok(Some(code(290))));
                assert_eq!(seen(&app, (80, 24)).contains(CODE), !other);
                let waiting = PairState::Waiting {
                    expires_in_secs: 290,
                };
                if told {
                    let _ = app.browsers_told(Some(known(waiting, false, false)));
                }
                let end = Effect::StopSharing {
                    grant: "grt_1".into(),
                    about: "api (@deniz)".into(),
                };
                assert_eq!(app.on_keys(b"\x02k", AREA), [end], "{other} {told}");
                // Once it is over there is nothing left to end.
                let over = known(PairState::Withdrawn, false, true);
                let _ = app.browsers_told(Some(over));
                assert_eq!(app.on_keys(b"\x02k", AREA), [], "{other} {told}");
            }
        }

        /// Nobody types into a window that came by itself, and no code is lost behind another.
        #[test]
        fn the_code_waits_for_the_window_that_is_open() {
            let mut app = app("en");
            let about = shares(&mut app);
            app.overlay = None;
            app.open_page(Page::Settings, &mut Vec::new());
            app.shared(&about, Ok(Some(code(290))));
            let _ = app.browsers_told(Some(status(false)));
            assert!(!seen(&app, (80, 24)).contains(CODE));
            app.overlay = None;
            let _ = app.browsers_told(Some(status(false)));
            assert!(seen(&app, (80, 24)).contains(CODE));
        }
    }
}
