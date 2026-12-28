use super::*;
use iced::widget::column;
use crate::draw::{self, TOO_LOUD};
use crate::{Listening, SILENT_READINGS, autogain, echo};
use iced::widget::text_input;
use wave3_sound::presets;

pub fn page(app: &App, wide: bool) -> Element<'_, Message> {
    match &app.state {
        None if app.service_stopped => problem(
            "The background service isn't running",
            "It keeps your settings and talks to the mic.",
            Some(("Start it", Message::StartService)),
            app.busy,
        ),
        None => problem("Connecting…", "", None, false),
        Some(s) => match s.status {
            Status::Denied => problem(
                "Your mic needs permission",
                "The Wave:3 is plugged in, but Linux only lets the administrator change its \
                 settings. This adds one small rule that lets you do it. You'll be asked for \
                 your password once. The prompt will say it's for /bin/sh. That's this app adding \
                 the rule.",
                Some(("Allow access", Message::GrantAccess)),
                app.busy,
            ),
            Status::Absent => {
                problem("No Wave:3 found", "Plug it in and it will show up here.", None, false)
            }
            Status::Error => problem("The mic isn't answering", &s.detail, None, false),
            Status::Ready | Status::ReadOnly => controls(app, s, wide),
        },
    }
}

fn problem<'a>(
    title: &'a str,
    detail: &'a str,
    action: Option<(&'a str, Message)>,
    busy: bool,
) -> Element<'a, Message> {
    let action = action.map(|(label, message)| {
        button(text(if busy { "Working…" } else { label }))
            .padding([7, 16])
            .style(style::main_button)
            .on_press_maybe((!busy).then_some(message))
    });
    container(
        column![
            ring(false, 40.0, |t| t.palette().text.scale_alpha(0.5)),
            text(title).size(18).font(BOLD).center(),
            (!detail.is_empty()).then(|| text(detail).style(dim).center()),
            action,
        ]
        .max_width(440)
        .spacing(12)
        .align_x(Alignment::Center),
    )
    .padding([44, 24])
    .center_x(Fill)
    .style(style::card)
    .into()
}

fn controls<'a>(app: &'a App, s: &'a Snapshot, wide: bool) -> Element<'a, Message> {
    let can_write = s.status == Status::Ready;
    let set = |field| can_write.then_some(move |on| Message::Switch(field, on));
    let read_only = (!can_write).then(|| {
        container(text(format!("Looking only: {}.", s.detail)))
            .padding([8, 12])
            .width(Fill)
            .style(style::alert(|p| p.warning))
    });
    let left = column![
        group("Input", column![
            mic_slide("Gain", Field::Gain, s.gain, format!("{:.1} dB", s.gain), can_write),
            level(app, s, can_write),
        ]),
        group("Processing", column![
            switch("Clipguard", "Catches sudden loud peaks", s.clipguard, set(Field::Clipguard)),
            switch("Low cut", "Removes rumble and desk bumps", s.low_cut, set(Field::LowCut)),
            switch("Gain lock", "Stops apps from changing the gain", s.gain_lock, set(Field::GainLock)),
        ]),
    ]
    .spacing(16);
    let dial = [("Gain", "mic"), ("Headphones", "headphone"), ("Mix", "mix")]
        .map(|(label, target)| (label, s.dial == target, Message::Dial(target)));
    let volume = format!("{:.1} dB", s.headphone_volume);
    let right = column![
        group("Headphones on the mic", column![
            mic_slide("Volume", Field::HeadphoneVolume, s.headphone_volume, volume, can_write),
            column![
                mic_slide("You hear", Field::MonitorMix, s.monitor_mix, mix(s.monitor_mix), can_write),
                row![
                    space().width(LABEL + 10.0),
                    hint("Your mic"),
                    space::horizontal(),
                    hint("Computer"),
                    space().width(74),
                ],
            ],
            switch("Mute headphones", "", s.headphone_mute, set(Field::HeadphoneMute)),
        ]),
        group("Dial", column![labeled("Controls", choices(dial, can_write))]),
        saved(app, s, can_write),
    ]
    .spacing(16);
    column![read_only, columns(wide, left.into(), right.into())].spacing(14).into()
}

