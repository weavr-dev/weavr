//! The teammates who watch a terminal of this computer or type in it (`remote-2` R-7): what the
//! sign says of them, and what its menu has.

use super::app::{App, Effect};
use super::hits::{clip, width};
use super::overlay::{Action, Item};
use crate::browsers::lasted;
use crate::commands::printable;
use crate::ipc::RemoteWatching;
use crate::output::now_ms;

/// From this contract on the service says who is there, so that a window can show it.
pub(super) const SAYS_WHO: u32 = 12;

const BETWEEN: &str = " · ";

impl App {
    pub(super) fn teammates(&self) -> &[RemoteWatching] {
        let status = self.browsers.status.as_ref();
        status.map_or(&[], |s| s.watching.as_slice())
    }

    /// "@deniz can type in api".
    fn does_there(&self, who: &RemoteWatching) -> String {
        let key = match who.types {
            true => "tui.marker.types",
            false => "tui.marker.watches",
        };
        let login = format!("@{}", printable(&who.login));
        let named = [
            ("login", login.as_str()),
            ("terminal", &printable(&who.alias)),
        ];
        self.texts.fmt(key, &named)
    }

    /// The sign in at most `room` columns. As long as a teammate is there it says who, also
    /// where that hides what else the row has; those left out are counted.
    pub(super) fn sign_words(&self, own: bool, room: u16) -> String {
        let sign = self.texts.get("tui.marker.sign");
        let light: String = sign.chars().take(1).collect();
        let people: Vec<String> = self
            .teammates()
            .iter()
            .map(|w| self.does_there(w))
            .collect();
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

    /// Who is there, since when and until when.
    pub(super) fn teammate_lines(&self) -> impl Iterator<Item = String> {
        self.teammates().iter().map(|who| {
            let since = lasted(&self.texts, now_ms() - who.since_ms);
            let time = printable(&who.expires_at);
            let until = self.texts.fmt("grant.until", &[("time", &time)]);
            [self.does_there(who), since, until].join(BETWEEN)
        })
    }

    fn sharing_of(who: &RemoteWatching) -> (String, String) {
        let about = format!("{} (@{})", printable(&who.alias), printable(&who.login));
        (who.grant_id.clone(), about)
    }

    /// Ends one sharing each; with only one there is nothing to tell apart.
    pub(super) fn teammate_items(&self) -> Vec<Item> {
        let alone = self.teammates().len() == 1;
        let item = |who: &RemoteWatching| {
            let (grant, about) = Self::sharing_of(who);
            let label = match alone {
                true => self.texts.get("tui.marker.end"),
                false => self.texts.fmt("tui.marker.end_one", &[("about", &about)]),
            };
            Item::new(label, Action::StopSharing { grant, about })
        };
        self.teammates().iter().map(item).collect()
    }

    /// Ends every sharing that somebody uses now.
    pub(super) fn cut_teammates(&self, effects: &mut Vec<Effect>) {
        effects.extend(self.teammates().iter().map(|who| {
            let (grant, about) = Self::sharing_of(who);
            Effect::StopSharing { grant, about }
        }));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use weavr_types::Layout;

    use crate::ipc::{RemoteConnected, RemoteStatus, RemoteWatching};
    use crate::output::now_ms;
    use crate::tui::app::{App, Effect};
    use crate::tui::testing::{press, rows, whole};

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
