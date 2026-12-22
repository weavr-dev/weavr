//! Draws the terminal interface (§4): workspaces on the left, the open one's tabs above its
//! panes, a status bar at the bottom.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};
use weavr_session::pane_rects;

use super::app::{App, model_rect, view_rect};
use super::hits::{self, Target, clip};
use super::pane_widget::draw_screen;
use super::theme::{Colours, Theme};
use super::watch::Mark;
use crate::messages::Messages;

/// Widest the shortcut list gets, border included.
const HELP_WIDTH: u16 = 64;

const HELP_KEYS: [&str; 22] = [
    "tui.help.detach",
    "tui.help.split_side",
    "tui.help.focus",
    "tui.help.grow",
    "tui.help.new_tab",
    "tui.help.switch_tab",
    "tui.help.close",
    "tui.help.workspaces",
    "tui.help.agents",
    "tui.help.menu",
    "tui.help.team",
    "tui.help.question",
    "tui.help.cut",
    "tui.help.prefix",
    "",
    "tui.help.mouse_click",
    "tui.help.mouse_buttons",
    "tui.help.mouse_drag",
    "tui.help.mouse_double",
    "tui.help.mouse_right",
    "tui.help.mouse_wheel",
    "tui.help.close_help",
];

pub fn render(app: &App, frame: &mut Frame<'_>) {
    let messages = &app.texts;
    let area = frame.area();
    if area.height < 3 {
        return;
    }
    let banner = !app.lost.is_empty();
    let panes = app.panes(area);
    let windows = app.window_area(area);
    frame.buffer_mut().set_style(area, app.theme.base());
    render_sidebar(app, frame, area);
    render_tabs(app, frame, area);
    if banner {
        let text = messages.fmt("tui.banner_lost", &[("aliases", &app.lost.join(", "))]);
        frame.render_widget(
            Paragraph::new(text).style(app.theme.warning()),
            Rect {
                y: area.y,
                height: 1,
                ..panes
            },
        );
    }
    render_panes(app, frame, panes, messages);
    app.render_status(frame, area);
    render_card(app, frame, area);
    app.render_note(frame, area, &app.theme);
    if app.help {
        render_help(frame, windows, messages, &app.theme);
    }
    if let Some(overlay) = &app.overlay {
        overlay.render(frame, windows, &app.theme);
    }
    // Last: nothing may cover it.
    if let Some(marker) = app.marker(area) {
        marker.draw(frame, &app.theme);
    }
    if app.colours == Colours::None {
        // The terminal library writes a change of colour as `ESC [ ; m` then, which would also
        // take bold and reversed away; so there is none to write.
        for cell in &mut frame.buffer_mut().content {
            cell.set_fg(Color::Reset).set_bg(Color::Reset);
        }
    }
}

/// A teammate's question over the panes (`conversation-2`).
fn render_card(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let Some(card) = app.card(area) else { return };
    frame.render_widget(Clear, card.outer);
    let title = Line::styled(format!(" {} ", card.title), app.theme.warning());
    let block = Block::bordered()
        .border_type(BorderType::Double)
        .title(title)
        .border_style(app.theme.warning_line());
    frame.render_widget(block.style(app.theme.raised()), card.outer);
    for (rect, text) in card.rows {
        frame.render_widget(Paragraph::new(text), rect);
    }
    let button = app.theme.accent_fill();
    for (rect, label, _) in card.buttons {
        frame.render_widget(Paragraph::new(label).style(button), rect);
    }
}

/// How a stage's sign is coloured; the sign itself tells it too (WR-UI-02).
pub(super) fn stage_style(stage: Option<Mark>, theme: &Theme) -> Style {
    match stage {
        Some(Mark::Waiting) => theme.warning_sign(),
        Some(Mark::Done) => theme.done_sign(),
        Some(_) => theme.working_sign(),
        None => Style::default(),
    }
}

