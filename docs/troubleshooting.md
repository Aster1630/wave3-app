# Troubleshooting

Start here. It says what the app sees:

```bash
wave3ctl status
```

If your terminal can't find `wave3ctl`, use the full path, `~/.local/bin/wave3ctl`.

Then find what matches:

| Problem | Go to |
| --- | --- |
| The window shows a message | [Needs permission](#your-mic-needs-permission), [permission wasn't given](#permission-wasnt-given), [only the person using this computer](#only-the-person-using-this-computer-can-control-the-mic), [no Wave:3 found](#no-wave3-found), [service isn't running](#the-background-service-isnt-running), [looking only](#looking-only), [didn't keep the change](#the-mic-didnt-keep-the-change) |
| No sound, or the wrong sound | [The mic is silent](#the-mic-is-silent), [effects or mix don't start](#voice-effects-or-the-stream-mix-dont-start), [Discord or OBS has no effects](#discord-or-obs-doesnt-have-the-effects), [an app isn't in the mix](#an-app-isnt-in-the-stream-mix) |
| Settings change or disappear | [The gain changes by itself](#the-gain-changes-by-itself), [settings don't come back](#settings-dont-come-back) |
| Keyboard shortcuts | [They don't work](#keyboard-shortcuts-dont-work) |
| Icons | [Yellow "W"](#the-window-has-a-yellow-w-icon), [no tray icon](#the-tray-icon-is-missing) |
| Something else | [Report a problem](#report-a-problem) |

## "Your mic needs permission"

This only happens with a copy from `./install.sh`. The access rule is missing or hasn't taken effect.

1. Click **Allow access** in the window and enter your password.
2. If the message stays, unplug the mic and plug it back in.
3. If it still stays, check that the rule is there:

   ```bash
   cat /etc/udev/rules.d/70-wave3.rules
   ```

   If there is no such file, run `wave3ctl setup` and paste the command it prints.

The rule applies to the person logged in at the computer, so it doesn't work over SSH.

## "Permission wasn't given"

The password dialog was closed or the password was refused. Click **Allow access** again. If no
dialog appears at all, your desktop has no polkit agent running, so use `wave3ctl setup` instead.

## "Only the person using this computer can control the mic"

With a package, only whoever is logged in at the computer itself can change the mic. This message means
that you are connected over SSH, or that someone else's session is on the screen right now.

If you are at the computer, restart polkit, which decides this, and look at the service's log:

```bash
sudo systemctl restart polkit
```

```bash
journalctl -u wave3-usbd -n 50
```

## "No Wave:3 found"

Check whether Linux sees the mic:

```bash
lsusb -d 0fd9:
```

- **Nothing is listed:** try another cable or USB port, without a hub.
- **The ID is `0fd9:0070`:** the app should find it. Restart the service, as below.
- **The ID is something else:** it's another Elgato device or the Wave:3 MK.2, which this app doesn't
  support.

## "The background service isn't running"

Click **Start it**, or run:

```bash
systemctl --user restart wave3d
```

If it stops again, its log says why:

```bash
journalctl --user -u wave3d -n 50
```

## "Looking only"

The app can read your mic but won't change it. Either its firmware uses a control version other than
5.3 or 5.4, or its settings don't look like a Wave:3's. Writing blindly could do harm, so the app
doesn't. Please [report it](#report-a-problem), because support for a new version starts with that
information.

## "The mic didn't keep the change"

The app reads every change back, and this time the mic had a different value. Try again. If you were
turning the dial at that moment, that explains it.

## The mic is silent

Click **Test** in the window.

- **"The mic is muted":** click the red button at the bottom left.
- **"The mic is sending pure silence":** unplug the mic and plug it back in. Other projects have seen
  the mic get stuck like this.
- **The bar moves:** the mic works. Check which microphone the other app is using.
- **"PipeWire doesn't list the Wave:3":** the mic is plugged in, but your sound system isn't using
  it. Turn it on in your desktop's sound settings.

## Voice effects or the stream mix don't start

The window says **It couldn't start** if nothing happened for a few seconds. The reason is in the
service's log:

```bash
journalctl --user -u wave3d -n 50
```

Fix what it says, then turn the switch off and on again. Both need PipeWire with WirePlumber. They
have been tested with PipeWire 1.6.

## Discord or OBS doesn't have the effects

Pick **Wave:3 with effects** as the mic in that app. If it isn't listed, check that **Use voice
effects** is on and restart the app, because some only look for mics when they start.

## An app isn't in the stream mix

- It has to be making sound to show up on the **Mixer** page.
- **Not in the stream mix** means that you gave the app its own output device, or that 8 other apps
  are already in the mix.

## The gain changes by itself

The mic volume in your desktop's sound settings is the same control as **Gain**, so moving one moves
the other. Some call and meeting apps move it too; look for "automatic gain" or "automatically
adjust microphone" in their settings. Run `wave3ctl watch` to see changes as they happen.

## Settings don't come back

- Mute and the dial's mode never do, on purpose.
- Changes made with the dial or with `wave3ctl --direct` aren't remembered. Set the mic up how you
  like it and click **Save all as they are now** in **Settings**.
- **Put them back automatically** must be on in **Settings**.
- Check that the service starts at login. This should print `enabled`:

  ```bash
  systemctl --user is-enabled wave3d
  ```

- If a settings file couldn't be read, the app moved it aside and started fresh. The old one is next to
  the new one, with a name ending in `.damaged`: mic settings are in `~/.local/state/wave3/`, and the
  app's own settings, volumes and effects are in `~/.config/wave3/`.

## Keyboard shortcuts don't work

**Settings** says which keys are in use, or what is wrong.

- **"no key yet":** click **Change keys** and pick one. If nothing opens, look for **Wave:3** in your
  desktop's own keyboard settings.
- **"Your desktop doesn't offer these shortcuts right now":** your desktop has no "global shortcuts"
  portal. Use [your desktop's own shortcuts](user-guide.md#without-the-portal) instead. The app tries
  again every 30 seconds.
- **The switch goes off by itself:** the question from your desktop was closed or answered with no. Turn
  it on again to be asked again.
- **The keys do something else:** another program uses them too. Pick different ones.

## The window has a yellow "W" icon

On Wayland, desktops take a window's icon from the installed app. A copy started with `./try.sh` or
`cargo run` isn't installed, so it gets a stand-in. If the installed app shows it too, log out and in
again.

## The tray icon is missing

- Check that **Show the tray icon** is on in **Settings**. Turning it on shows the icon right away.
- If you chose **Quit tray icon**, it comes back when you open the window or log in again.
- GNOME has no tray of its own. It needs the AppIndicator extension.

## Report a problem

Include the output of these:

```bash
wave3ctl status --json
```

```bash
journalctl --user -u wave3d -n 50
```

```bash
lsusb -d 0fd9:
```

The first shows your mic's settings, including the raw bytes. None of them include its serial number.
