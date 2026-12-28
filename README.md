<img src="packaging/org.aetherassembly.Wave3.svg" alt="" width="96">

# Wave:3 for Linux

A settings app for the Elgato Wave:3 microphone. Change gain, Clipguard, low cut, headphone volume and monitor mix from a window, the tray or the command line.

Your settings come back after you unplug the mic or restart. It also has app volumes, voice effects and a separate mix for your stream. It works offline, with no account and no telemetry.

## Screenshots

Click one to open it.

<details>
<summary>Microphone</summary>
<br>
<img src="docs/images/window.png" alt="The Microphone page: gain, level, processing, headphones, dial and presets" width="720">
</details>

<details>
<summary>Mixer</summary>
<br>
<img src="docs/images/mixer.png" alt="The Mixer page: devices, and two volumes for each app" width="720">
</details>

<details>
<summary>Voice effects</summary>
<br>
<img src="docs/images/effects.png" alt="The Voice effects page: noise removal, low cut, tone and compressor" width="720">
</details>

<details>
<summary>Settings</summary>
<br>
<img src="docs/images/settings.png" alt="The Settings page: theme, size, tray icon and remembered mic settings" width="720">
</details>

> **Status:** everything works with one real Wave:3 so far, with firmware 1.2.4 (control version 5.4), on CachyOS. The Debian and Fedora packages haven't been tried on those systems yet.

## What it does

- **Microphone:** gain, mute, Clipguard, low cut, gain lock, headphone volume, monitor mix and the light ring
- **Level meter and auto gain:** see how loud you are, or talk for 6 seconds and let the app set the gain
- **Presets:** switch between setups from the window, the tray or a keyboard shortcut
- **App volumes:** a volume and mute for each app that is playing
- **Separate stream mix:** a second volume for each app that only your stream hears
- **Voice effects:** noise removal, low cut, tone and a compressor, on an extra mic that any app can use
- **Themes:** light and dark, with Standard, Nord, Dracula, Catppuccin and Gruvbox colors

## Try it without installing

```bash
./try.sh
```

This opens the app with a simulated mic and never changes your real one's settings. The Mixer page does show your real apps, so volumes and devices you change there really change.

## Install

You need Rust 1.89 or newer, libusb, PipeWire and WirePlumber. The [user guide](docs/user-guide.md#install) lists the package names for Arch, Debian, Ubuntu and Fedora. Then, from this folder:

```bash
./install.sh
```

Open **Wave:3** from your app menu and click **Allow access**. You enter your password once.

You can also [build a package](docs/user-guide.md#install-as-a-package-instead) for Arch, Debian or Fedora.

## Use it from the terminal

```bash
wave3ctl set gain 24
```

```bash
wave3ctl toggle mute
```

The second one makes a good [keyboard shortcut](docs/user-guide.md#mute-with-a-keyboard-shortcut). See [all commands](docs/user-guide.md#the-command-line).

## Docs

- [User guide](docs/user-guide.md): installing, every setting, the tray, the command line, shortcuts
- [Troubleshooting](docs/troubleshooting.md): what each message means and what to do
- [Development](docs/development.md): how the parts fit together, the D-Bus interface, testing
- [Protocol](docs/protocol.md): what is sent to the mic over USB
- [Changelog](CHANGELOG.md): what is in each version
- [Contributing](.github/CONTRIBUTING.md) and [reporting a security problem](.github/SECURITY.md)
- [Privacy policy](.github/PRIVACY.md) and [terms](.github/TERMS.md)

## Which mics work

Only the original Wave:3, USB ID `0fd9:0070`. Check yours with `lsusb -d 0fd9:`. The Wave:3 MK.2 uses a different protocol and isn't supported.

Unlike Wave Link, the app has no VST effects and no firmware updates. The original Wave:3 has no ring color or brightness setting, so there is none here.

## May change soon

**How the app reaches the mic.** Today an access rule lets every program you run talk to the mic, any program in your session can change its settings through the service, and the password prompt names `/bin/sh`. A system-wide service that only accepts safe changes could replace all three. Installing would then need your password.

## Author and license

Made by [Aster](https://github.com/Aster1630), founder of
[AetherAssembly](https://aetherassembly.org).

Copyright (c) 2026 Aster (AetherAssembly). [MIT License](LICENSE).

## Credits

Others worked out how the mic is controlled, and this app was written from their notes:

[Pipemic](https://github.com/davidboulay/Pipemic), [LibreWave](https://github.com/zhgmx/LibreWave),
[abduldotdev/wave3](https://github.com/abduldotdev/wave3) and [wave3-research](https://github.com/LukasParke/wave3-research).
The recording used in the tests is from Pipemic, Copyright (c) 2026 David Boulay, under the [MIT License](LICENSES/Pipemic-MIT.txt).
[Librewave License](LICENSES/Librewave-MIT.txt)
[wave3-research License](LICENSES/wave3-research.txt)

The color themes use the palettes of [Nord](https://www.nordtheme.com),
[Dracula](https://draculatheme.com), [Catppuccin](https://catppuccin.com) and
[Gruvbox](https://github.com/morhetz/gruvbox), with small changes to keep text readable.

Not affiliated with Elgato or Corsair.
