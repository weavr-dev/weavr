//! Where the clickable parts of the interface are (session-3 F-3–F-6). The view draws its
//! buttons at these rectangles and the mouse handler reads them, so the two never disagree.

use ratatui::layout::Rect;
use ratatui::text::Line;
use weavr_session::PaneId;

use super::questions::CardButton;
use crate::messages::Messages;

/// Button texts, from the message catalog (WR-UI-08).
#[derive(Debug, Clone, Default)]
pub struct Labels {
    pub new_tab: String,
    pub new_workspace: String,
    pub workspaces: String,
    pub all_workspaces: String,
    pub help: String,
    pub quit: String,
    pub menu: String,
    pub split_side: String,
    pub split_stacked: String,
    pub close: String,
    pub background: String,
    pub settings: String,
    pub team_shares: String,
}

impl Labels {
    pub fn from_messages(m: &Messages) -> Labels {
        Labels {
            new_tab: m.get("tui.button.new_tab"),
            new_workspace: m.get("tui.button.new_workspace"),
            workspaces: m.get("tui.workspaces"),
            all_workspaces: m.get("tui.all_workspaces"),
            help: m.get("tui.button.help"),
            quit: m.get("tui.button.quit"),
            menu: m.get("tui.button.menu"),
            split_side: m.get("tui.button.split_side"),
            split_stacked: m.get("tui.button.split_stacked"),
            close: m.get("tui.button.close"),
            background: m.get("tui.background"),
            settings: m.get("tui.button.settings"),
            team_shares: m.get("tui.shares"),
        }
    }
}

/// What a click lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A workspace by its place in the sorted list.
    Workspace(usize),
    AllWorkspaces,
    NewWorkspace,
    Tab(usize),
    /// Tabs left out of the tab row on either side.
    EarlierTab,
    LaterTab,
    NewTab,
    Help,
    Quit,
    /// Everything a right click on the pane offers, for a left click.
    PaneMenu(PaneId),
    SplitSide(PaneId),
    SplitStacked(PaneId),
    ClosePane(PaneId),
    /// The team window, and the settings.
    Team,
    Settings,
    /// The heading of what teammates share, and one of them by its place in the list. Both
    /// open the whole list.
    TeamShares,
    TeamShare(usize),
    /// A button of the question card.
    Question(CardButton),
    /// A running session shown in no pane, by its place in the sidebar's background list.
    Hidden(usize),
}

/// Columns `text` takes on the screen.
pub fn width(text: &str) -> u16 {
    u16::try_from(Line::from(text).width()).unwrap_or(u16::MAX)
}

