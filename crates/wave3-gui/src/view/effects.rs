use super::*;
use iced::widget::column;
use wave3_sound::EFFECTS_MIC;
use wave3_sound::prefs::{Effects, LowCut};

pub fn page(app: &App, wide: bool) -> Element<'_, Message> {
    let e = app.sound.effects;
    let running = app.graph.as_ref().is_some_and(|g| g.node(EFFECTS_MIC).is_some());
    let plugged_in = app.graph.as_ref().is_some_and(|g| g.wave3_mic().is_some());
    let status = if !e.on {
        "Adds a second mic called \"Wave:3 with effects\". Your normal mic stays as it is."
    } else if app.service_stopped {
        "The background service isn't running, so the effects are off right now."
    } else if running {
        "Pick \"Wave:3 with effects\" as your mic in Discord or OBS."
    } else if app.graph.is_some() && !plugged_in {
        "Plug in your Wave:3 to start."
    } else {
        starting(app)
    };

    let tone = |label, value: f64, with: fn(Effects, f64) -> Effects| {
        slide(
            label,
            -12.0..=12.0,
            0.5,
            value,
            if value == 0.0 { "0 dB".into() } else { format!("{value:+.1} dB") },
            Some((move |v| Message::EffectsMoving(with(e, v)), Message::EffectsDone)),
        )
    };
    let low_cut = [("Off", LowCut::Off), ("80 Hz", LowCut::Gentle), ("120 Hz", LowCut::Strong)]
        .map(|(label, low_cut)| {
            (label, e.low_cut == low_cut, Message::Effects(Effects { low_cut, ..e }))
        });
    let noise = app
        .noise_plugin
        .then_some(move |on| Message::Effects(Effects { noise_removal: on, ..e }));
    let about_noise = if app.noise_plugin {
        "Fans, keyboards and other noise"
    } else {
        "Needs the RNNoise plugin, which isn't installed"
    };

    let left = column![group("Clean up", column![
        switch("Remove background noise", about_noise, e.noise_removal && app.noise_plugin, noise),
        labeled("Low cut", choices(low_cut, true)),
        hint("80 Hz for talking up close, 120 Hz from further away."),
    ]),
    group("Even out", column![
        slide(
            "Compressor",
            0.0..=100.0,
            5.0,
            e.compressor,
            format!("{:.0}%", e.compressor),
            Some((
                move |compressor| Message::EffectsMoving(Effects { compressor, ..e }),
                Message::EffectsDone,
            )),
        ),
        hint("Makes quiet and loud parts more alike."),
    ])]
    .spacing(16);
    let flat = Effects { on: e.on, ..Default::default() };
    let right = column![group("Tone", column![
        tone("Bass", e.bass, |e, bass| Effects { bass, ..e }),
        tone("Mid", e.mid, |e, mid| Effects { mid, ..e }),
        tone("Treble", e.treble, |e, treble| Effects { treble, ..e }),
    ]),
    row![
        small_button("Reset all effects", (e != flat).then_some(Message::Effects(flat))),
    ]]
    .spacing(16);
    column![
        group("Effects mic", column![switch(
            "Use voice effects",
            status,
            e.on,
            Some(move |on| Message::Effects(Effects { on, ..e })),
        )]),
        columns(wide, left.into(), right.into()),
    ]
    .spacing(16)
    .into()
}