/// The workspaces, the running sessions no pane shows, then the open agents.
fn render_sidebar(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let Some(sidebar) = app.sidebar_area(area) else {
        return;
    };
    let title = clip(&app.labels.weavr, sidebar.width.saturating_sub(1));
    let title_row = Rect {
        height: 1,
        ..sidebar
    };
    let style = app.theme.accent().add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(title).style(style), title_row);
    let hidden = app.hidden_sessions();
    for (rect, target) in app.sidebar_rows(area) {
        let agent = target.and_then(|t| app.agent_row(t, rect.width));
        if let Some(line) = agent {
            frame.render_widget(Paragraph::new(line), rect);
            continue;
        }
        let line = match target {
            Some(Target::Workspace(index)) => {
                let open = index == app.open_workspace();
                let count = match app.workspace_running(index) {
                    0 => String::new(),
                    n => format!(" {n}"),
                };
                let stage = app.workspace_mark(index);
                let symbol = stage.map_or_else(String::new, |s| format!(" {}", s.symbol()));
                let shared = if app.workspace_shared(index) {
                    " ●"
                } else {
                    ""
                };
                let room = rect
                    .width
                    .saturating_sub(2 + hits::width(&count) + hits::width(&symbol))
                    .saturating_sub(hits::width(shared));
                let name = clip(&app.workspace_name(index), room);
                let gap = usize::from(room.saturating_sub(hits::width(&name)));
                let mark = if open { '▸' } else { ' ' };
                let line = Line::from(vec![
                    format!("{mark} {name}{}", " ".repeat(gap)).into(),
                    Span::styled(shared, app.theme.shared()),
                    Span::styled(symbol, stage_style(stage, &app.theme)),
                    count.into(),
                ]);
                if open {
                    line.style(app.theme.accent().add_modifier(Modifier::BOLD))
                } else {
                    line
                }
            }
            Some(Target::NewWorkspace) => {
                Line::styled(app.labels.new_workspace.as_str(), app.theme.accent())
            }
            Some(Target::AllWorkspaces) => {
                Line::styled(app.labels.all_workspaces.as_str(), app.theme.muted())
            }
            Some(Target::Hidden(index)) => {
                let alias = hidden.get(index).and_then(|id| app.alias_of(id));
                let id = hidden.get(index);
                let stage = id.and_then(|id| app.agents.mark(id.as_str()));
                let shared = match id {
                    Some(id) if app.shares.shared(id.as_str()) => " ●",
                    _ => "",
                };
                let room = rect.width.saturating_sub(3 + hits::width(shared));
                let symbol = stage.map_or('·', Mark::symbol);
                Line::from(vec![
                    Span::styled(format!(" {symbol} "), stage_style(stage, &app.theme)),
                    clip(alias.unwrap_or_default(), room).into(),
                    Span::styled(shared, app.theme.shared()),
                ])
            }
            Some(Target::TeamShares) => {
                let count = format!(" {}", app.team_shares.len());
                let room = rect.width.saturating_sub(hits::width(&count));
                let name = clip(&app.labels.team_shares, room);
                Line::styled(format!("{name}{count}"), app.theme.muted())
            }
            Some(Target::TeamShare(index)) => {
                let label = app.team_shares.get(index).map(App::team_share_label);
                clip(&label.unwrap_or_default(), rect.width).into()
            }
            Some(Target::Team) => {
                Line::styled(clip(&app.team_label(), rect.width), app.theme.accent())
            }
            Some(Target::Settings) => {
                Line::styled(app.labels.settings.as_str(), app.theme.accent())
            }
            _ => Line::styled(app.labels.background.as_str(), app.theme.muted()),
        };
        frame.render_widget(Paragraph::new(line), rect);
    }
}

/// The open workspace's tabs, above its panes (W-3).
fn render_tabs(app: &App, frame: &mut Frame<'_>, area: Rect) {
    for (rect, target) in app.tab_bar(area) {
        let line = match target {
            Target::Tab(index) => {
                let label = clip(&app.tab_label(index), rect.width.saturating_sub(2));
                let line = Line::from(format!(" {label} "));
                if index == app.layout.active_tab {
                    line.style(app.theme.accent_fill())
                } else {
                    line
                }
            }
            Target::EarlierTab => Line::styled("‹", app.theme.accent()),
            Target::LaterTab => Line::styled("›", app.theme.accent()),
            _ => Line::styled(app.labels.new_tab.as_str(), app.theme.accent()),
        };
        frame.render_widget(Paragraph::new(line), rect);
    }
}

