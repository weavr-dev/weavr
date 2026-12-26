//! The open agents of all workspaces with the work they started, in a window, and the way to a
//! terminal's pane.

use weavr_types::{Child, Kind};
use weavr_types::{SessionId, workspace_key};

use super::app::{App, Effect};
use super::overlay::{Action, Item, Overlay, Panel};
use super::watch::{Mark, Seen, with_rows};

/// What stands before the work at `index` of `count`.
pub(super) fn branch(index: usize, count: usize) -> &'static str {
    if index + 1 < count {
        "├─"
    } else {
        "└─"
    }
}

fn sign(agent: &Seen) -> char {
    agent.mark.map_or('·', Mark::symbol)
}

impl App {
    /// A command or a subagent, told apart by the sign too: `$ …` or `» …`.
    pub(super) fn child_label(&self, child: &Child) -> String {
        let (sign, kind) = match child.kind {
            Kind::Shell => ('$', "shell"),
            Kind::Monitor => ('$', "monitor"),
            Kind::Task => ('$', "task"),
            Kind::Subagent => ('»', "subagent"),
        };
        let name = child.name.clone();
        let name = name.unwrap_or_else(|| self.texts.get(&format!("tui.child.{kind}")));
        format!("{sign} {name}")
    }

    /// The name of the workspace the agent is in.
    pub(super) fn agent_place(&self, agent: &Seen) -> Option<String> {
        let same = |p: &std::path::Path| workspace_key(p) == agent.workspace;
        let place = self.workspaces().iter().position(|w| same(&w.path));
        let folder = || Some(agent.folder.file_name()?.to_string_lossy().into_owned());
        place.map(|i| self.workspace_name(i)).or_else(folder)
    }

    /// Every open agent with all its work, for the keyboard and for lists too long for the
    /// column.
    pub(super) fn agent_list(&self) -> Overlay {
        let mut items = Vec::new();
        let agents = self.agents.agents();
        for agent in &agents {
            let Ok(id) = SessionId::parse(&agent.session) else {
                continue;
            };
            let state = agent.mark.map_or("tui.stage.idle", Mark::key);
            let mut about = vec![
                self.full_name(&id, &agent.alias),
                agent.agent.clone(),
                self.texts.get(state),
            ];
            about.extend(self.agent_place(agent));
            let show = || Action::GoTo(id.clone());
            let label = format!("{} {}", sign(agent), about.join(" · "));
            items.push(Item::new(label, show()));
            let work = with_rows(&agent.children, |id| agents.iter().any(|a| a.session == id));
            for (i, child) in work.iter().enumerate() {
                let branch = branch(i, work.len());
                let mut label = format!("{branch} {}", self.child_label(child));
                if let Some(doing) = &child.doing {
                    label = format!("{label} · {doing}");
                }
                items.push(Item::new(label, Action::LookAt(id.clone(), child.clone())));
            }
        }
        let mut lines = Vec::new();
        if items.is_empty() {
            lines.push(self.texts.get("tui.agents.none"));
            items.push(self.item("tui.menu.ok", Action::Dismiss));
        }
        Overlay::Panel(Panel {
            title: self.labels.agents.clone(),
            lines,
            items,
            ..Panel::default()
        })
    }

    /// Goes on to the agent whose workspace was just opened.
    pub fn arrive(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        if let Some(id) = self.going_to.take() {
            self.show_here(&id, &mut effects);
        }
        effects
    }

