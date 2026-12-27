//! The color themes, each with a dark and a light version.

use iced::theme::Palette;
use iced::{Color, Theme, color};
use std::sync::LazyLock;
use wave3_ipc::prefs::Colors;

/// All of them, in the order Settings shows them.
pub const ALL: [(Colors, &str); 5] = [
    (Colors::Standard, "Standard"),
    (Colors::Nord, "Nord"),
    (Colors::Dracula, "Dracula"),
    (Colors::Catppuccin, "Catppuccin"),
    (Colors::Gruvbox, "Gruvbox"),
];

/// Contrast that small text needs.
const READABLE: f32 = 4.5;

#[derive(Debug, Clone)]
pub struct Shades {
    pub palette: Palette,
    /// The surface of a card.
    pub raised: Color,
    pub sidebar: Color,
    pub dark: bool,
    /// Text on the accent color.
    pub on_primary: Color,
    /// Text on the muted button.
    pub on_danger: Color,
    pub link: Color,
    /// Less prominent text.
    pub dim: Color,
}

/// White where it can be read, dark on pastel colors.
fn ink(on: Color) -> Color {
    if Color::WHITE.relative_contrast(on) >= 4.0 { Color::WHITE } else { color!(0x11131a) }
}

fn mix(a: Color, b: Color, share: f32) -> Color {
    let blend = |a: f32, b: f32| a + (b - a) * share;
    Color::from_rgb(blend(a.r, b.r), blend(a.g, b.g), blend(a.b, b.b))
}

/// As close to `from` as can be read on every surface.
fn readable(from: Color, text: Color, surfaces: [Color; 3]) -> Color {
    (0..=20)
        .map(|step| mix(from, text, step as f32 / 20.0))
        .find(|c| surfaces.iter().all(|s| c.relative_contrast(*s) >= READABLE))
        .unwrap_or(text)
}

struct Source {
    background: Color,
    raised: Color,
    sidebar: Color,
    text: Color,
    primary: Color,
    success: Color,
    warning: Color,
    danger: Color,
}

fn source(colors: Colors, dark: bool) -> Source {
    match (colors, dark) {
        (Colors::Standard, true) => Source {
            background: color!(0x14161f),
            raised: color!(0x1e212e),
            sidebar: color!(0x10121a),
            text: color!(0xe9ebf5),
            primary: color!(0x6470f0),
            success: color!(0x37b877),
            warning: color!(0xe3a43c),
            danger: color!(0xc7353e),
        },
        (Colors::Standard, false) => Source {
            background: color!(0xf1f2f8),
            raised: Color::WHITE,
            sidebar: color!(0xe6e8f1),
            text: color!(0x1a1d2b),
            primary: color!(0x4350d6),
            success: color!(0x1b8553),
            warning: color!(0xc07a06),
            danger: color!(0xc02c36),
        },
        // https://www.nordtheme.com
        (Colors::Nord, true) => Source {
            background: color!(0x2e3440),
            raised: color!(0x3b4252),
            sidebar: color!(0x292e39),
            text: color!(0xeceff4),
            primary: color!(0x88c0d0),
            success: color!(0xa3be8c),
            warning: color!(0xebcb8b),
            danger: color!(0xbf616a),
        },
        (Colors::Nord, false) => Source {
            background: color!(0xeceff4),
            raised: Color::WHITE,
            sidebar: color!(0xe5e9f0),
            text: color!(0x2e3440),
            primary: color!(0x5e81ac),
            // Nord's own green and yellow are too pale for a light background.
            success: color!(0x5c7f45),
            warning: color!(0xb1722a),
            danger: color!(0xb4505a),
        },
        // https://draculatheme.com, and its light version, Alucard
        (Colors::Dracula, true) => Source {
            background: color!(0x282a36),
            raised: color!(0x343746),
            sidebar: color!(0x21222c),
            text: color!(0xf8f8f2),
            primary: color!(0xbd93f9),
            success: color!(0x50fa7b),
            warning: color!(0xffb86c),
            danger: color!(0xff5555),
        },
        (Colors::Dracula, false) => Source {
            background: color!(0xfffbeb),
            raised: Color::WHITE,
            sidebar: color!(0xf3efdf),
            text: color!(0x1f1f1f),
            primary: color!(0x644ac9),
            success: color!(0x14710a),
            warning: color!(0xa34d14),
            danger: color!(0xcb3a2a),
        },
        // https://catppuccin.com: Mocha and Latte
        (Colors::Catppuccin, true) => Source {
            background: color!(0x1e1e2e),
            raised: color!(0x313244),
            sidebar: color!(0x181825),
            text: color!(0xcdd6f4),
            primary: color!(0xcba6f7),
            success: color!(0xa6e3a1),
            warning: color!(0xf9e2af),
            danger: color!(0xf38ba8),
        },
        (Colors::Catppuccin, false) => Source {
            background: color!(0xeff1f5),
            raised: Color::WHITE,
            sidebar: color!(0xe6e9ef),
            text: color!(0x4c4f69),
            primary: color!(0x8839ef),
            success: color!(0x40a02b),
            warning: color!(0xdf8e1d),
            danger: color!(0xd20f39),
        },
        // https://github.com/morhetz/gruvbox
        (Colors::Gruvbox, true) => Source {
            background: color!(0x282828),
            raised: color!(0x3c3836),
            sidebar: color!(0x1d2021),
            text: color!(0xebdbb2),
            primary: color!(0x8ec07c),
            success: color!(0xb8bb26),
            warning: color!(0xfabd2f),
            danger: color!(0xfb4934),
        },
        (Colors::Gruvbox, false) => Source {
            background: color!(0xfbf1c7),
            raised: color!(0xfffbe6),
            sidebar: color!(0xf2e5bc),
            text: color!(0x3c3836),
            primary: color!(0x427b58),
            success: color!(0x79740e),
            warning: color!(0xb57614),
            danger: color!(0xcc241d),
        },
    }
}

