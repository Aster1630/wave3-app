# Development

## How it fits together

```text
wave3-gui   wave3-tray   wave3ctl
     \          |          /
      D-Bus: org.aetherassembly.Wave3
                |
              wave3d  ──  ~/.local/state/wave3/state.json
                |
      D-Bus: org.aetherassembly.Wave3.Usb     (system bus, packages only)
                |
           wave3-usbd
                |
        USB interface 3  ──  Wave:3
```

One program, `wave3d`, owns the mic. Everything else asks it over D-Bus, so the window, tray and
command line always agree. `wave3ctl --direct` is the one exception, for finding faults.

`wave3-usbd` runs as root and is the only program with access to the USB device. `wave3d` and
`wave3ctl --direct` ask it. Where it isn't installed, as with `install.sh` or a build tree, they open the
device themselves, which needs the udev rule from **Allow access**.

| Crate | What it holds |
| --- | --- |
| `wave3-proto` | The mic's settings block: decode, edit, check. No input or output |
| `wave3-device` | USB access, the client for `wave3-usbd`, the simulated mic, and the safe way to change a setting |
| `wave3-ipc` | The D-Bus interface, a client for the tray and window, the desktop portal, and the app's own preferences |
| `wave3-sound` | App volumes, devices, voice effects and the stream mix, through PipeWire. Also presets and backups |
| `wave3-usbd` | The system service: reads the mic and changes its settings for whoever polkit allows |
| `wave3d` | The background service: connecting, restoring, remembering, keyboard shortcuts, and running the effects and mix |
| `wave3ctl` | The command line |
| `wave3-tray` | The tray icon |
| `wave3-gui` | The window |

`wave3d` reads the mic every 500 ms, or looks for it once a second while it's unplugged. When a mic
appears it restores the remembered settings, then checks again after 2.5 and 5 seconds. It does the
same after the computer wakes up.

The app's own preferences, such as the theme, are in `~/.config/wave3/settings.json`. The window
writes them, and follows changes made by others, such as a restored backup. The tray and `wave3d` read
them when they need to know. `wave3d` writes one thing: it switches the keyboard shortcuts off when you
tell your desktop no.

## Sound

`wave3-sound` uses PipeWire's own programs: `pw-dump` to see what is there, `wpctl`, `pw-metadata` and
`pw-cli` to change it, `pw-record` and `pw-play` for the meter and **Hear yourself**.

The window writes choices to `~/.config/wave3/sound.json`. While effects or the mix are on, `wave3d`
runs one extra process, `pipewire -c $XDG_RUNTIME_DIR/wave3/helper.conf`, which holds all virtual
devices. It ends together with `wave3d`. If it crashes, its devices disappear, apps go back to normal
playback, and `wave3d` starts it again up to four times. When PipeWire itself restarts, `wave3d` asks
for it every two seconds and then starts the helper anew.

```text
app ─ wave3.slot.N ─┬─ wave3.hear.N ─ your output
                    └─ wave3.tap.N ─ wave3.send.N ─┐
mic ──────── wave3.mictap ─ wave3.micsend ─────────┴─ wave3.mix.in ─ wave3.mix

mic ─ wave3.effects ─ wave3.mic
```

Each app is sent to a slot with a `target.object` entry in PipeWire's metadata, which is removed again
when the mix is turned off. Everything the app creates has a name that starts with `wave3.`.

Test this on a separate PipeWire, not the one you are using: start `pipewire` and `wireplumber` with
their own `XDG_RUNTIME_DIR` and session bus, then run `wave3d --fake --sound` in there. Plain
`wave3d --fake` leaves sound alone.

## Rules that protect the mic

These are deliberate. Please keep them.

- Send only class requests (`0xA1`, `0x21`), never vendor requests. Vendor requests have put a Wave:3
  into firmware-update mode.
- Change settings only through `wave3_device::update`. It reads the whole block, changes one part,
  writes it and reads it back. It holds interface 3 the whole time, so `wave3d` and
  `wave3ctl --direct` can't undo each other's changes.
- Write only to control versions in `KNOWN_APIS`, and only when every value in the block makes sense.
- Never detach `snd-usb-audio`. Claim interface 3 alone, for one read or one change at a
  time.
- Leave bytes nobody understands as they were.

The bytes themselves are described in [protocol.md](protocol.md).

## Run it without a mic

`./try.sh` opens the window with a simulated mic on its own message bus. For the service alone, use
`wave3d --fake`. That one uses your normal message bus, so stop the real service
first. Its settings go in a separate file, `simulated.json`.

