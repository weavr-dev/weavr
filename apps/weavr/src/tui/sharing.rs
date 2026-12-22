//! Sharing from the interface (`policy-2` P-5): the window behind "Share…", and what teammates
//! share. The window starts at the narrowest choice and says what each wider one means before
//! anything is saved; the service and the relay decide (WR-ARC-02).

use weavr_policy::{ApprovalMode, Capability, Scope};

use super::app::{App, Effect};
use super::overlay::{Action, Item, Page};
use crate::access::consequences;
use crate::commands::printable;
use crate::grants::Held;
use crate::ipc::{Request, ShareWhat};
use crate::team::{Overview, TeamShare};

/// Offered lengths in seconds, the first one chosen; the last has no end.
const LENGTHS: &[(Option<i64>, &str)] = &[
    (Some(3600), "tui.share.hour"),
    (Some(4 * 3600), "tui.share.hours"),
    (Some(86_400), "tui.share.day"),
    (Some(7 * 86_400), "tui.share.week"),
    (None, "tui.share.no_end"),
];

/// What the open share window has chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareForm {
    /// What can be shared from where the menu was, narrowest first, with its name.
    places: Vec<(ShareWhat, String)>,
    place: usize,
    /// A teammate's login, or `None` for everyone; unset until chosen: the first teammate.
    who: Option<Option<String>>,
    length: usize,
    /// They may ask the agent, not only see the session.
    asks: bool,
    /// Questions reach the agent without the owner's yes.
    automatic: bool,
    pub busy: bool,
    pub error: Option<String>,
}

/// One choice in the share window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Place(usize),
    Who(Option<String>),
    Length(usize),
    Asks,
    Automatic,
}

impl ShareForm {
    pub fn new(places: Vec<(ShareWhat, String)>) -> ShareForm {
        ShareForm {
            places,
            place: 0,
            who: None,
            length: 0,
            asks: true,
            automatic: false,
            busy: false,
            error: None,
        }
    }

    fn choose(&mut self, choice: Choice) {
        self.error = None;
        match choice {
            Choice::Place(i) => self.place = i,
            Choice::Who(who) => self.who = Some(who),
            Choice::Length(i) => self.length = i,
            Choice::Asks => self.asks = !self.asks,
            Choice::Automatic => self.automatic = !self.automatic,
        }
    }
}

impl App {
    /// The team's id and name, and who can be shared with: each teammate, then everyone.
    fn share_with(&self) -> Option<(&str, &str, Vec<Option<String>>)> {
        let Some(Overview::Team {
            id, name, members, ..
        }) = &self.team.overview
        else {
            return None;
        };
        let me = self.team.account.as_ref().map(|(login, _)| login.as_str());
        let others = members.iter().map(|(login, _)| login);
        let others = others.filter(|l| !me.is_some_and(|me| me.eq_ignore_ascii_case(l)));
        let people = others.cloned().map(Some).chain([None]).collect();
        Some((id, name, people))
    }

    fn who_label(&self, who: Option<&str>, team: &str) -> String {
        match who {
            Some(login) => format!("@{login}"),
            None => self.texts.fmt("grant.everyone", &[("team", team)]),
        }
    }

    /// The chosen person; a teammate who left meanwhile is no longer one.
    fn chosen_who(form: &ShareForm, people: &[Option<String>]) -> Option<String> {
        let kept = form.who.clone().filter(|w| people.contains(w));
        kept.unwrap_or_else(|| people.first().cloned().flatten())
    }

    pub(super) fn open_share(
        &mut self,
        places: Vec<(ShareWhat, String)>,
        effects: &mut Vec<Effect>,
    ) {
        // Sharing needs an account; the team window is the way to one.
        if self.team.account.is_none() || self.team.lost() {
            return self.open_page(Page::Team, effects);
        }
        self.share = Some(ShareForm::new(places));
        self.open_page(Page::Share, effects);
    }

    pub(super) fn share_choose(&mut self, choice: Choice, effects: &mut Vec<Effect>) {
        let stays = matches!(choice, Choice::Asks | Choice::Automatic);
        if let Some(form) = &mut self.share {
            form.choose(choice);
        }
        if !stays {
            self.open_page(Page::Share, effects);
        }
    }

