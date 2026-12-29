//! The accounts of this computer in the team window (`identity-3`): which one is active, going on
//! with another one, adding one and taking one away.

use super::app::{App, Effect};
use super::overlay::{Action, Item, Overlay, Page, Panel};
use crate::accounts::called;
use crate::commands::printable;
use crate::ipc::AccountView;

/// A switch that waits for its person, because something live would end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waits {
    pub to: AccountView,
    /// What would end.
    pub ends: Vec<String>,
}

impl App {
    /// Those that are not in use now.
    fn kept(&self) -> impl Iterator<Item = &AccountView> {
        self.team.accounts.iter().filter(|a| !a.active)
    }

    /// Its login, with the server where that is not the same for all.
    fn shown(&self, account: &AccountView) -> String {
        let elsewhere = |other: &AccountView| other.server != account.server;
        match self.team.accounts.iter().any(elsewhere) {
            true => format!("{} · {}", called(account), printable(&account.server)),
            false => called(account),
        }
    }

    /// The line that names the account in use; it says so where others are here too.
    pub(super) fn active_line(&self, login: &str, server: &str) -> String {
        let line = format!("@{login} · {server}");
        match self.kept().next() {
            Some(_) => format!("{line} · {}", self.texts.get("accounts.active")),
            None => line,
        }
    }

    /// What a switch does, before it; or what is going on.
    pub(super) fn switching_lines(&self) -> Vec<String> {
        let line = match &self.team.at_work {
            Some(at_work) => at_work.clone(),
            None if self.kept().next().is_some() => self.texts.get("tui.accounts.about"),
            None => return Vec::new(),
        };
        vec![String::new(), line]
    }

    /// Going on with a kept account, adding one while one is active, and taking one away.
    pub(super) fn switching_items(&self, adds: bool) -> Vec<Item> {
        // One at a time.
        if self.team.at_work.is_some() {
            return Vec::new();
        }
        let row = |key: &str, account: &AccountView, action: Action| {
            let shown = self.shown(account);
            Item::new(self.texts.fmt(key, &[("account", &shown)]), action)
        };
        let switch = self.kept().map(|a| {
            let key = match a.login_needed {
                true => "tui.accounts.log_in",
                false => "tui.accounts.switch",
            };
            row(key, a, Action::UseAccount(a.clone()))
        });
        let add = adds.then(|| self.item("tui.accounts.add", Action::AddAccount));
        let remove = self.kept().map(|a| {
            row(
                "tui.accounts.remove",
                a,
                Action::AskRemoveAccount(a.clone()),
            )
        });
        switch.chain(add).chain(remove).collect()
    }

    pub(super) fn account_action(&mut self, action: Action, effects: &mut Vec<Effect>) {
        match action {
            Action::AddAccount => {
                if let Some((_, server)) = self.team.account.clone() {
                    effects.push(Effect::AddAccount { server });
                }
            }
            Action::UseAccount(account) => self.switch_to(account, false, effects),
            Action::EndLiveAndUse(account) => self.switch_to(account, true, effects),
            Action::AskRemoveAccount(account) => {
                let login = printable(&account.login);
                self.overlay = Some(Overlay::Panel(Panel {
                    title: self.texts.get("tui.accounts.remove_title"),
                    lines: vec![
                        self.texts
                            .fmt("tui.accounts.ask_remove", &[("login", &login)]),
                    ],
                    items: vec![
                        self.item("tui.accounts.keep", Action::OpenPage(Page::Team)),
                        self.item("tui.accounts.remove_now", Action::RemoveAccount(account)),
                    ],
                    ..Panel::default()
                }));
            }
            Action::RemoveAccount(account) => {
                self.begins("tui.accounts.removing", &account);
                effects.push(Effect::RemoveAccount { account });
                self.open_page(Page::Team, effects);
            }
            _ => {}
        }
    }

    fn switch_to(&mut self, account: AccountView, end_live: bool, effects: &mut Vec<Effect>) {
        if self.team.at_work.is_some() {
            return;
        }
        self.begins("tui.accounts.asking", &account);
        effects.push(Effect::UseAccount { account, end_live });
        self.open_page(Page::Team, effects);
    }

    fn begins(&mut self, key: &str, account: &AccountView) {
        let login = printable(&account.login);
        self.team.at_work = Some(self.texts.fmt(key, &[("login", &login)]));
        (self.team.note, self.team.error, self.team.waits) = (None, None, None);
    }