## Test

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets
```

GitHub also looks up every library in the RustSec list of known security problems, each Monday and
whenever `Cargo.lock` changes. To do it yourself, run `cargo audit`. It fails for security problems and
only mentions libraries that nobody maintains anymore.

No test needs a mic. The notable ones:

- `wave3-proto/tests/recording.rs` replays a recording of a real Wave:3 and checks that our changes
  produce the same bytes.
- `wave3-gui` draws every state of the window. Set `WAVE3_SHOTS` to an existing folder to keep the
  pictures, which is how the screenshots in these docs were made.

## Packages

```bash
packaging/build.sh arch
```

This builds a package in `target/packages/`. Use `deb`, `rpm` or `arch`, or nothing for every kind
your computer has the tools for (`dpkg-deb`, `rpmbuild`, `makepkg`).

Packages install for the whole computer and include `wave3-usbd`, so nobody has to click **Allow
access**. Its unit, D-Bus and polkit files are in `packaging/system/`. The service starts by itself when the window, tray or command line first asks for it.

A package only runs on systems with the same glibc or newer. One built on Arch is too new for most
other distributions, so build release packages on an old system.

## Make a release

GitHub builds the packages for everyone else, on systems old enough for them to work widely.

1. Set the version in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. In [CHANGELOG.md](../CHANGELOG.md), give the version its date in place of "Not released yet".
3. Push that, then open **Actions → Release → Run workflow** on GitHub. This tests the app and builds
   and installs every package without releasing anything. The packages are attached to the run.
4. If it passed, push the tag:

   ```bash
   git tag v0.0.1 && git push origin v0.0.1
   ```

5. The same steps run again and end with a draft release: packages for Arch, Debian and Fedora,
   their checksums, and this version's part of the changelog. Read it and click **Publish release**.

It stops early if the tag, `Cargo.toml` and the changelog don't agree.

## D-Bus interface

Session bus, name and interface `org.aetherassembly.Wave3`, path `/org/aetherassembly/Wave3`.

| Method | Takes | Returns |
| --- | --- | --- |
| `GetState` | | The state, below |
| `Set` | setting name, value, both as text | The value the mic kept |
| `Save` | | How many settings are remembered |
| `Restore` | | |
| `Forget` | | |
| `Remembered` | | The remembered settings, by name |
| `SetRemembered` | settings by name | How many are remembered now. Also writes them to the mic |
| `ChangeShortcuts` | | |

The property `Shortcuts` says which keyboard shortcuts work, in words for the user.

The signal `StateChanged` carries the new state after every change, including changes made on the mic.

```bash
busctl --user call org.aetherassembly.Wave3 /org/aetherassembly/Wave3 org.aetherassembly.Wave3 Set ss gain 24
```

`Set` takes the same names and values as `wave3ctl`. Failures come back as
`org.freedesktop.DBus.Error.Failed` with a message fit to show to people.

The state is a structure with these fields, in order. `wave3ctl status --json` prints the same thing.

| Field | Type | Notes |
| --- | --- | --- |
| `status` | text | `ready`, `read-only`, `denied`, `absent` or `error` |
| `detail` | text | The reason, when not `ready` |
| `api`, `firmware` | text | Versions the mic reports |
| `gain` | number | dB |
| `mute`, `clipguard`, `low_cut` | true/false | |
| `headphone_volume` | number | dB |
| `headphone_mute` | true/false | |
| `monitor_mix` | number | 0 mic, 100 computer |
| `dial` | text | `mic`, `headphone` or `mix` |
| `led_flip`, `gain_lock` | true/false | |
| `raw` | text | The settings block as hex, for bug reports |
| `remembered` | whole number | How many settings will be restored |

The settings are only meaningful when `status` is `ready` or `read-only`.

### The system service

System bus, name and interface `org.aetherassembly.Wave3.Usb`, path `/org/aetherassembly/Wave3/Usb`.

| Method | Takes | Returns |
| --- | --- | --- |
| `Read` | | A reading |
| `Change` | settings by name, at least one | A reading, taken after the change |

A reading holds a number that changes when the mic was plugged in again, the control version, the
firmware version, and the settings block. Names and limits are those of `Set`. There is deliberately no
way to send the mic anything else.

Every caller needs the polkit action `org.aetherassembly.wave3.control`, which only the active local
session has. The service exits after a minute without calls, and D-Bus starts it again.

To try it without root, run `wave3-usbd --fake` with `DBUS_SYSTEM_BUS_ADDRESS` set to a private bus that
also has something answering as `org.freedesktop.PolicyKit1`.

## Icons

`packaging/org.aetherassembly.Wave3.svg` is the app icon. `org.aetherassembly.Wave3-small.svg` is a
simpler one for 24 px and below. The three bars stand for Wave:3. Edges in the big one sit on multiples
of 4, which keeps them sharp at 32 and 64 px. `install.sh` installs both under the same name, in different size
folders. The tray uses your theme's own microphone icons, because they change to show mute.
