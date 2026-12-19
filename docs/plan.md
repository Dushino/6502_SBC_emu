# Implementation plan

The order in which the emulator is built. It implements the
[specification](specification.md) along the [project areas](areas.md)
(A1–A11) and the decisions D1–D6 made there.

**Status:** agreed with the author, December 2026; steps 1-24 done
(16 December 2026). Phase 7 (logic analyser and pattern generator, steps
25-28) was added on the author's request and is done too, and so is phase 8
(peripherals on the pins of other devices, steps 29-32), and phase 9 (the
manual checks made automatic, steps 33-38). Progress is shown in the
[overview](#overview); other work goes on with the items of
[todo.md](../todo.md).

## How every step is done

1. Implement the step and write tests for every change.
2. Run the whole check: `scripts/check.sh` (formatting, Clippy, all tests).
   If anything fails, fix it and run the check again until it passes.
3. Update the documentation and [todo.md](../todo.md); mark the step in the
   table below.
4. Propose a commit message and wait until the author commits and says to
   continue.

Bugs and new requirements found during a step go into `todo.md` first.

### Documents that grow with the steps

| Document | Contents |
| --- | --- |
| `docs/manual.md` | User manual: starting the emulator, configuration reference, debugger, windows |
| `docs/architecture.md` | Developer documentation: crates, modules, main types, how the parts work together |
| [development-setup.md](development-setup.md) | Preparing the development environment |

### Test data

| Data | Licence | Where |
| --- | --- | --- |
| Klaus Dormann's functional tests (6502, 65C02 extended opcodes) | GPL-3.0 | Stored in the repository with attribution, `crates/sbc-core/tests/data/klaus2m5/` |
| Tom Harte's SingleStepTests (`65x02`) | MIT | Too large to store; downloaded by `scripts/fetch-test-data.sh` into a directory ignored by git |
| Our own test ROMs | GPL-3.0 | Sources for ca65 and the assembled binaries stored in the repository, so the tests do not need cc65 |

## Overview

| Step | Title | Areas | Status |
| --- | --- | --- | --- |
| 1 | Workspace and check script | A10 | done |
| 2 | Technology check: SDL3 + Dear ImGui | A9 | done (manual check UI-1 by the author) |
| 3 | Bus, memory and bank switching | A2 | done |
| 4 | CPU: NMOS 6502 | A1 | done |
| 5 | CPU: WDC 65C02 | A1 | done |
| 6 | Machine and timing | A7 | done |
| 7 | File formats | A4 | done |
| 8 | Configuration file and command line | A3 | done |
| 9 | 6522 VIA, part 1: ports, timers, interrupts | A5 | done |
| 10 | 6551 ACIA (W65C51N) | A5 | done |
| 11 | VGA4 | A5 | done |
| 12 | Debugger core, part 1: disassembler, execution control, breakpoints | A8 | done |
| 13 | Debugger core, part 2: watchpoints, warnings, trace, stopwatch | A8 | done |
| 14 | End-to-end test of the G3 machine | A10 | done |
| 15 | Serial port | A6 | done |
| 16 | Main window and run loop | A9 | done (manual check UI-2 by the author) |
| 17 | Debugger panels | A9 | done (manual check UI-3 by the author) |
| 18 | G3 peripheral windows | A9 | done (manual check UI-4 by the author) |
| 19 | *Load program* dialog and power cycle | A9 | done (check UI-5 automatic, step 34) |
| 20 | First run with the real BIOS and ESP32 | all | done (manual check BIOS-1 by the author) |
| 21 | 6522 VIA, part 2: handshake, shift register | A5, A9 | done (check UI-6 automatic, step 33) |
| 22 | `PORT_IN` and `PORT_OUT` | A5, A9 | done (check UI-7 automatic, step 34) |
| 23 | 6520 PIA | A5, A9 | done (check UI-8 automatic, step 33) |
| 24 | 6526 CIA | A5, A9 | done (check UI-9 automatic, step 33) |
| 25 | Logic analyser, part 1: recording, trigger, VCD export | A8 | done |
| 26 | Logic analyser, part 2: its window | A9 | done (manual check UI-12 by the author) |
| 27 | Pattern generator, part 1: file format and driving the pins | A5, A8 | done |
| 28 | Pattern generator, part 2: its window and table editor | A9 | done (check UI-13 automatic, step 36) |
| 29 | Keypad matrix | A5, A9 | done |
| 30 | Seven-segment display | A5, A9 | done |
| 31 | 6530 RRIOT and `MIRROR` | A2, A5, A9 | done |
| 32 | KIM-1 machine | A9 | done |
| 33 | Test robot for the main window; checks UI-6, UI-8, UI-9 | A9, A10 | done |
| 34 | Automatic checks UI-4, UI-5, UI-7 | A9, A10 | done |
| 35 | Automatic checks UI-11, UI-12 | A9, A10 | done |
| 36 | Automatic checks UI-13, UI-14 | A9, A10 | done |
| 37 | Automatic checks UI-15, UI-16, UI-18; the list left for the author | A9, A10 | done |
| 38 | Automatic checks UI-10 and the rest of UI-3 | A9, A10 | done |
| 39 | Slowed-down run (10× to 1 000 000× slower) | A7, A9 | done |
| 40 | Keyboard shortcuts for the speed | A9 | done |
| 41 | A proportional font for the texts of the user interface | A9 | done |
| 42 | A light colour scheme and the scheme of the system | A9 | done (manual check UI-19 by the author) |
| 43 | Configuration window: system items, files, memory map | A3, A9 | done (manual check UI-20 by the author) |
| 44 | Configuration window: forms of keypads and displays | A9 | done |
| 45 | New, open and save-as configuration; start without a configuration; run after start | A9 | done (manual check UI-21 by the author) |
| 46 | Configuration window: preview of keypads and displays | A9 | done |
| 47 | Source-level debugging, part 1: the debug file of ld65 and the panel *Source* | A3, A8, A9 | done (manual check UI-22 by the author) |
| 48 | Source-level debugging, part 2: breakpoints on source lines, stepping by lines | A8, A9 | done (manual check UI-22 steps 4-5 by the author) |
| 49 | Source-level debugging, part 3: the `.zap` source of `zapc` | A8, A9 | done (manual check UI-22 step 6 by the author) |
| 50 | Source-level debugging, part 4: code without a `.zap` line or a source; *Follow PC* stays on | A8, A9 | done (manual check UI-22 steps 7 and 8 by the author) |
| 51 | Source-level debugging, part 5: F11 through the instructions of a `.zap` line, F10 over a call made as a jump | A4, A8, A9 | done (manual check UI-22 step 9 by the author) |
| 52 | Source-level debugging, part 6: F11 shows an instruction before it executes it | A9 | done (manual check UI-22 steps 9 and 10 by the author) |
| 53 | Syntax in colours, part 1: the assembly of ca65 | A9 | done (manual check UI-22 step 12 by the author) |
| 54 | Syntax in colours, part 2: `.zap` sources | A9 | done (manual check UI-22 step 13 by the author) |
| 55 | Syntax in colours, part 3: the panel *Disassembly* | A9 | done (manual check UI-22 step 14 by the author) |
| 56 | Faint lines between the columns of the panel *Source* | A9 | done (manual check UI-22 step 15 by the author) |

After step 20 the emulator is usable for the BIOS work. Steps 21–24 add the
peripherals the reference machine does not need.

## Phase 1 — Foundation

### Step 1: Workspace and check script

**Goal:** an empty but complete project that builds and tests.

- Cargo workspace with the crates `sbc-core`, `sbc-host` and `sbc-emu` (D2).
  `sbc-emu` only prints its version and usage.
- `scripts/check.sh`: `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- Formatting and Clippy settings.
- **Tests:** one trivial test per crate, to prove the check runs them.
- **Documentation:** setup guide section 8 (build, test, check);
  `docs/architecture.md` (crate layout); README build section.

### Step 2: Technology check: SDL3 + Dear ImGui

**Goal:** prove decision D1 before any user interface work depends on it.

- `sbc-emu` opens an SDL3 window with Dear ImGui: docking enabled and a demo
  window that can be dragged out as a separate desktop window and back.
- Exact versions pinned in `Cargo.toml`.
- Find out which system packages the build needs. **The author installs
  them** following the new section 6 of the setup guide.
- If the check fails, the step stops and D1 is decided again together.
- **Tests:** the workspace check still passes; a manual check list
  (window opens, docking works, a window can leave the main window and
  return) carried out by the author.
- **Documentation:** setup guide section 6; `docs/architecture.md`
  (user interface libraries).

## Phase 2 — Emulation core

All of this phase lives in `sbc-core` and runs without a window.

### Step 3: Bus, memory and bank switching

**Goal:** the address space of the machine.

- The common device interface: read, write, side-effect-free peek, advance
  by n cycles, IRQ output, reset.
- RAM, ROM (content given directly; files come in step 7), unmapped
  addresses (`$FF`).
- Mirroring with the alignment rule, overlap rules.
- `MBANK` with the banked window and `RAM BANK <n>` mirrors.
- Bus events for later use by the debugger: unmapped access, write to ROM.
- **Tests:** decoding, mirroring, alignment and overlap errors, bank
  switching including the G3 example from the specification (6.3), events.

### Step 4: CPU: NMOS 6502

**Goal:** a complete, cycle-counted NMOS 6502.

- All documented instructions and addressing modes, exact cycle counts
  including page-crossing and branch penalties, NMOS decimal mode, the
  `JMP ($xxFF)` behaviour.
- IRQ, NMI, reset, `BRK`.
- Undocumented opcodes stop with an error.
- **Tests:** unit tests of reset, interrupts, cycle counts and special cases;
  Klaus Dormann's 6502 functional test (includes decimal mode with valid
  BCD); SingleStepTests for all documented opcodes (final registers, memory
  and cycle count, decimal mode with all inputs; the cycle-by-cycle bus
  activity is not compared because dummy accesses are not emulated).
  Klaus Dormann's separate decimal test is not used: it is not published as
  a binary and needs a different assembler; the SingleStepTests cover the
  same ground.
- `scripts/fetch-test-data.sh` downloads the SingleStepTests.

### Step 5: CPU: WDC 65C02

**Goal:** the CPU of the reference machine.

- The 65C02 instructions and addressing modes, `RMB/SMB/BBR/BBS`, `WAI`,
  `STP`, 65C02 decimal mode with its extra cycle.
- Reserved opcodes stop with an error.
- **Tests:** unit tests for the new instructions, `WAI` and `STP`; Klaus
  Dormann's 6502 functional test and 65C02 extended opcodes test (its test
  of reserved opcodes as NOPs is skipped, see
  `crates/sbc-core/tests/data/klaus2m5/README.md`); SingleStepTests for the
  WDC 65C02 except `WAI` and `STP`, which they do not cover.

### Step 6: Machine and timing

**Goal:** the machine as a whole, without peripherals yet.

- The machine: CPU, bus, devices, IRQ as a wired AND of all device outputs,
  NMI edge.
- Power-on, reset.
- Run for a given number of cycles; the pacing calculation (cycles owed
  for the elapsed time and `CLOCK`); measuring the effective speed.
- **Tests:** IRQ wiring with fake devices, reset behaviour (RAM kept),
  pacing arithmetic with a simulated clock.

### Step 7: File formats

**Goal:** everything the emulator reads from files.

- ROM image with `OFFSET` and the size check.
- Atari `.com` / `.xex` loader: segments, repeated `$FFFF` headers, bank
  selection, all-or-nothing loading, errors for ROM, devices and unmapped
  addresses.
- ld65 label files; symbols starting with `__` ignored.
- Font file (exactly 2048 bytes).
- **Tests:** valid files, truncated files, wrong sizes, a segment hitting
  ROM; a `.com` file and a label file produced by ca65/ld65 (stored in the
  repository).

### Step 8: Configuration file and command line

**Goal:** the machine is built from a configuration file.

- Parser with error messages (file, line): numbers, comments, quoted paths,
  paths relative to the configuration file.
- System items `CPU`, `CLOCK`, `VGA_SCALE`, `LABELS`, `LOAD`.
- Address items for the types implemented so far (`RAM`, `ROM`, `MBANK`);
  the other types are recognised and reported as "not implemented yet"
  until their step.
- Command line `<config-file> --load <file>:<bank> --labels <file>`.
- Building the machine and power cycle (rebuild from configuration and
  command line).
- **Tests:** a valid configuration of every kind, every error message,
  the order of loads (configuration first, then command line).
- **Documentation:** `docs/manual.md` begins: starting the emulator and the
  configuration reference.

## Phase 3 — Peripherals of the reference machine

### Step 9: 6522 VIA, part 1: ports, timers, interrupts

**Goal:** everything the BIOS uses from the VIA.

- Ports A and B with data direction registers; pin state as seen from
  outside (for the window later).
- Timer 1 one-shot and free-run with PB7 output, timer 2 one-shot and PB6
  pulse counting.
- Interrupt flag and enable registers, IRQ output.
- Control lines and the shift register are only stored as registers; their
  function comes in step 21.
- **Tests:** register-level tests, timer timing in cycles, the BIOS set-up of
  the 100 Hz timer at 6.125 MHz.

### Step 10: 6551 ACIA (W65C51N)

**Goal:** the ACIA with the serial link interface.

- Registers, programmed reset, frame format and baud rate from the
  control and command registers.
- Transmitter: frame duration in cycles, the WDC "transmit register empty"
  behaviour, transmit overrun warning.
- Receiver: bytes paced by the baud rate, overrun flag, receive interrupt.
- Modem lines as specified.
- The serial link interface with a fake for tests; the terminal back end
  (buffer for the terminal window).
- Usual baud rates only on the serial device; a warning for the others.
- **Tests:** transmit and receive timing, overrun cases, interrupts, baud
  rate changes passed to the link, warnings.

### Step 11: VGA4

**Goal:** the video adapter.

- The four areas as write overlays over RAM or ROM; reads from what lies
  under them.
- Video RAM with power-on content and the optional font file.
- Picture: 320 × 240 pixels in memory, colours `BBGGGRRR`.
- Program loading (`Bus::load`, step 7) writes through the VGA areas too.
- **Tests:** writes reach both RAM and video RAM, reads come from RAM or ROM,
  the font copy through ROM as the BIOS does it, a loaded program in a VGA
  area reaches video RAM, pixel tests of the picture.

### Step 12: Debugger core, part 1: disassembler, execution control, breakpoints

**Goal:** the base of the debugger.

- Disassembler for both CPUs, with labels.
- Run, pause, step into, step over, step out, run to cursor.
- Breakpoints at an address or label.
- **Tests:** disassembly of every opcode of both CPUs; every kind of step
  on small programs; breakpoints.

### Step 13: Debugger core, part 2: watchpoints, warnings, trace, stopwatch

**Goal:** the rest of the debugger core.

- Watchpoints for read, write and access on an address or range.
- Automatic stops and warnings from the table in the specification
  (section 9.3), each switchable; the messages list.
- Trace of the last executed instructions; stopwatch.
- **Tests:** every stop condition and warning; trace contents; stopwatch.

### Step 14: End-to-end test of the G3 machine

**Goal:** prove that the parts work together before the user interface exists.

- A test ROM written for ca65 for a G3 configuration: VIA 100 Hz interrupt,
  ACIA echo through the fake link, writes to video RAM, bank switching.
- The test runs the machine from a configuration file and checks memory,
  the received bytes and the picture.
- **Tests:** the end-to-end test itself.
- **Documentation:** `docs/architecture.md` updated with the whole core.

## Phase 4 — Host

### Step 15: Serial port

**Goal:** the ACIA talks to a real serial device.

- `sbc-host`: the serial link interface on the `serialport` crate (D4): open,
  set baud rate and frame format, non-blocking send and receive.
- Clear messages when the port cannot be opened.
- **Tests:** automated tests over a pseudo-terminal pair; a manual test with
  the ESP32 described in the manual.

## Phase 5 — User interface

### Step 16: Main window and run loop

**Goal:** the emulator runs a configuration in a window.

- Main window with menu, toolbar (run, pause, steps, Reset, NMI, IRQ,
  maximum speed) and status bar (state, PC, cycles, effective speed).
- The run loop in a single thread (D3): every frame runs the cycles owed,
  then draws.
- Messages panel; layout saved per configuration file.
- **Tests:** the logic behind the toolbar and status bar; manual check list.

### Step 17: Debugger panels

**Goal:** the debugger in the window.

- Registers and flags (editable while paused), disassembly with breakpoint
  markers and run to cursor, memory view (CPU view or a chosen bank,
  editable), stack, breakpoints and watchpoints, trace, stopwatch.
- **Tests:** the logic behind the panels (formatting, editing, address
  input with labels); manual check list.

### Step 18: G3 peripheral windows

**Goal:** windows for the peripherals of the reference machine.

- VGA display with the scale factor.
- ACIA terminal window (when no serial device is configured).
- VIA window as in the mockup: pins with direction and level, clickable
  inputs, registers, IRQ state.
- `MBANK` window: the selected bank.
- **Tests:** the logic behind the windows (pin states, clicks); manual check
  list.

### Step 19: *Load program* dialog and power cycle

**Goal:** the last GUI functions from the specification.

- File browser drawn with Dear ImGui (D5) with bank selection; loading allowed
  while paused.
- *File → Power cycle*.
- **Tests:** the file browser logic (listing, filtering, navigation) on a
  temporary directory; manual check list.

### Step 20: First run with the real BIOS and ESP32

**Goal:** the emulator does the job it was made for.

- A G3 configuration file in the repository (now `machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`,
  added by the author during step 11, moved from `hw_cfg/` in step 16).
- The author runs the real BIOS with the ESP32 connected; problems found go
  into `todo.md` and are fixed.
- **Documentation:** `docs/manual.md` complete for everything implemented;
  the manual check lists collected in one document.

## Phase 6 — Further peripherals

Each step adds the chip logic, its window and its configuration type, with
register-level tests and the manual check list for the window.

### Step 21: 6522 VIA, part 2: handshake, shift register

Control lines CA1, CA2, CB1, CB2 with handshake modes; the shift register
modes; clickable control lines in the window. Also: reading or writing ORA
/ ORB clears the CA / CB flags (CA2 / CB2 only outside independent
interrupt mode); accessing SR clears the SR flag; input latching on CA1 /
CB1 (ACR bits 0 and 1).

### Step 22: `PORT_IN` and `PORT_OUT`

Input port with switch and push-button bits, output port with LEDs.

### Step 23: 6520 PIA

Ports, control registers, CA1/CA2/CB1/CB2, IRQA and IRQB.

### Step 24: 6526 CIA

Ports, timers A and B, time-of-day clock, internal serial shift register,
interrupt control.

## Phase 7 — Logic analyser and pattern generator

Requested by the author after the pin points (todo.md, 2026-12-16): fast
and more complex waveforms on the pins of the peripherals, seen and made at
the exactness of one cycle. Both work in the cycles of the emulated machine,
not in real time, so a waveform is the same every time. They build on the
pins of the devices (`Device::pin_names`, `pin_levels`) and the machine's
per-cycle watching of chosen devices made for the pin points.

### Step 25: Logic analyser, part 1: recording, trigger, VCD export

The core in `sbc-core`, with tests; no window yet.

- **Channels:** any pins of the devices (`ItemId`, pin). The machine watches
  the pins of the channels together with those of the pin points; every
  change goes to the analyser first, then to the pin points.
- **Register lane:** reads and writes of the devices' registers (cycle, PC,
  address, value), from the bus's access log, kept only for addresses of
  devices.
- **Recording:** all the time while the program runs, into a ring buffer of
  changes (cycle, PC of the instruction, channel, level, cause); 16 bytes a
  change, 1 M changes by default. The levels at the start of the recording
  are kept, so the oldest kept change still has the levels before it. The
  debugger gives the analyser the PC of each step with its changes; changes
  from outside (a window, the RES line) are found by comparing the pins.
- **Trigger:** *off* (only the ring) or *single*: an edge on a channel
  (rising, falling, any), a pattern of levels on channels (0, 1, don't care;
  fires when it becomes true), both together (the edge while the pattern
  holds), or a register access (address, read / write / any, optional
  value). After the trigger the recording goes on for a set time; then the
  capture is complete: the recording stops and, if chosen, the program
  stops too (`Stop::Capture`, a message in the status bar). Before the
  trigger, all the buffer holds is kept; after it, the buffer does not
  overwrite the trigger: if it fills up, the capture is complete early.
- **VCD export** (IEEE 1364 Value Change Dump, for GTKWave and PulseView):
  one scope per device, one 1-bit wire per channel, `$timescale 1 ns`,
  times from the cycles and the clock frequency; the register lane is
  not exported.
- **Cost:** a device with a recorded pin is advanced one cycle at a time,
  as with a pin point (measured 34 ns instead of 18 ns per cycle with one
  recorded VIA pin, on a loop of short instructions); without channels
  nothing slows down (checked against the version before).

### Step 26: Logic analyser, part 2: its window

Lanes of the channels and the register lane; time axis in cycles and µs;
zoom by the wheel, panning by dragging; two cursors with the time between
them; jumps to the next / previous edge; groups of pins shown as a bus in
hexadecimal; a tooltip with the cycle, the time and the instruction with its
label; the trigger settings; *Record in analyser* in the menu of every pin
of the device windows; the export to a VCD file; channels and trigger saved
per configuration. Done: `analyzer_view.rs` (without drawing),
`analyzer_settings.rs`, `analyzer_window.rs`; the pins' menus in
`pin_watch.rs`; GTKWave and PulseView in the setup guide (section 11);
manual section 3.9; manual check UI-12.

### Step 27: Pattern generator, part 1: file format and driving the pins

The file format (chosen with the author: the stimuli files of Microchip
Studio's AVR simulator with extensions, documented in
[stimuli.md](stimuli.md)), its reader and writer; the generator drives the
inputs of devices at exact cycles through one method of the devices
(`Device::drive_pin`, with `input_pins` and `output_pins`) instead of code
for every chip; waiting for edges and levels of the program's outputs;
delays in cycles or in time; repeats; files running at the same time
(`$stimulate`); `$break`; the debugger's events (break, error, driving an
output); the analyser's cause *by the pattern generator*. No window yet.

### Step 28: Pattern generator, part 2: its window and table editor

The table editor of the file in a window (load, save, start, stop,
restart, the line being carried out, errors with line numbers); pins driven
by the generator take precedence over the clicks in the device windows; a
warning when the generator drives a pin the program uses as an output; an
optional configuration item that starts a file at power-on. Done:
`stim_table.rs` (without drawing), `generator_window.rs`, `STIMULI` in the
configuration, `Session::generator_driven` in the port views and the
`PORT_IN` window; manual section 3.10; manual check UI-13.

## Phase 8 — Peripherals on the pins of other devices

Requested by the author (todo.md, 2026-12-16): peripherals that are not on
the bus but wired to the pins of the devices, so that boards such as the
KIM-1 can be put together. The 6530 RRIOT follows (steps 31 and 32); the
6532 is decided and deferred (todo.md).

### Step 29: Keypad matrix

The keypad of the configuration item `KEYPAD` (the decisions: todo.md):
rows selected by output pins straight or through a decoder, columns driven
on input pins, keys with labels and keys of the computer, extra keys on
RES, NMI and IRQ, optional ghosting and contact bounce; its window with
keycaps; the column pins owned by the keypad in the device windows and
towards the pattern generator; the analyser's cause *by the keypad*. Long
configuration lines may continue on the next line after `\`.

Done: `config/keypad.rs` (`KeypadConfig`), line continuation in
`config/parse.rs`; `keypad.rs` (`bind`, `Keypad`: rows, columns, ghosting,
bounce), updated after an instruction that wrote to the device of the rows
(`Bus::device_writes`, decided by the author) or at once after a key
changes; `Origin::Keypad` and `Cause::Keypad`; the generator leaves the
columns alone (`GeneratorEventKind::DrivesKeypad`); `keypad_window.rs`,
`Session::press_key`, `hold_extra`, `pin_owners`; specification section
7.10, manual sections 2.2 and 3.6; manual check UI-14.

### Step 30: Seven-segment display

The display of the configuration item `DISPLAY7` (the decisions: todo.md):
segment pins and digits selected straight or through a decoder (also in
descending order, for the keypad too), a static display of one digit;
looked at after an instruction that wrote to the devices of its pins;
brightness over the last 20 ms of emulated time; its window with slanted
digits, glow, scale and the codes of the digits.

Done: `wiring.rs` (pins and selections shared with the keypad, decoder
outputs also downwards: `DECODER 7-0`), `config/words.rs`,
`config/display7.rs` (`Display7Config`), `display7.rs` (`Display7`: spans of
the last 20 ms, `picture`), `Machine::add_display` (looked at after writes
to the devices of its pins and at reset); `display7_window.rs`, the looks
saved in the `.window` file (`DisplayLook`); the test machine
`crates/sbc-emu/tests/data/display/` (`scan.s`); specification section
7.11, manual sections 2.2 and 3.6; manual check UI-15.

### Step 31: 6530 RRIOT and `MIRROR`

The 6530 described by its parts (`RIOT6530 <chip> ROM|RAM|IO`; the
decisions: todo.md): ROM and RAM as memory of the bus, the I/O part a
device with ports A and B, their DDRs and the interval timer, PB5/PB6 as
chip selects, PB7 as the interrupt output wired to IRQ or NMI; the item
`MIRROR` for incomplete address decoding; the window of the chip.

Done: `devices/riot6530/` (`Riot6530`, `InterruptLine`), `Device::nmi` and
the NMI input of the machine; the bus with the alias table (`decode`),
`add_mirror`, `add_repeated_rom`, `add_repeated_ram`, `set_name`;
`MapItem::Riot6530` (`RiotPart`) and `MapItem::Mirror`; `riot_window.rs`;
the test machine `crates/sbc-emu/tests/data/riot/` (`riot.s`); specification
sections 4.3, 4.4 and 7.5, manual sections 2.3 and 3.6; manual check UI-16.
A first run of the real KIM-1 monitor with the author's ROM images (in the
scratchpad) showed `0000 00` on the display.

### Step 32: KIM-1 machine

A configuration of the KIM-1 in `machines/KIM-1/` with the ROM images of
the author: the two 6530s, RAM, `MIRROR`, keypad and display, checked
against the code of the monitor; a manual check that the monitor runs.

Done: `machines/KIM-1/`: `kim1.cfg` (wiring from figures 3.5 and 3.6 of the
User Manual, checked against the monitor), `kim1.lbl` from the listing of
the manual by `make-labels.py` (the listing corrected in six places until it
assembles to the original ROMs byte for byte), `vectors.com` (NMI and IRQ
vectors to `$1C00`), `README.md`; the test `crates/sbc-core/tests/kim1.rs`
works the monitor by the keypad and reads the display; manual section 2.4,
manual check UI-17.

## Phase 9 — Manual checks made automatic

Requested by the author (todo.md, 2026-12-17): most steps of the manual
checks only click and read what the windows show, so a test can do them.
A **test robot** draws the whole main window with Dear ImGui but without a
screen or OpenGL, with the machine running on a clock the test moves; it
reads the texts and colours of the drawn frame, moves the mouse, clicks,
holds keys and types. What needs eyes (how a picture looks, windows dragged
out onto the desktop, the speed of the computer) or hardware stays in
`docs/manual-checks.md`; the steps made automatic are taken out of it, and
each check names its test. The robot puts its events straight into Dear
ImGui: it does not test SDL, X11 or the window manager.

### Step 33: Test robot for the main window; checks UI-6, UI-8, UI-9

The main window draws without OpenGL (the VGA window keeps the place of its
picture) and takes its time from a clock a test can set; the part of
`run` that restores the saved layout is a method of the window, used by
the robot too. The robot (`main_window/robot.rs`) and the checks of the
VIA control lines (UI-6), the PIA window (UI-8) and the CIA window (UI-9).

Done: `main_window.rs` (`Clock`, `draw` with `gl` as an `Option`,
`restore`), `Peripherals` and `VgaWindow` without OpenGL;
`main_window/robot.rs` (`Robot`; its own tests: reading, clicking, the
clock); `main_window/checks/` with `ui6_via_control_lines`,
`ui8_pia_window`, `ui9_cia_window`, all steps of the three checks; they are
taken out of `docs/manual-checks.md`; architecture: *The test robot*.

### Step 34: Automatic checks UI-4, UI-5, UI-7

The peripheral windows of the G3 test machine, *Load program* and the
power cycle (on a copy of the machine in a temporary directory), the
input and output ports.

Done: the robot reads the colours of texts (greyed out, errors), the
columns under a heading, the switches of `PORT_IN` and the LEDs of
`PORT_OUT`; it types, double-clicks, makes the main window narrow and
starts the emulator again with the layout it saved (`MainWindow::layout_file`,
taken out of `run`); characters are put in lines by the top of their line;
it looks a moment after a click or a key. `main_window/checks/` with
`ui4_peripheral_windows` (all steps but 2 and 4: the look of the VGA
picture and a window dragged onto the desktop stay with a person),
`ui5_load_and_power_cycle` and `ui7_ports`; `test_support::TempDir`. The
robot found three bugs, fixed (`todo.md`): the value of `PORT_IN` did not
show a held push-button, an error in *Load program* hid why loading waits,
1 MHz was shown as `1000.0 kHz`.

### Step 35: Automatic checks UI-11, UI-12

Pin points and the logic analyser.

Done: the robot sees lines drawn with a texture too (the rings and frames
of pin points, at a thickness of 2), ignores triangles without area, and
can right-click, click with Shift held, click a tab (by the colour under
its label, which may be cut short), drag (the splitter of the dock nodes,
to make the analyser large), choose in a combo box (its list below or
above it, turned with the wheel), tell a ticked check box, find a row of a
table and the vertical lines of a waveform. `main_window/checks/` with
`ui11_pin_points` (all steps but 13: the speed with a point set) and
`ui12_logic_analyser` (all steps but 2, 11, 12 and 15: a desktop window,
GTKWave, PulseView, the speed). The check UI-12 asked to tick *Stop the
program then*, which is ticked from the start; it now says so.

### Step 36: Automatic checks UI-13, UI-14

The pattern generator and the keypad matrix.

Done: the robot holds keys of the keyboard (`key_down`, `key_up`) and
takes as the list of a combo box only the texts that came with it (so that
the same word in another row is not taken). `main_window/checks/` with
`ui13_pattern_generator` and `ui14_keypad`, all their steps; the helpers
`ports_copy` (the test machine of UI-7 with more lines, in a temporary
directory) and `enlarge_bottom` (the splitter above the panels at the
bottom dragged up). The keypad window is dragged into the dock on the right
to be seen beside the VIA window. The check UI-13 added `$device $8300`
before the loop, whose lines then named pins of `PORT_IN` (the start
refuses them, rightly); the test adds `$device $8000` after `D0 = 1`, and
waits 200 ms instead of 20 ms to see the first value.

### Step 37: Automatic checks UI-15, UI-16, UI-18; the list left for the author

The seven-segment display (its brightness as numbers), the 6530 RRIOT and
`MIRROR`, the options and debug setups (a restart keeps them). Then one
short check for the author with what needs a person: pictures, windows on
the desktop, the speed, GTKWave and PulseView.

Done: the robot reads the colours in a place (`colors_in`: the brightness
of the segments), the text above a pin name (`above`: `In` or `Out`), the
middle of a word of a text (a byte of the memory panel) and double-clicks a
place. `main_window/checks/` with `ui15_seven_segment_display` (all steps
but 2 and 9: how the digits and the ghosts look), `ui16_rriot` and
`ui18_options_and_debug_setups`, all their steps. `docs/manual-checks.md`
begins with *What needs a person*: the steps left, with the time they take.
The check UI-16 asked to *Arm* the analyser, which needs a trigger; without
one it records all the time, which the check now says.

### Step 38: Automatic checks UI-10 and the rest of UI-3

The font window and the steps of the debugger panels not run yet.

Done: the robot draws with the font of the program as the platform does
(`platform::load_font` and `size_style`, now public): its context loads the
font explicitly and builds the atlas again after a new one; it reads the
font from a file of settings of its own (`Robot::start_with_settings`) and
tells the size of a character (`cell`) and of the picture of one
(`glyph_size`: two fonts of one size differ in it). It waits two frames
before a key and after typing (a field takes the focus back, and its list
shows, some frames later). `main_window/checks/` with `ui3_debugger_panels`
and `ui10_font`, all their steps (the font one needs a monospaced font of
the system for steps 2-6). The robot found a bug, fixed (`todo.md`): Enter
in the memory panel did not go on with the next byte.

## Phase 10 — Slowed-down run

Requested by the author (todo.md, 2026-12-18): besides real time and
maximum speed, the machine runs 10×, 100×, … 1 000 000× slower than its
`CLOCK`, to watch a program, the pins and the displays at work.

### Step 39: Slowed-down run (10× to 1 000 000× slower)

The pacer of the machine takes a slowdown: the cycles owed are those of the
clock divided by it, so everything that counts the cycles of the machine
(timers, bit times, the brightness of displays, the pattern generator, the
logic analyser, the stopwatch) slows down with it. The session keeps a
speed (maximum, 1×, 10× … 1 000 000× slower) instead of the maximum speed
switch; the toolbar shows it as a combo box *Speed*, the menu *Run* as a
submenu; without `CLOCK` it is greyed out. The layout keeps it (`speed`;
the old `max_speed=1` reads as maximum speed). The status bar says the
slowdown in the state and shows the speed down to hertz with the
percentage, measured over a longer time when few cycles run.

- **Tests:** the pacer at every slowdown (also below one cycle per frame),
  the speed of the session, its control and its saving; the texts of the
  status bar; the test robot: the combo box and the menu, the speed kept
  after a restart (UI-18), a slow machine counting its cycles.

Done: `Pacer::set_slowdown`, `SpeedMeter::set_window` (sbc-core);
`controls::Speed` and `Control::Speed` in place of `Control::MaxSpeed`;
`Session::speed` and `set_speed` (also after a power cycle);
`status::format_speed` down to hertz, `percent_decimals`,
`describe_command` with the speed; the combo box *Speed* of the toolbar,
the submenu *Run → Speed*, the option `speed` of the layout (the old
`max_speed` read too); `main_window/tests.rs` (the test robot: the combo
box, the menu, a machine without `CLOCK`, an old layout); the robot clicks
a menu of the menu bar (`click_menu`). The checks UI-15 and UI-18 choose
the speed in the combo box.

### Step 40: Keyboard shortcuts for the speed

Requested by the author (todo.md, 2026-12-18). Ctrl+PageDown and Ctrl with
minus of the numeric keypad make the machine one step slower, Ctrl+PageUp
and Ctrl with plus of the keypad one step faster, along the speeds of the
combo box (from 1 000 000× slower up to maximum speed; nothing at the
ends). They work as the other shortcuts, also while typing into a field;
without `CLOCK` they do nothing. *Run → Speed* begins with *Slower* and
*Faster* with their shortcuts; the tooltip of the combo box names them.

- **Tests:** the steps of the speeds and their ends, the keys of the
  controls, the session; the test robot: the keys, also in the field of
  the terminal (no character typed), and the menu items.

Done: `Speed::slower` and `faster`, `Control::Slower` and `Faster`, the
shortcut keys `PageDown`, `PageUp`, `KeypadSubtract`, `KeypadAdd` (with
Ctrl); *Slower* and *Faster* at the top of *Run → Speed*; the tooltip of
the combo box; tests in `controls.rs`, the session and
`main_window/tests.rs`.

## Phase 11 — A proportional font

### Step 41: A proportional font for the texts of the user interface

Requested by the author (todo.md, 2026-12-18). Two fonts: the *text* font
for the texts of the user interface and the *values* font (monospaced, as
now) for values and code. The settings of the program keep both
(`text_font`: a file, or the font of the system; the values font as now)
and one size. By default the text font is the proportional font of the
system after fontconfig (`fc-match sans-serif:lang=cs`), the font of the
values if there is none. The window is drawn in the text font; the places that
show values or code push the values font: the disassembly, the memory
panel, the registers, the stack, the rows of the trace and of the messages,
the terminal, the register lines and the pin names of the device windows,
the analyser, the stimuli table, the status bar, the fields of addresses
and values. *View → Font...* shows two lists (*Text*: the fonts of the
system with Czech letters; *Values*: the monospaced ones), one size, and a
preview of each.

The test robot reads both fonts: it draws the characters of each, knows
which font a character is in, and counts the spaces of a proportional text
from the width of each character. Without a file of settings of its own it
draws the texts in the values font, so the checks read as before.

- **Tests:** the settings (reading, writing, the default), the list of the
  fonts of the system, the font of the system found; the robot: the menu,
  buttons and tabs in the text font, the values in the values font, the
  Font window with both lists, a restart keeping both.

Done: `fonts::TextFont`, `text_choices`, `system_text_font`;
`platform::load_fonts` (the atlas cleared at once: removing one font makes
the other's handle stale), `Fonts`, `FontsLoaded`; `panel::set_fonts`,
`values_font` and `text_font`, used in the panels and windows listed above
(and in the menus among values for the texts); the Font window with two
lists and two previews; the robot reads both fonts (`Text::text_font`, the
spaces from the widths of the characters); `ui10_font` checks the places of
the fonts. If no proportional font is found, the texts are in the font of
the values (not the built-in one).

### Step 42: A light colour scheme and the scheme of the system

Requested by the author (todo.md, 2026-12-18). Decided by the author
(2026-12-18):

- *View → Colours* chooses *System* (the default), *Light* or *Dark*; the
  choice is saved in the settings of the program (`colours=` in
  `~/.config/sbc-emu/settings`).
- *System* asks the desktop: first the XDG portal through SDL
  (`SDL_GetSystemTheme`), then the name of the GTK theme (`GTK_THEME`,
  `xfconf-query`, `gsettings`): a name with `dark` in it is dark, any other
  light. Changes are followed while the program runs.
- Every colour of the program's own drawing gets a light variant with the
  same meaning (texts of errors and states, the PC and labels in the
  disassembly, pin levels and directions, switches, the pin markers, the
  waveforms of the logic analyser, the shadow and lock of the keycaps).
  The seven-segment displays, the LEDs of the ports and the VGA picture
  stay as on the hardware.

A new module `theme.rs`: the scheme and the choice, the palette of each
scheme (the current one per thread, as the fonts in `panel.rs`), the style
of Dear ImGui for each scheme, the GTK theme found and watched by a thread.
The platform asks the window for its scheme before every frame and gives
it the scheme of the system when the window needs it; the style changes
between frames. The robot does the same with a scheme of the system set
by the test.

- **Tests:** the choice in the settings; the scheme from the name of a GTK
  theme and from the output of `xfconf-query` and `gsettings`; the watcher
  follows a change; the texts of each palette can be read on the
  background of its scheme (contrast); the frames of both styles stand out;
  the robot: *View → Colours → Light* gives the light style and the light
  palette, saved in the settings; *System* follows the system while
  running; a restart keeps the choice.

Done: `theme.rs` (`Scheme`, `SchemeChoice`, `Palette` with `DARK` and
`LIGHT`, `palette()`, `apply_style` moved from `platform.rs`,
`gtk_theme_name`, `GtkWatcher`); `App::scheme` and
`platform::SystemScheme`; *View → Colours* and the key `colours` in the
main window; the windows take their colours from the palette; the robot
follows the scheme and its desktop is set by the test
(`set_system_scheme`). Without any answer of the desktop (no portal
preference, no GTK theme found) the colours are dark, as before. Manual
check UI-19: how both schemes look and a real desktop followed.

### Step 43: Configuration window: system items, files, memory map

Requested by the author (todo.md, 2026-12-18), decided by the author
(2026-12-18). A new menu *Machine*: *Configuration...* (Ctrl+K) and *Power
cycle* (moved from *File*, Ctrl+Shift+F5 as before). The window
*Configuration* edits a draft of the configuration file of the machine:

- **System and files** (a tab): `CPU`, `CLOCK` (empty: maximum speed),
  `VGA_SCALE`; the `LABELS`, `LOAD` (with the bank) and `STIMULI` files in a
  table, added, removed and chosen with a file browser.
- **Memory map** (a tab): a bar of `$0000-$FFFF` coloured by the type of the
  items, a table of the address items sorted by address (from, to, type,
  parameters, comment), *Add* and *Remove*, and a form of the selected item:
  the range, the type and fields by type (a file and offset for `ROM`, the
  bank of `RAM BANK`, the mask and window of `MBANK`, the target of
  `MIRROR`, the serial device and fixed speed of `ACIA` with the devices of
  `/dev/serial/by-id/`, the chip, part and options of `RIOT6530`, the font of
  `VGA_FONT`), and the comment.
- **Keypads and displays** (a tab): `KEYPAD` and `DISPLAY7` items as text,
  as in the file (continuation lines and comments included).
- The draft is checked after every change as a power cycle would build it,
  without opening serial devices: the first error is shown with its item
  (the row is marked). *Save and power cycle* writes the file and power
  cycles; with an error it is greyed out. *Revert* reads the file again.
  Closing with changes asks first; a file changed by another program since
  it was read is not overwritten without a second press.
- **The file keeps its comments and order** (`sbc_core::config::document`):
  an unchanged item keeps its lines; a changed one is written on one line
  in a normal form, with its comment at the end; a removed one goes with
  the comment lines above it if they form a paragraph with it alone; a new
  one goes after the last item of its kind (or of its group: system items,
  address items, files, keypads and displays).

- **Tests:** the document (the lines kept, changed, removed and added, the
  line of each item for errors), the normal form of every item read back
  equal (all configurations of the repository), the form of each type of
  item; the robot: the window opened from the menu and by Ctrl+K, a clock
  changed, an item added, an error shown and corrected, saved with the
  comments kept and the machine power cycled with the new item, revert,
  the question on closing.

Done: `sbc_core::config::document` (`ConfigDocument`, `ItemKind`, `Entry`,
`item_text`, `item_count`, `line_comment`, `line_with_comment`) and
`parse_item`; `config_form.rs` (`MapForm`, `MapType`, `FileForm`,
`relative_path`, `free_range`), `config_window.rs`, `file_chooser.rs`; the
menu *Machine* with `Control::Configuration` (Ctrl+K) and *Power cycle*.
The robot finds the box of a combo box with its label on the left
(`Text::item_left_at`) and all places of a text (`places_of`). After *Save*
the window takes the focus again, as the windows of new devices appear in
front of it. Manual check UI-20: the real machines and a serial adapter.

### Step 44: Configuration window: forms of keypads and displays

Decided by the author (2026-12-18). The tab *Keypads and displays* edits
the selected `KEYPAD` or `DISPLAY7` in a form:

- **Pins:** the device of the rows, columns, segments or digits is chosen
  among the devices with pins of the draft (by its name and range); each
  line (row, column, segment a-g and dp, digit) has a list of the pins of
  the device; *Fill* sets consecutive pins from the first one, up or down.
  The selection of the rows and digits: one pin per line, active low or
  high, or a decoder (the pins bit 0 first, the output of line 0, going up
  or down); the columns and segments with their active level. A display
  may have no digit pins (one digit, always selected).
- **Keys:** a grid of rows × columns, each cell a label and a key of the
  computer (a list of the key names; none); an empty label is no key.
- **Layout and extra keys:** `LAYOUT` as lines of labels (one line per line
  of the window), with a button that fills it after the matrix; `EXTRA` as
  a table (label, RESET, NMI or IRQ, key) with *Add* and *Remove*;
  *Ghosting* and *Bounce*.
- **Display:** the number of digits, the groups, the colour.
- **Written** in the normal form: a `KEYPAD` on several lines continued by
  `\` (the size, `ROWS` and `COLUMNS`; `KEYS`; `LAYOUT`; `EXTRA` and the
  options), a `DISPLAY7` on one line; pins in ranges where they follow one
  another (`PB0-PB3`, `PA6-PA0`).
- *Edit as text* switches the item to the text of step 43 and back (if it
  can be read); an item the form cannot read opens as text.
- No preview (the windows of the devices show the result after *Save*); a
  preview is a requirement in `todo.md`.

- **Tests:** the normal form of every keypad and display of the repository
  read back equal; the pin ranges; the form of each kind of selection; the
  robot: a keypad changed in the form (a key, a pin by *Fill*, an extra
  key) and a display added, saved and power cycled; text and back.

Done: `device_form.rs` (`KeypadForm`, `DisplayForm`, `SelectForm`,
`PinsForm`, `pin_ranges`), `device_fields.rs` (the fields; a keypad in the
tabs *Matrix and pins*, *Keys of the matrix*, *Extra keys and layout*, so
that the form needs no scrolling), `ConfigDocument::set_item_lines`; the
devices with pins come from the machine the check builds. The keypad of the
KIM-1 is written back exactly as in its file. The robot takes the text in
front as the box of a combo box (the texts of the windows behind it were
found first).

### Step 45: New, open and save-as configuration; start without a configuration

Decided by the author (2026-12-18):

- *Machine → New configuration...*: a dialog with the name and directory of
  the new file and what it starts from: *Empty* (CPU 65C02, CLOCK 1MHz, RAM
  `$0000-$FFFF`) or a copy of any configuration chosen in a file browser
  (`machines/` offered: the Ex65C02SBC_G3, the KIM-1); the paths of the copy
  are written relative to the new file, so it finds the same ROMs, labels
  and programs. Then the emulator switches to the new machine and opens the
  window *Configuration*.
- *Machine → Save configuration as...*: the draft of the window
  *Configuration* (or the file, without a draft) under a new name, the paths
  written relative to the new place, the layout copied next to it; the
  emulator goes on with the new file (a power cycle only if the draft had
  changes).
- *Machine → Open configuration...* (Ctrl+Shift+O) and *Open recent* (the
  last 10, kept in the settings of the program).
- A switch of the machine is like a new start with the new configuration:
  the layout of the old machine is saved, the new one is read from the file
  next to its configuration; breakpoints and the other debug settings of
  the old machine are dropped; `--load`, `--labels` and `--layout` of the
  command line held only for the first configuration. A draft with changes
  in the window *Configuration* is offered for saving first.
- `sbc-emu` without an argument starts the configuration of the last start
  (the first of the `recent=` lines of the settings of the program);
  without one, or if it is missing, an empty machine
  (`~/.config/sbc-emu/empty.cfg`, made when needed) and *Open
  configuration...* opened at once.
- *Run → Run after start* (author, 2026-12-18): whether the machine runs as
  soon as it is powered on (yes by default), for each configuration (kept
  in its layout); it holds after a power cycle too; without it the machine
  waits at the reset vector.

- **Tests:** the recent configurations, the empty machine, a configuration
  moved to another directory (its files found), the dialog, the command
  line without a configuration; the robot: open (Ctrl+Shift+O), a machine
  that cannot be built, open recent with a draft (Cancel, Discard), new
  (a copy of the KIM-1, an empty one), save as (without and with a
  draft), run after start (a power cycle, a restart); the program without
  a configuration (the empty machine, the last one).

Done: `machine_files.rs`, `machine_dialog.rs`, `main_window/machines.rs`,
`Control::OpenConfiguration`, *Run → Run after start*
(`Session::set_run_after_start`, `run_after_start=` in the layout), `run`
as a loop over the machines, `App::title`, the robot's `switched`. Opening
another machine closes the main window and opens it again where it was (a
new start, as decided); the switch was also checked in a real process
(SDL started again). Manual check UI-21: the real desktop.

### Step 46: Configuration window: preview of keypads and displays

Requested by the author (todo.md, 2026-12-18), decided by the author
(2026-12-18):

- The keypad gets a fourth tab *Preview*; a display has its preview under
  its form.
- The preview is drawn from the machine the check of the draft builds, as
  the windows of the keypad and the display will draw it after *Save*.
- A display shows all its segments lit (`8.` in every digit, the point only
  with its pin), in its colour and groups; the tooltip of a digit tells the
  pins that select it and the pins of its segments.
- A keypad shows its keycaps as its window (the layout, the extra keys in
  their colour) with the tooltip of each key (row, column, pins, keys of
  the computer); clicks do nothing.
- With an error in the draft the preview shows the last state that could
  be built, with a note.

- **Tests:** the robot: the preview of the keypad of the KIM-1 (its keys,
  a tooltip that follows a change of the form), the note of an error, the
  display lit in its colour (and in another one chosen), the tooltip of a
  digit.

Done: the configuration window keeps the keypads and displays of the
machine its check built (`built_keypads`, `built_displays`); the forms
draw them with `keypad_window::draw_preview` (the keycaps of the window,
`key_info` in the tooltip without the hints of the mouse) and
`display7_window::draw_preview` (`preview_tooltip`).

### Step 47: Source-level debugging, part 1: the debug file of ld65 and the panel *Source*

Requested by the author (todo.md, 2026-12-18), decided by the author
(2026-12-18) for steps 47-49: both levels of source (the assembly lines of
the debug file of ld65, and the `.zap` lines that `zapc` writes as
comments into the assembly), a panel *Source*, the source lines in the
disassembly, the debug file given in the configuration, stepping by lines
while the panel has the focus, breakpoints on lines kept as file and line.

- **The debug file** (`sbc_core::formats::debug_info`): the files (name,
  size, modification time), the lines with their address ranges (from
  their spans and segments), the labels (`type=lab` symbols). A source file
  named relative to the directory ld65 ran in is looked for next to the
  debug file and in the directories above it.
- **Configuration:** `DEBUGINFO <file.dbg>` (repeatable, like `LABELS`) and
  `--dbg <file.dbg>` on the command line; read at power-on and at every
  power cycle; its labels join those of the label files.
- **The panel *Source*** (*View → Source*): the list of the source files,
  the file around the PC with line numbers and the address of each line
  that has code, the line of the PC marked as in the disassembly, *Follow
  PC*; a note when a source file is newer than the debug file or missing.
- **The disassembly** shows the source line above the instructions of each
  line as a grey comment (a check box *Source*, saved with the layout).
- The test ROM of the G3 gets its debug file (`build.sh` with `--dbgfile`).

- **Tests:** the debug file read (files, lines, addresses, labels; spans of
  several parts; errors), the source files found; the configuration item and
  the command line; the robot: the panel follows the PC, the source lines in
  the disassembly, the note of a newer source.

Done: `sbc_core::formats::debug_info` (`parse_debug_info`, `DebugInfo`),
`DEBUGINFO` and `--dbg` (`Config::debug_infos`, `StartupOptions::debug_infos`
and `StartupOptions::new`, `MachineSetup::debug_infos`, the summary of
`--check`), the item in the configuration window (*Add debug info...*) and
in copies of a configuration; `source_files.rs` (the session keeps the
sources and finds the line of an address), `source_panel.rs`, the source
lines of the disassembly (*Source lines*, `disassembly.source` in the
layout); the panel is docked with the VGA and the memory by default and
opened when the machine has a debug file. The labels of a debug file leave
out the names of `__`, as label files do (`zapc` writes its branch labels
so). The test ROM of the G3 has its debug file (`g3test.dbg`), and the G3
machine its `DEBUGINFO`. Checked with the real BIOS (`bios.s` of `zapc`).

### Step 48: Source-level debugging, part 2: breakpoints on source lines, stepping by lines

Decided by the author (2026-12-18):

- A breakpoint on a source line is set as in the disassembly: a click on
  the left margin, a double click, F9 on the selected line while the panel
  *Source* has the focus; the menu of a line offers *Toggle breakpoint*,
  *Run to cursor* (Ctrl+F10) and *Set PC here*.
- A line without code takes the breakpoint to the next line that has code.
- A line whose code lies in several places stops at each of them.
- F11 and F10 with the focus in the panel *Source* step by source lines:
  the machine runs until the PC reaches the start of another source line;
  code without source lines is run through; F10 executes calls and
  interrupts as a whole; breakpoints stop it, F6 pauses it; Shift+F11 steps
  out of the subroutine as before.
- The panel *Breakpoints* shows such a breakpoint as `bios.s:42` with its
  address, and its field takes `bios.s:42` too; the debug setup keeps
  `breakpoint=./src/bios.s:42`; a line that has no code after a rebuild
  and a power cycle keeps its breakpoint, which does not stop, and the
  messages say so (as for a label that is gone).

Done: `Location::Source` with `Resolve` (`Labels`, `config::Symbols`),
`Breakpoint::addresses` (one per place of a line), `PointError::NoCode`
and `SourceLine` (a source line is no address of data for a watchpoint),
`LineStarts`, `Command::StepLine` and `StepOverLine`; in the session
`toggle_source_breakpoint`, `source_marker`, `step_line`, the messages of
breakpoints lost by a power cycle (also for labels, which only the list
showed before); the panel *Source* with its margin, menu and focus. Found
on the way and fixed (todo.md): the disassembly did not follow the PC
while the mouse rested over it during steps, and a touch of the wheel
switched *Follow PC* off.

### Step 49: Source-level debugging, part 3: the `.zap` source of `zapc`

Decided by the author (2026-12-18):

- The comments `; <file>.zap <line>: <text>` that `zapc` writes into the
  assembly give the `.zap` line of the code after them: the code belongs to
  the last such comment above it, up to the next one or the header of the
  next procedure or function (`; -- Procedure X --`, `; -- Function X --`).
  The prologue of a procedure before its first comment belongs to no line
  (F11 into a call stops at its first `.zap` line); the condition of a
  `while` compiled at the end of the loop goes to the last line of its body
  (`zapc` writes no comment there; a comment before the condition would
  give it to the `while` line).
- The panel *Source* has the level *Zap / Assembly*; *Zap* is offered when
  the assembly has such comments, and is the default then; the list of files
  shows the `.zap` files.
- The grey source lines of the disassembly follow the level of the panel.
- Breakpoints and stepping on `.zap` lines as on the lines of the assembly
  (`bios.zap:33`; the whole path only when two files have the same name);
  the dot of a breakpoint shows on every line whose code has its address,
  whatever level it was set at.
- The `.zap` files are read from the paths of the comments; a file that is
  not there is looked for by its name next to the assembly and above it.

Done: `formats::zap` (`zap_comment`, `zap_lines`, `zap_debug_info`: a
debug file of the `.zap` lines made from the assembly and the ranges of its
lines); in `sbc-emu` `SourceLevel` and `zap_level` (the `.zap` sources with
their notes); the session keeps both levels (`load_sources`,
`set_source_level`; the sources, the PC line and the line starts of the
stepping follow the level shown, breakpoints resolve at both); the combo of
the level in the panel *Source*, kept in the layout (`source.level`); the
test program `crates/sbc-emu/tests/data/zap` (written by hand as `zapc`
writes it). Found on the way and fixed (todo.md): the dot of a breakpoint
showed only on a line that starts at its address.

### Step 50: Source-level debugging, part 4: code without a `.zap` line or a source; *Follow PC* stays on

Found in manual check UI-22 (2026-12-18): after F11 from `bios.zap:16`
(`CIO_Init()`) nothing showed what happened. The step was right (to
`CIO.zap:224`), but the panel stayed on `bios.zap`: choosing the file had
switched *Follow PC* off. Code without a `.zap` line (a block `asm ... end`,
the start of a procedure) was passed by F11 and not shown.

Decided by the author (2026-12-18):

- *Follow PC* never switches itself off (panels *Source* and
  *Disassembly*): not by the mouse wheel, *Go to* or choosing a file. While
  the program runs, the view follows the PC unless the mouse is over the
  panel; while it is paused, the view can be moved freely.
- After a step (F11, F10, Shift+F11) or a stop, a view that does not show
  the PC goes to it once (also to another file), with *Follow PC* off too.
- Stepping goes on in the `.zap` source where there is a `.zap` line,
  otherwise in the assembly source, and as the last resort in the
  disassembly:
  - at the level *Zap*, code without a `.zap` line (a block `asm ... end`,
    `; ASM_BLOCK_BEGIN` in the assembly; the code after it up to the next
    comment of `zapc`) is shown and stepped by its assembly lines; the list
    of files has the assembly files after the `.zap` files, and the panel
    says why an assembly file is shown;
  - the start of a procedure before its first comment (storing the
    parameters) belongs to the first `.zap` line of the procedure, so F11
    into a call stops on that line (this changes step 49);
  - code with no source line at all: the panel *Source* shows the
    disassembly around the PC instead of a file (the last entry of the list
    of files), with breakpoints, run to cursor and *Set PC here* as in the
    panel *Disassembly*; F11 and F10 step by instructions there.

Done: `formats::zap::zap_lines` gives the start of a procedure to its first
line and a block of assembly to none (`asm_block`); `config::line_stops`
(the starts of the lines and every address without a line) for the
stepping; in `sbc-emu` `with_assembly` (the `.zap` level with the assembly
lines of the code no `.zap` line covers, its files marked `fallback`), the
session steps and shows by that level; `PcWatch` and `moves_to_pc` in both
panels (*Follow PC* is never switched off; after a step or a stop the view
goes to the PC); the panel *Source* shows the disassembly for code without
a source (`draw_code`), its cursor a `Cursor` (a line or an address); the
test program `tests/data/zap` got `Store` (a parameter stored, a block
`asm`) and `nosrc.bin`, a ROM without a source. Checked with the real
BIOS: `set_2k_mem` (`vga.zap`) is shown at `bios.s:150` and following.

### Step 51: Source-level debugging, part 5: F11 through the instructions of a `.zap` line, F10 over a call made as a jump

Found in manual check UI-22 (2026-12-19): F11 on `vga.zap:202`
(`bg_ptr^ = VGA_BG`: `LDA _VGA_BG`, `STA (_BG_PTR)`) goes to the next line
as F10 does, though the author expects to see the place in the `.s`; F10 on
`vga.zap:190` (`cpy_2k_mem($F0, page)`), the last line of its procedure,
goes into the procedure called, because `zapc` makes `BRA _CPY_2K_MEM` of a
`JSR` followed by `RTS`.

Decided by the author (2026-12-19), at the level *Zap* (*Assembly* stays as
it is):

- F11 on a `.zap` line without a call (or in the part of the line after its
  last call) goes through its instructions, shown in the assembly, up to the
  end of the line; then the panel is back in the `.zap` source. On a line
  with a call F11 enters the procedure called, as before.
- The first F11 executes the first instruction and shows the second one; a
  line of one instruction goes on to the next line: every press executes
  something. (Changed in step 52.)
- F10 goes over a call made as a jump (`JMP`, `BRA` or a branch to the label
  of another procedure) as over a `JSR`: it stops after the procedure
  returned.
- F10 in the middle of a `.zap` line finishes the line.

Done: `formats::zap::zap_calls` (every `JSR` in the code of the `.zap`
lines, every jump or branch to the label of another procedure, and the last
instruction of a procedure the program goes on from into the next one, as
`zapc` leaves out a jump to the label that follows);
`Debugger::set_jump_calls` (the step over waits for the return address on
top of the stack); in the session `rest_without_call`, `pc_line` and
`stepped_line`; the panel *Source* shows the line of the assembly with the
note *The instructions of …*, and the assembly files at the level *Zap*
have the addresses of all their lines. Checked with the real BIOS from the
reset on: 202 → `bios.s:281` → 204 with F11; 190 → 181, 243 → 182 and
`bios.zap:16` → 32 with F10; in 300 presses of F10, and of F11, every one
moved the line shown.

### Step 52: Source-level debugging, part 6: F11 shows an instruction before it executes it

Found by the author in manual check UI-22 (2026-12-19): the F11 that goes
from the `.zap` to the `.s` executed the first instruction of the line at
once, so it was never seen, and a line of one instruction was never shown in
the `.s` at all.

Decided by the author (2026-12-19; to be judged in use, it may change):

- F11 on a `.zap` line without a call first only shows the instruction at
  the PC in the assembly and executes nothing; every next press executes
  the instruction shown.
- On a line with a call F11 enters the procedure at once, as before: the
  instructions before the call are the only ones executed unseen.
- F11 that returns into the middle of a `.zap` line stops there, shown in
  the assembly (before, the rest of the line was executed).
- Going to another file by a call or a jump needs no press of its own: the
  PC stands before the line shown. F10, the level *Assembly* and the panel
  *Disassembly* stay as they are.

Done: `Session::step_line` (the first press sets `inside_line` without a
command for the debugger; `RTS` and `RTI` are executed by `StepInto`);
the panel *Source* goes to the line of the PC also when only the line
changed, not the PC (`pc_line_seen`). Checked with the real BIOS: 202 →
`bios.s:280` → 281 → 204; `system.zap:70` → `bios.s:428` → 73;
`bios.zap:32` → … → `bios.s:498` (`RTS`) → 762 (`BEQ`) → 38; in 300 presses
of F11, and of F10, every one moved the line shown.

## Phase 12 — Syntax in colours

Requested by the author (todo.md, 2026-12-19): the syntax of the 65(C)02
assembly (ca65) and of `.zap` files in colours in the panel *Source*.

**Analysis.** The author's VS Code extension
(`~/src/ZAP-compiler/IDE_Integration/dushino.zap-language/syntaxes/`) has a
grammar for both languages. It gives the kinds of text and their colours,
but its rules are not taken over: it knows the instructions only in small
letters (`zapc` writes `LDA`), not those of the 65C02 (`stz`, `bra`, ...),
and takes a word for an instruction or a directive wherever it stands. The
rules come from `tokenizer.py` of the compiler and from the syntax of ca65.
No regular expressions and no new dependency are needed: both languages can
be read from left to right, character by character.

A prototype of both scanners was run over the author's sources: in 612
`.zap` files (46 982 lines) 54 885 keywords, types, numbers, strings,
directives and attributes were found where the tokenizer of the compiler
finds them, 7 differ (`.else`, which the tokenizer splits); in 92 assembly
files (24 744 lines) the only words taken for macros are macros.

| Kind | In the assembly | In `.zap` |
| --- | --- | --- |
| comment | `; ...` | `; ...`, `/* ... */` over several lines |
| keyword | | `proc`, `if`, `while`, `end`, `asm`, ...; `low`, `high`, `peek`, `poke`, `sizeof`, ... |
| type | | `byte`, `word`, `long`, `const`, `static`, `volatile`, `port` |
| instruction | the first word of a statement, if it is one of the 6502 or 65C02 | in a block `asm` |
| directive | every word with a dot (`.segment`, `.byte`) | `.include`, `.module`, `.ifdef`, ... |
| function | a macro: the first word of a statement that is no instruction (`ADD_JMPT`) | a name before `(` |
| label | `name:`, `@local:`, `NAME = ...`, `:=`, `.set` | |
| number | `$FF`, `%1010`, `10`, `0FFh` | `$FF`, `%1010`, `10`, `0xFF`, `0b1010` |
| string | `"..."`, `'A'` | `"..."`, `'A'` with escapes |
| attribute | | `#keep`, `#noexport`, `#asm`, ... |

The rest (names, operators) has the usual colour of the text.

Decided by the author (2026-12-19): the colours of the author's VS Code
(Light+ and Dark+, with the own colour of the attributes); the line of the
PC in the colours of the syntax too, on a grey bar instead of the blue one,
stronger than the grey of the mouse; the panel *Disassembly* in colours too.

### Step 53: Syntax in colours, part 1: the assembly of ca65

- `syntax.rs` (the kinds, the pieces of a line) and `syntax/ca65.rs` (the
  scanner of a line): functions without drawing. A name may have `$` in it
  (`.feature dollar_in_identifiers`, as `zapc` writes `_MAIN$OLDTMR`: the
  part after `$` is no number).
- The pieces are found once, when the sources are read (power-on), and kept
  in `Source` beside the lines, not in every frame.
- The language follows the extension of the file: `.s`, `.asm`, `.inc`,
  `.a65`, `.mac`; another one (a `.c` of cc65 in the debug file) stays without
  colours.
- Drawing: `code_line` gets the text with its pieces: the line itself (the
  click, the mouse, the bar of the PC) without a text, the pieces over it,
  each in its colour, with the tabs expanded.
- The colours of each kind in `Palette` for both schemes, with a test that
  each can be read on the window (contrast 4.5), as for the other colours.
- Tests: the scanner (labels, local labels, macros, `$` in names, strings
  with `;`, instructions in both cases, names that look like instructions
  in an operand); the pieces of a line never overlap; the test robot reads
  the colours in the panel.

Done as planned. The bar of the PC is grey with a thin blue frame: a grey
on which the colours can still be read differs too little from that of the
selected line. Seven colours of Visual Studio Code are darker (in the light
scheme) or lighter (in the dark one) where they had less contrast than 4.5
on the bar. Run once over the author's 92 assembly files: no line loses any
text, and the words taken for macros are macros. The tests found that the
prototype took `bne :-` for a label.

### Step 54: Syntax in colours, part 2: `.zap` sources

- `syntax/zap.rs`: the scanner of a file, as comments `/* ... */` and
  blocks `asm ... end` go over several lines. Words in any case. A block
  `asm` and the body of a procedure with `#asm` are coloured as the
  assembly, up to a line with `end` alone (a comment may follow), as the
  compiler reads them.
- Tests as in step 53, with the test program `tests/data/zap`; the scanner
  compared once more with the tokenizer of the compiler on the author's
  sources (not a part of the test suite, as these are not in this
  repository).

Done as planned: `syntax/zap.rs`, with the keywords, types, attributes and
their colours besides those of step 53. `low`, `high`, `loww`, `highw`,
`sizeof`, `peek` and `poke` are keywords only before `(`, as they are names
for the tokenizer. Compared with the tokenizer on the 612 of the author's
`.zap` files it accepts: 54 885 words, numbers and strings are of the same
kind; the only differences are the directives, which the tokenizer gives as
a dot and a word (`.` and `else`), and the attributes after `#asm`, which it
gives at the place of `#asm`; in the 123 blocks of assembly nothing is
taken for Zap, and each ends where the compiler ends it.

### Step 55: Syntax in colours, part 3: the panel *Disassembly*

The instruction, the labels and the numbers of the disassembly in the same
colours, also in the disassembly the panel *Source* shows for code without
a source.

Done as planned, with the scanner of step 53 (`syntax::instruction`), as the
disassembler writes the syntax of ca65; a test runs it over all the opcodes
of both processors. The labels have the colour of the labels of the sources
instead of their own blue. The lines of the source between the instructions
stay grey, so that the code stands out from them.

### Step 56: Faint lines between the columns of the panel *Source*

Requested by the author (2026-12-19): a very faint vertical line between
the number of the line, the address and the source itself, for `.s` and
`.zap` files.

Done: two lines in the middle of the gaps before and after the address
(`COLUMNS`), so no text moves; drawn over all the lines of the view at once,
so they are not broken between the lines; their colour (`Palette::columns`)
has a contrast of 1.15 to 1.4 in the window and on the bar of the PC. The
disassembly, also that in the panel *Source*, has none.

## Later

Not planned in detail yet:

- RIOT 6532 (deferred, see `todo.md`).
- Windows port.
