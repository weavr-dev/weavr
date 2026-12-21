//! Where the clickable parts of the interface are (session-3 F-3–F-6). The view draws its
//! buttons at these rectangles and the mouse handler reads them, so the two never disagree.

use ratatui::layout::Rect;
use ratatui::text::Line;
use weavr_session::PaneId;

use crate::messages::Messages;

/// Button texts, from the message catalog (WR-UI-08).
#[derive(Debug, Clone, Default)]
pub struct Labels {
    pub new_tab: String,
    pub help: String,
    pub quit: String,
    pub split_side: String,
    pub split_stacked: String,
    pub close: String,
    pub background: String,
}

impl Labels {
    pub fn from_messages(m: &Messages) -> Labels {
        Labels {
            new_tab: m.get("tui.button.new_tab"),
            help: m.get("tui.button.help"),
            quit: m.get("tui.button.quit"),
            split_side: m.get("tui.button.split_side"),
            split_stacked: m.get("tui.button.split_stacked"),
            close: m.get("tui.button.close"),
            background: m.get("tui.background"),
        }
    }
}

/// What a click lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Tab(usize),
    NewTab,
    Help,
    Quit,
    SplitSide(PaneId),
    SplitStacked(PaneId),
    ClosePane(PaneId),
    /// A running session shown in no pane, by its place in the sidebar's background list.
    Hidden(usize),
}

fn width(text: &str) -> u16 {
    u16::try_from(Line::from(text).width()).unwrap_or(u16::MAX)
}

/// Right-aligned buttons in the status bar, the last row of `area`.
pub fn status_button_rects(area: Rect, labels: &Labels) -> Vec<(Rect, Target)> {
    let y = area.y + area.height.saturating_sub(1);
    let mut end = (area.x + area.width).saturating_sub(1);
    let mut out = Vec::new();
    for (label, target) in [(&labels.quit, Target::Quit), (&labels.help, Target::Help)] {
        let w = width(label);
        if w == 0 || end < area.x + w {
            break;
        }
        let x = end - w;
        out.push((Rect::new(x, y, w, 1), target));
        end = x.saturating_sub(1);
    }
    out.reverse();
    out
}

/// Buttons on the top border of `pane` at `rect`, right-aligned before the corner; none when
/// the pane is too narrow for them and a bit of its title.
pub fn pane_buttons(rect: Rect, pane: PaneId, labels: &Labels) -> Vec<(Rect, Target)> {
    let buttons = [
        (&labels.split_side, Target::SplitSide(pane)),
        (&labels.split_stacked, Target::SplitStacked(pane)),
        (&labels.close, Target::ClosePane(pane)),
    ];
    let total: u16 = buttons.iter().map(|(l, _)| width(l)).sum();
    if total == 0 || rect.width < total + 8 {
        return Vec::new();
    }
    let mut x = rect.x + rect.width - 1 - total;
    buttons
        .into_iter()
        .map(|(label, target)| {
            let w = width(label);
            let r = Rect::new(x, rect.y, w, 1);
            x += w;
            (r, target)
        })
        .collect()
}

/// Rows of the sidebar at `sidebar`: one per tab, the new-tab button, then (after a heading
/// row) one per background session.
pub fn sidebar_targets(sidebar: Rect, tabs: usize, hidden: usize) -> Vec<(Rect, Target)> {
    let inner_width = sidebar.width.saturating_sub(2);
    let bottom = sidebar.y + sidebar.height.saturating_sub(1);
    let rows = (0..=tabs)
        .map(|i| {
            (
                i,
                if i < tabs {
                    Target::Tab(i)
                } else {
                    Target::NewTab
                },
            )
        })
        .chain((0..hidden).map(|i| (tabs + 2 + i, Target::Hidden(i))));
    rows.map_while(|(offset, target)| {
        let y = sidebar.y + 1 + u16::try_from(offset).ok()?;
        (y < bottom).then(|| (Rect::new(sidebar.x + 1, y, inner_width, 1), target))
    })
    .collect()
}

pub fn contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}