fn mix(computer: f64) -> String {
    match computer {
        0.0 => "Only mic".into(),
        100.0 => "Only PC".into(),
        c => format!("{:.0} / {c:.0}", 100.0 - c),
    }
}

fn mic_slide<'a>(
    label: &'a str,
    field: Field,
    value: f64,
    shown: String,
    can_write: bool,
) -> Element<'a, Message> {
    let (range, step) = match field {
        Field::Gain => (0.0..=40.0, 0.5),
        Field::HeadphoneVolume => (-60.0..=0.0, 0.5),
        _ => (0.0..=100.0, 5.0),
    };
    let moved = can_write.then_some((move |v| Message::Slide(field, v), Message::SlideDone));
    slide(label, range, step, value, shown, moved)
}

fn level<'a>(app: &'a App, s: &Snapshot, can_write: bool) -> Element<'a, Message> {
    let words = match (&app.listening, &app.echo) {
        (_, Some(echo::Step::Recording)) => format!("Say something. Recording {} seconds…", echo::SECONDS),
        (_, Some(_)) => "Playing it back…".into(),
        (Listening::No, None) => match &app.advice {
            Some(advice) => advice.clone(),
            None => "Aim for the green mark when you talk normally.".into(),
        },
        _ if s.mute => "The mic is muted.".into(),
        _ if app.silent_for >= SILENT_READINGS => {
            "The mic is sending pure silence. Unplug it, plug it back in, and test again.".into()
        }
        (Listening::AutoGain(readings), _) => {
            let left = (autogain::READINGS - readings.len()).div_ceil(20);
            format!("Talk the way you normally do. {left} seconds left.")
        }
        _ if app.peak > TOO_LOUD => "Too loud. Turn the gain down.".into(),
        _ => "Talk normally. Your peaks should reach the green mark.".into(),
    };
    let listening = app.listening != Listening::No;
    let (level, peak) = if listening { (app.level, app.peak) } else { (draw::FLOOR, draw::FLOOR) };
    let free = app.echo.is_none() && !listening;
    let auto = free && can_write && !s.mute;
    column![
        row![
            text("Level").width(LABEL),
            container(draw::meter(level, peak)).padding(iced::padding::top(5)).width(Fill),
            text(if listening { format!("{peak:.0} dB") } else { String::new() })
                .width(64)
                .align_x(Alignment::End),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        hint(words),
        row![
            if listening {
                small_button("Stop", Some(Message::Test(false)))
            } else {
                small_button("Test", free.then_some(Message::Test(true)))
            },
            small_button("Auto gain", auto.then_some(Message::AutoGain)),
            small_button("Hear yourself", (free && !s.mute).then_some(Message::Echo)),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .into()
}

fn saved<'a>(app: &'a App, s: &'a Snapshot, can_write: bool) -> Element<'a, Message> {
    let mut list = column![].spacing(4);
    for (name, preset) in &app.presets {
        let active = presets::matches(s, &app.sound.effects, preset);
        list = list.push(
            row![
                button(text(name)).padding([4, 10]).width(Fill).style(style::choice(active)).on_press_maybe(
                    can_write.then(|| Message::UsePreset(name.clone()))
                ),
                button(text("Delete").size(SMALL))
                    .padding([4, 8])
                    .style(style::bare)
                    .on_press(Message::DeletePreset(name.clone())),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    let named = !app.preset_name.trim().is_empty();
    group("Presets", column![
        (!app.presets.is_empty()).then_some(list),
        row![
            text_input("Name, such as Calls", &app.preset_name)
                .padding([5, 9])
                .style(style::input)
                .on_input(Message::PresetName)
                .on_submit(Message::SavePreset),
            small_button("Save current", named.then_some(Message::SavePreset)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ])
}
