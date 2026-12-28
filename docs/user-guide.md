# User guide

- [Quick start](#quick-start)
- [Install](#install)
- [Allow access](#allow-access)
- [The window](#the-window)
- [Mixer](#mixer)
- [Voice effects](#voice-effects)
- [Settings](#settings)
- [The tray icon](#the-tray-icon)
- [The command line](#the-command-line)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Back up and restore](#back-up-and-restore)
- [What is remembered](#what-is-remembered)
- [Update or uninstall](#update-or-uninstall)

## Quick start

1. [Install the app](#install) and open **Wave:3** from your app menu.
2. If it says your mic needs permission, click [**Allow access**](#allow-access).
3. Click **Auto gain** and talk the way you normally do until it's done.
4. Click **Hear yourself** to check how you sound.
5. Type a name under **Presets** and click **Save current**, so you can always come back to this.

## Install

You need:

- Rust 1.89 or newer, to build the app
- libusb
- PipeWire and WirePlumber, for the level meter, the mixer and voice effects
- polkit (`pkexec`), for the **Allow access** button
- xdg-desktop-portal, for keyboard shortcuts and the backup window. Most desktops already have it

| System | Packages |
| --- | --- |
| Arch, CachyOS | `rust libusb pipewire pipewire-audio wireplumber polkit` |
| Debian, Ubuntu | `build-essential pkg-config libusb-1.0-0-dev pipewire-bin wireplumber pkexec`, and Rust from [rustup.rs](https://rustup.rs) if yours is older than 1.89 |
| Fedora | `cargo pkgconf-pkg-config libusb1-devel pipewire-utils wireplumber polkit` |

The app is used on CachyOS, and every change is built and tested on Ubuntu. Nobody has tried it on
Fedora yet.

From the project folder:

```bash
./install.sh
```

It installs for your user only and doesn't ask for a password:

| What | Where |
| --- | --- |
| Programs | `~/.local/bin/` |
| App menu entry | `~/.local/share/applications/` |
| Icons | `~/.local/share/icons/hicolor/` |
| Background service | `~/.config/systemd/user/wave3d.service` |
| Man page | `~/.local/share/man/man1/wave3ctl.1` |
| Tray icon at login | `~/.config/autostart/wave3-tray.desktop` |

The background service starts right away. The tray icon appears when you open the window, and at
every login after that.

### Install as a package instead

A package is the safer choice. It adds a small system service that is the only program allowed near the
mic's USB side, so there is no **Allow access** step, and other programs can't send the mic anything
odd. This builds one for the system you're on, in `target/packages/`:

```bash
packaging/build.sh
```

| System | Install it | Remove it |
| --- | --- | --- |
| Arch, CachyOS | `sudo pacman -U target/packages/*.pkg.tar.zst` | `sudo pacman -R wave3-app` |
| Debian, Ubuntu | `sudo apt install ./target/packages/*.deb` | `sudo apt remove wave3-app` |
| Fedora | `sudo dnf install ./target/packages/*.rpm` | `sudo dnf remove wave3-app` |

Building on Fedora also needs `rpm-build`. The Debian and Fedora packages haven't been used with a
real mic yet.

Use either a package or `./install.sh`, not both. If you used `./install.sh` before, run
`./install.sh --uninstall` first, because its copy would be used instead of the package's.

If you ever clicked **Allow access**, also remove the rule it added. The package doesn't need it, and
it lets every program you run talk to the mic:

```bash
sudo rm /etc/udev/rules.d/70-wave3.rules
```

Then unplug the mic and plug it back in.

## Allow access

Only for a copy from `./install.sh`. Packages take care of this.

<img src="images/allow-access.png" alt="The message Your mic needs permission, with an Allow access button" width="720">

Linux lets only the administrator change the mic's settings. Sound works without this, but no app
running as you can set the gain.

Open **Wave:3** from the app menu and click **Allow access**. After you enter your password, it adds
one rule, `/etc/udev/rules.d/70-wave3.rules`, that lets whoever is logged in at the computer control
this one mic. You only do this once.

The password prompt says it wants to run `/bin/sh`. That is this app adding the rule. It can't show its
own name there, because nothing of it is installed for the whole computer yet.

To do it by hand, run `wave3ctl setup` and paste the command it prints.

If the window still says the mic needs permission, unplug the mic and plug it back in.

## The window

<img src="images/window.png" alt="The Microphone page: gain, level, processing, headphones, dial and presets" width="720">

The pages are on the left. The mute button below them is always there and does the same as tapping
the top of the mic.

On the **Microphone** page, changes reach the mic as you make them. Turning the dial or tapping the
mic updates the window too.

| Setting | What it does |
| --- | --- |
| **Gain** | How much the mic is amplified, 0 to 40 dB |
| **Test** | Shows your level live. The line on the bar is your latest peak |
| **Auto gain** | Listens for 6 seconds while you talk, then sets the gain for you |
| **Hear yourself** | Records 5 seconds and plays them back on your default output. With voice effects on, you hear those too |
| **Clipguard** | Catches sudden loud peaks so they don't distort |
| **Low cut** | Removes rumble and desk bumps |
| **Gain lock** | Stops other apps from changing the gain |
| **Volume** | Headphone volume, -60 to 0 dB |
| **You hear** | What you hear in the headphones: your own mic, the computer, or a mix |
| **Mute headphones** | Silences the headphone output |
| **Dial** | What turning the dial changes: mic gain, headphones or mix |

### Set your gain

Click **Auto gain** and talk the way you normally do until it's done. Or do it by hand:

1. Click **Test** and talk normally.
2. Move **Gain** until your peaks reach the green mark under the bar, around -12 dB.
3. If it says **Too loud**, turn the gain down.
4. Click **Stop**.

Nothing you say is ever saved to disk. **Test** and **Auto gain** only measure how loud you are, and
the clip from **Hear yourself** is gone once it has played. Opening another page or closing the window
stops the meter too.

### Presets

A preset keeps your voice effects and all mic settings except mute and the dial. Set everything up, type
a name and click **Save current**. Click a preset to use it. Saving under the same name replaces it.

Presets are also in the tray menu, and `wave3ctl preset Calls` uses one from a terminal.

## Mixer

<img src="images/mixer.png" alt="The Mixer page: devices, and two volumes for each app" width="720">

- **Sound plays on** and **Default mic** change what your whole desktop uses.
- **Volumes** lists every app that is making sound, each with its own volume and mute.

### Separate stream mix

Turn this on if you stream or record and want your viewers to hear something different from you, for
example no Discord, or quieter music.

1. Turn on **Separate stream mix**. Every app now has two volumes: **You hear** and **Your stream
   hears**. Your mic has one for the stream.
2. In OBS, add an **Audio Input Capture** and pick **Wave:3 Stream Mix**.
3. Turn off OBS's own **Desktop Audio** and mic, or your viewers hear everything twice.

Good to know:

- The mix has room for 8 apps at a time. Others play normally but aren't in it.
- An app that you gave its own output device stays on that device and isn't in the mix.
- Muting the mic itself mutes it for the stream too.
- Turning the mix off puts every app back to playing normally.
- Volumes are kept for the next time an app plays. **Forget closed apps** appears when there are some for
  apps that aren't playing, and removes those.

## Voice effects

<img src="images/effects.png" alt="The Voice effects page: noise removal, low cut, tone and compressor" width="720">

Turning this on adds a second mic called **Wave:3 with effects**. Pick it in Discord, OBS or any
other app. The normal mic stays as it is, so an app that uses that one hears no effects.

| Setting | What it does |
| --- | --- |
| **Remove background noise** | Removes fans, keyboards and other noise. Needs the [RNNoise plugin](#install-the-noise-removal-plugin) |
| **Low cut** | Removes low rumble below 80 or 120 Hz. This is separate from the mic's own low cut, so you only need one |
| **Bass, Mid, Treble** | Makes each part of your voice up to 12 dB louder or quieter |
| **Compressor** | Brings quiet and loud parts closer together |

### Install the noise removal plugin

**Remove background noise** uses a free plugin that isn't part of the app. The switch is gray until the
plugin is installed. Reopen the window afterwards.

| System | How to get it |
| --- | --- |
| Arch, CachyOS | `sudo pacman -S noise-suppression-for-voice` |
| openSUSE Tumbleweed | `sudo zypper install noise-suppression-for-voice` |
| Fedora | Not in Fedora itself. The community repository [ycollet/audinux](https://copr.fedorainfracloud.org/coprs/ycollet/audinux/) has it as `ladspa-noise-suppression-for-voice` |
| Debian, Ubuntu | No package. Add it by hand, as below |

By hand, on any system:

1. Download `linux-rnnoise.zip` from the plugin's
   [releases page](https://github.com/werman/noise-suppression-for-voice/releases) and unpack it.
2. Find `librnnoise_ladspa.so` in it. In that folder, run:

   ```bash
   sudo install -Dm644 librnnoise_ladspa.so /usr/local/lib/ladspa/librnnoise_ladspa.so
   ```

This has only been tried on CachyOS. Neither the community repository nor the plugin is run by us.

### Where these choices are kept

Choices for the mixer and effects are kept in `~/.config/wave3/sound.json`, and presets in
`~/.config/wave3/presets.json`.

## Settings

<img src="images/settings.png" alt="The Settings page: theme, tray icon, shortcuts, remembered settings and backup" width="720">

Changes apply right away.

| Setting | What it does |
| --- | --- |
| **Mode** | Light, dark, or the same as your desktop |
| **Color cards** | The colors: Standard, Nord, Dracula, Catppuccin or Gruvbox. Each has a light and a dark version |
| **Size** | Makes everything in the window larger |
| **Show the tray icon** | Turns the tray icon on or off, also at login |
| **Clicking it** | Whether a click on the tray icon opens the window or mutes the mic |
| **Use keyboard shortcuts** | Turns on [shortcuts that work in every app](#keyboard-shortcuts) |
| **Flip lights** | Turns the light ring around, for a mic mounted upside down |
| **Put them back automatically** | Whether [remembered settings](#what-is-remembered) go back to the mic after unplugging, restarting or sleep |
| **Save a backup**, **Restore one** | Puts everything in one file, or [back again](#back-up-and-restore) |

*Flip lights* only shows while a mic is connected.

The version, author and license are here too. These choices are kept in
`~/.config/wave3/settings.json`. Delete that file to go back to the defaults.

## The tray icon

- **Click:** opens the window
- **Middle click:** mutes or unmutes
- **Right click:** a menu with mute, presets, open and quit

You can swap the first two, or turn the icon off, in [Settings](#settings).

The icon shows a crossed-out microphone when the mic is muted or can't be controlled. Hover over it
to see which.

## The command line

```bash
wave3ctl status
```

| Command | What it does |
| --- | --- |
| `wave3ctl status` | Shows the mic and every setting. Add `--json` for scripts |
| `wave3ctl get gain` | Prints one setting |
| `wave3ctl set gain 24` | Changes one setting |
| `wave3ctl toggle mute` | Flips an on/off setting |
| `wave3ctl watch` | Prints changes as they happen, until you press Ctrl+C |
| `wave3ctl save` | Remembers all current settings |
| `wave3ctl restore` | Writes the remembered settings to the mic now |
| `wave3ctl forget` | Forgets all remembered settings |
| `wave3ctl preset Calls` | Uses a preset, with its voice effects. Without a name, lists them all |
| `wave3ctl backup FILE` | Saves [everything](#back-up-and-restore) to a file |
| `wave3ctl restore-backup FILE` | Replaces everything with what is in the file |
| `wave3ctl setup` | Shows how to allow access by hand |
| `wave3ctl help` | Explains everything, or one command or setting, such as `wave3ctl help gain` |

`man wave3ctl` has all of this too.

Settings you can use with `get` and `set`:

| Name | Values |
| --- | --- |
| `gain` | 0 to 40, in dB |
| `mute` | `on`, `off` |
| `clipguard` | `on`, `off` |
| `low-cut` | `on`, `off` |
| `headphone-volume` | -60 to 0, in dB |
| `headphone-mute` | `on`, `off` |
| `monitor-mix` | 0 (mic only) to 100 (computer only) |
| `dial` | `mic`, `headphone`, `mix` |
| `led-flip` | `on`, `off` |
| `gain-lock` | `on`, `off` |

Gain and headphone volume move in steps of 0.5, and the mix in steps of 5. Other values are rounded
to the nearest step.

`--direct` talks to the mic without the background service, for example
`wave3ctl --direct status`. It works with `status`, `get`, `set` and `toggle`. Changes made this way
aren't remembered.

A command that fails prints the reason and exits with code 1 (2 if the command itself was mistyped).

## Keyboard shortcuts

Turn on **Use keyboard shortcuts** in **Settings**. Your desktop then asks which keys to use:

| Shortcut | What it does |
| --- | --- |
| **Mute or unmute the mic** | Suggests Ctrl+Alt+M |
| **Talk while held** | Push-to-talk: opens the mic while you hold the key and mutes it when you let go. You pick the key |

They work in every app, also while the window is closed. For push-to-talk, mute the mic first.

**Settings** shows which keys are in use, and **Change keys** opens your desktop's window for them. If
you say no when your desktop asks, the switch goes off again. If your desktop stops watching the keys
while you talk, the mic is muted.

This needs a desktop with the "global shortcuts" portal, such as KDE Plasma or a recent GNOME. The app
never sees any other keys you press.

### Without the portal

On other desktops, make a shortcut in the desktop's own settings that runs this, with your own user
name. A package puts the program in `/usr/bin/` instead:

```text
/home/YOU/.local/bin/wave3ctl toggle mute
```

A preset works the same way, with `wave3ctl preset Calls`. Push-to-talk isn't possible like this.

## Back up and restore

**Settings → Save a backup** puts everything you set up in one file:

- presets, with their voice effects
- voice effects, app volumes and the stream mix
- everything on the **Settings** page
- the remembered mic settings

**Restore one** replaces all of that with what is in the file. What you had before is saved first, in
`~/.local/state/wave3/before-restore.json`. To undo a restore, restore that file.

The file is plain text and contains the names of your presets and of apps whose volume you changed.

From a terminal:

```bash
wave3ctl backup ~/wave3-backup.json
```

```bash
wave3ctl restore-backup ~/wave3-backup.json
```

## What is remembered

| | Comes back after unplugging or restarting? |
| --- | --- |
| Changes made in the window or with `wave3ctl` | Yes |
| Changes made with the dial | Only after **Settings → Save all as they are now** |
| Mute | Never, so the mic can't come back muted without you noticing |
| What the dial controls | Never |

Some desktops set the mic's volume a few seconds after it is plugged in, which changes the gain. The
app checks again after 2.5 and 5 seconds and puts your setting back.

If you turn off **Put them back automatically**, the list is kept but not used. `wave3ctl restore`
still puts it back when you ask.

**Forget** clears the list. It doesn't change the mic.

The list is kept in `~/.local/state/wave3/state.json`, which only you can read.

## Update or uninstall

To update, get the new version of this folder and run `./install.sh` again. Your settings and access
stay as they are. The tray icon switches to the new version by itself.

To uninstall:

```bash
./install.sh --uninstall
```

The service and the tray icon stop within a few seconds.

Some things are left in place in case you reinstall. To remove your remembered mic settings,
presets and app settings:

```bash
rm -r ~/.local/state/wave3 ~/.config/wave3
```

If you used **Allow access**, take away its rule with this and then unplug the mic:

```bash
sudo rm /etc/udev/rules.d/70-wave3.rules
```