    /// Asks the service for the grant as it stands in the window.
    pub(super) fn share_now(&mut self, effects: &mut Vec<Effect>) {
        let Some((team, name, people)) = self.share_with() else {
            return;
        };
        let team = team.to_owned();
        let Some(form) = self.share.as_ref().filter(|f| !f.busy) else {
            return;
        };
        let who = Self::chosen_who(form, &people);
        let (what, place) = form.places[form.place].clone();
        let mut capabilities = vec![Capability::Discover, Capability::Status];
        if form.asks {
            capabilities.push(Capability::Ask);
        }
        let about = format!("{place} ({})", self.who_label(who.as_deref(), name));
        let request = Request::Grant {
            grantee: who,
            what,
            capabilities,
            duration_secs: LENGTHS[form.length].0,
            mode: if form.asks && form.automatic {
                ApprovalMode::AutoAccept
            } else {
                ApprovalMode::Manual
            },
            team: Some(team),
        };
        if let Some(form) = &mut self.share {
            form.busy = true;
            form.error = None;
        }
        effects.push(Effect::Share {
            request: Box::new(request),
            about,
        });
    }

    /// What came of it: the window closes, or says why not and keeps the choices.
    pub fn shared(&mut self, about: &str, result: Result<(), String>) {
        let Some(form) = &mut self.share else { return };
        form.busy = false;
        match result {
            Ok(()) => {
                self.share = None;
                if self.on_share_page() {
                    self.overlay = None;
                }
                let said = self.texts.fmt("tui.share.done", &[("about", about)]);
                self.notice = Some(super::app::Notice::Text(said));
            }
            Err(reason) => {
                form.error = Some(reason.clone());
                if !self.on_share_page() {
                    self.notice = Some(super::app::Notice::Text(reason));
                }
            }
        }
    }

    pub(super) fn share_title(&self) -> String {
        let place = self.share.as_ref().map(|f| f.places[f.place].1.clone());
        let place = place.unwrap_or_default();
        self.texts.fmt("tui.share.title", &[("name", &place)])
    }

    pub(super) fn share_lines(&self) -> Vec<String> {
        let Some(form) = &self.share else {
            return Vec::new();
        };
        let Some((_, _, people)) = self.share_with() else {
            let key = match &self.team.overview {
                Some(Overview::Choose { .. }) => "tui.team.choose",
                Some(_) => "tui.team.none",
                None => "tui.team.loading",
            };
            let line = self.team.error.clone();
            return vec![line.unwrap_or_else(|| self.texts.get(key))];
        };
        let who = Self::chosen_who(form, &people);
        let automatic = form.asks && form.automatic;
        let endless = LENGTHS[form.length].0.is_none();
        let what = &form.places[form.place].0;
        let mut lines: Vec<String> = form.error.iter().cloned().collect();
        lines.extend(consequences(
            &self.texts,
            who.is_none(),
            what,
            endless,
            automatic,
        ));
        if form.asks && !automatic {
            lines.push(self.texts.get("tui.share.asked"));
        }
        lines.push(self.texts.get("tui.share.never"));
        lines
    }

    pub(super) fn share_items(&self) -> Vec<Item> {
        let close = self.item("tui.menu.close", Action::Dismiss);
        let (Some(form), Some((_, team, people))) = (&self.share, self.share_with()) else {
            return vec![
                self.item("tui.page.team", Action::OpenPage(Page::Team)),
                close,
            ];
        };
        let row = |key: &str, value: &str, action| {
            Item::new(format!("{}: {value}", self.texts.get(key)), action)
        };
        let who = Self::chosen_who(form, &people);
        let may = self.texts.get(if form.asks {
            "tui.share.may_ask"
        } else {
            "tui.share.may_see"
        });
        let mut items = Vec::new();
        if form.places.len() > 1 {
            let place = &form.places[form.place].1;
            let action = Action::OpenPage(Page::SharePlace);
            items.push(row("tui.share.what", place, action));
        }
        items.push(row(
            "tui.share.who",
            &self.who_label(who.as_deref(), team),
            Action::OpenPage(Page::ShareWho),
        ));
        let length = self.texts.get(LENGTHS[form.length].1);
        let action = Action::OpenPage(Page::ShareLength);
        items.push(row("tui.share.length", &length, action));
        items.push(row("tui.share.may", &may, Action::Choose(Choice::Asks)));
        if form.asks {
            let accept = self.texts.get(if form.automatic {
                "tui.share.accept_auto"
            } else {
                "tui.share.accept_ask"
            });
            let action = Action::Choose(Choice::Automatic);
            items.push(row("tui.share.accept", &accept, action));
        }
        items.push(self.item(
            if form.busy {
                "tui.share.busy"
            } else {
                "tui.share.now"
            },
            Action::ShareNow,
        ));
        items.push(close);
        items
    }