    /// Something live would end: asks in the team window, or says so if that is closed by now.
    pub(super) fn switch_waits(&mut self, waits: Waits) {
        let login = printable(&waits.to.login);
        self.team.waits = Some(waits);
        if matches!(self.page(), Some((Page::Team, _))) {
            self.open_page(Page::EndLive, &mut Vec::new());
        } else {
            self.tell(self.texts.fmt("tui.accounts.waits", &[("login", &login)]));
        }
    }

    pub(super) fn end_live_lines(&self) -> Vec<String> {
        let Some(waits) = &self.team.waits else {
            return Vec::new();
        };
        let login = printable(&waits.to.login);
        let ends = waits.ends.iter().map(|one| format!("  {one}"));
        std::iter::once(self.texts.fmt("accounts.ends", &[("login", &login)]))
            .chain(ends)
            .collect()
    }

    pub(super) fn end_live_items(&self) -> Vec<Item> {
        let stay = self.item("tui.accounts.stay", Action::OpenPage(Page::Team));
        let go = self.team.waits.as_ref().map(|waits| {
            let action = Action::EndLiveAndUse(waits.to.clone());
            self.item("tui.accounts.end_and_switch", action)
        });
        std::iter::once(stay).chain(go).collect()
    }

    /// The same for what went wrong; it stays longer.
    pub(super) fn failed_in_team(&mut self, text: String) {
        if matches!(self.page(), Some((Page::Team, _))) {
            self.team.error = Some(text);
        } else {
            self.say_failed(text);
        }
    }

