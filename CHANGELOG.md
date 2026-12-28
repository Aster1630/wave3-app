# Changelog

## 0.0.1

The first version. Not released yet.

### Microphone

- Gain, mute, Clipguard, low cut, gain lock, headphone volume and mute, monitor mix, what the dial
  controls, and flipped lights
- A live level meter that shows when you are too quiet or too loud
- **Auto gain**, which listens to you talk and sets the gain
- **Hear yourself**, which plays back 5 seconds of your mic without saving them
- Presets for the mic settings and voice effects
- Settings come back after unplugging, restarting or sleep

### Sound

- Volume and mute for each app that is playing
- Default output and default mic
- **Separate stream mix:** a second volume for each app and your mic that only your stream hears
- **Voice effects:** noise removal, low cut, bass, mid, treble and a compressor, on an extra mic

### App

- A window with Microphone, Mixer, Voice effects and Settings pages
- Light and dark mode, and five color themes: Standard, Nord, Dracula, Catppuccin and Gruvbox
- Three text sizes
- A tray icon to mute, use a preset or open the window
- **Keyboard shortcuts** that work in every app: mute, and push-to-talk
- **Backup:** save everything to one file and restore it, on this computer or another
- `wave3ctl` for the terminal and scripts, with `wave3ctl help` and a man page
- `install.sh`, and packages for Arch, Debian and Fedora based systems

### Security

- Packages reach the mic through a small system service that only accepts safe changes, and only from
  the person using the computer. Other programs no longer get access to the mic's USB side

### Not confirmed yet

- The Debian and Fedora packages on those systems
- Keyboard shortcuts on desktops other than KDE Plasma
- The noise removal plugin outside Arch based systems

### May change soon

- `install.sh` still uses the older access rule, because the system service needs your password to
  install