    /// The lists behind the window's rows; choosing goes back to the window.
    pub(super) fn share_choices(&self, page: Page) -> Vec<Item> {
        let Some(form) = &self.share else {
            return Vec::new();
        };
        let item = |label: String, choice, marked| Item {
            label,
            action: Action::Choose(choice),
            marked,
        };
        match page {
            Page::SharePlace => (form.places.iter().enumerate())
                .map(|(i, (_, name))| item(name.clone(), Choice::Place(i), i == form.place))
                .collect(),
            Page::ShareLength => (LENGTHS.iter().enumerate())
                .map(|(i, (_, key))| item(self.texts.get(key), Choice::Length(i), i == form.length))
                .collect(),
            _ => {
                let Some((_, team, people)) = self.share_with() else {
                    return Vec::new();
                };
                let chosen = Self::chosen_who(form, &people);
                people
                    .iter()
                    .map(|who| {
                        let label = self.who_label(who.as_deref(), team);
                        item(label, Choice::Who(who.clone()), *who == chosen)
                    })
                    .collect()
            }
        }
    }

    /// With whom a grant is, and what it is for.
    pub(super) fn grant_words(&self, g: &Held) -> (String, String) {
        let login = g.grantee.as_deref().map(printable);
        let who = self.who_label(login.as_deref(), &printable(&g.team));
        let name = printable(&g.session_alias);
        let place = match g.scope() {
            Some(Scope::Workspace(_)) => self.texts.fmt("grant.workspace", &[("name", &name)]),
            Some(Scope::Device) => self.texts.get("grant.device"),
            _ => name,
        };
        (who, place)
    }

    /// A teammate's shared session in the left column and in the full list.
    pub fn team_share_label(share: &TeamShare) -> String {
        let sign = match share.state.as_str() {
            "busy" => "… ",
            "blocked" => "! ",
            "offline" => "○ ",
            _ => "● ",
        };
        format!("{sign}@{}/{}", share.owner, share.alias)
    }

    /// Everything shared in the team: what others share with this person, then the own shares.
    pub(super) fn team_shares_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mine = self.shares.all();
        if !mine.is_empty() {
            lines.push(self.texts.get("tui.shares.mine"));
        }
        for g in mine {
            let (who, place) = self.grant_words(g);
            lines.push(format!("  {place} → {who}"));
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(self.texts.get(if self.team_shares.is_empty() {
            "team.sessions_none"
        } else {
            "tui.shares.copy"
        }));
        lines
    }

    pub(super) fn team_shares_items(&self) -> Vec<Item> {
        let shares = self.team_shares.iter().map(|s| {
            let state = self.texts.get(&format!("session_state.{}", s.state));
            let label = format!("{} · {state} · {}", Self::team_share_label(s), s.device);
            Item::new(label, Action::Copy(ask_command(s)))
        });
        let close = self.item("tui.menu.close", Action::Dismiss);
        shares.chain([close]).collect()
    }
}

