//! The mic's light ring and the level meter, built from plain boxes.

use crate::style;
use iced::widget::{column, container, row, space, stack};
use iced::{Color, Element, Fill, FillPortion, Length, Theme, border};

type Ink = fn(&Theme) -> Color;

/// The ring on top of the mic. Filled while sound gets through.
pub fn ring<'a, M: 'a>(filled: bool, size: f32, color: Ink) -> Element<'a, M> {
    let dot = container(space()).width(size * 0.4).height(size * 0.4).style(move |theme| {
        let fill = if filled { color(theme) } else { Color::TRANSPARENT };
        container::Style::default().background(fill).border(border::rounded(size))
    });
    container(dot)
        .center(size)
        .style(move |theme| {
            let edge = border::rounded(size / 2.0).width(size * 0.11).color(color(theme));
            container::Style::default().border(edge)
        })
        .into()
}

/// Quietest level the meter shows.
pub const FLOOR: f32 = -60.0;
/// Louder than this is close to distorting.
pub const TOO_LOUD: f32 = -3.0;
/// Where the loudest moments of normal speech should end up.
const GOOD: std::ops::Range<f32> = -18.0..-9.0;

fn color(level: f32) -> Ink {
    match level {
        l if l > TOO_LOUD => |t| t.palette().danger,
        l if l > GOOD.end => |t| t.palette().warning,
        _ => |t| t.palette().success,
    }
}

/// Widths are shares of the whole meter, in thousandths.
fn share(from: f32, to: f32) -> Length {
    FillPortion((((to - from) / -FLOOR).clamp(0.0, 1.0) * 1000.0) as u16)
}

fn block<'a, M: 'a>(width: Length, height: f32, color: Ink) -> Element<'a, M> {
    container(space())
        .width(width)
        .height(height)
        .style(move |theme| {
            container::Style::default()
                .background(color(theme))
                .border(border::rounded(height / 2.0))
        })
        .into()
}

/// A level bar with the latest peak held and the good range marked below.
pub fn meter<'a, M: 'a>(level: f32, peak: f32) -> Element<'a, M> {
    let gap = |from, to| space().width(share(from, to));
    let level_bar = (level > FLOOR + 1.0).then(|| {
        row![block(share(FLOOR, level), 10.0, color(level)), gap(level, 0.0)]
    });
    let peak_mark = (peak > FLOOR + 1.0).then(|| {
        row![gap(FLOOR, peak - 0.5), block(3.0.into(), 10.0, color(peak)), gap(peak, 0.0)]
    });
    column![
        stack![block(Fill, 10.0, style::line)].push(level_bar).push(peak_mark),
        row![
            gap(FLOOR, GOOD.start),
            block(share(GOOD.start, GOOD.end), 3.0, |t| t.palette().success),
            gap(GOOD.end, 0.0),
        ],
    ]
    .spacing(4)
    .into()
}
