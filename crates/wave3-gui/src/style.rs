//! Colors and shapes.

use iced::theme::{Mode, Palette};
use iced::overlay::menu as overlay_menu;
use iced::widget::{button, container, pick_list, progress_bar, slider, text, text_input, toggler};
use iced::{Color, Font, Theme, border, font};
use crate::colors::{Shades, of};
use wave3_ipc::prefs::Look;

pub const BOLD: Font = Font { weight: font::Weight::Semibold, ..Font::DEFAULT };
const ROUND: f32 = 6.0;

/// Whether to use the dark version of a theme.
pub fn is_dark(look: Look, desktop: Mode) -> bool {
    match look {
        Look::Dark => true,
        Look::Light => false,
        Look::System => desktop == Mode::Dark,
    }
}

/// Outlines and empty tracks.
pub fn line(theme: &Theme) -> Color {
    theme.palette().text.scale_alpha(if of(theme).dark { 0.16 } else { 0.18 })
}

/// Less prominent than normal text, but still easy to read.
pub fn dim(theme: &Theme) -> text::Style {
    text::Style { color: Some(of(theme).dim) }
}

pub fn card(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(of(theme).raised.into()),
        border: border::rounded(ROUND).width(1).color(line(theme).scale_alpha(0.6)),
        ..Default::default()
    }
}

/// A message that needs attention: a colored edge on a normal surface.
pub fn alert(color: fn(&Palette) -> Color) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        border: border::rounded(ROUND).width(1.5).color(color(&theme.palette())),
        ..card(theme)
    }
}

/// The big mute button. Muted is a solid block, so it can't be missed.
pub fn mute(muted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.palette();
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (background, text_color, edge) = if muted {
            let shade = if hovered { 0.9 } else { 1.0 };
            (palette.danger.scale_alpha(shade), of(theme).on_danger, palette.danger)
        } else {
            let edge = palette.success.scale_alpha(if hovered { 1.0 } else { 0.55 });
            (of(theme).raised, palette.text, edge)
        };
        button::Style {
            background: Some(background.into()),
            text_color,
            border: border::rounded(ROUND).width(1.5).color(edge),
            ..Default::default()
        }
    }
}

pub fn main_button(theme: &Theme, status: button::Status) -> button::Style {
    let primary = theme.palette().primary;
    let alpha = match status {
        button::Status::Active => 1.0,
        button::Status::Hovered | button::Status::Pressed => 0.88,
        button::Status::Disabled => 0.5,
    };
    button::Style {
        background: Some(primary.scale_alpha(alpha).into()),
        text_color: of(theme).on_primary,
        border: border::rounded(5),
        ..Default::default()
    }
}

/// An outlined button for actions that shouldn't stand out.
pub fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let plain = bare(theme, status);
    let faded = if status == button::Status::Disabled { 0.5 } else { 1.0 };
    button::Style {
        border: border::rounded(5).width(1).color(line(theme).scale_alpha(faded)),
        ..plain
    }
}

/// Only text or an icon until the pointer is over it.
pub fn bare(theme: &Theme, status: button::Status) -> button::Style {
    let text = theme.palette().text;
    let (fill, ink) = match status {
        button::Status::Active => (0.0, 1.0),
        button::Status::Hovered => (0.08, 1.0),
        button::Status::Pressed => (0.14, 1.0),
        button::Status::Disabled => (0.0, 0.4),
    };
    button::Style {
        background: Some(text.scale_alpha(fill).into()),
        text_color: text.scale_alpha(ink),
        border: border::rounded(5),
        ..Default::default()
    }
}

pub fn link(theme: &Theme, status: button::Status) -> button::Style {
    let hovered = status == button::Status::Hovered;
    button::Style {
        text_color: if hovered { theme.palette().text } else { of(theme).link },
        ..Default::default()
    }
}

/// The strip behind a row of choices.
pub fn track(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.palette().text.scale_alpha(0.07).into()),
        border: border::rounded(6),
        ..Default::default()
    }
}