    /// Focuses the session's pane in the open workspace, or gives it one; `false` when it is
    /// not of this workspace.
    pub(super) fn show_here(&mut self, id: &SessionId, effects: &mut Vec<Effect>) -> bool {
        if let Some((tab, pane)) = self.pane_of(id) {
            if tab != self.layout.active_tab {
                self.layout.active_tab = tab;
                effects.push(Effect::SaveLayout);
            }
            self.focus(pane);
            return true;
        }
        let hidden = self.hidden_sessions().contains(id);
        if hidden {
            self.bring_back(id.clone(), effects);
        }
        hidden || self.show_failed(id, effects)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use crate::tui::hits::Target;
    use crate::tui::testing::sid;
    use std::path::PathBuf;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Rect;
    use ratatui::style::Modifier;
    use weavr_types::{Child, Kind, Stage};
    use weavr_types::{Layout, SplitDir, workspace_key};

    use super::super::app::Workspace;
    use super::super::keys::{MouseButton, MouseEvent, MouseKind};
    use super::super::watch::Sample;
    use super::*;

    const HERE: &str = "C:/proje/arayüz";
    const THERE: &str = "C:/proje/sunucu";

    fn child(kind: Kind, name: &str) -> Child {
        Child::new(kind, (!name.is_empty()).then(|| name.to_owned()))
    }

    fn sample(session: char, folder: &str, alias: &str, agent: &str, stage: Stage) -> Sample {
        Sample {
            session: sid(session).to_string(),
            workspace: workspace_key(&PathBuf::from(folder)),
            folder: folder.into(),
            alias: alias.into(),
            agent: agent.into(),
            stage: Some(stage),
            background: Some(Vec::new()),
        }
    }

    /// Two workspaces: here `api` in the first tab and `web` in the second, there `test`.
    fn app() -> App {
        let mut app = App::new(HERE.into(), Layout::new(Some(sid('a'))), Vec::new());
        app.add_session(sid('a'), "api".into(), 70, 20);
        let pane = app.layout.new_tab("2");
        app.assign(pane, sid('b'), "web".into(), 70, 20);
        app.layout.active_tab = 0;
        app.set_workspaces(vec![Workspace {
            path: THERE.into(),
            title: None,
            place: None,
        }]);
        let mut api = sample('a', HERE, "api", "Claude Code", Stage::Idle);
        api.background = Some(vec![
            child(Kind::Shell, "Derleme izle"),
            child(Kind::Subagent, "Kod oku"),
            child(Kind::Task, ""),
        ]);
        let web = sample('b', HERE, "web", "OpenCode", Stage::Thinking);
        let test = sample('c', THERE, "test", "Antigravity", Stage::Waiting);
        app.agents.observe(vec![api, web, test]);
        app
    }

    fn area(height: u16) -> Rect {
        Rect::new(0, 0, 100, height)
    }

    fn sidebar(app: &App, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal
            .draw(|f| super::super::view::render(app, f))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let row = |y| (0..22).map(|x| buffer[(x, y)].symbol()).collect();
        (0..height - 1).map(row).collect()
    }

    fn click(app: &mut App, wanted: Target) -> Vec<Effect> {
        let targets = app.targets(area(24));
        let place = targets.iter().find(|(_, t)| *t == wanted);
        let (rect, _) = place.unwrap_or_else(|| panic!("no {wanted:?} in {targets:?}"));
        let event = MouseEvent {
            kind: MouseKind::Press(MouseButton::Left),
            col: rect.x + 1,
            row: rect.y,
            mods: 0,
        };
        app.on_mouse(event, area(24))
    }

    #[test]
    fn the_column_shows_the_agents_and_their_work_as_a_tree() {
        let app = app();
        let rows = sidebar(&app, 24);
        assert_eq!(
            rows[2..11],
            [
                "▼ arayüz              ",
                "  › api       bg work ",
                "    ├─ $ Derleme izle ",
                "    ├─ » Kod oku      ",
                "    └─ $ background … ",
                "    web       working ",
                "                      ",
                "▼ sunucu              ",
                "    test      waiting ",
            ]
        );
    }

    #[test]
    fn a_low_window_keeps_everything_else_and_says_how_many_more() {
        let mut app = app();
        let rows = sidebar(&app, 10);
        assert!(
            rows.contains(&"  › api +3    bg work ".to_owned()),
            "{rows:#?}"
        );
        for kept in ["arayüz", "sunucu", "[+ Workspace]"] {
            assert!(
                rows.iter().any(|r| r.contains(kept)),
                "no {kept}: {rows:#?}"
            );
        }
        let long = "çok-uzun-bir-terminal-adı";
        let many = (0..9).map(|i| {
            let id = char::from_digit(i, 10).unwrap();
            sample(id, HERE, &format!("{long}-{i}"), "Claude Code", Stage::Idle)
        });
        app.agents.observe(many.collect());
        let rows = sidebar(&app, 12);
        assert!(
            rows.contains(&"    çok-uzun-bir-ter… ".to_owned()),
            "{rows:#?}"
        );
        let more = rows.iter().find(|r| r.starts_with("    … +")).unwrap();
        let shown = rows.iter().filter(|r| r.contains("çok-uzun")).count();
        assert_eq!(more.trim(), format!("… +{}", 9 - shown), "{rows:#?}");
    }

    #[test]
    fn a_click_goes_to_the_agents_tab_and_pane() {
        let mut app = app();
        let split = app.focused_pane().unwrap();
        let other = app.layout.split(split, SplitDir::SideBySide).unwrap();
        app.focus(other);
        // Its work leads to it too.
        assert_eq!(click(&mut app, Target::Work(0, 1)), []);
        assert_eq!(app.focused_pane(), Some(split));
        assert_eq!(click(&mut app, Target::Terminal(1)), [Effect::SaveLayout]);
        assert_eq!(app.layout.active_tab, 1);
        assert_eq!(app.session_in(app.focused_pane().unwrap()), Some(&sid('b')));
    }

    /// `adapter-11` AC-1: in the column and in the list.
    #[test]
    fn a_click_on_work_that_can_be_looked_into_opens_its_window() {
        let mut app = app();
        let mut api = sample('a', HERE, "api", "Claude Code", Stage::Idle);
        let id = Some("b1".to_owned());
        api.background = Some(vec![Child {
            id,
            ..child(Kind::Shell, "Build")
        }]);
        app.agents.observe(vec![api]);
        let asks = [Effect::LookAt { id: "b1".into() }];
        assert_eq!(click(&mut app, Target::Work(0, 0)), asks);
        assert!(app.looked_at().is_some());
        app.overlay = None;
        app.on_keys(b"\x02a", area(24));
        assert_eq!(app.on_keys(b"\x1b[B\r", area(24)), asks);
    }

    /// `adapter-11` AC-9.
    #[test]
    fn a_subagent_says_beside_its_title_what_it_does_now() {
        let mut app = app();
        let works = |name: &str, doing: &str| Child {
            id: Some("a1".to_owned()),
            doing: Some(doing.to_owned()),
            ..child(Kind::Subagent, name)
        };
        let mut api = sample('a', HERE, "api", "Claude Code", Stage::Idle);
        api.background = Some(vec![
            works("Check the first part", "Run the tests of the cart"),
            works("Check the second part", "Read: cart.rs"),
            // In the narrow column 5 columns are left beside this one, and 4 beside the next.
            works("Basket", "Read: cart.rs"),
            works("Kod oku", "Read: cart.rs"),
            works("Check the third part", "Bash"),
            child(Kind::Subagent, "Check the last part"),
        ]);
        app.agents.observe(vec![api]);
        let column = |total: u16, wide: usize| -> Vec<String> {
            let rows = crate::tui::testing::rows(&app, (total, 30));
            let work = rows.iter().skip(4).take(6);
            work.map(|r| r.chars().take(wide).collect()).collect()
        };
        assert_eq!(
            column(120, 27),
            [
                "    ├─ » Check the f… Run …",
                "    ├─ » Check the s… Read…",
                "    ├─ » Basket Read: cart…",
                "    ├─ » Kod oku Read: car…",
                "    ├─ » Check the th… Bash",
                "    └─ » Check the last pa…",
            ]
        );
        assert_eq!(
            column(100, 21),
            [
                "    ├─ » Check the f…",
                "    ├─ » Check the s…",
                "    ├─ » Basket Read…",
                "    ├─ » Kod oku     ",
                "    ├─ » Check the t…",
                "    └─ » Check the l…",
            ]
        );
        // Quieter than the title.
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        let draw = |f: &mut ratatui::Frame<'_>| super::super::view::render(&app, f);
        terminal.draw(draw).unwrap();
        let buffer = terminal.backend().buffer();
        let quiet = |x: u16| buffer[(x, 6)].modifier.contains(Modifier::DIM);
        assert_eq!(
            (buffer[(9, 6)].symbol(), buffer[(16, 6)].symbol()),
            ("B", "R")
        );
        assert_eq!((quiet(9), quiet(16)), (false, true));
        // Where there is room both are whole, and the window of the work has the title alone.
        app.on_keys(b"\x02a", area(24));
        let Some(Overlay::Panel(panel)) = &app.overlay else {
            panic!("no list")
        };
        let listed = &panel.items[1].label;
        assert_eq!(
            listed,
            "├─ » Check the first part · Run the tests of the cart"
        );
        app.on_keys(b"\x1b[B\r", area(24));
        assert_eq!(app.work_window().title, "» Check the first part · running");
    }

    /// `session-10` AC-9: `web` is a helper of `api`, which waits for it with a command.
    #[test]
    fn a_command_that_waits_for_a_listed_helper_has_no_row_of_its_own() {
        let mut app = app();
        let build = Child {
            id: Some("b2".to_owned()),
            ..child(Kind::Shell, "Build")
        };
        let waits = |session: char| Child {
            waits_for: Some(sid(session).to_string()),
            ..child(Kind::Shell, "Wait")
        };
        let works = |app: &mut App, background: Vec<Child>, helper: bool| {
            let api = Sample {
                background: Some(background),
                ..sample('a', HERE, "api", "Claude Code", Stage::Idle)
            };
            let web = sample('b', HERE, "web", "OpenCode", Stage::Thinking);
            let both = [api, web].into_iter().take(1 + usize::from(helper));
            assert_eq!(app.agents.observe(both.collect()), []);
        };
        works(&mut app, vec![waits('b')], true);
        let rows = sidebar(&app, 24);
        assert_eq!(
            rows[3..5],
            ["  › api       bg work ", "    web       working "],
            "it is still busy: {rows:#?}"
        );
        // The row after it is still the one that a click opens.
        works(&mut app, vec![waits('b'), build], true);
        let rows = sidebar(&app, 24);
        assert_eq!(rows[4], "    └─ $ Build        ", "{rows:#?}");
        let asks = [Effect::LookAt { id: "b2".into() }];
        assert_eq!(click(&mut app, Target::Work(0, 0)), asks);
        app.overlay = None;
        app.on_keys(b"\x02a", area(24));
        let labels = |app: &App| match &app.overlay {
            Some(Overlay::Panel(panel)) => {
                let labels = panel.items.iter().map(|i| i.label.clone());
                labels.collect::<Vec<String>>()
            }
            _ => panic!("no list"),
        };
        assert_eq!(labels(&app)[1], "└─ $ Build");
        assert_eq!(labels(&app).len(), 3);
        // A helper that is no agent has no row in that window, so there the command has one.
        app.overlay = None;
        works(&mut app, vec![waits('b')], false);
        assert_eq!(sidebar(&app, 24)[4], "    web               ");
        app.on_keys(b"\x02a", area(24));
        assert_eq!(labels(&app)[1], "└─ $ Wait");
        // One that is listed nowhere hides nothing.
        app.overlay = None;
        works(&mut app, vec![waits('e')], true);
        assert_eq!(sidebar(&app, 24)[4], "    └─ $ Wait         ");
    }

    #[test]
    fn a_click_on_an_agent_no_pane_shows_brings_it_back() {
        let mut app = app();
        app.layout.close_tab(1);
        assert_eq!(app.hidden_sessions(), [sid('b')]);
        assert!(click(&mut app, Target::Terminal(1)).contains(&Effect::SaveLayout));
        assert_eq!(app.session_in(app.focused_pane().unwrap()), Some(&sid('b')));
    }

    #[test]
    fn a_click_on_an_agent_elsewhere_opens_its_workspace_and_then_its_pane() {
        let mut app = app();
        let effects = click(&mut app, Target::Terminal(2));
        assert_eq!(effects, [Effect::OpenWorkspace { path: THERE.into() }]);
        let mut layout = Layout::new(Some(sid('d')));
        let pane = layout.new_tab("2");
        layout.assign(pane, sid('c'));
        layout.active_tab = 0;
        app.switch(THERE.into(), layout);
        app.add_session(sid('c'), "test".into(), 70, 20);
        assert_eq!(app.arrive(), [Effect::SaveLayout]);
        assert_eq!(app.focused_pane(), Some(pane));
        // Only once: the owner may go on from there.
        app.layout.active_tab = 0;
        assert_eq!(app.arrive(), []);
        assert_eq!(app.layout.active_tab, 0);
    }

    #[test]
    fn the_whole_list_opens_from_the_keyboard() {
        let mut app = app();
        app.on_keys(b"\x02a", area(24));
        let Some(Overlay::Panel(panel)) = app.overlay.clone() else {
            panic!("no list")
        };
        let labels: Vec<&str> = panel.items.iter().map(|i| i.label.as_str()).collect();
        let wanted = [
            "& api · Claude Code · background work running · arayüz",
            "├─ $ Derleme izle",
            "├─ » Kod oku",
            "└─ $ background task",
            "… web · OpenCode · thinking · arayüz",
            "! test · Antigravity · waiting for you · sunucu",
        ];
        assert_eq!(labels, wanted);
        app.on_keys(b"\x1b[B\x1b[B\x1b[B\x1b[B\r", area(24));
        assert_eq!(app.layout.active_tab, 1, "the fifth row is web's");
        assert!(app.overlay.is_none());
        app.agents.observe(Vec::new());
        app.on_keys(b"\x02a", area(24));
        assert!(
            matches!(&app.overlay, Some(Overlay::Panel(p)) if p.lines == ["No agent is open."])
        );
    }
}
