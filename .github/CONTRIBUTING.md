# Contributing

Thanks for helping! Please read the [Code of Conduct](CODE_OF_CONDUCT.md) first. For anything bigger
than a small fix, open an issue before you start, so we can agree on it.

## Get started

You need Rust 1.89 or newer and libusb. You don't need a mic:

```bash
./try.sh
```

This opens the window with a simulated mic and doesn't touch your settings.
[docs/development.md](../docs/development.md) explains how the parts fit together.

## Before you open a pull request

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

- Say how you tested it, and whether that was on a real mic or the simulated one.
- Update the docs and [CHANGELOG.md](../CHANGELOG.md) if people will notice the change.
- Start commit messages with `feat`, `fix`, `docs`, `build`, `test` or `refactor`, for example
  `fix(tray): show the right preset`.

## Rules that protect the mic

Pull requests that break these can't be merged:

1. Only class requests (`0xA1` to read, `0x21` to write) on `wIndex 0x3303`. Never vendor requests
   (`0xC1`, `0x41`). They can put the mic into firmware-update mode.
2. Write only on control versions 5.3 and 5.4. Adding one needs a recording from a real mic.
3. Every write reads the whole block, changes it, writes it and reads it back, while holding the mic
   so no other program can get in between.
4. Never detach `snd-usb-audio`. Claim only interface 3.
5. No network access, telemetry, accounts or firmware updates.

## Code from other projects

Only copy code whose license allows it. Keep its copyright notice in `LICENSES/` and add a credit to
the README. Don't copy from projects without a license.

By contributing, you agree that your work is released under the [MIT License](../LICENSE).
