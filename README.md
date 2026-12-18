# 6502 SBC emulator

A simulator of a single-board computer (SBC) with a **MOS 6502** or
**WDC 65C02** CPU. The following can be attached to the CPU:

- peripheral chips from the 6502 family (e.g. 6520 PIA, 6522 VIA, 6526 CIA, 6530 RRIOT, 6551 ACIA),
- simple input and output ports,
- a VGA adapter.

The simulator is written in **Rust** and its user interface uses
**Dear ImGui** and **SDL**. The primary platform is Linux; a Windows port may
be considered later.

![The main window: registers, stack, disassembly with labels, the VGA display and the pins of the VIA](docs/images/ex65c02sbc.png)

*The Ex65C02SBC, a 65C02 at 6.125 MHz with a VGA adapter, starting its BIOS.*

![The KIM-1 with its display and keypad, the disassembly and the memory](docs/images/kim-1.png)

*The [KIM-1](machines/KIM-1/README.md) (1976) with its original ROMs: the display shows
address `0200` and the byte `18` stored there.*

## Project status

The [specification](docs/specification.md), the
[project areas](docs/areas.md) and the
[implementation plan](docs/plan.md) are agreed; steps 1-24 of the plan are
done, and so is phase 7, a logic analyser and a pattern generator (its
stimuli files: [docs/stimuli.md](docs/stimuli.md)); phase 8, peripherals
on the pins of other devices, has a keypad matrix and a seven-segment
display (steps 29 and 30) and the 6530 RRIOT with `MIRROR` (step 31), with
which the emulator runs a [KIM-1](machines/KIM-1/README.md) with its
original ROMs (step 32); the work goes on with [todo.md](todo.md). The emulation core (CPU, memory, bank switching,
file formats, configuration) and the peripherals of the reference machine
(6522 VIA, 6551 ACIA, VGA4) work; the ACIA can talk to a real serial device
(the ESP32 peripheral through a USB serial adapter). The emulator can check a
machine configuration (`--check`). The debugger core (disassembler, execution
control, breakpoints, watchpoints, pin points, warnings, trace, a logic
analyser with export to VCD, a pattern generator) works, and the main window
runs the machine with the debugger panels and the peripheral windows (VGA
display, ACIA terminal, VIA pins, bank switch); programs can be loaded while
paused and the machine power cycled after rebuilding the BIOS; the
configuration can be changed in a window of the emulator (*Machine →
Configuration...*), and new machines made and opened from the menu
*Machine* (without an argument the emulator starts the last one). It runs the
real BIOS, its ACIA connected to the ESP32 peripheral (the BIOS does not talk
to it yet: the communication protocol is the next work on the BIOS). The other peripherals of the
specification (6520 PIA, 6526 CIA, input and output ports) are there too,
and a keypad matrix and seven-segment displays on the pins of devices (e.g.
the keyboard and display of a KIM-1), and the 6530 RRIOT; only the 6532
RIOT is deferred. How to use it:
[docs/manual.md](docs/manual.md).
Current tasks are in [todo.md](todo.md).

## Repository layout

| Path | Contents |
| --- | --- |
| [README.md](README.md) | This overview |
| [todo.md](todo.md) | Open tasks, bugs, requirements and questions |
| [Cargo.toml](Cargo.toml) | Cargo workspace |
| [crates/](crates/) | Source code: `sbc-core`, `sbc-host`, `sbc-emu` |
| [scripts/](scripts/) | Helper scripts: `check.sh` (the whole check), `build.sh` (the program as one file), `fetch-test-data.sh` |
| [docs/](docs/) | Project documentation |
| [machines/](machines/) | Machine configurations: the reference machine Ex65C02SBC_G3, the [KIM-1](machines/KIM-1/README.md) |
| [work/](work/) | Author's working materials (draft specification, UI mockup) |
| [CLAUDE.md](CLAUDE.md) | Collaboration rules for the AI assistant Claude |
| [LICENSE](LICENSE) | GPL-3.0 license |

## Building

First prepare the development environment as described in
[docs/development-setup.md](docs/development-setup.md). Then, in the
repository directory:

```bash
cargo build                      # build
cargo run -p sbc-emu -- --help   # run
scripts/check.sh                 # formatting, lints and all tests
scripts/build.sh ~/.local/bin    # the program sbc-emu as one file, see the manual
```

How the code is organised is described in
[docs/architecture.md](docs/architecture.md).

## License

GNU General Public License v3.0 — see [LICENSE](LICENSE).
