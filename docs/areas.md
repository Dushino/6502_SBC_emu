# Project areas

The emulator split into areas of work. Each area has a clear responsibility,
covers sections of the [specification](specification.md) and can be tested on
its own. The [implementation plan](plan.md) will order the work within and
across these areas.

**Status:** agreed with the author, December 2026.

## Overview

```text
+----------------------------- sbc-emu (program) ------------------------------+
|  A9 User interface (SDL3 + Dear ImGui)                A3 Command line          |
+---------------------------------------+---------------------------------------+
                                        |
+------------------------------- sbc-core (library) ----------------------------+
|  A7 Machine and scheduler                                                      |
|    |-- A1 CPU                                                                  |
|    |-- A2 Bus and memory map --- A5 Peripheral chips --- serial link interface |
|    '-- A8 Debugger core                                         |              |
|  A3 Configuration          A4 File formats                      |              |
+-----------------------------------------------------------------|-------------+
                                                                  |
+--------------------- sbc-host (library) ------------------------+-------------+
|  A6 Host connections: serial ports (Linux now, Windows later)                  |
+-------------------------------------------------------------------------------+
```

- **sbc-core** contains all emulation logic. It does not depend on SDL,
  Dear ImGui or the operating system, so all of it can be tested quickly
  without a window or hardware.
- **sbc-host** contains the operating-system specific parts.
- **sbc-emu** is the program: user interface, command line, wiring.

The three-crate layout is decision D2 below.

## Areas

### A1 CPU

- NMOS 6502 and WDC 65C02 instruction sets, exact cycle counts, decimal mode,
  IRQ, NMI, reset, `BRK`, `WAI`, `STP`.
- Detection of undocumented and reserved opcodes.
- The CPU accesses memory only through the bus (A2).
- **Specification:** section 5.
- **Tests:** a unit test per instruction group; the public CPU test suites
  (decision D6).

### A2 Bus and memory map

- Address decoding from the configuration: RAM, ROM, mirroring, overlaps,
  the `MBANK` bank switching with the `RAM BANK` mirror, VGA write
  overlays, unmapped addresses.
- The common interface of all devices: read, write, advance by n cycles,
  IRQ output, reset.
- **Side-effect-free read** ("peek") for the debugger. Reading the ACIA data
  register in the memory view must not clear its status flags.
- Events for the debugger: unmapped access, write to ROM, watchpoint hits.
- **Specification:** sections 4.3, 6, 7.1.
- **Tests:** decoding, mirroring, alignment errors, bank switching, overlays.

### A3 Configuration and command line

- Parser of the configuration file with error messages (file, line).
- Validation: ranges, alignment, overlaps, file sizes.
- Building the machine (A7) from the parsed configuration.
- Command-line arguments `--load`, `--labels`.
- **Specification:** sections 3, 4, 12.
- **Tests:** valid and invalid configurations, every error message.

### A4 File formats

- ROM image with `OFFSET`.
- Atari `.com` / `.xex` loader with bank selection and all-or-nothing loading.
- ld65 label files (`-Ln`).
- Font file (2048 bytes).
- **Specification:** sections 6.2, 7.9, 9.4, 10.
- **Tests:** valid files, truncated files, wrong sizes, segments hitting ROM
  or devices.

### A5 Peripheral chips

The logic of every chip, without user interface or operating system:

| Chip | Priority | Specification |
| --- | --- | --- |
| `MBANK` | G3 | 6.3 |
| 6522 VIA | G3 | 7.3 |
| 6551 ACIA (W65C51N) | G3 | 7.6 |
| VGA4 (video RAM and picture) | G3 | 7.9 |
| `PORT_IN`, `PORT_OUT` | further | 7.7, 7.8 |
| 6520 PIA | further | 7.2 |
| 6526 CIA | further | 7.4 |
| RIOT | deferred | 7.5 |

- **G3** marks the chips the reference machine needs; they come first.
- The ACIA talks to the outside world only through a **serial link
  interface**. A6 implements it for real ports; tests use a fake.
- VGA produces a 320 × 240 picture in memory. A9 only displays it.
- **Tests:** register-level tests of every chip, timer and baud-rate timing
  in cycles, interrupt behaviour.

### A6 Host connections

- Serial port: open, set baud rate and frame format from the ACIA registers,
  non-blocking send and receive.
- Implementation of the serial link interface from A5.
- Linux first; kept separate so a Windows implementation can be added.
- **Specification:** section 7.6, 13.
- **Tests:** automated tests use a pseudo-terminal pair instead of a real
  adapter. A manual test with the ESP32 is described in the documentation.

### A7 Machine and scheduler

- The machine: CPU, bus, devices, the IRQ and NMI wiring.
- Power-on, reset, power cycle.
- Running for a given number of cycles; real-time pacing to `CLOCK`;
  maximum speed; measuring the effective speed.
- **Specification:** sections 7.1, 8, 11 (power cycle).
- **Tests:** pacing arithmetic, reset and power-cycle behaviour, IRQ wiring.

### A8 Debugger core

- Execution control: run, pause, step into, step over, step out, run to
  cursor.
- Breakpoints, watchpoints, automatic stops and warnings, messages.
- Labels, disassembler, trace of the last instructions, stopwatch.
- **Specification:** section 9.
- **Tests:** every stop condition; disassembler output for every opcode.

