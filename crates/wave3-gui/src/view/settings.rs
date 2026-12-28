use super::*;
use crate::colors::Shades;
use iced::widget::column;
use iced::{Color, border};
use wave3_ipc::prefs::{Look, Prefs, Size, TrayClick};

pub fn page(app: &App, wide: bool) -> Element<'_, Message> {
    let prefs = app.prefs;
    let prefer = Message::Prefer;
    let look = [("System", Look::System), ("Light", Look::Light), ("Dark", Look::Dark)]
        .map(|(label, look)| (label, prefs.look == look, prefer(Prefs { look, ..prefs })));
    let size = [("Normal", Size::Normal), ("Large", Size::Large), ("Larger", Size::Larger)]
        .map(|(label, size)| (label, prefs.size == size, prefer(Prefs { size, ..prefs })));
    let click = [("Open window", TrayClick::Open), ("Mute mic", TrayClick::Mute)]
        .map(|(label, tray_click)| {
            (label, prefs.tray_click == tray_click, prefer(Prefs { tray_click, ..prefs }))
        });

    let mic = mic_of(app);
    let can_write = mic.is_some_and(|s| s.status == Status::Ready);
    let lights = mic.map(|s| {
        group("Lights", column![switch(
            "Flip lights",
            "For a mic mounted upside down",
            s.led_flip,
            can_write.then_some(|on| Message::Switch(Field::LedFlip, on)),
        )])
    });
    let remembered = app.state.as_ref().map_or(0, |s| s.remembered);
    let count = match remembered {
        0 => "Nothing is remembered yet. Changes you make in this app are added as you go.".into(),
        n => format!("{n} are remembered. Changes made with the dial aren't, unless you save them."),
    };

    let left = column![
        group("Tray icon", column![
            switch(
                "Show the tray icon",
                "Mute the mic from your panel",
                prefs.tray,
                Some(move |tray| prefer(Prefs { tray, ..prefs })),
            ),
            prefs.tray.then(|| labeled("Clicking it", choices(click, true))),
        ]),
        shortcuts(app),
        lights,
    ]
    .spacing(16);
    let right = column![
        group("Remembered mic settings", column![
            switch(
                "Put them back automatically",
                "After unplugging, restarting or sleep",
                prefs.restore,
                Some(move |restore| prefer(Prefs { restore, ..prefs })),
            ),
            hint(count),
            row![
                small_button("Save all as they are now", can_write.then_some(Message::Save)),
                small_button("Forget", (remembered > 0).then_some(Message::Forget)),
            ]
            .spacing(8),
        ]),
        group("Backup", column![
            hint("Everything you've set up here, in one file."),
            row![
                small_button("Save a backup", (!app.busy).then_some(Message::SaveBackup)),
                small_button("Restore one", (!app.busy).then_some(Message::RestoreBackup)),
            ]
            .spacing(8),
            app.backup.as_deref().map(hint),
        ]),
    ]
    .spacing(16);
    let appearance = group("Appearance", column![
        columns(
            wide,
            labeled("Mode", choices(look, true)),
            labeled("Size", choices(size, true)),
        ),
        color_cards(app, wide),
    ]);
    column![appearance, columns(wide, left.into(), right.into()), about(mic)].spacing(16).into()
}

fn shortcuts(app: &App) -> Element<'_, Message> {
    let prefs = app.prefs;
    let about = if !prefs.shortcuts {
        "Mute or push-to-talk, from any app"
    } else if app.service_stopped {
        "The background service isn't running, so they're off right now."
    } else {
        &app.shortcuts
    };
    group("Keyboard shortcuts", column![
        switch(
            "Use keyboard shortcuts",
            about,
            prefs.shortcuts,
            Some(move |shortcuts| Message::Prefer(Prefs { shortcuts, ..prefs })),
        ),
        prefs.shortcuts.then(|| small_button("Change keys", Some(Message::ChangeShortcuts))),
    ])
}

fn color_cards(app: &App, wide: bool) -> Element<'_, Message> {
    let prefs = app.prefs;
    let mut cards = colors::ALL
        .map(|(colors, name)| {
            let picture = preview(colors::shades(colors, app.dark()));
            button(column![picture, text(name).size(SMALL)].spacing(5))
                .padding(6)
                .width(Fill)
                .style(style::swatch(prefs.colors == colors))
                .on_press(Message::Prefer(Prefs { colors, ..prefs }))
                .into()
        })
        .into_iter();
    let per_row = if wide { colors::ALL.len() } else { 3 };
    let mut rows = column![].spacing(8);
    while cards.len() > 0 {
        let mut line = row(cards.by_ref().take(per_row)).spacing(8);
        // Keep the cards of an unfinished row as wide as the others.
        if cards.len() == 0 && !wide {
            line = line.push(space::horizontal());
        }
        rows = rows.push(line);
    }
    rows.into()
}

/// A tiny drawing of the window.
fn preview<'a>(shades: &'static Shades) -> Element<'a, Message> {
    let bar = |width: f32, height: f32, color: Color| {
        container(space()).width(width).height(height).style(move |_| {
            container::Style::default().background(color).border(border::rounded(height / 2.0))
        })
    };
    let (text, primary) = (shades.palette.text, shades.palette.primary);
    let side = column![
        bar(14.0, 4.0, primary),
        bar(14.0, 3.0, text.scale_alpha(0.35)),
        bar(14.0, 3.0, text.scale_alpha(0.35)),
    ]
    .spacing(5);
    let card = column![
        bar(44.0, 4.0, text.scale_alpha(0.85)),
        bar(30.0, 3.0, text.scale_alpha(0.45)),
        row![bar(20.0, 5.0, primary), bar(10.0, 5.0, shades.palette.success)].spacing(4),
    ]
    .spacing(4);
    let fill = |color: Color| {
        move |_: &iced::Theme| {
            container::Style::default().background(color).border(border::rounded(3))
        }
    };
    container(row![
        container(side).padding(6).height(Fill).style(fill(shades.sidebar)),
        container(container(card).padding([4, 6]).width(Fill).height(Fill).style(fill(shades.raised)))
            .padding(4),
    ])
    .padding(1)
    .width(Fill)
    .height(38)
    .style(|_| style::preview(shades))
    .into()
}

const APP: &str = env!("CARGO_PKG_VERSION");

fn about<'a>(mic: Option<&Snapshot>) -> Element<'a, Message> {
    let link = |label, address| {
        button(text(label).size(SMALL)).padding(0).style(style::link).on_press(Message::Open(address))
    };
    row![
        column![
            hint(concat!("Made by ", env!("CARGO_PKG_AUTHORS"), ". MIT License.")),
            hint(match mic {
                Some(s) => format!("Version {APP}. Mic firmware {}, control version {}.", s.firmware, s.api),
                None => format!("Version {APP}."),
            }),
        ]
        .width(Fill),
        link("Website", env!("CARGO_PKG_HOMEPAGE")),
        link("Source code", env!("CARGO_PKG_REPOSITORY")),
    ]
    .spacing(16)
    .padding([0, 4])
    .into()
}
