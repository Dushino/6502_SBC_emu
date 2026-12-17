# KIM-1

The KIM-1 of MOS Technology (1976) for the emulator: a 6502 at 1 MHz,
1 KB of RAM, two 6530 RRIOTs with the monitor in their mask ROMs, a keypad
of 23 keys and a six-digit LED display.

```text
sbc-emu machines/KIM-1/kim1.cfg
```

![The KIM-1 in the emulator: the display, the keypad, the disassembly and the memory](../../docs/images/kim-1.png)

*A program loaded at `$0200`: the display shows the address and its first byte, `$18` (`CLC`).
The panels are docked here; arrange them as you like.*

## Files

| File | Contents |
| --- | --- |
| `6530-002 fillerbyte00.bin`, `6530-003 fillerbyte00.bin` | The original ROMs of the two 6530s (the monitor at `$1C00`, the tape routines at `$1800`) |
| `doc/` | The KIM-1 User Manual (text and HTML with the figures) |
| `kim1.cfg` | The configuration of the machine |
| `kim1.lbl` | The labels of the monitor (205), made by `make-labels.py` |
| `make-labels.py` | Makes `kim1.lbl` from the listing in `doc/userman.txt` and checks it against the ROMs |
| `vectors.com` | Sets the NMI and IRQ vectors (`$17FA`, `$17FE`) to `$1C00` |

## The machine

After the User Manual (sections 3 and 6, figures 3.5 and 3.6), checked
against the code of the monitor:

| Addresses | What |
| --- | --- |
| `$0000-$03FF` | RAM |
| `$1700-$173F` | 6530-003: ports A and B, timer (the application connector) |
| `$1740-$177F` | 6530-002: ports A and B, timer (keypad, display, TTY, tape) |
| `$1780-$17BF`, `$17C0-$17FF` | the RAM of the 6530-003 and of the 6530-002 |
| `$1800-$1BFF`, `$1C00-$1FFF` | the ROM of the 6530-003 and of the 6530-002 |
| `$2000-$FFFF` | the 8 KB again (A13-A15 are not decoded): the CPU finds its vectors at `$1FFA-$1FFF` |

- PB6 of both 6530s is a chip select. PB7 is not wired to IRQ or NMI (on
  the real board a wire on the application connector does that: add `IRQ`
  or `NMI` to the `IO` line).
- Keypad: the 74145 on PB1-PB4 selects the rows with its outputs 0-2; a
  pressed key pulls its column PA6-PA0 low; no diodes (`GHOSTING`).
  ST is wired to NMI, RS to RES.
- Display: outputs 4-9 of the 74145 select the six digits, PA0-PA6 the
  segments (high = lit).

## Keys

In the window *Keypad 1*, by the mouse or, while the window has the focus,
by the keyboard:

| KIM-1 | Computer |
| --- | --- |
| `0`-`9`, `A`-`F` | the same keys, digits also on the numeric keypad |
| `+` | `+` of the numeric keypad |
| `GO` | Enter |
| `AD`, `DA`, `PC` | F1, F2, F3 |
| `ST`, `RS` | F7, F8 |

For example: `AD 0 2 0 0` shows address `0200`, `DA A 9` writes `$A9`
there, `+` goes on to `0201`, `AD 0 2 0 0 GO` starts the program at
`$0200`, `ST` stops it (the display shows where it was).

## The vectors

The ST key and `BRK` need the NMI and IRQ vectors of the monitor in the
RAM of the 6530-002 (`$17FA`, `$17FE`); on the real KIM-1 the user enters
them after every power-on (User Manual, section 2). `vectors.com`, loaded
by the configuration (`LOAD vectors.com`), sets both to `$1C00`; take the
line out to start as the real machine does.

## The labels

The monitor listing in the User Manual was typed in by hand. `make-labels.py`
converts it for ca65, corrects the places where it was typed wrong (the
list `FIXES` in the script: an equate, a branch, three instructions and the
padding before the vectors) and assembles it; only when the result equals
both ROMs byte for byte it writes `kim1.lbl`. It needs Python 3 and cc65
(`docs/development-setup.md`).

## Not emulated

The TTY interface, the cassette interface and the SST switch (single step
by NMI). Without the TTY jumper the monitor works with the keypad and the
display.
