use super::*;
use iced::widget::column;
use crate::{Channel, Side};
use iced::widget::pick_list;
use wave3_sound::STREAM_MIX;
use wave3_sound::graph::{Graph, Kind, Node};
use wave3_sound::prefs::Level;

const NAME: f32 = 130.0;

#[derive(Debug, Clone, PartialEq)]
struct Device {
    id: u32,
    label: String,
}

impl std::fmt::Display for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn page(app: &App, wide: bool) -> Element<'_, Message> {
    let Some(graph) = &app.graph else {
        return group("Sound", column![hint("Asking PipeWire what is playing…")]);
    };
    let devices = columns(
        wide,
        device("Sound plays on", graph, Kind::Output, &graph.default_output),
        device("Default mic", graph, Kind::Mic, &graph.default_mic),
    );
    column![devices, stream_mix(app, graph), volumes(app, graph, wide)].spacing(16).into()
}

fn device<'a>(title: &'a str, graph: &Graph, kind: Kind, now: &str) -> Element<'a, Message> {
    let choice = |n: &Node| Device { id: n.id, label: n.label.clone() };
    let all: Vec<_> = graph.devices(kind).into_iter().map(choice).collect();
    let chosen = graph.node(now).map(choice);
    group(title, column![
        pick_list(all, chosen, |d| Message::UseDevice(d.id))
            .placeholder("Nothing found")
            .padding([6, 10])
            .width(Fill)
            .style(style::picker)
            .menu_style(style::menu),
    ])
}

fn stream_mix<'a>(app: &'a App, graph: &Graph) -> Element<'a, Message> {
    let on = app.sound.mix.on;
    let status = if !on {
        "Gives every app a second volume that only your stream hears."
    } else if app.service_stopped {
        "The background service isn't running, so there is no stream mix right now."
    } else if graph.node(STREAM_MIX).is_none() {
        starting(app)
    } else {
        "In OBS, add an audio input and pick \"Wave:3 Stream Mix\"."
    };
    group("Stream mix", column![switch("Separate stream mix", status, on, Some(Message::StreamMix))])
}

fn volumes<'a>(app: &'a App, graph: &Graph, wide: bool) -> Element<'a, Message> {
    let mixing = app.sound.mix.on;
    let apps = graph.apps();
    let cell = |words| container(hint(words)).width(Fill).into();
    let mut table = column![].spacing(9);
    if mixing {
        let titles = [cell("You hear"), cell("Your stream hears")];
        table = table.push(line(wide, String::new(), titles.into()));
        let mic = strip(app.sound.mix.mic, Channel::Mic);
        let mic = vec![cell("Set on the Microphone page"), mic];
        table = table.push(line(wide, "Your mic".into(), mic));
    }
    for playing in &apps {
        let channel = |side| Channel::App(playing.name.clone(), side);
        let own = Level { volume: playing.volume.min(1.0), mute: playing.mute };
        let strips = match graph.slot_of(playing) {
            _ if !mixing => vec![strip(own, channel(Side::Hear))],
            Some(_) => {
                let levels = app.sound.mix.apps.get(&playing.name).copied().unwrap_or_default();
                vec![
                    strip(levels.hear, channel(Side::Hear)),
                    strip(levels.stream, channel(Side::Stream)),
                ]
            }
            None => vec![strip(own, channel(Side::Hear)), cell("Not in the stream mix")],
        };
        table = table.push(line(wide, playing.name.clone(), strips));
    }
    let empty = apps.is_empty().then(|| hint("Nothing is playing. Apps show up here when they make sound."));
    let closed = app.closed_apps().len();
    let forget = (closed > 0).then(|| {
        let saved = match closed {
            1 => "1 closed app has a saved volume.".to_string(),
            n => format!("{n} closed apps have saved volumes."),
        };
        row![
            container(hint(saved)).width(Fill),
            button(text("Forget closed apps").size(SMALL))
                .padding([4, 10])
                .style(style::quiet)
                .on_press(Message::ForgetClosedApps),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    });
    group("Volumes", column![table, empty, forget])
}

/// A name and what belongs to it. Without much room, two sliders need a line of
/// their own.
fn line<'a>(wide: bool, name: String, cells: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let beside = wide || cells.len() == 1;
    let named = !name.is_empty();
    let name = container(text(name).wrapping(text::Wrapping::None)).clip(true);
    let cells = row(cells).spacing(18).align_y(Alignment::Center);
    if beside {
        row![name.width(NAME), cells].spacing(18).align_y(Alignment::Center).into()
    } else {
        column![named.then_some(name), cells].spacing(3).into()
    }
}

/// Mute, slider and percentage.
fn strip<'a>(level: Level, channel: Channel) -> Element<'a, Message> {
    let moved = channel.clone();
    let label = if level.mute { "Muted" } else { "Mute" };
    row![
        button(text(label).size(SMALL).width(38).center())
            .padding([3, 5])
            .style(style::small_mute(level.mute))
            .on_press(Message::Mute(channel, !level.mute)),
        rail(0.0..=1.0, 0.01, level.volume, Some((
            move |v| Message::Volume(moved.clone(), v),
            Message::MixDone,
        ))),
        text(format!("{:.0}%", level.volume * 100.0)).width(40).align_x(Alignment::End),
    ]
    .spacing(10)
    .width(Fill)
    .align_y(Alignment::Center)
    .into()
}
