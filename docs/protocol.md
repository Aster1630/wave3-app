# How the app talks to the mic

Elgato Wave:3, USB `0fd9:0070`. Not for the Wave:3 MK.2, which uses a different protocol.

## Requests

USB class requests on endpoint 0, `wIndex 0x3303` (entity 0x33, interface 3).

| | bmRequestType | bRequest | wValue | Length |
| - | - | - | - | - |
| Read config | `0xA1` | `0x85` | 0 | 16 |
| Write config | `0x21` | `0x05` | 0 | 16 |
| Read version | `0xA1` | `0x85` | 10 | 2, then 52 (API 5.3) or 54 (API 5.4) |

Never send vendor requests (`0xC1`, `0x41`). wave3-research saw them put a mic into firmware-update mode.

## Config block

Numbers are signed little-endian 8.8 fixed point.

| Bytes | Setting | Values |
| - | - | - |
| 0–1 | Gain | 0 to 40 dB, step 0.5 |
| 2–3 | Unknown | written back unchanged |
| 4 | Mic mute | 0, 1 |
| 5 | Clipguard | 0, 1 |
| 6 | Low cut | 0, 1 |
| 7–8 | Headphone volume | -60 to 0 dB, step 0.5 |
| 9 | Headphone mute | 0, 1 |
| 10–11 | Monitor mix | 0 (mic) to 100 (computer) %, step 5 |
| 12 | Dial controls | 1 mic, 2 headphones, 3 mix |
| 13 | "All LEDs off" | 0, 1; two projects saw no effect, so the app leaves it alone |
| 14 | Flip lights | 0, 1 |
| 15 | Gain lock | 0, 1 |

## Where other notes differ

The wave3-research README describes a different layout. This app follows Pipemic, LibreWave and
abduldotdev/wave3, which agree with each other. Pipemic also recorded a mic (control version 5.3)
while its settings were changed in Wave Link, which confirms bytes 0 to 12. Bytes 14 and 15 were
confirmed by trying them with this app on a real mic. So:

- Bytes 10, 11 and 13 aren't ring colors, 14 isn't the monitor mix and 15 isn't brightness.
  This mic has no color or brightness setting. The ring is white when live and red when muted.
- Message 1 isn't an audio level. It is the raw reading of the touch pad. The app measures the
  level from the audio itself.
- Gain and low cut are real hardware settings and can be written.
- The version message is 52 or 54 bytes, not 51.

## Safety rules in the code

- Writes only on API 5.3 and 5.4, and only if every byte in the block is plausible.
- Every write is read, change one field, write, read back, compare. No other program can use the
  controls in between.
- `snd-usb-audio` is never detached.

These rules only bind this app. With a package, no other program gets near the mic's USB side. The
access rule that `install.sh` uses lets every program you run talk to it, because a udev rule can't allow
some requests and not others.
