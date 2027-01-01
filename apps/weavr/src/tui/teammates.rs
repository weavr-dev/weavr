//! The teammates who watch a terminal of this computer or type in it (`remote-2` R-7): what the
//! sign says of them, what its menu has, and what this window says of a sharing by itself.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use weavr_types::SessionId;

use super::app::{App, Effect};
use super::hits::{clip, width};
use super::live::LiveCode;
use super::overlay::{Action, Item};
use crate::browsers::lasted;
use crate::commands::printable;
use crate::ipc::RemoteShared;
use crate::output::now_ms;

/// From this contract on the service says who is there, so that a window can show it.
pub(super) const SAYS_WHO: u32 = 12;

const BETWEEN: &str = " · ";

/// Clicks on a note that has just appeared under the mouse do nothing for this long.
const SETTLE: Duration = Duration::from_millis(500);

/// A teammate whom the sign names: there now, or until a moment ago.
struct Guest<'a> {
    grant: &'a str,
    login: &'a str,
    terminal: &'a str,
    types: bool,
    until: &'a str,
    /// Since when they are there; `None` once they have gone.
    since: Option<i64>,
    /// Whether somebody who has gone typed there.
    typed: bool,
    /// The sharing is over.
    ended: bool,
}

/// What this window has heard of the terminals that are shared live, each by its grant's id.
#[derive(Default)]
pub(super) struct Sharings {
    /// The service told of them before. What is there when a window opens rings nothing.
    heard: bool,
    /// How often its teammate came.
    visits: BTreeMap<String, u32>,
    /// Those that this window told of, or began itself.
    told: BTreeSet<String>,
    /// Those whose end it told of.
    over: BTreeSet<String>,
    /// What this window asked to share and has no answer for, as the answer will name it.
    asked: Vec<String>,
    /// Those that began elsewhere and that nobody has clicked away yet, the first one first.
    begun: Vec<RemoteShared>,
    /// Since when the first of them is on the screen.
    since: Option<Instant>,
}

impl Sharings {
    /// This window asks for a live sharing; until the answer it is not known which one it is.
    pub(super) fn asks(&mut self, about: &str) {
        self.asked.push(about.to_owned());
    }

    /// The answer came; `grant`: the sharing that this window began.
    pub(super) fn answered(&mut self, about: &str, grant: Option<&str>) {
        if let Some(at) = self.asked.iter().position(|a| a == about) {
            self.asked.remove(at);
        }
        self.told.extend(grant.map(str::to_owned));
    }

    fn close_first(&mut self) -> Option<RemoteShared> {
        let first = (!self.begun.is_empty()).then(|| self.begun.remove(0));
        self.since = (!self.begun.is_empty()).then(Instant::now);
        first
    }
}

