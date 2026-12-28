# Security Policy

## Report a problem

Please **don't** open a public issue for a security problem. Email
[security@aetherassembly.org](mailto:security@aetherassembly.org) instead, with:

- what the problem is and what someone could do with it
- how to reproduce it
- your version (`wave3ctl --version`) and distribution

We aim to reply within 72 hours, fix it privately, and credit you unless you'd rather we didn't.

Only the newest version gets security fixes.

## What the app may do

- **USB:** it reads and changes the mic's settings. It never sends vendor requests, because those can
  put the mic into firmware-update mode, and it never sends firmware.
- **Network:** none. The service's systemd unit also blocks internet sockets.
- **Administrator rights, from a package:** one small program, `wave3-usbd`, runs as root and is the only
  one that touches the mic's USB side. It can read the mic's settings and change them by name within
  their normal limits, and nothing else. polkit lets only the person using the computer ask for that.
  systemd takes away its other powers: it can't change your files, see your home folder, use other devices or
  reach a network.
- **Administrator rights, from `install.sh`:** only **Allow access** asks for them, once, to install the
  access rule. The command is built into the program, so it can't be swapped for another file.
- **Keyboard shortcuts:** your desktop watches the keys and only reports the ones you chose for this app.
- **Files:** settings are saved so that only your user can read them.

## Limits you should know about

These follow from how Linux desktops work. They aren't bugs, but you should know them:

- **Any program in your desktop session can change the mic's settings** through the service's D-Bus
  interface, or make it forget them. Linux desktops can't tell your programs apart. Values are
  checked, so they stay within the mic's normal range.

These two only apply to a copy from `install.sh`:

- **The access rule covers the whole USB device.** Any program you run can then talk to the mic,
  and nothing makes other programs follow this app's safety rules. A udev rule can't be narrower.
- **The Allow access prompt names `/bin/sh`**, not the app, because nothing of the app is installed
  for the whole computer at that point. The window says so before you click.

A rule left over from `install.sh` keeps working after you switch to a package. The
[user guide](../docs/user-guide.md#install-as-a-package-instead) says how to remove it.

More about the mic's protocol: [docs/protocol.md](../docs/protocol.md)
