//! Colours of the interface's own parts (session-4 W-12). Session screens keep their colours.

use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Stable name in the settings file; its label is `tui.theme.<id>` in the catalog.
    pub id: &'static str,
    /// The focused pane, buttons and the chosen item.
    pub accent: Color,
    /// Unfocused borders and secondary text.
    pub muted: Color,
    pub warning: Color,
    /// Background and text of the status bar; `None` reverses the terminal's own.
    bar: Option<(Color, Color)>,
}

const fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::Rgb(r, g, b)
}

/// The first one is the default: it follows the terminal's palette, so it is readable on any
/// background (D-3).
pub const THEMES: [Theme; 5] = [
    Theme {
        id: "terminal",
        accent: Color::Cyan,
        muted: Color::DarkGray,
        warning: Color::Yellow,
        bar: None,
    },
    Theme {
        id: "weavr",
        accent: rgb(0x5E_F2C2),
        muted: rgb(0x4A_6A70),
        warning: rgb(0xFF_C46B),
        bar: Some((rgb(0x0E_3B40), rgb(0xE6_FFF6))),
    },
    Theme {
        id: "night",
        accent: rgb(0x7A_A2F7),
        muted: rgb(0x56_5F89),
        warning: rgb(0xE0_AF68),
        bar: Some((rgb(0x29_2E42), rgb(0xC0_CAF5))),
    },
    Theme {
        id: "light",
        accent: rgb(0x00_6B5E),
        muted: rgb(0x6B_7280),
        warning: rgb(0x9A_5B00),
        bar: Some((rgb(0xD5_E8E4), rgb(0x10_2A27))),
    },
    Theme {
        id: "contrast",
        accent: Color::White,
        muted: Color::Gray,
        warning: Color::LightYellow,
        bar: Some((Color::White, Color::Black)),
    },
];

impl Default for Theme {
    fn default() -> Theme {
        THEMES[0]
    }
}

impl Theme {
    /// The theme called `id`; the default for a name this version does not know.
    pub fn named(id: &str) -> Theme {
        THEMES.into_iter().find(|t| t.id == id).unwrap_or_default()
    }

    pub fn accent(&self) -> Style {
        Style::default().fg(self.accent)
    }

    pub fn muted(&self) -> Style {
        Style::default().fg(self.muted)
    }

    pub fn warning(&self) -> Style {
        Style::default().fg(self.warning)
    }

    /// Shared with teammates, like a recording light: red in every theme.
    pub fn shared(&self) -> Style {
        let red = if self.id == "light" {
            rgb(0xB4_2318)
        } else {
            Color::LightRed
        };
        Style::default().fg(red).add_modifier(Modifier::BOLD)
    }

    pub fn bar(&self) -> Style {
        match self.bar {
            Some((back, text)) => Style::default().bg(back).fg(text),
            None => Style::default().add_modifier(Modifier::REVERSED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_theme_name_gives_the_default() {
        assert_eq!(Theme::named("night").id, "night");
        assert_eq!(Theme::named("yok").id, "terminal");
    }
}