impl App {
    /// Whom the sign names: who is there, those who may type first, then who has just gone.
    fn guests(&self) -> Vec<Guest<'_>> {
        let Some(status) = &self.browsers.status else {
            return Vec::new();
        };
        let here = status.watching.iter().map(|w| Guest {
            grant: &w.grant_id,
            login: &w.login,
            terminal: &w.alias,
            types: w.types,
            until: &w.expires_at,
            since: Some(w.since_ms),
            typed: false,
            ended: false,
        });
        let is_here = |id: &str| status.watching.iter().any(|w| w.grant_id == id);
        let gone = status.shared.iter();
        let gone = gone.filter(|s| s.on_sign && !is_here(&s.grant_id));
        let gone = gone.map(|s| Guest {
            grant: &s.grant_id,
            login: &s.login,
            terminal: &s.alias,
            types: s.types,
            until: &s.expires_at,
            since: None,
            typed: s.typed,
            ended: s.ended,
        });
        here.chain(gone).collect()
    }

    pub(super) fn has_guests(&self) -> bool {
        !self.guests().is_empty()
    }

    /// What is known of the sharing by this grant; nothing from a service that only says who is
    /// there now.
    pub(super) fn sharing(&self, grant: &str) -> Option<&RemoteShared> {
        let status = self.browsers.status.as_ref()?;
        status.shared.iter().find(|s| s.grant_id == grant)
    }

    /// "@deniz can type in api".
    fn does_there(&self, who: &Guest<'_>) -> String {
        let key = match (who.since, who.types, who.typed) {
            (Some(_), true, _) => "tui.marker.types",
            (Some(_), false, _) => "tui.marker.watches",
            (None, _, true) => "tui.marker.typed",
            (None, _, false) => "tui.marker.was",
        };
        let login = format!("@{}", printable(who.login));
        let named = [
            ("login", login.as_str()),
            ("terminal", &printable(who.terminal)),
        ];
        self.texts.fmt(key, &named)
    }

    /// The sign in at most `room` columns. As long as a teammate is there it says who, also
    /// where that hides what else the row has; those left out are counted.
    pub(super) fn sign_words(&self, own: bool, room: u16) -> String {
        let sign = self.texts.get("tui.marker.sign");
        let light: String = sign.chars().take(1).collect();
        let people: Vec<String> = self.guests().iter().map(|w| self.does_there(w)).collect();
        let first = if own {
            format!("{sign}{BETWEEN}")
        } else {
            format!("{light} ")
        };
        let all = (1..=people.len()).rev().map(|shown| {
            let left = people.len() - shown;
            let more = if left > 0 {
                format!(" +{left}")
            } else {
                String::new()
            };
            format!("{first}{}{more}", people[..shown].join(BETWEEN))
        });
        let mut all = all.peekable();
        let fits = |words: &String| width(words) <= room;
        let mut words = all.peek().cloned().unwrap_or(sign);
        for shorter in all {
            words = shorter;
            if fits(&words) {
                break;
            }
        }
        clip(&words, room)
    }

    /// Who is there, since when and until when; and who has just gone.
    pub(super) fn teammate_lines(&self) -> Vec<String> {
        let line = |who: &Guest<'_>| {
            let since = who.since.map(|ms| lasted(&self.texts, now_ms() - ms));
            let until = match who.ended {
                true => self.texts.get("remote.shared.over"),
                false => self.until(who.until),
            };
            let parts = [Some(self.does_there(who)), since, Some(until)];
            parts
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(BETWEEN)
        };
        self.guests().iter().map(line).collect()
    }

    fn until(&self, end: &str) -> String {
        self.texts.fmt("grant.until", &[("time", &printable(end))])
    }

    fn about(terminal: &str, login: &str) -> String {
        format!("{} (@{})", printable(terminal), printable(login))
    }

    /// The sharings that the sign tells of and that can still be ended.
    fn to_end(&self) -> Vec<(String, String)> {
        let guests = self.guests().into_iter().filter(|who| !who.ended);
        let named = guests.map(|w| (w.grant.to_owned(), Self::about(w.terminal, w.login)));
        named.collect()
    }

    /// Ends one sharing each; with only one there is nothing to tell apart.
    pub(super) fn teammate_items(&self) -> Vec<Item> {
        let all = self.to_end();
        let alone = all.len() == 1;
        let item = |(grant, about): (String, String)| {
            let label = match alone {
                true => self.texts.get("tui.marker.end"),
                false => self.texts.fmt("tui.marker.end_one", &[("about", &about)]),
            };
            Item::new(label, Action::StopSharing { grant, about })
        };
        all.into_iter().map(item).collect()
    }

    /// Ends every sharing that stands, whether somebody is there, was there, or has not used the
    /// code yet: each of them could come in a moment later.
    pub(super) fn cut_teammates(&mut self, effects: &mut Vec<Effect>) {
        let mut all = self.to_end();
        let known = self.browsers.status.iter().flat_map(|s| &s.shared);
        let stands = known.filter(|s| !s.ended);
        let named = stands.map(|s| (s.grant_id.clone(), Self::about(&s.alias, &s.login)));
        // The service may not have told of the one that has just begun.
        let new = self.live_code.iter().filter_map(LiveCode::to_end);
        for one in named.chain(new) {
            if !all.iter().any(|(grant, _)| *grant == one.0) {
                all.push(one);
            }
        }
        self.browsers.sharings.begun.clear();
        let ends = |(grant, about)| Effect::StopSharing { grant, about };
        effects.extend(all.into_iter().map(ends));
    }

    /// Looks for what is new in what the service said of the live sharings: somebody came, or
    /// one began that this window did not begin itself. Both ring.
    pub(super) fn look_at_sharings(&mut self) -> bool {
        let Some(status) = &self.browsers.status else {
            return false;
        };
        let known = &mut self.browsers.sharings;
        let mut news = false;
        // A service that does not count says only who is there: each sharing rings once then.
        let there = status.watching.iter().map(|w| (&w.grant_id, 1));
        let counted = status.shared.iter().map(|s| (&s.grant_id, s.visits));
        for (grant, visits) in there.chain(counted) {
            let before = known.visits.entry(grant.clone()).or_default();
            news |= visits > *before;
            *before = visits.max(*before);
        }
        let stands = status.shared.iter().filter(|s| !s.ended);
        // The one that this window is asking for may be among them already.
        if known.asked.is_empty() {
            for one in stands.clone() {
                if known.told.insert(one.grant_id.clone()) {
                    known.begun.push(one.clone());
                    news = true;
                }
            }
        }
        known
            .begun
            .retain(|b| stands.clone().any(|s| s.grant_id == b.grant_id));
        match known.begun.is_empty() {
            true => known.since = None,
            false => drop(known.since.get_or_insert_with(Instant::now)),
        }
        let over = status.shared.iter().filter(|s| s.ended && s.typed);
        let over = over.filter(|s| known.over.insert(s.grant_id.clone()));
        // With the terminal itself went what ran in it.
        let gone = |s: &&RemoteShared| {
            let id = SessionId::parse(&s.session_id).ok();
            let session = id.and_then(|id| self.sessions.get(&id));
            session.is_some_and(|s| s.ended.is_some())
        };
        let goes_on: Vec<String> = over
            .filter(|s| !gone(s))
            .map(|s| crate::browsers::goes_on(&self.texts, s))
            .collect();
        let heard = std::mem::replace(&mut known.heard, true);
        if !goes_on.is_empty() {
            self.browsers.note = Some((Instant::now(), goes_on.join(" ")));
        }
        news && heard
    }

    /// The note that a terminal is shared live, and the button in it.
    pub(super) fn begun_note(&self) -> Option<(String, String)> {
        let one = self.browsers.sharings.begun.first()?;
        let key = match one.types {
            true => "tui.sharing.began_typing",
            false => "tui.sharing.began_watching",
        };
        let login = format!("@{}", printable(&one.login));
        let until = self.until(&one.expires_at);
        let named = [
            ("login", login.as_str()),
            ("terminal", &printable(&one.alias)),
            ("until", &until),
        ];
        Some((
            self.texts.fmt(key, &named),
            self.texts.get("tui.sharing.end"),
        ))
    }

    /// A click on that note: `ends` the sharing, or only closes the note.
    pub(super) fn click_begun(&mut self, ends: bool, effects: &mut Vec<Effect>) {
        let since = self.browsers.sharings.since;
        if since.is_some_and(|since| since.elapsed() < SETTLE) {
            return;
        }
        if let Some(one) = self.browsers.sharings.close_first().filter(|_| ends) {
            effects.push(Effect::StopSharing {
                about: Self::about(&one.alias, &one.login),
                grant: one.grant_id,
            });
        }
    }

    /// The key for what needs you: closes the note and goes to the terminal it is about.
    pub(super) fn go_to_begun(&mut self, effects: &mut Vec<Effect>) -> bool {
        let Some(one) = self.browsers.sharings.close_first() else {
            return false;
        };
        let id = SessionId::parse(&one.session_id).ok();
        if let Some(id) = id.filter(|id| self.terminals().iter().any(|t| t.id == *id)) {
            self.go_to(&id, effects);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_types::Layout;

    use crate::ipc::{PairState, RemoteConnected, RemoteShared, RemoteStatus, RemoteWatching};
    use crate::output::now_ms;
    use crate::tui::app::{App, Effect};
    use crate::tui::testing::{press, rows, sid, whole};

    use super::SETTLE;

    const SIZE: (u16, u16) = (80, 24);

    fn app() -> App {
        App::new("C:/code/shop".into(), Layout::new(None), Vec::new())
    }

    fn deniz(types: bool) -> RemoteWatching {
        RemoteWatching {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types,
            since_ms: now_ms() - 5 * 60_000,
            expires_at: "2027-01-01T10:15:00Z".into(),
        }
    }

    fn can() -> RemoteWatching {
        RemoteWatching {
            grant_id: "grt_2".into(),
            login: "can".into(),
            alias: "web".into(),
            ..deniz(false)
        }
    }

    fn there(watching: Vec<RemoteWatching>) -> RemoteStatus {
        RemoteStatus {
            watching,
            ..RemoteStatus::default()
        }
    }

    fn with_own(status: RemoteStatus) -> RemoteStatus {
        RemoteStatus {
            on: true,
            connected: vec![RemoteConnected {
                near: false,
                browser_id: "rbr_1".into(),
                label: "Firefox".into(),
                since_ms: now_ms(),
            }],
            ..status
        }
    }

    fn last_row(app: &App, size: (u16, u16)) -> String {
        rows(app, size).pop().unwrap()
    }

    fn ends(grant: &str, about: &str) -> Effect {
        Effect::StopSharing {
            grant: grant.into(),
            about: about.into(),
        }
    }

    #[test]
    fn ac_6_the_sign_names_the_person_and_what_they_may_do() {
        let mut app = app();
        for (status, sign) in [
            (there(vec![deniz(false)]), " ● @deniz is watching api "),
            (there(vec![deniz(true)]), " ● @deniz can type in api "),
            (
                there(vec![deniz(true), can()]),
                " ● @deniz can type in api · @can is watching web ",
            ),
            (
                with_own(there(vec![deniz(true)])),
                " ● REC · @deniz can type in api ",
            ),
        ] {
            let _ = app.browsers_told(Some(status));
            for size in [(60, 20), SIZE, (120, 30)] {
                let row = last_row(&app, size);
                assert!(row.ends_with(sign), "{size:?} {sign}: {row}");
            }
        }
        // Where there is no room for all of them it says how many more there are.
        let _ = app.browsers_told(Some(there(vec![deniz(true), can()])));
        let row = last_row(&app, (40, 12));
        assert!(row.ends_with(" ● @deniz can type in api +1 "), "{row}");
        for size in [(24, 10), (24, 2)] {
            let row = last_row(&app, size);
            assert!(row.starts_with(" ● @deniz can type"), "{size:?}: {row}");
        }
        // What somebody else chose as a name draws nothing of its own.
        let _ = app.browsers_told(Some(there(vec![RemoteWatching {
            login: "de\u{1b}[2Jniz\u{202e}".into(),
            ..deniz(false)
        }])));
        let (_, sign) = app.sign(whole(SIZE)).unwrap();
        assert!(sign.contains("is watching api"), "{sign}");
        assert!(!sign.contains(['\u{1b}', '\u{202e}']), "{sign:?}");
    }

    #[test]
    fn ac_6_one_action_ends_the_sharing() {
        let area = whole(SIZE);
        let about = "api (@deniz)";
        let mut app = app();
        let _ = app.browsers_told(Some(there(vec![deniz(true)])));
        app.a_while_later(area);
        assert_eq!(app.on_mouse(press(78, 23), area), [], "it only opens");
        let screen = rows(&app, SIZE).join("\n");
        for part in [
            "@deniz can type in api",
            "for 5 min",
            "until 2027-01-01T10:15:00Z",
            "› End sharing",
        ] {
            assert!(screen.contains(part), "{part}:\n{screen}");
        }
        // Nothing of the switch for one's own browsers (R-11).
        for other in ["Remote access", "remote access", "Disconnect"] {
            assert!(!screen.contains(other), "{other}:\n{screen}");
        }
        assert_eq!(app.on_keys(b"\r", area), [ends("grt_1", about)]);

        // The key ends all that the sign tells of, with no window in between.
        assert_eq!(app.on_keys(b"\x02k", area), [ends("grt_1", about)]);
        let both = with_own(there(vec![deniz(true), can()]));
        let _ = app.browsers_told(Some(both));
        assert_eq!(
            app.on_keys(b"\x02k", area),
            [
                Effect::CutBrowsers,
                ends("grt_1", about),
                ends("grt_2", "web (@can)"),
            ]
        );
        app.on_mouse(press(78, 23), area);
        let screen = rows(&app, SIZE).join("\n");
        for part in [
            "End sharing: api (@deniz)",
            "End sharing: web (@can)",
            "Disconnect your browser",
            "Firefox",
        ] {
            assert!(screen.contains(part), "{part}:\n{screen}");
        }
    }

    /// AC-5, R-8: also one whose code nobody has used, whose note was clicked away, or whose
    /// teammate is away and could come back without a code. What is over is not ended again.
    #[test]
    fn ac_5_the_key_ends_every_sharing_that_stands() {
        let area = whole(SIZE);
        let of = |grant: &str, alias: &str, one: RemoteShared| RemoteShared {
            grant_id: grant.into(),
            alias: alias.into(),
            ..one
        };
        let away = RemoteShared {
            on_sign: false,
            ..was_there(false)
        };
        let over = RemoteShared {
            ended: true,
            ..was_there(false)
        };
        let mut app = app();
        let _ = app.browsers_told(Some(RemoteStatus {
            watching: vec![deniz(false)],
            shared: vec![
                of("grt_1", "api", was_there(false)),
                of("grt_2", "web", just_begun(false)),
                of("grt_3", "test", away),
                of("grt_4", "logs", over),
            ],
            ..RemoteStatus::default()
        }));
        while button(&app, SIZE).is_some() {
            read(&mut app);
            let at = button(&app, SIZE).unwrap();
            assert_eq!(app.on_mouse(press(at.0, at.1 - 1), area), []);
        }
        assert_eq!(
            app.on_keys(b"\x02k", area),
            [
                ends("grt_1", "api (@deniz)"),
                ends("grt_2", "web (@deniz)"),
                ends("grt_3", "test (@deniz)"),
            ]
        );
        // The menu of the sign has only what the sign names.
        app.on_mouse(press(78, 23), area);
        let screen = rows(&app, SIZE).join("\n");
        assert!(screen.contains("› End sharing"), "{screen}");
        assert!(!screen.contains("web"), "{screen}");
    }

    #[test]
    fn the_menu_goes_when_nobody_is_there_any_more() {
        let area = whole(SIZE);
        let mut app = app();
        let _ = app.browsers_told(Some(there(vec![deniz(false)])));
        app.on_mouse(press(78, 23), area);
        assert!(app.overlay.is_some());
        let _ = app.browsers_told(Some(there(Vec::new())));
        assert!(app.overlay.is_none());
        assert!(!last_row(&app, SIZE).contains('●'));
    }

    /// What the service knows of the sharing `grt_1` once deniz was there and is gone again.
    fn was_there(types: bool) -> RemoteShared {
        RemoteShared {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types,
            since_ms: now_ms() - 10 * 60_000,
            expires_at: "2027-01-01T10:15:00Z".into(),
            code: PairState::Paired {
                browser_id: "rbr_1".into(),
                label: "Firefox".into(),
            },
            used_at_ms: Some(now_ms() - 5 * 60_000),
            visits: 1,
            here: false,
            last_here_ms: Some(now_ms()),
            typed: false,
            on_sign: true,
            ended: false,
        }
    }

    /// Nobody used the code yet.
    fn just_begun(types: bool) -> RemoteShared {
        RemoteShared {
            code: PairState::Waiting {
                expires_in_secs: 290,
            },
            used_at_ms: None,
            visits: 0,
            last_here_ms: None,
            on_sign: false,
            ..was_there(types)
        }
    }

    fn known(shared: Vec<RemoteShared>) -> RemoteStatus {
        RemoteStatus {
            shared,
            ..RemoteStatus::default()
        }
    }

    /// AC-14: the windows look once a second, and a visit can be shorter.
    #[test]
    fn ac_14_the_sign_names_who_has_just_gone() {
        let area = whole(SIZE);
        let typed = RemoteShared {
            typed: true,
            ..was_there(true)
        };
        for (shared, sign) in [
            (was_there(false), " ● @deniz was just in api "),
            (was_there(true), " ● @deniz was just in api "),
            (typed.clone(), " ● @deniz just typed in api "),
        ] {
            let mut app = app();
            let _ = app.browsers_told(Some(known(vec![shared])));
            let row = last_row(&app, SIZE);
            assert!(row.ends_with(sign), "{sign}: {row}");
            // They can come back, so it can still be ended, in one gesture as well.
            assert_eq!(app.on_keys(b"\x02k", area), [ends("grt_1", "api (@deniz)")]);
            app.a_while_later(area);
            app.on_mouse(press(78, 23), area);
            assert_eq!(app.on_keys(b"\r", area), [ends("grt_1", "api (@deniz)")]);
        }
        // Who is there comes first, and once.
        let mut app = app();
        let mut both = known(vec![
            RemoteShared {
                here: true,
                ..was_there(true)
            },
            RemoteShared {
                grant_id: "grt_2".into(),
                login: "can".into(),
                alias: "web".into(),
                ..was_there(false)
            },
        ]);
        both.watching = vec![deniz(true)];
        let _ = app.browsers_told(Some(both));
        let row = last_row(&app, SIZE);
        let sign = " ● @deniz can type in api · @can was just in web ";
        assert!(row.ends_with(sign), "{row}");

        // It is over: that is said, and there is nothing left to end.
        let over = RemoteShared {
            ended: true,
            ..typed
        };
        let _ = app.browsers_told(Some(known(vec![over])));
        assert!(last_row(&app, SIZE).ends_with(" ● @deniz just typed in api "));
        app.a_while_later(area);
        app.on_mouse(press(78, 23), area);
        let screen = rows(&app, SIZE).join("\n");
        assert!(screen.contains("the sharing is over"), "{screen}");
        assert!(!screen.contains("End sharing"), "{screen}");
        assert_eq!(app.on_keys(b"\x02k", area), []);
        let _ = app.browsers_told(Some(known(Vec::new())));
        assert!(app.overlay.is_none() && !last_row(&app, SIZE).contains('●'));
    }

    /// AC-14, R-15: by the count of the service, not by who is there at the moment.
    #[test]
    fn ac_14_every_visit_rings_also_one_that_is_over() {
        let mut app = app();
        assert!(!app.browsers_told(Some(known(Vec::new()))));
        let _ = app.browsers_told(Some(known(vec![just_begun(false)])));
        assert!(!app.browsers_told(Some(known(vec![just_begun(false)]))));
        let visits = |visits| {
            Some(known(vec![RemoteShared {
                visits,
                on_sign: false,
                ..was_there(false)
            }]))
        };
        assert!(app.browsers_told(visits(1)));
        let row = last_row(&app, SIZE);
        assert!(
            !row.contains('●'),
            "the service says how long it stays: {row}"
        );
        assert!(!app.browsers_told(visits(1)));
        assert!(!app.browsers_told(None));
        assert!(app.browsers_told(visits(3)));
        let mut app = self::app();
        assert!(!app.browsers_told(visits(3)), "on its screen at once");
    }

    /// The place of the button in the note.
    fn button(app: &App, size: (u16, u16)) -> Option<(u16, u16)> {
        let rows = rows(app, size);
        let (row, line) = rows.iter().enumerate().find(|(_, r)| r.contains("[End"))?;
        let col = line[..line.find("[End")?].chars().count();
        Some((u16::try_from(col).ok()?, u16::try_from(row).ok()?))
    }

    /// The words of the note, whatever its lines.
    fn noted(app: &App) -> String {
        let lines = app.note_lines(whole(SIZE)).unwrap_or_default();
        lines.join(" ")
    }

    /// The note has been on the screen for a while.
    fn read(app: &mut App) {
        app.a_while_later(whole(SIZE));
        let since = &mut app.browsers.sharings.since;
        *since = since.and_then(|at| at.checked_sub(SETTLE));
    }

    /// AC-15: no sharing begins unseen, wherever it was started.
    #[test]
    fn ac_15_a_window_says_that_a_terminal_is_shared_live() {
        let area = whole(SIZE);
        for (types, may) in [
            (false, "@deniz may watch api"),
            (true, "@deniz may type in api"),
        ] {
            let begun = || Some(known(vec![just_begun(types)]));
            let mut app = app();
            assert!(!app.browsers_told(Some(known(Vec::new()))));
            assert!(app.browsers_told(begun()), "it rings");
            assert!(!app.browsers_told(begun()), "once");
            assert!(noted(&app).contains(may), "{}", noted(&app));
            // It is no window: what somebody types goes where it went before.
            assert!(app.overlay.is_none());
            app.a_while_later(area);
            app.on_keys(b"y\r", area);
            let at = button(&app, SIZE).expect("it stays until it is read");
            // It has just come under the mouse: that click was meant for something else.
            assert_eq!(app.on_mouse(press(at.0, at.1), area), []);
            read(&mut app);
            assert_eq!(
                app.on_mouse(press(at.0, at.1), area),
                [ends("grt_1", "api (@deniz)")]
            );
            assert_eq!(button(&app, SIZE), None);

            // A click beside the button only closes it; it does not come again.
            let mut app = self::app();
            assert!(
                !app.browsers_told(begun()),
                "there before the window: said, no bell"
            );
            read(&mut app);
            let at = button(&app, SIZE).unwrap();
            assert_eq!(app.on_mouse(press(at.0, at.1 - 1), area), []);
            assert_eq!(button(&app, SIZE), None);
            let _ = app.browsers_told(begun());
            assert_eq!(button(&app, SIZE), None);

            // The gesture that cuts everybody off ends it too, and with it goes the note.
            let mut app = self::app();
            let _ = app.browsers_told(begun());
            assert_eq!(app.on_keys(b"\x02k", area), [ends("grt_1", "api (@deniz)")]);
            let over = RemoteShared {
                ended: true,
                ..just_begun(types)
            };
            let mut app = self::app();
            let _ = app.browsers_told(begun());
            let _ = app.browsers_told(Some(known(vec![over])));
            assert_eq!(button(&app, SIZE), None);
        }
        // Several wait for one another; on the smallest screens there is still the button.
        let mut app = app();
        let other = RemoteShared {
            grant_id: "grt_2".into(),
            alias: "web".into(),
            ..just_begun(false)
        };
        let _ = app.browsers_told(Some(known(vec![just_begun(true), other])));
        for size in [SIZE, (60, 12), (40, 12)] {
            assert!(button(&app, size).is_some(), "{size:?}");
        }
        // By the key for what needs you as well, which ends nothing.
        assert_eq!(app.on_keys(b"\x02g", area), []);
        assert!(noted(&app).contains("@deniz may watch web"));
        assert_eq!(app.on_keys(b"\x02g", area), []);
        assert_eq!(button(&app, SIZE), None);
    }

    /// What somebody started there may outlast the sharing: said however it ended, once.
    #[test]
    fn the_end_of_a_sharing_says_what_may_go_on() {
        let over = |typed| RemoteShared {
            typed,
            ended: true,
            ..was_there(true)
        };
        for typed in [false, true] {
            let mut app = app();
            let _ = app.browsers_told(Some(known(vec![was_there(true)])));
            let _ = app.browsers_told(Some(known(vec![over(typed)])));
            let says = |app: &App| rows(app, SIZE).join("\n").contains("may still run");
            assert_eq!(says(&app), typed);
            let area = whole(SIZE);
            app.a_while_later(area);
            if let Some(note) = app.note_rect(area) {
                app.on_mouse(press(note.x + 1, note.y + 1), area);
            }
            let _ = app.browsers_told(Some(known(vec![over(typed)])));
            assert!(!says(&app), "once");
        }
    }

    /// The note leads to the terminal it is about; and where the terminal itself has ended, so
    /// has what ran in it.
    #[test]
    fn the_notes_know_the_terminal_they_are_about() {
        let area = whole(SIZE);
        let with_terminals = || {
            let mut app = App::new(
                "C:/code/shop".into(),
                Layout::new(Some(sid('a'))),
                Vec::new(),
            );
            app.add_session(sid('a'), "web".into(), 56, 20);
            let pane = app.layout.new_tab("2");
            app.assign(pane, sid('b'), "api".into(), 56, 20);
            app.layout.active_tab = 0;
            app
        };
        let in_api = |one: RemoteShared| RemoteShared {
            session_id: sid('b').to_string(),
            ..one
        };
        let mut app = with_terminals();
        let _ = app.browsers_told(Some(known(vec![in_api(just_begun(true))])));
        let ends = |e: &Effect| matches!(e, Effect::StopSharing { .. });
        assert!(!app.on_keys(b"\x02g", area).iter().any(ends));
        assert_eq!(app.layout.active_tab, 1);
        assert_eq!(noted(&app), "");

        for ended in [false, true] {
            let mut app = with_terminals();
            if ended {
                app.on_ended(&sid('b'), Some(0));
            }
            let over = RemoteShared {
                typed: true,
                ended: true,
                ..in_api(was_there(true))
            };
            let _ = app.browsers_told(Some(known(vec![over])));
            assert_eq!(noted(&app).contains("may still run"), !ended);
        }
    }

    /// AC-14: the list of what one shares tells what came of it.
    #[test]
    fn ac_14_the_list_says_whether_and_when_the_code_was_used() {
        let grant = serde_json::json!({
            "id": "grt_1", "session_id": "ses_1", "session_alias": "api", "grantee": "deniz",
            "expires_at": "2027-01-01T10:15:00Z", "capabilities": ["discover", "status", "view"],
        });
        let grant: weavr_client::Held = serde_json::from_value(grant).unwrap();
        let mut app = app();
        app.shares = crate::tui::shares::Shares::new(&[grant], &[], "2027-01-01T10:00:00Z");
        let typed = RemoteShared {
            typed: true,
            last_here_ms: Some(now_ms() - 3 * 60_000),
            ..was_there(false)
        };
        let here = RemoteShared {
            here: true,
            ..was_there(false)
        };
        for (shared, says) in [
            (Vec::new(), ""),
            (vec![just_begun(false)], " · the code is not used yet"),
            (vec![here], " · code used 5 min ago · connected now"),
            (
                vec![typed],
                " · code used 5 min ago · last connected 3 min ago · typed there",
            ),
        ] {
            let _ = app.browsers_told(Some(known(shared)));
            let line = format!("  api → @deniz · watch live, without typing{says}");
            assert_eq!(app.team_shares_lines()[1], line);
        }
    }

    /// A warning, so it rings with the sounds turned off too, but not at every reconnection.
    #[test]
    fn a_teammate_who_comes_rings_once() {
        let mut app = app();
        assert!(!app.browsers_told(Some(there(Vec::new()))));
        assert!(app.browsers_told(Some(there(vec![deniz(false)]))));
        assert!(!app.browsers_told(Some(there(vec![deniz(false)]))));
        assert!(!app.browsers_told(Some(there(Vec::new()))));
        assert!(!app.browsers_told(None));
        assert!(!app.browsers_told(Some(there(vec![deniz(false)]))));
        assert!(app.browsers_told(Some(there(vec![deniz(false), can()]))));
        // Whoever is there when the window opens is on its screen at once.
        let mut app = self::app();
        assert!(!app.browsers_told(Some(there(vec![deniz(true)]))));
    }
}
