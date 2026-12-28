# Privacy Policy

_Last updated: 2026-12-27_

> The canonical, always-current version of this document is hosted at
> [legal.aetherassembly.org/wave3/privacy.html](https://legal.aetherassembly.org/wave3/privacy.html).
> This copy is provided for convenience when browsing the repository and may lag behind the hosted version.

## Overview

Wave:3 for Linux changes the settings of an Elgato Wave:3 microphone. It works offline. It has no accounts, no telemetry, no crash reports and no update checks, and it never sends your voice or anything else to us or anyone else.

## Who We Are

Wave:3 for Linux is made by Aster, as part of [AetherAssembly](https://aetherassembly.org/about.html). For privacy questions, contact [privacy@aetherassembly.org](mailto:privacy@aetherassembly.org).

## Your Voice

The app uses sound from your microphone only while one of these is on:

- **Test and Auto gain** measure how loud you are and throw the sound away at once.
- **Hear yourself** records 5 seconds, plays them back and then discards them. The clip is only ever in memory and is never saved to disk.
- **Voice effects and the stream mix** pass sound along live. They add extra microphones to your computer, and any app you let use a microphone, such as Discord or OBS, can pick them. What that app does with the sound is up to that app and its own privacy policy.

## What Is Stored on Your Computer

All of it is in plain files that only your user account can read:

- **Microphone settings** to put back later, in `~/.local/state/wave3/`
- **App settings and presets**, including the names you give your presets, in `~/.config/wave3/`
- **Stream mix volumes**, in `~/.config/wave3/sound.json`. This includes the names of apps whose volume you changed while the stream mix was on. **Forget closed apps** on the Mixer page removes the ones that aren't playing.
- **What you had before restoring a backup**, in `~/.local/state/wave3/before-restore.json`. It holds the same things as the files above.
- **Backups you save yourself**, wherever you put them. They hold the same things too.
- **A temporary settings file for the sound helper**, which includes your microphone's device name. It is removed when you log out.

If one of these files can't be read, the app keeps the old one next to it with a name ending in `.damaged`.

The background service also writes errors to your system's own log. They can include the microphone's settings and the location of the files above, but no sound.

## Your Keyboard

If you turn on keyboard shortcuts, your desktop watches for the keys you chose and tells the app when one of them is pressed or released. The app never sees anything else you type.

## What Is Sent Over the Internet

Nothing, by the app itself. If you click a link in the app, it opens in your web browser, and that website's own privacy policy applies.

If you contact us by email or open an issue on GitHub, we receive what you choose to write. Issues on GitHub are public, and [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) applies to them.

## Deleting Your Data

To delete everything the app has stored, uninstall it and then delete `~/.local/state/wave3/`, `~/.config/wave3/` and any backups you saved. Uninstalling alone leaves those folders in place.

## Checking This Yourself

The app is open source, so anyone can read what it does. Versions that someone else changed or packaged may behave differently.

## Changes to This Policy

If a later version stores or sends anything new, this policy will be updated before that version is released.

## Contact

[privacy@aetherassembly.org](mailto:privacy@aetherassembly.org)
