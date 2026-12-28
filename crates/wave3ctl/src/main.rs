//! wave3ctl: the command line for the Wave:3.

use clap::{CommandFactory, Parser, Subcommand};
use futures_lite::StreamExt;
use std::path::PathBuf;
use std::process::ExitCode;
use wave3_device::{Connector, UDEV_RELOAD, UDEV_RULE, UDEV_RULE_PATH, read_only_reason, update};
use wave3_device::{system::{self, AnyConnector}, usb::UsbConnector};
use wave3_ipc::{Snapshot, Status, Wave3Proxy, explain};
use wave3_proto::Field;
use wave3_sound::{backup, presets};

/// Printed by `--version`; `-V` prints the number alone.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nMade by ", env!("CARGO_PKG_AUTHORS"),
    "\nMIT License, no warranty",
    "\n", env!("CARGO_PKG_HOMEPAGE"),
    "\n", env!("CARGO_PKG_REPOSITORY"),
);

#[derive(Parser)]
#[command(
    version,
    long_version = LONG_VERSION,
    about = "Control an Elgato Wave:3 microphone",
    after_help = "Run 'wave3ctl help' for all settings and some examples.",
    after_long_help = overview(),
    disable_help_subcommand = true
)]
struct Cli {
    /// Talk to the mic without the background service, such as when it isn't running
    #[arg(long, global = true)]
    direct: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the mic and all its settings
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Print one setting
    Get { setting: String },
    /// Change one setting, e.g. `set gain 24` or `set clipguard on`
    #[command(after_help = settings_help())]
    Set {
        setting: String,
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Flip an on/off setting, e.g. `toggle mute`
    Toggle { setting: String },
    /// Print changes as they happen, including ones made on the mic
    Watch,
    /// Remember the mic's current settings for the next plug-in
    Save,
    /// Write the remembered settings to the mic now
    Restore,
    /// Forget all remembered settings
    Forget,
    /// Use a preset saved in the window, or list them all
    Preset { name: Option<String> },
    /// Save your presets, voice effects, volumes and settings to a file
    Backup { file: PathBuf },
    /// Replace them with the ones in a file made by `backup`
    RestoreBackup { file: PathBuf },
    /// Show how to let your user control the mic (needed once)
    Setup,
    /// Explain everything, or one command or setting, e.g. `help gain`
    Help { topic: Option<String> },
}

/// Name, what it can be set to, and what it does.
const SETTINGS: [(Field, &str, &str); 10] = [
    (Field::Gain, "0 to 40 (dB)", "How loud the mic picks you up."),
    (Field::Mute, "on, off", "Silences the mic, like touching its top."),
    (Field::Clipguard, "on, off", "Keeps sudden loud sounds from distorting."),
    (Field::LowCut, "on, off", "Removes deep rumble, such as traffic or a bumped desk."),
    (Field::HeadphoneVolume, "-60 to 0 (dB)", "Volume of the headphones plugged into the mic."),
    (Field::HeadphoneMute, "on, off", "Silences the headphones plugged into the mic."),
    (
        Field::MonitorMix,
        "0 (mic only) to 100 (computer only)",
        "What you hear in the headphones plugged into the mic.",
    ),
    (Field::Dial, "mic, headphone, mix", "What turning the dial changes."),
    (Field::LedFlip, "on, off", "Turns the light ring around, for a mic mounted upside down."),
    (Field::GainLock, "on, off", "Stops apps from changing the gain."),
];

fn settings_help() -> String {
    let lines = SETTINGS.map(|(field, values, _)| format!("  {:<18}{values}", field.name()));
    format!("Settings:\n{}", lines.join("\n"))
}

fn overview() -> String {
    format!(
        "{}

Examples:
  wave3ctl status                     show the mic and all its settings
  wave3ctl set gain 24                set the gain to 24 dB
  wave3ctl toggle mute                mute, or unmute
  wave3ctl preset Streaming           use a preset, with its voice effects
  wave3ctl backup ~/wave3-backup.json save everything to a file
  wave3ctl help gain                  explain one setting

More: man wave3ctl",
        settings_help()
    )
}

/// What `help TOPIC` prints.
fn help(topic: Option<&str>) -> Result<String, String> {
    let mut all = Cli::command();
    all.build();
    let Some(topic) = topic else { return Ok(all.render_long_help().to_string()) };
    if let Some((field, values, about)) = SETTINGS.iter().find(|(f, ..)| f.name() == topic) {
        let example = values.split([' ', ',']).next().unwrap_or_default();
        return Ok(format!(
            "{about}\n\nCan be: {values}\n\nRead it:   wave3ctl get {field}\nChange it: wave3ctl set {field} {example}\n"
        ));
    }
    match all.find_subcommand_mut(topic) {
        Some(command) => Ok(command.render_long_help().to_string()),
        None => Err(format!(
            "there is no command or setting called '{topic}'; 'wave3ctl help' lists them all"
        )),
    }
}

/// Shell command that installs the udev rule. Used by `setup`.
fn setup_command() -> String {
    let rule = UDEV_RULE.lines().find(|l| l.starts_with("SUBSYSTEM")).unwrap_or_default();
    let reload = UDEV_RELOAD.replace("udevadm", "sudo udevadm");
    format!("echo '{rule}' | sudo tee {UDEV_RULE_PATH} && {reload}")
}

fn print_status(s: &Snapshot) {
    match s.status {
        Status::Ready => println!("Wave:3 connected (firmware {}, control version {})", s.firmware, s.api),
        Status::ReadOnly => println!("Wave:3 connected, read-only: {}", s.detail),
        _ => return println!("{}", s.detail),
    }
    let unit = |f| match f {
        Field::Gain | Field::HeadphoneVolume => " dB",
        Field::MonitorMix => "% computer",
        _ => "",
    };
    for f in Field::ALL {
        println!("  {:<18}{}{}", f.name(), s.text(f), unit(f));
    }
    println!("  {:<18}{}", "remembered", match s.remembered {
        0 => "nothing yet".into(),
        n => format!("{n} settings"),
    });
}

fn print_state(s: &Snapshot, json: bool) -> Result<(), String> {
    if json {
        println!("{}", serde_json::to_string_pretty(s).map_err(|e| e.to_string())?);
    } else {
        print_status(s);
    }
    Ok(())
}

fn flipped(s: &Snapshot, name: &str) -> Result<(Field, &'static str), String> {
    let field: Field = name.parse().map_err(|e| format!("{e}"))?;
    if !field.is_bool() {
        return Err(format!("{field} isn't an on/off setting"));
    }
    Ok((field, if s.text(field) == "on" { "off" } else { "on" }))
}

/// Fail for a mic whose settings can't be read, instead of printing zeros.
fn readable(s: Snapshot) -> Result<Snapshot, String> {
    if s.has_settings() { Ok(s) } else { Err(s.detail) }
}

fn direct(command: Command) -> Result<(), String> {
    let mut mic = AnyConnector::new(UsbConnector).connect().map_err(|e| e.to_string())?;
    let config = mic.read_config().map_err(|e| e.to_string())?;
    let mut s = Snapshot::default();
    s.fill(mic.version(), &config);
    let reason = read_only_reason(mic.version(), &config);
    s.status = if reason.is_some() { Status::ReadOnly } else { Status::Ready };
    s.detail = reason.unwrap_or_default();

    let (field, text) = match command {
        Command::Status { json } => return print_state(&s, json),
        Command::Get { setting } => {
            let field: Field = setting.parse().map_err(|e| format!("{e}"))?;
            println!("{}", s.text(field));
            return Ok(());
        }
        Command::Set { setting, value } => (setting.parse().map_err(|e| format!("{e}"))?, value),
        Command::Toggle { setting } => {
            let (field, value) = flipped(&s, &setting)?;
            (field, value.to_string())
        }
        _ => return Err("this command needs the background service; leave out --direct".into()),
    };
    let value = field.parse_value(&text).map_err(|e| e.to_string())?;
    let after = update(&mut *mic, &[(field, value)]).map_err(|e| e.to_string())?;
    println!("{field} {}", after.get(field).unwrap_or(value));
    Ok(())
}

async fn through_service(command: Command) -> Result<(), String> {
    let err = |e: zbus::Error| explain(&e);
    let bus = zbus::Connection::session().await.map_err(err)?;
    let mic = Wave3Proxy::new(&bus).await.map_err(err)?;
    match command {
        Command::Status { json } => print_state(&mic.get_state().await.map_err(err)?, json)?,
        Command::Get { setting } => {
            let field: Field = setting.parse().map_err(|e| format!("{e}"))?;
            println!("{}", readable(mic.get_state().await.map_err(err)?)?.text(field));
        }
        Command::Set { setting, value } => {
            println!("{setting} {}", mic.set(&setting, &value).await.map_err(err)?);
        }
        Command::Toggle { setting } => {
            let state = readable(mic.get_state().await.map_err(err)?)?;
            let (field, value) = flipped(&state, &setting)?;
            println!("{field} {}", mic.set(field.name(), value).await.map_err(err)?);
        }
        Command::Watch => {
            let mut changes = mic.receive_state_changed().await.map_err(err)?;
            let mut last = mic.get_state().await.map_err(err)?;
            print_status(&last);
            while let Some(change) = changes.next().await {
                let s = change.args().map_err(err)?.state().clone();
                if s.status != last.status {
                    print_status(&s);
                } else {
                    for f in Field::ALL.into_iter().filter(|f| s.text(*f) != last.text(*f)) {
                        println!("{f} {}", s.text(f));
                    }
                }
                last = s;
            }
        }
        Command::Save => println!("remembered {} settings", mic.save().await.map_err(err)?),
        Command::Restore => {
            mic.restore().await.map_err(err)?;
            println!("restored");
        }
        Command::Forget => {
            mic.forget().await.map_err(err)?;
            println!("forgotten");
        }
        Command::Preset { name } => {
            let path = presets::path().ok_or("HOME is not set")?;
            let all = presets::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let Some(name) = name else {
                all.keys().for_each(|name| println!("{name}"));
                return Ok(());
            };
            let preset = all.get(&name).ok_or_else(|| format!("there is no preset called '{name}'"))?;
            for (setting, value) in presets::settings(preset) {
                mic.set(setting.name(), value).await.map_err(err)?;
            }
            let sound = wave3_sound::prefs::SoundPrefs::path().ok_or("HOME is not set")?;
            presets::apply_effects(&sound, preset)?;
            println!("now using {name}");
        }
        Command::Setup | Command::Help { .. } | Command::Backup { .. } | Command::RestoreBackup { .. } => {
            unreachable!("handled in main")
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Setup if system::available() => {
            println!("Nothing to do: the installed package already takes care of it.");
            Ok(())
        }
        Command::Setup => {
            println!("Run this once, in a terminal:\n\n{}\n", setup_command());
            println!("If the mic still isn't reachable afterwards, unplug it and plug it back in.");
            Ok(())
        }
        Command::Help { topic } => help(topic.as_deref()).map(|text| print!("{text}")),
        command if cli.direct => direct(command),
        Command::Backup { file } => {
            backup::save(&file).map(|()| println!("saved to {}", file.display()))
        }
        Command::RestoreBackup { file } => backup::restore(&file).map(|undo| {
            println!("restored; what you had before is in {}", undo.display());
        }),
        command => zbus::block_on(through_service(command)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wave3ctl: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_explains_every_command_and_setting() {
        let all = help(None).unwrap();
        for field in Field::ALL {
            assert!(all.contains(field.name()), "{field} is missing");
            assert!(help(Some(field.name())).unwrap().contains("wave3ctl set"));
        }
        for command in Cli::command().get_subcommands() {
            assert!(all.contains(command.get_name()));
            assert!(help(Some(command.get_name())).unwrap().contains("Usage"));
        }
        assert!(help(Some("nonsense")).is_err());
    }

    #[test]
    fn the_man_page_has_every_command_and_setting() {
        let page = include_str!("../../../packaging/wave3ctl.1").replace("\\-", "-");
        let titles: Vec<_> = page
            .lines()
            .filter_map(|line| line.strip_prefix(".B"))
            .filter_map(|line| line.split_whitespace().find(|word| !["I", "R"].contains(word)))
            .collect();
        for field in Field::ALL {
            assert!(titles.contains(&field.name()), "{field} is missing");
        }
        for command in Cli::command().get_subcommands() {
            assert!(titles.contains(&command.get_name()), "{} is missing", command.get_name());
        }
    }

    #[test]
    fn the_examples_for_settings_can_really_be_set() {
        for (field, values, _) in SETTINGS {
            let example = values.split([' ', ',']).next().unwrap();
            assert!(field.parse_value(example).is_ok(), "{field} {example}");
        }
    }
}
