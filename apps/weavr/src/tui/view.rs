//! Draws the terminal interface (§4): workspace and tabs on the left, panes in the middle,
//! a status bar at the bottom.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};
use weavr_session::pane_rects;

use super::app::{App, SIDEBAR_WIDTH, model_rect, panes_area, view_rect};
use super::pane_widget::draw_screen;
use crate::messages::Messages;

const HELP_KEYS: [&str; 12] = [
    "tui.help.detach",
    "tui.help.split_side",
    "tui.help.split_stacked",
    "tui.help.focus",
    "tui.help.grow",
    "tui.help.new_tab",
    "tui.help.switch_tab",
    "tui.help.close",
    "tui.help.terminate",
    "tui.help.prefix",
    "",
    "tui.help.close_help",
];

pub fn render(app: &App, frame: &mut Frame<'_>, messages: &Messages) {
    let area = frame.area();
    if area.height < 3 {
        return;
    }
    let banner = !app.lost.is_empty();
    let panes = panes_area(area, banner);
    if panes.x > area.x {
        render_sidebar(
            app,
            frame,
            Rect {
                width: SIDEBAR_WIDTH,
                height: area.height - 1,
                ..area
            },
        );
    }
    if banner {
        let text = messages.fmt("tui.banner_lost", &[("aliases", &app.lost.join(", "))]);
        frame.render_widget(
            Paragraph::new(text).style(Style::default().fg(Color::Yellow)),
            Rect {
                y: area.y,
                height: 1,
                ..panes
            },
        );
    }
    render_panes(app, frame, panes, messages);
    render_status(
        app,
        frame,
        Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..area
        },
        messages,
    );
    if app.help {
        render_help(frame, area, messages);
    }
}

fn render_sidebar(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let name = app.workspace.file_name().map_or_else(
        || app.workspace.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let lines: Vec<Line<'_>> = app
        .layout
        .tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let style = if i == app.layout.active_tab {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default()
            };
            Line::styled(format!(" {} {}", i + 1, tab.name), style)
        })
        .collect();
    frame.render_widget(
        Paragraph::new(Text::from(lines)).block(Block::bordered().title(name)),
        area,
    );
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
                None => format!(" {} ", s.alias),
            },
            None => " — ".to_owned(),
        };
        let border = if focused {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let block = Block::bordered().title(title).border_style(border);
        let inner = block.inner(rect);
        frame.render_widget(block, rect);
        match session {
            Some(s) => {
                draw_screen(s.parser.screen(), inner, frame.buffer_mut());
                if focused && s.ended.is_none() {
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

fn render_status(app: &App, frame: &mut Frame<'_>, area: Rect, messages: &Messages) {
    let text = match app
        .confirm_terminate
        .as_ref()
        .and_then(|id| app.sessions.get(id))
    {
        Some(s) => messages.fmt("tui.confirm_terminate", &[("alias", &s.alias)]),
        None => messages.fmt(
            "tui.status",
            &[
                ("workspace", &app.workspace.display().to_string()),
                ("running", &app.running_count().to_string()),
            ],
        ),
    };
    frame.render_widget(
        Paragraph::new(text).style(Style::default().add_modifier(Modifier::REVERSED)),
        area,
    );
}

fn render_help(frame: &mut Frame<'_>, area: Rect, messages: &Messages) {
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
    let width = area.width.saturating_sub(4).min(64);
    let height = area
        .height
        .saturating_sub(2)
        .min(u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(Block::bordered().title(messages.get("tui.help_title"))),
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

    use super::*;

    fn sid(c: char) -> SessionId {
        SessionId::parse(&format!("ses_{}", c.to_string().repeat(32))).unwrap()
    }

    fn screen_text(app: &App) -> String {
        let messages = Messages::for_language("en");
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| render(app, f, &messages)).unwrap();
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

    fn one_session_app() -> App {
        let mut app = App::new(
            PathBuf::from(r"C:\proje\ön-yüz"),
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
            screen_text(&app).contains("Press Enter to start a shell"),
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
                && status.contains("Ctrl+B ?"),
            "{status}"
        );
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
            "Ctrl+B \"",
            "Ctrl+B c",
            "Ctrl+B x",
            "Ctrl+B X",
        ] {
            assert!(text.contains(key), "missing {key}:\n{text}");
        }
    }

    #[test]
    fn terminate_confirmation_is_shown_in_the_status_bar() {
        let mut app = one_session_app();
        app.confirm_terminate = Some(sid('a'));
        assert!(
            screen_text(&app)
                .lines()
                .last()
                .unwrap()
                .contains("Terminate api?")
        );
    }
}