/// `text` in at most `limit` columns; what does not fit is replaced by an ellipsis.
pub fn clip(text: &str, limit: u16) -> String {
    if width(text) <= limit {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if width(&out) >= limit {
            out.pop();
            break;
        }
    }
    if limit > 0 {
        out.push('…');
    }
    out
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
        (&labels.menu, Target::PaneMenu(pane)),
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

/// Rows of the sidebar at `sidebar`: the workspaces (around the open one when they do not all
/// fit), the new-workspace button, then under a heading (`None`) the background sessions. The
/// team and the settings are at the bottom when there is room; above them a heading for what
/// teammates share, with the first of them as far as a quarter of the column goes.
pub fn sidebar_rows(
    sidebar: Rect,
    workspaces: usize,
    open: usize,
    hidden: usize,
    shared: usize,
) -> Vec<(Rect, Option<Target>)> {
    let all_rows = usize::from(sidebar.height.saturating_sub(2));
    let mut bottom = Vec::new();
    if shared > 0 && all_rows >= 9 {
        bottom.push(Some(Target::TeamShares));
        let shown = shared.min(all_rows / 4 - 1);
        bottom.extend((0..shown).map(|i| Some(Target::TeamShare(i))));
    }
    if all_rows >= 6 {
        bottom.extend([Some(Target::Team), Some(Target::Settings)]);
    }
    let rows = all_rows - bottom.len();
    let hidden_rows = if hidden == 0 {
        0
    } else {
        1 + hidden.min((rows / 3).max(1))
    };
    let room = rows.saturating_sub(1 + hidden_rows).max(1);
    let mut targets = Vec::new();
    if workspaces <= room {
        targets.extend((0..workspaces).map(|i| Some(Target::Workspace(i))));
    } else {
        // The last row opens the full list.
        let shown = room.saturating_sub(1).max(1);
        let first = (open + 1).saturating_sub(shown);
        targets.extend((first..first + shown).map(|i| Some(Target::Workspace(i))));
        targets.push(Some(Target::AllWorkspaces));
    }
    targets.push(Some(Target::NewWorkspace));
    if hidden > 0 {
        targets.push(None);
        targets.extend((0..hidden_rows - 1).map(|i| Some(Target::Hidden(i))));
    }
    targets
        .into_iter()
        .take(rows)
        .enumerate()
        .chain((rows..).zip(bottom.iter().copied()))
        .map(|(i, target)| {
            let y = sidebar.y + 1 + u16::try_from(i).unwrap_or(u16::MAX);
            let width = sidebar.width.saturating_sub(2);
            (Rect::new(sidebar.x + 1, y, width, 1), target)
        })
        .collect()
}

/// Widest one tab's text gets in the tab row.
const TAB_WIDTH: u16 = 24;

/// The tab row at `row`: tabs from the left, then the new-tab button. When they do not all fit,
/// the active one is among those shown and an arrow stands for the rest on each side.
pub fn tab_bar(row: Rect, tabs: &[String], active: usize, new_tab: &str) -> Vec<(Rect, Target)> {
    let end = row.x + row.width;
    let size = |i: usize| width(&tabs[i]).min(TAB_WIDTH) + 2;
    let button = width(new_tab);
    let total: u16 = (0..tabs.len()).map(|i| size(i) + 1).sum();
    let fits = total + button <= row.width;
    // Room for both arrows when some tabs are left out.
    let room = row.width.saturating_sub(button + if fits { 0 } else { 4 });
    let mut first = 0;
    if !fits {
        while first < active && (first..=active).map(|i| size(i) + 1).sum::<u16>() > room {
            first += 1;
        }
    }
    let mut out = Vec::new();
    let mut x = row.x;
    let mut put = |x: &mut u16, w: u16, target: Target| {
        let w = w.min(end.saturating_sub(*x));
        if w > 0 {
            out.push((Rect::new(*x, row.y, w, 1), target));
        }
        *x = (*x + w + 1).min(end);
    };
    if first > 0 {
        put(&mut x, 1, Target::EarlierTab);
    }
    let limit = x + room;
    let mut next = first;
    while next < tabs.len() && (next == first || x + size(next) <= limit) {
        put(&mut x, size(next), Target::Tab(next));
        next += 1;
    }
    if next < tabs.len() {
        put(&mut x, 1, Target::LaterTab);
    }
    put(&mut x, button, Target::NewTab);
    out
}

pub fn contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_open_workspace_is_shown_when_the_list_is_long() {
        let sidebar = Rect::new(0, 0, 22, 12);
        let rows = sidebar_rows(sidebar, 30, 20, 2, 0);
        let targets: Vec<Option<Target>> = rows.iter().map(|(_, t)| *t).collect();
        assert!(targets.contains(&Some(Target::Workspace(20))));
        assert!(targets.contains(&Some(Target::AllWorkspaces)));
        assert!(targets.contains(&Some(Target::NewWorkspace)));
        assert!(targets.ends_with(&[
            Some(Target::Hidden(1)),
            Some(Target::Team),
            Some(Target::Settings)
        ]));
        assert_eq!(rows.last().map(|(r, _)| r.y), Some(10), "at the bottom");
        assert!(rows.iter().all(|(r, _)| r.y >= 1 && r.y < 11));
    }

    #[test]
    fn what_teammates_share_takes_a_quarter_at_most() {
        let shared = |height, count| -> Vec<Target> {
            let rows = sidebar_rows(Rect::new(0, 0, 22, height), 30, 20, 2, count);
            assert!(rows.windows(2).all(|p| p[0].0.y < p[1].0.y), "no overlap");
            assert!(rows.iter().any(|(_, t)| *t == Some(Target::Workspace(20))));
            let targets = rows.into_iter().filter_map(|(_, t)| t);
            targets
                .filter(|t| matches!(t, Target::TeamShares | Target::TeamShare(_)))
                .collect()
        };
        assert_eq!(shared(32, 40).len(), 7, "a heading and six");
        assert_eq!(shared(32, 2).len(), 3);
        assert_eq!(shared(11, 40), [Target::TeamShares, Target::TeamShare(0)]);
        assert!(shared(10, 40).is_empty(), "no room");
        assert!(shared(32, 0).is_empty());
    }

    #[test]
    fn long_text_is_cut_to_its_place() {
        assert_eq!(clip("kısa", 4), "kısa");
        assert_eq!(clip("uzun ad", 5), "uzun…");
        assert_eq!(clip("\u{4e2d}\u{6587}\u{4e2d}", 4), "\u{4e2d}…");
        assert_eq!(clip("ab", 0), "");
    }

    #[test]
    fn the_active_tab_stays_in_a_full_tab_row() {
        let tabs: Vec<String> = (1..=20).map(|i| format!("{i} oturum")).collect();
        let row = Rect::new(22, 0, 60, 1);
        for active in [0, 9, 19] {
            let hits = tab_bar(row, &tabs, active, "[+]");
            assert!(hits.iter().any(|(_, t)| *t == Target::Tab(active)));
            assert_eq!(hits.last().unwrap().1, Target::NewTab);
            for pair in hits.windows(2) {
                assert!(pair[0].0.x + pair[0].0.width <= pair[1].0.x);
            }
            let (last, _) = hits.last().unwrap();
            assert!(last.x + last.width <= 82);
            assert_eq!(last.width, 3, "the new-tab button is whole");
        }
        let few = tab_bar(row, &tabs[..2], 0, "[+]");
        let targets: Vec<Target> = few.iter().map(|(_, t)| *t).collect();
        assert_eq!(
            targets,
            vec![Target::Tab(0), Target::Tab(1), Target::NewTab]
        );
    }
}