fn render_panes(app: &App, frame: &mut Frame<'_>, area: Rect, messages: &Messages) {
    let Some(tab) = app.layout.active() else {
        frame.render_widget(
            Paragraph::new(messages.get("tui.empty_workspace")).wrap(Wrap { trim: true }),
            area,
        );
        return;
    };
    for (pane, rect) in pane_rects(tab, model_rect(area)) {
        let rect = view_rect(rect);
        let focused = pane == tab.focus;
        let session = app.session_in(pane).and_then(|id| app.sessions.get(id));
        let stage = app
            .session_in(pane)
            .and_then(|id| app.agents.mark(id.as_str()));
        let title = match session {
            Some(s) => match s.ended {
                Some(code) => {
                    let code = code.map_or_else(|| "?".to_owned(), |c| c.to_string());
                    format!(
                        " {} — {} ",
                        s.alias,
                        messages.fmt("tui.pane_exited", &[("code", &code)])
                    )
                }
                None => match s.parser.screen().scrollback() {
                    0 => match stage {
                        Some(stage) => format!(" {} · {} ", s.alias, messages.get(stage.key())),
                        None => format!(" {} ", s.alias),
                    },
                    lines => format!(
                        " {} — {} ",
                        s.alias,
                        messages.fmt("tui.scrolled", &[("lines", &lines.to_string())])
                    ),
                },
            },
            None => " — ".to_owned(),
        };
        // The focused pane is told apart by its thick border too, not by colour alone.
        let (border, kind) = if focused {
            (app.theme.focus(), BorderType::Thick)
        } else {
            (app.theme.border(), BorderType::Plain)
        };
        // Only a session waiting for its owner stands out; the rest stay calm.
        let title = match stage {
            Some(Mark::Waiting) => Line::styled(title, app.theme.warning()),
            _ => Line::styled(title, Style::default().fg(app.theme.text)),
        };
        let shared = app
            .session_in(pane)
            .filter(|_| session.is_some_and(|s| s.ended.is_none()))
            .is_some_and(|id| app.shares.shared(id.as_str()));
        let title = match shared {
            true => {
                let mut spans = vec![Span::styled(" ●", app.theme.shared())];
                let style = title.style;
                spans.extend(title.spans.into_iter().map(|s| s.patch_style(style)));
                Line::from(spans)
            }
            false => title,
        };
        let block = Block::bordered()
            .title(title)
            .border_type(kind)
            .border_style(border);
        let by_browser = app
            .session_in(pane)
            .is_some_and(|id| app.sized_by_browser(id));
        let block = match by_browser {
            true => {
                let text = format!(" {} ", messages.get("tui.pane_browser_size"));
                block.title_bottom(Line::styled(text, app.theme.warning()))
            }
            false => block,
        };
        let inner = block.inner(rect);
        frame.render_widget(block, rect);
        let buttons = if focused {
            hits::pane_buttons(rect, pane, &app.labels)
        } else {
            Vec::new()
        };
        for (button, target) in buttons {
            let label = match target {
                Target::PaneMenu(_) => &app.labels.menu,
                _ => &app.labels.close,
            };
            frame.render_widget(
                Paragraph::new(label.as_str()).style(app.theme.accent()),
                button,
            );
        }
        match session {
            Some(s) => {
                // The program's own ground, whatever the interface paints around it.
                frame.render_widget(Clear, inner);
                draw_screen(s.parser.screen(), inner, frame.buffer_mut());
                if let Some(selection) = app
                    .selection
                    .as_ref()
                    .filter(|sel| app.session_in(pane) == Some(&sel.session))
                {
                    highlight(selection, inner, frame);
                }
                if focused && s.ended.is_none() && app.overlay.is_none() {
                    let (row, col) = s.parser.screen().cursor_position();
                    if row < inner.height && col < inner.width {
                        frame.set_cursor_position(Position::new(inner.x + col, inner.y + row));
                    }
                }
            }
            None => frame.render_widget(
                Paragraph::new(messages.get("tui.pane_empty")).wrap(Wrap { trim: true }),
                inner,
            ),
        }
    }
}