### A9 User interface

- SDL3 window, Dear ImGui with docking and multi-viewport (decision D1).
- Main window: menu, toolbar, status bar.
- Debugger panels: registers, disassembly, memory, stack, breakpoints and
  watchpoints, trace, messages.
- Peripheral windows: port pins as in the mockup `work/image_68132ea7.jpg`,
  VGA display, ACIA terminal, `MBANK` state.
- *Load program* dialog, layout saved per configuration file.
- **Specification:** sections 7, 9.5, 11.
- **Tests:** the logic behind the windows (what is shown, what a click
  changes) lives in testable functions; the drawing itself is checked
  manually by a documented check list.

### A10 Testing and quality

- `cargo test` for the whole workspace; `cargo clippy` and `cargo fmt --check`
  are part of every test run.
- Test programs for the 6502: small ones are written as byte arrays in the
  tests; larger ones are assembled with ca65 and the resulting binaries are
  stored in the repository, so the tests do not need cc65 installed.
- An end-to-end test runs the machine without a window on a test ROM and
  checks memory and the VGA picture.

### A11 Documentation

- **User manual:** running the emulator, configuration reference, debugger,
  peripheral windows.
- **Developer documentation:** architecture (this document grows into it),
  building, testing.
- **Development setup guide:** [development-setup.md](development-setup.md).

## Dependencies

```text
A1 CPU ----------------+
A2 Bus and memory map -+--> A7 Machine --> A8 Debugger core --> A9 User interface
A4 File formats -------+        ^                                    ^
A5 Peripheral chips ---+        |                                    |
A3 Configuration ---------------+                                    |
A6 Host connections --------------------------------------------------+
```

The whole emulation (A1–A8) can be built and tested before the user
interface exists. The user interface comes after a short technology check
(D1).

## Decisions

All decisions below were confirmed by the author in December 2026.

### D1 User interface libraries

**Decision:** SDL3 with `dear-imgui-rs` and its SDL3 backend `dear-imgui-sdl3`,
rendered by the official Dear ImGui OpenGL3 renderer.

- `dear-imgui-rs` 0.24 (10 December 2026) wraps Dear ImGui 1.93.1 from the
  docking branch: docking is built in, multi-viewport is a feature flag.
- Its SDL3 backend supports multi-viewport; with the OpenGL3 renderer the
  project describes it as stable for desktop use.
- Actively developed (about 30 releases in 2026), licensed MIT or Apache-2.0,
  which is compatible with GPL-3.0.
- No libclang needed: the bindings are pregenerated; the C++ part is
  compiled with the system C++ compiler.

**Why not SDL2:** the established `imgui-rs` binding offers no multi-viewport
with SDL2, so peripheral windows could not leave the main window, which the
specification (section 11) requires.

**Risks and how to handle them:**

- Frequent releases with breaking changes: pin exact versions in `Cargo.toml`
  and upgrade deliberately.
- On Linux the backend may build SDL3 from source, which needs `cmake` and the
  X11 development packages. The exact package list will be found in the
  technology check and written into section 6 of the setup guide.
- Multi-viewport does not work under Wayland. Xubuntu 26.04 uses X11, so this
  does not matter now; it is noted for other systems.

**Technology check:** the first step of the user interface work builds a
minimal window with docking and one window dragged out as a separate desktop
window. Only after it works is the rest of the user interface built.

### D2 Code layout

**Decision:** a Cargo workspace with three crates, `sbc-core`, `sbc-host` and
`sbc-emu` (see [Overview](#overview)).

- The emulation cannot accidentally depend on the user interface.
- Most tests run without SDL and without hardware.

**Alternative:** one crate with modules: simpler at the start, but the
separation is only a convention.

### D3 Threads

**Decision:** a single thread. In every frame the user interface lets the
machine run for the number of cycles that corresponds to the elapsed time
(about 102 000 cycles per 1/60 s at 6.125 MHz), then draws the frame.

- No locking between threads; the debugger sees a consistent machine state
  at every moment.
- The pacing in A7 is simple: cycles owed = elapsed time × clock.
- The ACIA works with emulated cycles, so it is not affected by how the
  frames fall.

**Alternative:** the emulation in its own thread: more precise pacing, but the
debugger and windows need synchronisation. It can be added later if the
single thread proves too coarse.

### D4 Serial port library

**Decision:** the `serialport` crate (Linux and Windows, MPL-2.0, which is
compatible with GPL-3.0). Only the usual baud rates are needed
(specification, section 7.6): the serial device is a USB serial adapter,
which may not support the unusual 6551 rates.

### D5 *Load program* dialog

**Decision:** a simple file browser drawn with Dear ImGui. It needs no extra
system libraries and behaves the same on Linux and Windows.

**Alternative:** the native system dialog (`rfd` crate): looks familiar but
adds dependencies on desktop libraries.

### D6 CPU test suites

**Decision:** use the well-known public test suites in addition to our own
tests:

- Klaus Dormann's 6502 functional test and 65C02 extended opcodes test
  (GPL-3.0): whole-CPU tests in one binary each.
- Tom Harte's SingleStepTests for the 6502 and 65C02: thousands of cases per
  opcode, including cycle counts.

The plan will check their licences and decide whether the test data are
stored in the repository or downloaded by a script.