pub fn choice(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| match (chosen, status) {
        (true, button::Status::Disabled) => main_button(theme, status),
        (true, _) => main_button(theme, button::Status::Active),
        (false, _) => bare(theme, status),
    }
}

pub fn slide(theme: &Theme, status: slider::Status) -> slider::Style {
    let primary = theme.palette().primary;
    let radius = if status == slider::Status::Active { 7.0 } else { 8.0 };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (primary.into(), line(theme).into()),
            width: 4.0,
            border: border::rounded(2),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Color::WHITE.into(),
            border_width: 3.5,
            border_color: primary,
        },
    }
}

pub fn switch(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let (on, alpha) = match status {
        toggler::Status::Active { is_toggled } => (is_toggled, 1.0),
        toggler::Status::Hovered { is_toggled } => (is_toggled, 0.9),
        toggler::Status::Disabled { is_toggled } => (is_toggled, 0.45),
    };
    let palette = theme.palette();
    let track = if on { palette.primary } else { palette.text.scale_alpha(0.35) };
    toggler::Style {
        background: track.scale_alpha(alpha).into(),
        foreground: if on { of(theme).on_primary } else { Color::WHITE }.into(),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.12,
    }
}

/// A slider's rail without a handle, for values that can't be changed.
pub fn still(theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: line(theme).into(),
        bar: theme.palette().text.scale_alpha(0.55).into(),
        border: border::rounded(3),
    }
}

/// Behind everything.
pub fn backdrop(theme: &Theme) -> container::Style {
    container::Style::default().background(theme.palette().background)
}

pub fn sidebar(theme: &Theme) -> container::Style {
    container::Style::default().background(of(theme).sidebar)
}

pub fn divider(theme: &Theme) -> container::Style {
    container::Style::default().background(line(theme).scale_alpha(0.6))
}

/// A link in the sidebar.
pub fn nav(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let plain = bare(theme, status);
        if !open {
            return plain;
        }
        let primary = theme.palette().primary;
        button::Style {
            background: Some(primary.scale_alpha(if of(theme).dark { 0.35 } else { 0.16 }).into()),
            ..plain
        }
    }
}

/// An app's mute button: filled while muted.
pub fn small_mute(muted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let plain = quiet(theme, status);
        if !muted {
            return plain;
        }
        button::Style {
            background: Some(theme.palette().danger.into()),
            text_color: of(theme).on_danger,
            border: border::rounded(5).width(1).color(theme.palette().danger),
            ..plain
        }
    }
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.palette();
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: palette.background.into(),
        border: border::rounded(5).width(1).color(if focused { palette.primary } else { line(theme) }),
        icon: palette.text,
        placeholder: palette.text.scale_alpha(0.6),
        value: palette.text,
        selection: palette.primary.scale_alpha(0.4),
    }
}

pub fn picker(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let palette = theme.palette();
    let edge = if status == pick_list::Status::Active { line(theme) } else { palette.primary };
    pick_list::Style {
        text_color: palette.text,
        placeholder_color: palette.text.scale_alpha(0.6),
        handle_color: palette.text.scale_alpha(0.7),
        background: palette.background.into(),
        border: border::rounded(5).width(1).color(edge),
    }
}

pub fn menu(theme: &Theme) -> overlay_menu::Style {
    let palette = theme.palette();
    overlay_menu::Style {
        background: of(theme).raised.into(),
        border: border::rounded(5).width(1).color(line(theme)),
        text_color: palette.text,
        selected_text_color: of(theme).on_primary,
        selected_background: palette.primary.into(),
        shadow: Default::default(),
    }
}

/// A theme's card in Settings.
pub fn swatch(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let edge = if chosen { theme.palette().primary } else { line(theme) };
        button::Style {
            border: border::rounded(ROUND).width(if chosen { 2.0 } else { 1.0 }).color(edge),
            ..bare(theme, status)
        }
    }
}

/// The little window on that card, in the colors of its own theme.
pub fn preview(shades: &Shades) -> container::Style {
    let edge = border::rounded(4).width(1).color(shades.palette.text.scale_alpha(0.2));
    container::Style::default().background(shades.palette.background).border(edge)
}