/// Shows the selected cells of a pane reversed (F-7).
fn highlight(selection: &super::app::Selection, inner: Rect, frame: &mut Frame<'_>) {
    let buf = frame.buffer_mut();
    for row in 0..inner.height {
        for col in 0..inner.width {
            if !selection.contains(row, col) {
                continue;
            }
            if let Some(cell) = buf.cell_mut((inner.x + col, inner.y + row)) {
                let style = cell.style();
                cell.set_style(if style.add_modifier.contains(Modifier::REVERSED) {
                    style.remove_modifier(Modifier::REVERSED)
                } else {
                    style.add_modifier(Modifier::REVERSED)
                });
            }
        }
    }
}

fn render_help(frame: &mut Frame<'_>, area: Rect, messages: &Messages, theme: &Theme) {
    let lines: Vec<Line<'_>> = HELP_KEYS
        .iter()
        .map(|key| {
            Line::from(if key.is_empty() {
                String::new()
            } else {
                messages.get(key)
            })
        })
        .collect();
    let width = area.width.saturating_sub(4).min(HELP_WIDTH);
    let height = area
        .height
        .min(u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(Text::from(lines)).block(
            Block::bordered()
                .title(format!(" {} ", messages.get("tui.help_title")))
                .border_style(theme.focus())
                .style(theme.raised()),
        ),
        rect,
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use weavr_session::{Layout, SessionId, SplitDir};

    use super::super::app::panes_area;
    use super::*;

    fn sid(c: char) -> SessionId {
        SessionId::parse(&format!("ses_{}", c.to_string().repeat(32))).unwrap()
    }

    fn screen_text(app: &App) -> String {
        screen_of(app, (100, 24))
    }

    fn screen_of(app: &App, (cols, rows): (u16, u16)) -> String {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| render(app, f)).unwrap();
        let buf = terminal.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    /// As the service says it of a browser that came five minutes ago.
    fn connected(labels: &[&str]) -> crate::ipc::RemoteStatus {
        let since_ms = crate::conversation::now_ms() - 5 * 60_000;
        let connected = labels
            .iter()
            .enumerate()
            .map(|(i, label)| crate::ipc::RemoteConnected {
                browser_id: format!("rbr_{i}112131415161718191a1b1c"),
                label: (*label).into(),
                since_ms,
            });
        crate::ipc::RemoteStatus {
            on: true,
            connected: connected.collect(),
            ..Default::default()
        }
    }

    #[test]
    fn ac_10_the_marker_is_drawn_while_a_browser_is_connected() {
        for (language, says, time, cut) in [
            (
                "en",
                "● Browser connected",
                "for 5 min",
                "[ Cut off: Ctrl+B k ]",
            ),
            ("tr", "● Tarayıcı bağlı", "5 dakikadır", "[ Kes: Ctrl+B k ]"),
        ] {
            for cols in [80, 120] {
                let mut app = one_session_app();
                app.speak(Messages::for_language(language));
                let row = |app: &App| {
                    let screen = screen_of(app, (cols, 24));
                    screen.lines().nth(22).unwrap().to_owned()
                };
                assert!(!row(&app).contains(says));
                let _ = app.browsers_told(Some(connected(&["Chrome · Android"])));
                let shown = row(&app);
                for part in [says, "Chrome · Android", time, cut] {
                    assert!(shown.contains(part), "{part}: {shown}");
                }
                assert!(shown.trim_end().ends_with(cut), "{shown}");
                // Gone with the browser.
                let _ = app.browsers_told(Some(connected(&[])));
                assert!(!row(&app).contains(says));
            }
        }
    }

    fn one_session_app() -> App {
        let mut app = App::new(
            PathBuf::from("C:/proje/ön-yüz"),
            Layout::new(Some(sid('a'))),
            Vec::new(),
        );
        app.add_session(sid('a'), "api".into(), 70, 20);
        app
    }

    #[test]
    fn empty_workspace_shows_start_hint() {
        let mut layout = Layout::new(None);
        let only = layout.active().unwrap().focus;
        layout.close(only);
        let app = App::new(PathBuf::from("C:/proje"), layout, Vec::new());
        assert!(
            screen_text(&app).contains("Ctrl+B c"),
            "{}",
            screen_text(&app)
        );
    }

    #[test]
    fn pane_shows_session_screen_text_and_alias() {
        let mut app = one_session_app();
        app.on_output(&sid('a'), "merhaba dünya".as_bytes());
        let text = screen_text(&app);
        assert!(
            text.contains("merhaba dünya") && text.contains("api"),
            "{text}"
        );
    }

    #[test]
    fn exited_session_pane_shows_exit_code() {
        let mut app = one_session_app();
        app.on_ended(&sid('a'), Some(3));
        assert!(
            screen_text(&app).contains("exited (code 3)"),
            "{}",
            screen_text(&app)
        );
    }

    #[test]
    fn restored_empty_pane_says_session_not_running() {
        let app = App::new(PathBuf::from("C:/proje"), Layout::new(None), Vec::new());
        assert!(
            screen_text(&app).contains("Press Enter or click to start a shell"),
            "{}",
            screen_text(&app)
        );
    }

    #[test]
    fn status_bar_shows_workspace_and_session_count() {
        let mut app = one_session_app();
        app.layout
            .split(app.focused_pane().unwrap(), SplitDir::Stacked)
            .unwrap();
        let text = screen_text(&app);
        let status = text.lines().last().unwrap();
        assert!(
            status.contains("ön-yüz")
                && status.contains("1 running")
                && status.contains("F1 [Commands]  Ctrl+B then  ? [Keys]  d [Leave]"),
            "{status}"
        );
    }

    #[test]
    fn status_bar_says_when_teammates_questions_wait() {
        let mut app = one_session_app();
        let asked = |id: &str| serde_json::json!({"request_id": id, "status": "delivered"});
        let now = std::time::Instant::now();
        app.questions
            .update(&serde_json::json!([asked("r1"), asked("r2")]), now);
        let text = screen_text(&app);
        let status = text.lines().last().unwrap();
        assert!(
            status.contains("2 questions wait") && status.contains("Ctrl+B q"),
            "{status}"
        );
        app.questions.update(&serde_json::json!([]), now);
        let text = screen_text(&app);
        assert!(!text.lines().last().unwrap().contains("Ctrl+B q"));
    }

    #[test]
    fn daemon_restarted_banner_lists_lost_sessions() {
        let app = App::new(
            PathBuf::from("C:/proje"),
            Layout::new(None),
            vec!["api".into(), "web".into()],
        );
        assert!(
            screen_text(&app).contains("Lost sessions: api, web"),
            "{}",
            screen_text(&app)
        );
    }

    #[test]
    fn help_overlay_lists_all_shortcuts() {
        let mut app = one_session_app();
        app.help = true;
        let text = screen_text(&app);
        for key in [
            "Ctrl+B d",
            "Ctrl+B %",
            "/ \"   split",
            "Ctrl+B c",
            "Ctrl+B x",
            "/ X   close",
            "Ctrl+B w",
            "Ctrl+B m",
        ] {
            assert!(text.contains(key), "missing {key}:\n{text}");
        }
    }

    #[test]
    fn terminate_confirmation_is_shown_over_the_panes() {
        let mut app = one_session_app();
        app.on_keys(b"\x02X", WHOLE);
        let text = screen_text(&app);
        assert!(text.contains("Terminate api?"), "{text}");
        assert!(text.contains("Keep it running"), "{text}");
    }

    // --- mouse (session-3) ---

    use super::super::app::Notice;
    use super::super::hits::{pane_buttons, status_button_rects};
    use super::super::keys::{MouseButton, MouseEvent, MouseKind};

    const WHOLE: Rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 24,
    };

    fn buffer(app: &App) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| render(app, f)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn text_at(buf: &ratatui::buffer::Buffer, r: Rect) -> String {
        (r.x..r.x + r.width)
            .map(|x| buf[(x, r.y)].symbol())
            .collect()
    }

    #[test]
    fn a_theme_colours_the_frame_and_leaves_session_text_alone() {
        let mut app = one_session_app();
        app.on_output(&sid('a'), b"\x1b[31mkirmizi");
        let area = pane_rects(
            app.layout.active().unwrap(),
            model_rect(panes_area(WHOLE, false)),
        )[0]
        .1;
        let frame = view_rect(area);
        let colours = |app: &App| {
            let buf = buffer(app);
            let inside = &buf[(frame.x + 1, frame.y + 1)];
            assert_eq!(inside.symbol(), "k");
            (buf[(frame.x, frame.y + 1)].fg, inside.fg, inside.bg)
        };
        let before = colours(&app);
        app.theme = crate::tui::theme::Theme::named("night");
        let after = colours(&app);
        assert_ne!(before.0, after.0, "the focused border follows the theme");
        assert_eq!((before.1, before.2), (after.1, after.2));
    }

    #[test]
    fn what_a_program_draws_looks_the_same_in_every_theme() {
        let mut app = one_session_app();
        app.fit_sessions(WHOLE);
        app.on_output(&sid('a'), b"plain \x1b[1;33;44mcoloured\x1b[0m\r\n\r\nx");
        let panes = view_rect(
            pane_rects(
                app.layout.active().unwrap(),
                model_rect(panes_area(WHOLE, false)),
            )[0]
            .1,
        );
        let inside = |app: &App| {
            let buf = buffer(app);
            let rows = panes.y + 1..panes.y + panes.height - 1;
            let cells =
                rows.flat_map(|y| (panes.x + 1..panes.x + panes.width - 1).map(move |x| (x, y)));
            cells.map(|at| buf[at].clone()).collect::<Vec<_>>()
        };
        let first = inside(&app);
        for theme in crate::tui::theme::THEMES {
            app.theme = theme;
            assert!(inside(&app) == first, "{}", theme.id);
            assert_eq!(buffer(&app)[(1, 5)].bg, theme.base, "beside it: ours");
        }
    }

    #[test]
    fn few_colours_are_drawn_without_changing_what_was_chosen() {
        let mut app = one_session_app();
        app.settings.theme = Some("night".into());
        app.colours = Colours::Few;
        app.colour();
        assert_eq!(app.theme.id, "terminal");
        let chosen = super::super::overlay::Action::SetTheme("light");
        app.act(chosen, WHOLE, &mut Vec::new());
        assert_eq!(app.theme.id, "terminal");
        assert_eq!(app.settings.theme.as_deref(), Some("light"));
        app.colours = Colours::Full;
        app.colour();
        assert_eq!(app.theme.id, "light");
    }

    #[test]
    fn buttons_are_drawn_where_clicks_find_them() {
        let app = one_session_app();
        let buf = buffer(&app);
        let pane = app.focused_pane().unwrap();
        let rect = view_rect(
            pane_rects(
                app.layout.active().unwrap(),
                model_rect(panes_area(WHOLE, false)),
            )[0]
            .1,
        );
        let buttons = pane_buttons(rect, pane, &app.labels);
        let drawn: Vec<String> = buttons.iter().map(|(r, _)| text_at(&buf, *r)).collect();
        assert_eq!(drawn, vec!["[≡]", "[x]"]);
        let status: Vec<String> = status_button_rects(WHOLE, &app.labels)
            .iter()
            .map(|(r, _)| text_at(&buf, *r))
            .collect();
        assert_eq!(status, vec!["[Commands]", "[Keys]", "[Leave]"]);
    }

    #[test]
    fn workspaces_are_on_the_left_and_tabs_above_the_panes() {
        let mut app = one_session_app();
        app.set_workspaces(vec![super::super::app::Workspace {
            path: "C:/proje/sunucu".into(),
            title: None,
            running: 3,
        }]);
        let text = screen_text(&app);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains(" 1 api ") && lines[0].contains("[+ New tab]"));
        assert!(lines[0].starts_with("≡ Weavr "), "no box around it: {text}");
        let left = |i: usize| lines[i].chars().take(22).collect::<String>();
        let find = |name: &str| (0..24).map(left).find(|l| l.contains(name)).unwrap();
        assert!(find("ön-yüz").contains("▸") && find("ön-yüz").contains(" 1"));
        assert!(!find("sunucu").contains("▸") && find("sunucu").contains(" 3"));
        assert!(!find("[+ Workspace]").is_empty());
    }

    #[test]
    fn an_agents_stage_is_in_its_panes_title_and_on_its_workspace() {
        use crate::tui::watch::Sample;
        use weavr_adapter::Stage;
        let mut app = one_session_app();
        let key = weavr_session::workspace_key(&app.workspace);
        let mut at = |stage| {
            app.agents.observe(vec![Sample {
                session: sid('a').to_string(),
                workspace: key.clone(),
                stage: Some(stage),
                ..Sample::default()
            }]);
            let text = screen_text(&app);
            let row = text.lines().find(|l| l.contains("ön-yüz")).unwrap();
            let side: String = row.chars().take(22).collect();
            (text, side)
        };
        let (text, side) = at(Stage::Thinking);
        assert!(text.contains(" api · thinking "), "{text}");
        assert!(side.contains("… 1"), "{side}");
        at(Stage::Idle);
        let (text, side) = at(Stage::Idle);
        assert!(text.contains(" api · finished "), "{text}");
        assert!(side.contains("✓ 1"), "{side}");
        // Typing into the session means its owner has seen it.
        app.on_keys(b"x", WHOLE);
        let text = screen_text(&app);
        assert!(
            text.contains(" api ") && !text.contains("finished"),
            "{text}"
        );
    }

    #[test]
    fn a_shared_session_is_marked_and_its_menu_ends_the_sharing() {
        let mut app = one_session_app();
        assert!(!screen_text(&app).contains('●'));
        let key = weavr_session::workspace_key(&app.workspace);
        let grant = serde_json::from_value(serde_json::json!({"id": "grt_1",
            "session_alias": "api",
            "session_id": sid('a').to_string(), "grantee": "elif", "capabilities": ["ask"],
            "expires_at": "2026-12-22T15:00:00Z"}))
        .unwrap();
        app.shares = super::super::shares::Shares::new(
            &[grant],
            &[(sid('a').to_string(), key)],
            "2026-12-22T14:00:00Z",
        );
        let text = screen_text(&app);
        assert!(text.contains(" ● api "), "a mark, no words: {text}");
        let row = text.lines().find(|l| l.contains("ön-yüz")).unwrap();
        assert!(row.contains("● 1"), "the workspace too: {row}");
        app.on_keys(b"\x02m", WHOLE);
        let Some(super::super::overlay::Overlay::Panel(menu)) = &app.overlay else {
            panic!("no menu")
        };
        let stop = super::super::overlay::Action::StopSharing {
            grant: "grt_1".into(),
            about: "api (@elif)".into(),
        };
        let item = menu.items.iter().find(|i| i.action == stop).unwrap();
        assert!(item.label.contains("@elif"), "{}", item.label);
    }

    #[test]
    fn the_question_card_is_drawn_where_clicks_find_its_buttons() {
        let mut app = one_session_app();
        let question = serde_json::json!([{"request_id": "r1", "status": "delivered",
            "from": "elif", "from_device": "elif-pc", "alias": "api", "question": "Hazır mı?"}]);
        app.questions.update(&question, std::time::Instant::now());
        let buf = buffer(&app);
        let card = app.card(WHOLE).unwrap();
        assert_eq!(card.buttons.len(), 3);
        for (rect, label, _) in card.buttons {
            assert_eq!(text_at(&buf, rect), label);
        }
        assert!(screen_text(&app).contains("Hazır mı?"));
    }

    #[test]
    fn a_menu_is_drawn_where_clicks_find_its_items() {
        let mut app = one_session_app();
        app.on_keys(b"\x02m", WHOLE);
        let buf = buffer(&app);
        let Some(super::super::overlay::Overlay::Panel(panel)) = &app.overlay else {
            panic!("no menu")
        };
        for (rect, index) in panel.rects(WHOLE).items {
            assert!(text_at(&buf, rect).contains(&panel.items[index].label));
        }
    }

    #[test]
    fn selection_is_highlighted_inside_its_pane_only() {
        let mut app = one_session_app();
        app.fit_sessions(WHOLE);
        app.on_output(&sid('a'), b"secilecek metin");
        let at = |kind, col, row| MouseEvent {
            kind,
            col,
            row,
            mods: 0,
        };
        app.on_mouse(at(MouseKind::Press(MouseButton::Left), 23, 2), WHOLE);
        app.on_mouse(at(MouseKind::Release(MouseButton::Left), 30, 2), WHOLE);
        let buf = buffer(&app);
        let reversed = |x: u16, y: u16| buf[(x, y)].modifier.contains(Modifier::REVERSED);
        assert!(
            (23..=30).all(|x| reversed(x, 2)),
            "the selected cells are highlighted"
        );
        assert!(
            !reversed(31, 2) && !reversed(10, 2),
            "nothing outside the selection is"
        );
        assert!(matches!(app.notice, Some(Notice::Copied(8))));
        assert!(
            screen_text(&app)
                .lines()
                .last()
                .unwrap()
                .contains("Copied 8 characters.")
        );
    }

    #[test]
    fn a_scrolled_pane_says_it_shows_history() {
        let mut app = one_session_app();
        app.fit_sessions(WHOLE);
        let lines: String = (0..60).map(|i| format!("satir {i}\r\n")).collect();
        app.on_output(&sid('a'), lines.as_bytes());
        app.on_mouse(
            MouseEvent {
                kind: MouseKind::WheelUp,
                col: 40,
                row: 10,
                mods: 0,
            },
            WHOLE,
        );
        let text = screen_text(&app);
        assert!(text.contains("history: 3 lines up"), "{text}");
        assert!(
            text.contains("satir 38"),
            "the pane shows older lines:\n{text}"
        );
    }

    #[test]
    fn help_lists_the_mouse_too() {
        let mut app = one_session_app();
        app.help = true;
        let text = screen_text(&app);
        for line in [
            "Drag a border",
            "Double click",
            "Right click opens a menu",
            "Shift+drag",
        ] {
            assert!(text.contains(line), "missing {line}:\n{text}");
        }
    }

    #[test]
    fn status_bar_says_when_ctrl_b_waits_for_a_command() {
        let mut app = one_session_app();
        app.on_keys(b"\x02", WHOLE);
        let text = screen_text(&app);
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with(" Ctrl+B: now a key"),
            "{text}"
        );
    }

    #[test]
    fn background_sessions_are_listed_in_the_sidebar() {
        let mut app = one_session_app();
        let pane = app.focused_pane().unwrap();
        let other = app.layout.split(pane, SplitDir::SideBySide).unwrap();
        app.layout.tabs[0].focus = pane;
        app.on_keys(b"\x02x", WHOLE);
        assert_eq!(app.focused_pane(), Some(other));
        let text = screen_text(&app);
        let sidebar: Vec<String> = text.lines().map(|l| l.chars().take(21).collect()).collect();
        let heading = sidebar.iter().position(|l| l.contains("Background"));
        assert!(sidebar[heading.unwrap() + 1].contains("api"), "{text}");
    }

    #[test]
    fn every_help_line_fits_the_shortcut_box_in_both_languages() {
        for lang in ["en", "tr"] {
            let messages = Messages::for_language(lang);
            for key in HELP_KEYS.iter().filter(|k| !k.is_empty()) {
                let text = messages.get(key);
                let width = Line::from(text.as_str()).width();
                assert!(
                    width <= usize::from(HELP_WIDTH - 2),
                    "{lang} {key} is {width} wide: {text}"
                );
            }
        }
    }
}