    /// Says what came of it: in the team window, or over the panes if that is closed.
    pub(super) fn say_in_team(&mut self, text: String) {
        if matches!(self.page(), Some((Page::Team, _))) {
            self.team.note = Some(text);
        } else {
            self.say(text);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use ratatui::layout::Rect;
    use weavr_types::Layout;

    use super::super::panels::Login;
    use super::*;
    use crate::messages::{LANGUAGES, Messages};

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 30,
    };

    fn account(login: &str) -> AccountView {
        AccountView {
            id: format!("id-{login}"),
            login: login.into(),
            server: "https://ornek.test".into(),
            active: login == "elif",
            login_needed: login == "can",
        }
    }

    /// elif is active; deniz is kept, and can, who needs a login.
    fn app(language: &str) -> App {
        let mut app = App::new("C:/proje".into(), Layout::new(None), Vec::new());
        app.speak(Messages::for_language(language));
        app.team.account = Some(("elif".into(), "https://ornek.test".into()));
        app.team.accounts = ["elif", "deniz", "can"].map(account).to_vec();
        app.open_page(Page::Team, &mut Vec::new());
        app
    }

    fn window(app: &App) -> &Panel {
        match &app.overlay {
            Some(Overlay::Panel(panel)) => panel,
            other => panic!("{other:?}"),
        }
    }

    fn row<'a>(app: &'a App, action: &Action) -> &'a Item {
        let mut rows = window(app).items.iter();
        rows.find(|i| i.action == *action)
            .unwrap_or_else(|| panic!("no {action:?}"))
    }

    fn asks(effects: &[Effect]) -> Vec<&Effect> {
        let of_team = |e: &&Effect| matches!(e, Effect::LoadTeam | Effect::LoadAccounts);
        effects.iter().filter(|e| !of_team(e)).collect()
    }

    /// AC-16, AC-5.
    #[test]
    fn ac_16_the_team_window_lists_the_accounts_and_switches() {
        for (language, _) in LANGUAGES {
            let mut app = app(language);
            let said = window(&app).lines.join("\n");
            let active = app.texts.get("accounts.active");
            let mut lines = said.lines();
            assert!(lines.any(|l| l.contains("@elif") && l.ends_with(&active)));
            assert!(
                said.contains(&app.texts.get("tui.accounts.about")),
                "{said}"
            );
            let deniz = Action::UseAccount(account("deniz"));
            assert!(row(&app, &deniz).label.contains("@deniz"));
            let can = row(&app, &Action::UseAccount(account("can")));
            assert_eq!(
                can.label,
                app.texts.fmt("tui.accounts.log_in", &[("account", "@can")])
            );
            row(&app, &Action::AddAccount);

            // One choice, and nothing is asked before.
            let mut effects = Vec::new();
            app.run(deniz.clone(), AREA, &mut effects);
            let use_deniz = |end_live| Effect::UseAccount {
                account: account("deniz"),
                end_live,
            };
            assert_eq!(asks(&effects), [&use_deniz(false)]);
            assert!(window(&app).lines.iter().any(|l| l.contains("@deniz")));
            // A second press does nothing, wherever it comes from.
            assert!(!window(&app).items.iter().any(|i| i.action == deniz));
            let mut again = Vec::new();
            app.act(deniz, AREA, &mut again);
            assert!(asks(&again).is_empty());

            app.team.at_work = None;
            let ends = vec!["Firefox".to_owned()];
            let to = account("deniz");
            app.switch_waits(Waits { to, ends });
            assert!(window(&app).lines.iter().any(|l| l.contains("Firefox")));
            assert_eq!(window(&app).selected, 0);
            assert_eq!(window(&app).items[0].action, Action::OpenPage(Page::Team));
            let mut effects = Vec::new();
            app.run(window(&app).items[1].action.clone(), AREA, &mut effects);
            assert_eq!(asks(&effects), [&use_deniz(true)]);
        }
    }

    /// A-8: who logged out still finds the accounts that are kept.
    #[test]
    fn ac_9_in_local_use_the_kept_accounts_are_offered() {
        let mut app = app("en");
        app.team.account = None;
        app.team.accounts.remove(0);
        app.refresh_page();
        row(&app, &Action::Connect);
        row(&app, &Action::UseAccount(account("deniz")));
        let adds = |i: &Item| i.action == Action::AddAccount;
        assert!(!window(&app).items.iter().any(adds), "connecting does it");
    }

    /// A-11: inside a session, and from an older service, no list comes.
    #[test]
    fn ac_11_without_a_list_only_the_active_account_is_shown() {
        let mut app = app("en");
        app.team.accounts.clear();
        app.refresh_page();
        let said = window(&app).lines.join("\n");
        assert!(said.contains("@elif · https://ornek.test"), "{said}");
        assert!(!said.contains(&app.texts.get("tui.accounts.about")));
        let of_kept = |i: &Item| {
            let action = &i.action;
            matches!(action, Action::UseAccount(_) | Action::AskRemoveAccount(_))
        };
        assert!(!window(&app).items.iter().any(of_kept));
    }

    /// A-9: with a question before it.
    #[test]
    fn ac_16_an_account_is_removed_after_a_question() {
        let mut app = app("en");
        let mut effects = Vec::new();
        app.run(
            Action::AskRemoveAccount(account("deniz")),
            AREA,
            &mut effects,
        );
        assert!(asks(&effects).is_empty());
        assert!(window(&app).lines[0].contains("@deniz"));
        assert_eq!(window(&app).items[0].action, Action::OpenPage(Page::Team));
        app.run(window(&app).items[1].action.clone(), AREA, &mut effects);
        let account = account("deniz");
        assert_eq!(asks(&effects), [&Effect::RemoveAccount { account }]);
    }

    /// The window was closed while the relay was asked: no window opens over somebody's typing.
    #[test]
    fn what_came_of_a_switch_is_said_where_the_person_is() {
        let mut app = app("en");
        app.overlay = None;
        let to = account("deniz");
        app.switch_waits(Waits {
            to,
            ends: Vec::new(),
        });
        assert!(app.overlay.is_none());
        app.say_in_team("You are @deniz now.".into());
        assert_eq!(app.team.note, None);
    }

    #[test]
    fn the_server_is_named_where_there_are_several() {
        let mut app = app("en");
        app.team.accounts[1].server = "https://baska.test".into();
        app.refresh_page();
        let other = Action::UseAccount(app.team.accounts[1].clone());
        assert!(row(&app, &other).label.contains("https://baska.test"));
    }

    /// `identity-2`, the browser may be logged in at GitHub with the same account.
    #[test]
    fn while_the_other_account_is_waited_for_the_window_says_what_to_do() {
        let mut app = app("en");
        app.team.login = Some(Login::Waiting {
            url: "https://github.com/login/device".into(),
            code: "AB-12".into(),
        });
        app.refresh_page();
        let said = window(&app).lines.join(" ");
        for word in ["AB-12", "@elif", "Switch account", "Add account"] {
            assert!(said.contains(word), "{word}: {said}");
        }
        app.team.account = None;
        app.refresh_page();
        let said = window(&app).lines.join(" ");
        assert!(!said.contains("Switch account"), "a first login");
    }
}