impl Shades {
    fn new(colors: Colors, dark: bool) -> Self {
        let s = source(colors, dark);
        let surfaces = [s.background, s.raised, s.sidebar];
        // 72% text on the surface it has least contrast with.
        let faint = mix(if dark { s.raised } else { s.sidebar }, s.text, 0.72);
        Self {
            palette: Palette {
                background: s.background,
                text: s.text,
                primary: s.primary,
                success: s.success,
                warning: s.warning,
                danger: s.danger,
            },
            raised: s.raised,
            sidebar: s.sidebar,
            dark,
            on_primary: ink(s.primary),
            on_danger: ink(s.danger),
            link: readable(s.primary, s.text, surfaces),
            dim: readable(faint, s.text, surfaces),
        }
    }
}

/// Theme objects are cheap to clone, but not to make.
static THEMES: LazyLock<Vec<(Colors, Shades, Theme)>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for (colors, name) in ALL {
        for dark in [false, true] {
            let shades = Shades::new(colors, dark);
            let name = format!("{name} {}", if dark { "dark" } else { "light" });
            let theme = Theme::custom(name, shades.palette);
            all.push((colors, shades, theme));
        }
    }
    all
});

pub fn theme(colors: Colors, dark: bool) -> Theme {
    let found = THEMES.iter().find(|(c, s, _)| *c == colors && s.dark == dark);
    found.expect("every theme is in the list").2.clone()
}

pub fn shades(colors: Colors, dark: bool) -> &'static Shades {
    let found = THEMES.iter().find(|(c, s, _)| *c == colors && s.dark == dark);
    &found.expect("every theme is in the list").1
}

/// The colors a theme object lacks. No two themes share a palette.
pub fn of(theme: &Theme) -> &'static Shades {
    let palette = theme.palette();
    &THEMES.iter().find(|(_, s, _)| s.palette == palette).unwrap_or(&THEMES[0]).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_easy_to_read() {
        for (colors, name) in ALL {
            for dark in [false, true] {
                let s = shades(colors, dark);
                let check = |what: &str, a: Color, b: Color, least: f32| {
                    let got = a.relative_contrast(b);
                    assert!(got >= least, "{name}, dark {dark}: {what} {got:.2}");
                };
                for surface in [s.palette.background, s.raised, s.sidebar] {
                    check("text", s.palette.text, surface, 5.5);
                    check("dim text", s.dim, surface, READABLE);
                    check("link", s.link, surface, READABLE);
                }
                check("text on the accent", s.on_primary, s.palette.primary, 4.0);
                check("text on mute", s.on_danger, s.palette.danger, 4.0);
                check("sliders", s.palette.primary, s.raised, 3.0);
                check("live light", s.palette.success, s.raised, 3.0);
                assert_eq!(of(&theme(colors, dark)).palette, s.palette, "{name} isn't unique");
            }
        }
    }
}
