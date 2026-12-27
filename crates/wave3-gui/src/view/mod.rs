//! What the window looks like. This file has the frame and the parts every
//! page is built from.

mod effects;
mod mic;
mod mixer;
mod settings;

use crate::colors;
use crate::draw::ring;
use crate::style::{self, BOLD, dim};
use crate::{App, Message, PAGE, Page};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Column, button, column, container, mouse_area, responsive, row, scrollable, slider, space,
    text, toggler,
};
use iced::{Alignment, Element, Fill, mouse};
use std::ops::RangeInclusive;
use wave3_ipc::{Snapshot, Status};
use wave3_proto::Field;

pub const TEXT: f32 = 14.0;
const SMALL: f32 = 12.5;
const SIDEBAR: f32 = 190.0;
/// Below this, a page puts its columns under each other.
const TWO_COLUMNS: f32 = 640.0;
/// Wider than this, sliders get hard to aim.
const WIDEST: f32 = 1100.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let content = row![
        sidebar(app),
        container(space()).width(1).height(Fill).style(style::divider),
        responsive(|size| page(app, size.width >= TWO_COLUMNS)),
    ];
    // iced only repaints what changed, and forgets that its second buffer still
    // has the old theme's background. As a box, the background counts as changed.
    container(content).style(style::backdrop).into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let link = |label, page| {
        button(text(label))
            .padding([8, 12])
            .width(Fill)
            .style(style::nav(app.page == page))
            .on_press(Message::Go(page))
    };
    let mic = app.state.as_ref().filter(|s| s.has_settings());
    container(
        column![
            container(text("Wave:3").size(18).font(BOLD)).padding([6, 12]),
            link("Microphone", Page::Mic),
            link("Mixer", Page::Mixer),
            link("Voice effects", Page::Effects),
            link("Settings", Page::Settings),
            space::vertical(),
            mic.map(|s| mute_button(s.mute, s.status == Status::Ready)),
        ]
        .spacing(2),
    )
    .padding(10)
    .width(SIDEBAR)
    .height(Fill)
    .style(style::sidebar)
    .into()
}

/// Always in reach, whichever page is open.
fn mute_button<'a>(muted: bool, can_write: bool) -> Element<'a, Message> {
    let (light, title, hint) = if muted {
        (ring(false, 24.0, |t| colors::of(t).on_danger), "Muted", "Click to unmute")
    } else {
        (ring(true, 24.0, |t| t.palette().success), "Live", "Click to mute")
    };
    let hint = text(if can_write { hint } else { "Looking only" }).size(SMALL);
    let hint = if muted { hint } else { hint.style(dim) };
    button(
        row![light, column![text(title).size(15).font(BOLD), hint]]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([9, 12])
    .width(Fill)
    .style(style::mute(muted))
    .on_press_maybe(can_write.then_some(Message::Switch(Field::Mute, !muted)))
    .into()
}

fn page(app: &App, wide: bool) -> Element<'_, Message> {
    let (title, body) = match app.page {
        Page::Mic => ("Microphone", mic::page(app, wide)),
        Page::Mixer => ("Mixer", mixer::page(app, wide)),
        Page::Effects => ("Voice effects", effects::page(app, wide)),
        Page::Settings => ("Settings", settings::page(app, wide)),
    };
    let notice = app.notice.as_deref().map(|why| {
        container(
            row![
                text(why).width(Fill),
                button(text("Close").size(SMALL))
                    .padding([2, 8])
                    .style(style::bare)
                    .on_press(Message::Dismiss),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(style::alert(|p| p.danger))
    });
    let content = column![text(title).size(20).font(BOLD), notice, body].spacing(14);
    scrollable(container(container(content).max_width(WIDEST).width(Fill)).padding([16, 20]))
        .id(PAGE)
        .direction(Direction::Vertical(Scrollbar::new().width(6).scroller_width(6).margin(3)))
        .width(Fill)
        .height(Fill)
        .into()
}

/// Side by side when there is room.
fn columns<'a>(wide: bool, left: Element<'a, Message>, right: Element<'a, Message>) -> Element<'a, Message> {
    if wide {
        row![container(left).width(Fill), container(right).width(Fill)].spacing(16).into()
    } else {
        column![left, right].spacing(16).into()
    }
}

fn group<'a>(title: &'a str, content: Column<'a, Message>) -> Element<'a, Message> {
    container(column![text(title).font(BOLD), content.spacing(11)].spacing(11))
        .padding([12, 14])
        .width(Fill)
        .style(style::card)
        .into()
}

fn hint<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(words).size(SMALL).style(dim).into()
}

fn small_button<'a>(label: &'a str, message: Option<Message>) -> Element<'a, Message> {
    button(text(label)).padding([5, 11]).style(style::quiet).on_press_maybe(message).into()
}

const LABEL: f32 = 78.0;

/// Label, slider and value on one line. `None` as `moved` means look only.
fn slide<'a>(
    label: &'a str,
    range: RangeInclusive<f64>,
    step: f64,
    value: f64,
    shown: String,
    moved: Option<(impl Fn(f64) -> Message + 'a, Message)>,
) -> Element<'a, Message> {
    row![
        text(label).width(LABEL),
        rail(range, step, value, moved),
        text(shown).width(64).align_x(Alignment::End),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn rail<'a>(
    range: RangeInclusive<f64>,
    step: f64,
    value: f64,
    moved: Option<(impl Fn(f64) -> Message + 'a, Message)>,
) -> Element<'a, Message> {
    match moved {
        Some((moved, released)) => slider(range, value, moved)
            .step(step)
            .height(18)
            .style(style::slide)
            .on_release(released)
            .into(),
        None => {
            let range = *range.start() as f32..=*range.end() as f32;
            iced::widget::progress_bar(range, value as f32).girth(4).style(style::still).into()
        }
    }
}

/// The whole row can be clicked, not just the switch.
fn switch<'a>(
    label: &'a str,
    about: &'a str,
    on: bool,
    change: Option<impl Fn(bool) -> Message + 'a>,
) -> Element<'a, Message> {
    let flipped = change.as_ref().map(|change| change(!on));
    let line = row![
        column![text(label), (!about.is_empty()).then(|| hint(about))].width(Fill),
        toggler(on).size(17).style(style::switch).on_toggle_maybe(change),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    match flipped {
        Some(message) => {
            mouse_area(line).on_press(message).interaction(mouse::Interaction::Pointer).into()
        }
        None => line.into(),
    }
}

/// A few options side by side, one of them chosen.
fn choices<'a, const N: usize>(
    options: [(&'a str, bool, Message); N],
    enabled: bool,
) -> Element<'a, Message> {
    let buttons = options.map(|(label, chosen, message)| {
        button(text(label).width(Fill).center())
            .padding([4, 6])
            .width(iced::Length::FillPortion(label.len().max(6) as u16))
            .style(style::choice(chosen))
            .on_press_maybe(enabled.then_some(message))
            .into()
    });
    container(row(buttons).spacing(2)).padding(2).style(style::track).into()
}

fn labeled<'a>(label: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    row![text(label).width(LABEL), control].spacing(10).align_y(Alignment::Center).into()
}

fn starting(app: &App) -> &'static str {
    if app.overdue {
        "It couldn't start. To see why, run: journalctl --user -u wave3d -n 50"
    } else {
        "Starting…"
    }
}

/// The mic, if its settings can be read.
fn mic_of(app: &App) -> Option<&Snapshot> {
    app.state.as_ref().filter(|s| s.has_settings())
}