/// The command that asks a shared session's agent; the question is left to type.
pub fn ask_command(share: &TeamShare) -> String {
    let target = format!("@{}/{}", share.owner, share.alias);
    if target.contains(char::is_whitespace) {
        format!("weavr ask \"{target}\" ")
    } else {
        format!("weavr ask {target} ")
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use ratatui::layout::Rect;
    use weavr_session::Layout;

    use super::*;
    use crate::tui::overlay::Overlay;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 30,
    };

    fn app() -> App {
        let mut app = App::new("C:/proje".into(), Layout::new(None), Vec::new());
        app.team.account = Some(("deniz".into(), "https://ornek.test".into()));
        let member = |login: &str| (login.to_owned(), "member".to_owned());
        app.team.overview = Some(Overview::Team {
            id: "team_1".into(),
            name: "Ödeme".into(),
            invites: true,
            members: vec![member("Deniz"), member("elif"), member("can")],
            others: Vec::new(),
        });
        app
    }

    fn places() -> Vec<(ShareWhat, String)> {
        vec![
            (ShareWhat::Session("ses_1".into()), "api".into()),
            (
                ShareWhat::Workspace("C:/proje".into()),
                "workspace proje".into(),
            ),
            (ShareWhat::Device, "everything on this computer".into()),
        ]
    }

    fn window(app: &App) -> (Vec<String>, Vec<String>) {
        let Some(Overlay::Panel(p)) = &app.overlay else {
            panic!("no window")
        };
        (
            p.lines.clone(),
            p.items.iter().map(|i| i.label.clone()).collect(),
        )
    }

    fn act(app: &mut App, action: Action) -> Vec<Effect> {
        let mut effects = Vec::new();
        app.run(action, AREA, &mut effects);
        effects
    }

    #[test]
    fn sharing_starts_narrow_and_says_what_each_wider_choice_means() {
        let mut app = app();
        act(&mut app, Action::OpenShare(places()));
        let (lines, items) = window(&app);
        for row in [
            "What: api",
            "With: @elif",
            "For: 1 hour",
            "May: see it and ask its agent",
            "Questions: ask me each time",
        ] {
            assert!(items.contains(&row.to_owned()), "{row}: {items:?}");
        }
        let all = lines.join("\n");
        assert!(!all.contains("later") && !all.contains("No end"), "{all}");

        act(&mut app, Action::OpenPage(Page::ShareWho));
        let (_, people) = window(&app);
        assert_eq!(people[..3], ["@elif", "@can", "everyone on Ödeme"]);
        act(&mut app, Action::Choose(Choice::Who(None)));
        act(&mut app, Action::Choose(Choice::Place(1)));
        act(&mut app, Action::Choose(Choice::Length(4)));
        act(&mut app, Action::Choose(Choice::Automatic));
        let (lines, items) = window(&app);
        let all = lines.join("\n");
        for said in [
            "ones you open later",
            "joins the team later",
            "No end",
            "without asking you",
        ] {
            assert!(all.contains(said), "{said}: {all}");
        }
        assert!(items.contains(&"With: everyone on Ödeme".to_owned()));

        let effects = act(&mut app, Action::ShareNow);
        let [Effect::Share { request, .. }] = &effects[..] else {
            panic!("{effects:?}")
        };
        assert_eq!(
            **request,
            Request::Grant {
                grantee: None,
                what: ShareWhat::Workspace("C:/proje".into()),
                capabilities: vec![Capability::Discover, Capability::Status, Capability::Ask],
                duration_secs: None,
                mode: ApprovalMode::AutoAccept,
                team: Some("team_1".into()),
            }
        );
        assert!(
            act(&mut app, Action::ShareNow).is_empty(),
            "a second click does not share twice"
        );
        app.shared("x", Err("The server is away.".into()));
        app.refresh_page();
        assert_eq!(window(&app).0[0], "The server is away.");
        app.shared("x", Ok(()));
        assert!(app.overlay.is_none());
    }

    #[test]
    fn seeing_only_never_carries_automatic_acceptance_along() {
        let mut app = app();
        act(&mut app, Action::OpenShare(places()));
        act(&mut app, Action::Choose(Choice::Automatic));
        act(&mut app, Action::Choose(Choice::Asks));
        let (lines, items) = window(&app);
        assert!(!items.iter().any(|i| i.starts_with("Questions")));
        assert!(!lines.join(" ").contains("without asking you"));
        let effects = act(&mut app, Action::ShareNow);
        let [Effect::Share { request, .. }] = &effects[..] else {
            panic!("{effects:?}")
        };
        let Request::Grant {
            mode, capabilities, ..
        } = &**request
        else {
            panic!("not a grant")
        };
        assert_eq!(*mode, ApprovalMode::Manual);
        assert!(!capabilities.contains(&Capability::Ask));
    }

    #[test]
    fn a_teammate_who_left_is_not_shared_with() {
        let mut app = app();
        act(&mut app, Action::OpenShare(places()));
        act(&mut app, Action::Choose(Choice::Who(Some("can".into()))));
        if let Some(Overview::Team { members, .. }) = &mut app.team.overview {
            members.retain(|(l, _)| l != "can");
        }
        app.refresh_page();
        assert!(window(&app).1.contains(&"With: @elif".to_owned()));
    }

    #[test]
    fn without_an_account_sharing_leads_to_the_team_window() {
        let mut app = app();
        app.team.account = None;
        act(&mut app, Action::OpenShare(places()));
        let Some(Overlay::Panel(p)) = &app.overlay else {
            panic!("no window")
        };
        assert_eq!(p.page, Some(Page::Team));
        assert!(app.share.is_none());
    }

    #[test]
    fn a_shared_session_is_copied_as_a_command() {
        let share = |alias: &str| TeamShare {
            owner: "elif".into(),
            alias: alias.into(),
            device: "EV".into(),
            state: "idle".into(),
        };
        assert_eq!(ask_command(&share("api")), "weavr ask @elif/api ");
        assert_eq!(ask_command(&share("ön yüz")), "weavr ask \"@elif/ön yüz\" ");
        assert_eq!(App::team_share_label(&share("api")), "● @elif/api");
    }
}
