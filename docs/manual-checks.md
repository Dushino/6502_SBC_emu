# Manual checks

Checks that automated tests cannot do, because they need a person to look at
the screen or to handle real hardware. Each check names the plan step that
introduced it. Steps that only click and read what the windows show are done
by the test robot (plan phase 9, [architecture](architecture.md), *The test
robot*); a check made automatic names its test. Run the relevant checks
after changes to the user interface, and all of them before a release.

| Check | What | Last run |
| --- | --- | --- |
| [UI-1](#ui-1-user-interface-libraries-plan-step-2) | SDL, OpenGL, Dear ImGui docking and desktop windows | 2026-12-15, passed |
| [UI-2](#ui-2-main-window-plan-step-16) | Main window, run control, layout | 2026-12-16, passed after fixes |
| [UI-3](#ui-3-debugger-panels-plan-step-17) | Debugger panels | automatic (plan step 38) |
| [UI-4](#ui-4-peripheral-windows-plan-step-18) | Peripheral windows | 2026-12-18, steps 2 and 4 passed (author); the rest automatic (plan step 34) |
| [UI-5](#ui-5-loading-a-program-and-power-cycle-plan-step-19) | Loading a program, power cycle | automatic (plan step 34) |
| [UI-6](#ui-6-via-control-lines-plan-step-21) | VIA control lines | automatic (plan step 33) |
| [UI-7](#ui-7-input-and-output-ports-plan-step-22) | Input and output ports | automatic (plan step 34) |
| [UI-8](#ui-8-pia-window-plan-step-23) | PIA window | automatic (plan step 33) |
| [UI-9](#ui-9-cia-window-plan-step-24) | CIA window | automatic (plan step 33) |
| [BUILD-1](#build-1-the-program-as-one-file) | The program as one file | 2026-12-18, passed (author) |
| [UI-10](#ui-10-font) | Fonts and their size | automatic (plan steps 38, 41) |
| [UI-11](#ui-11-pin-points) | Pin points | 2026-12-18, step 13 passed (author); the rest automatic (plan step 35) |
| [UI-12](#ui-12-logic-analyser-plan-step-26) | Logic analyser | 2026-12-19, steps 2, 10-12 and 15 passed (author); the rest automatic (plan step 35) |
| [UI-13](#ui-13-pattern-generator-plan-step-28) | Pattern generator | automatic (plan step 36) |
| [UI-14](#ui-14-keypad-matrix-plan-step-29) | Keypad matrix | automatic (plan step 36) |
| [UI-15](#ui-15-seven-segment-display-plan-step-30) | Seven-segment display | 2026-12-18, steps 2 and 9 passed (author); the rest automatic (plan step 37) |
| [UI-16](#ui-16-6530-rriot-and-mirror-plan-step-31) | 6530 RRIOT and `MIRROR` | automatic (plan step 37) |
| [UI-17](#ui-17-kim-1-plan-step-32) | KIM-1 | 2026-12-16, passed |
| [UI-18](#ui-18-options-and-debug-setups) | Options and debug setups | automatic (plan step 37) |
| [UI-19](#ui-19-colours-plan-step-42) | Colour schemes | 2026-12-18, steps 1-5 passed (author); the choice and the scheme of the system automatic (plan step 42) |
| [UI-20](#ui-20-configuration-window-plan-step-43) | Configuration window | 2026-12-19, steps 1-5 passed (author); the window, the draft, saving, the forms automatic (plan steps 43, 44) |
| [UI-21](#ui-21-machines-plan-step-45) | Machines: new, open, save as, start without a configuration | 2026-12-19, steps 1-4 passed (author); the dialogs and switches automatic (plan step 45) |
| [UI-22](#ui-22-source-plan-steps-47-52) | The panel *Source*, breakpoints and steps on lines | 2026-12-19, all steps passed (author; 7-11 in a shortened run); automatic (plan steps 47, 48, 50-52) |
| [SER-1](#ser-1-serial-device-with-the-esp32-peripheral-plan-step-15) | Serial device with the ESP32 | 2026-12-18, passed (author; step 3 by Claude, 2026-12-16) |
| [BIOS-1](#bios-1-the-real-bios-with-the-esp32-plan-step-20) | The real BIOS with the ESP32 | 2026-12-16, passed |

## What needs a person

All the automatic checks run with `scripts/check.sh` (or alone with
`cargo test -p sbc-emu main_window::checks`, about half a minute). What is
left needs eyes on the screen, the desktop, a real computer's speed, other
programs or hardware:

| What | Steps | About |
| --- | --- | --- |
| The libraries, desktop windows (UI-1) | all | 5 min |
| The main window, run control, layout (UI-2) | all | 15 min |
| The VGA picture, a window dragged out (UI-4) | 2, 4 | 2 min |
| The speed with a pin point (UI-11) | 13 | 1 min |
| A desktop window, GTKWave, PulseView, the speed (UI-12) | 2, 10-12, 15 | 10 min |
| How the digits and their ghosts look (UI-15) | 2, 9 | 2 min |
| The KIM-1 with its ROMs (UI-17) | all | 10 min |
| The program as one file (BUILD-1) | 4, 5 | 5 min |
| The ESP32 (SER-1, BIOS-1) | SER-1 4-7, BIOS-1 all | 15 min |
| How the colour schemes look, the theme of the desktop (UI-19) | 1-5 | 5 min |
| The configuration window on the real machines, the serial devices (UI-20) | 1-5 | 10 min |
| Another machine on the desktop, the start without a configuration (UI-21) | 1-4 | 5 min |
| The panel *Source* with the real BIOS (UI-22) | 1-15 | 15 min |

## UI-1: User interface libraries (plan step 2)

Start the user interface test in the repository directory:

```bash
cargo run -p sbc-emu -- --ui-test
```

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the terminal | `SDL video driver: x11`, an `OpenGL:` line with version 3.2 or higher, and `Separate desktop windows (multi-viewport): available` |
| 2 | Look at the window | Windows *Check list*, *VGA test pattern* and *Dear ImGui Demo* inside the main window |
| 3 | Drag a window by its title bar onto the edge or centre of another window | Docking targets appear; on release the window docks (as a tab or a split) |
| 4 | Drag a window outside the main window | It becomes a separate desktop window |
| 5 | Drag that window back into the main window | It returns inside the main window |
| 6 | Look at *VGA test pattern* | 16 × 16 colour cells, black at top left, white at bottom right; a white bar moves to the right |
| 7 | Move the *Scale* slider | The pattern size changes; pixels stay sharp |
| 8 | Drag *VGA test pattern* outside the main window | The pattern and the moving bar still show in the separate window |
| 9 | Close the main window | The program ends; the terminal shows `Frames drawn: …` |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-15 | Xubuntu 26.04.1 LTS, X11, AMD Radeon (Mesa) | passed |

## UI-2: Main window (plan step 16)

Start the emulator with the test machine of the end-to-end test (its ACIA
is on the terminal, so no hardware is needed):

```bash
cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg
```

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | Title `sbc-emu - g3.cfg`; menu *File, Run, View, Help*; toolbar *Run, Pause, Step into, Step over, Step out, Reset, NMI, IRQ*, *Maximum speed*; the *Messages* panel docked at the bottom; status bar at the bottom |
| 2 | Look at the status bar | `Running`, a PC, cycles growing, `6.125 MHz (100 %)` (give or take a little), `CPU waiting 96 %` (about); the values change four times per second, can be read and do not jump sideways (2026-12-16) |
| 3 | Press F6 (or *Pause*) | `Paused`; the cycles stop; *Pause* greyed out, *Run* and the steps available |
| 4 | Press F11 a few times | The PC changes with every press; the status bar stays `Paused` |
| 5 | Press F10 and Shift+F11 | F10 steps; Shift+F11 shows `Stepping out` (the main loop of the test program never returns); press F6 |
| 6 | Press F5 | `Running` again, the speed back at about 100 % |
| 7 | Tick *Maximum speed* | The speed rises far above 100 % (`… MHz (… %)`); untick it: about 100 % again |
| 8 | Press *Reset* | The program starts again (the cycles keep counting), still `Running` |
| 9 | Hold *IRQ*, press *NMI* | Nothing breaks; the program keeps running |
| 10 | Open *Stops and warnings* in the messages panel | All events listed; the stop of the invalid opcode cannot be changed |
| 11 | Drag the *Messages* panel out of the main window, release the button, move the mouse; then drag it back | It becomes a separate desktop window with the desktop's frame and stays where the button was released (it does not follow the mouse; added after a bug report, 2026-12-16), then docks again |
| 11a | Resize the dragged-out panel by its edges and corners, also to the smallest size and back | The size follows the mouse; it cannot become smaller than about 320 × 120 and can always be enlarged |
| 11b | Make the dragged-out panel large, collapse it by the triangle of its own title bar, expand it again | It gets back the size it had before (added after a bug report, 2026-12-16) |
| 12 | Move the panel somewhere else, close the window with its close button, start again | The panel is where it was left; the layout is in `crates/sbc-core/tests/data/g3/g3.layout` next to the configuration (ignored by git) |
| 13 | *View → Reset layout* | The panel is back at the bottom |
| 13a | Move and resize the main window, close it, start again | The window opens at the same place and size |
| 13b | With an external monitor: put the window on it, close, disconnect the monitor, start again | The window opens fully visible on the remaining screen |
| 14 | *View → Messages* | The panel hides and shows again |
| 15 | Press Ctrl+Q | The emulator ends |
| 16 | Drag two panels out of the main window, close the emulator, start it again and wait 3 s; then press Alt+F4 | The main window has the keyboard focus after the start (its title bar is active), although the dragged-out panels open after it; Alt+F4 ends the emulator (added after a bug report, 2026-12-16) |
| 17 | Look at *Maximum speed* (unticked), *Follow PC* and the *Go to* field of the disassembly | Check boxes, input fields and buttons have a visible frame; an unticked check box is easy to find |

The same with the real BIOS (its ACIA on the ESP32): `cargo run -p sbc-emu --
machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg` (step 20 checks the BIOS itself).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | all passed except 12: the undocked panel was docked again after a restart; fixed |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | 12, 11a, 13a, 13b passed after the fixes (layout, main window geometry, frames of dragged-out panels) |

## UI-3: Debugger panels (plan step 17)

All steps are done by the test robot (plan step 38): the test
`ui3_debugger_panels` in `crates/sbc-emu/src/main_window/checks/`, which
starts the G3 test machine, checks the places of the panels and the PC line
of the disassembly, steps, changes a register and a flag, sets and removes
breakpoints (by the margin, F9, run to cursor), goes to labels in the
memory panel, edits RAM (two bytes after one another; ROM cannot be),
compares the banks, stops at a watchpoint and measures a tick with the
stopwatch, reads the stack, scrolls the disassembly, and chooses labels
from the list of a field by a part of their name. Run it alone with `cargo
test -p sbc-emu ui3_debugger_panels`.

## UI-4: Peripheral windows (plan step 18)

Steps 1, 3, 3a and 5-18 are done by the test robot (plan step 34): the test
`ui4_peripheral_windows` in `crates/sbc-emu/src/main_window/checks/`, which
starts the G3 test machine, checks the tabs of the windows, changes the VGA
scale (and starts the emulator again), types into the ACIA terminal and
looks at the new characters of the VGA picture, clicks a pin of the VIA,
makes the window narrow, stops at a breakpoint in the interrupt, steps
through the markers the program writes into the banks and hides and shows
the VIA window. Run it alone with `cargo test -p sbc-emu
ui4_peripheral_windows`.

What needs a person: start the test machine as for UI-2 and choose *View →
Reset layout* first (a layout saved by an older version does not dock the
new windows):

```bash
cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg
```

The test program uses a computed font, not a readable one: its characters
on the VGA picture are patterns.

| # | Action | Expected result |
| --- | --- | --- |
| 2 | Look at the VGA picture | Top left the title `G3 TEST` as yellow-on-blue patterns, the rest of the screen light patterns on dark teal; the pixels are sharp squares |
| 4 | Drag the VGA tab out of the main window and enlarge it | A separate desktop window with the picture, still updated |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | steps 2 and 4 passed |

## UI-5: Loading a program and power cycle (plan step 19)

All steps are done by the test robot (plan step 34): the test
`ui5_load_and_power_cycle` in `crates/sbc-emu/src/main_window/checks/`,
which copies the G3 test machine with `program.com` and an empty directory
`sub` into a temporary directory, works the *Load program* dialog (*All
files*, directories, the bank, a file that is not a program, a file that is
not there, loading while running), reads the loaded program in the memory
panel, power cycles with Ctrl+Shift+F5, with a ROM file missing, with
another clock and without the VIA, and with the configuration back. Run it
alone with `cargo test -p sbc-emu ui5_load_and_power_cycle`.

## UI-6: VIA control lines (plan step 21)

All steps are done by the test robot (plan step 33): the test
`ui6_via_control_lines` in `crates/sbc-emu/src/main_window/checks/`, which
starts the G3 test machine, clicks the control lines of the VIA, reads their
texts, the flags (`IFR`) and the colours of their dots, and presses *Reset*.
Run it alone with `cargo test -p sbc-emu ui6_via_control_lines`.

## UI-7: Input and output ports (plan step 22)

All steps are done by the test robot (plan step 34): the test `ui7_ports`
in `crates/sbc-emu/src/main_window/checks/`, which starts
`crates/sbc-emu/tests/data/ports/ports.cfg`, switches bits of `PORT_IN`,
holds its push-buttons, reads the ports in the memory panel, checks the
LEDs of `PORT_OUT` and power cycles. Run it alone with `cargo test -p
sbc-emu ui7_ports`.

## UI-8: PIA window (plan step 23)

All steps are done by the test robot (plan step 33): the test
`ui8_pia_window` in `crates/sbc-emu/src/main_window/checks/`, which starts
`crates/sbc-emu/tests/data/ports/ports.cfg`, opens the PIA window, checks
its texts and dots, clicks `CA1`, `CB2` and `PA3` and presses *Reset*. Run
it alone with `cargo test -p sbc-emu ui8_pia_window`.

## UI-9: CIA window (plan step 24)

All steps are done by the test robot (plan step 33): the test
`ui9_cia_window` in `crates/sbc-emu/src/main_window/checks/`, which starts
`crates/sbc-emu/tests/data/ports/ports.cfg`, opens the CIA window, checks
its texts and dots, watches the time of day count, clicks `FLAG`, shifts a
bit in through `SP` and `CNT` and presses *Reset*. Run it alone with `cargo
test -p sbc-emu ui9_cia_window`.

## BUILD-1: The program as one file

`scripts/build.sh` (development-setup.md, section 10).

| # | Action | Expected result |
| --- | --- | --- |
| 1 | In the repository directory: `scripts/build.sh` | `Built: …/dist/sbc-emu`; the script prints `sbc-emu 0.1.0` |
| 2 | `ldd dist/sbc-emu` | No `libSDL3` in the list (SDL3 is linked in) |
| 3 | In another directory: `<repository>/dist/sbc-emu --ui-test` | The test window of UI-1 with `SDL video driver: x11` and `Separate desktop windows (multi-viewport): available` |
| 4 | `scripts/build.sh ~/.local/bin`, log out and in if `~/.local/bin` was new, then `sbc-emu --version` in any directory | `sbc-emu 0.1.0` |
| 5 | `sbc-emu ~/src/6502_SBC_emu/machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg` from another directory | The emulator starts with the BIOS, as through cargo |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (run by Claude) | steps 1-3 passed (step 3 with `--frames 3`); steps 4-5 are the author's, as they install into `~/.local/bin` |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | all steps passed |

## UI-10: Font

All steps are done by the test robot (plan steps 38 and 41): the test
`ui10_font` in `crates/sbc-emu/src/main_window/checks/`, which starts the
G3 test machine with a file of settings of its own (in a temporary
directory), checks which places are in the font of the texts (the font of
the system) and which in that of the values, chooses a monospaced font of
the system for the values (DejaVu Sans Mono if there is one; without any,
steps 2-6 are left out) and the font of the values for the texts, checks
the previews and that the fonts change at once, sets 18 pixels and checks
that the pins of the VIA and the headings of *Messages* and *Trace* do not
overlap, starts again, starts another configuration, and goes back to the
default. Run it alone with `cargo test -p sbc-emu ui10_font`.

## UI-11: Pin points

Steps 1-12 are done by the test robot (plan step 35): the test
`ui11_pin_points` in `crates/sbc-emu/src/main_window/checks/`, which starts
`crates/sbc-emu/tests/data/ports/ports.cfg`, sets pin points from the menus
of `PA0` and of the IRQ output of the VIA (and sees their rings and frames
and the tooltip), lets them stop the program (also after a tick of the
timer, measured with the stopwatch), switches one off and adds one on `D0`
of `PORT_IN` in the breakpoints panel, power cycles, and removes them all.
Run it alone with `cargo test -p sbc-emu ui11_pin_points`.

What needs a person: the speed of the computer. Start the test machine of
UI-7 (`crates/sbc-emu/tests/data/ports/ports.cfg`), choose *View → Reset
layout* and open the tab *6522 VIA ($8000-$80FF)*.

| # | Action | Expected result |
| --- | --- | --- |
| 13 | Right-click the dot of `CB2` (never changes), *Stop on any change*; F5 | The status bar shows the speed at 100 % as without the point |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | step 13 passed |

## UI-12: Logic analyser (plan step 26)

Steps 1-10, 13 and 14 are done by the test robot (plan step 35): the test
`ui12_logic_analyser` in `crates/sbc-emu/src/main_window/checks/`, which
starts `crates/sbc-emu/tests/data/ports/ports.cfg`, records IRQ of the VIA
from the menu of its text, makes the main window and the analyser large
(instead of a desktop window), finds the pulses of IRQ, zooms in on one and
reads the tooltips of its edges (19 cycles), measures 10 ms with the
cursors and steps with *Edge >*, adds port B as a bus and the registers of
the VIA, triggers on the falling edge of IRQ and on the read of the timer,
exports a VCD file (into a temporary directory), starts the emulator again
and removes a lane. Run it alone with `cargo test -p sbc-emu
ui12_logic_analyser`.

What needs a person: a desktop window, GTKWave, PulseView and the speed of
the computer. For steps 11 and 12 install GTKWave and PulseView (development
setup, section 11). Start the test machine of UI-7
(`crates/sbc-emu/tests/data/ports/ports.cfg`), choose *View → Reset layout*
and open the tab *6522 VIA ($8000-$80FF)*. Prepare a recording: right-click
`IRQ: …` at the top of the VIA window, choose *Record in analyser*; in the
analyser open *Channels*, choose `PB (bus of 8 pins) - 6522 VIA
($8000-$80FF)`, *Add*.

| # | Action | Expected result |
| --- | --- | --- |
| 2 | Drag the tab *Logic analyser* out of the main window and make it large | A separate desktop window, still updated |
| 10 | Export a capture for steps 11 and 12: *Trigger*: *Pins*, edge `IRQ - VIA $8000`, `falling`; *Record after the trigger* `2` `ms` (*Stop the program then* is ticked already); *Arm*; when it is complete, *Export VCD...*, *Save* | `Exported … entries to …/ports-analyser.vcd` |
| 11 | In a terminal: `gtkwave crates/sbc-emu/tests/data/ports/ports-analyser.vcd`; open the scope `sbc` / `6522_VIA_8000`, add the signals; click *Zoom Fit* (GTKWave opens on the first nanoseconds) | IRQ, PB0-PB7 and `trigger`; the IRQ pulses 10 ms apart, `trigger` high from the trigger on |
| 12 | PulseView: *Open* (the arrow next to it) → *Import Value Change Dump data...*, the same file | The same waveforms |
| 15 | With the channels recorded, look at the status bar | The speed stays at 100 % |

Delete the exported file afterwards (`rm crates/sbc-emu/tests/data/ports/ports-analyser.vcd`).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | step 2 passed; GTKWave read an export of the Ex65C02SBC (IRQ of the VIA only, no trigger; the file has the IRQ pulses 10 ms apart); steps 10-12 as written and 15 not run yet, PulseView not installed |
| 2026-12-18 | Xubuntu 26.04.1 LTS, GTKWave, PulseView (author) | steps 10-12 and 15 passed with an export of the Ex65C02SBC (IRQ); *Zoom Fit* in GTKWave shows the whole recording; the export of `ports.cfg` (PB0-PB7, `trigger`) still to be checked |
| 2026-12-19 | Xubuntu 26.04.1 LTS, GTKWave, PulseView (author) | all steps confirmed by the author; the export of this day is of the Ex65C02SBC (IRQ and `trigger`, the IRQ pulses 10 ms apart) |

## UI-13: Pattern generator (plan step 28)

All steps are done by the test robot (plan step 36): the test
`ui13_pattern_generator` in `crates/sbc-emu/src/main_window/checks/`, which
starts `crates/sbc-emu/tests/data/ports/ports.cfg`, makes the table of a new
file line by line (`set`, a delay, `$repeat` for ever with `$wait IRQ fall`
and `CA1 ^= 1`), starts it and watches port A and CA1 of the VIA, types a
wrong value, adds `D0 = 1` on `PORT_IN` (followed by `$device $8000` again,
as `$device` holds for all the lines after it), sees the switch wait and
work again after *Stop*, saves the file into a temporary directory, reads
back a line the format cannot read, lets the machine's check refuse a start,
and starts the file from a configuration with `STIMULI` and after a power
cycle. Its delay is 200 ms instead of 20 ms: the robot looks once a frame.
Run it alone with `cargo test -p sbc-emu ui13_pattern_generator`.

## UI-14: Keypad matrix (plan step 29)

All steps are done by the test robot (plan step 36): the test `ui14_keypad`
in `crates/sbc-emu/src/main_window/checks/`, which writes a copy of
`crates/sbc-emu/tests/data/ports/ports.cfg` with a 4x4 keypad on port B of
the VIA into a temporary directory, checks its `--check` summary, drags the
keypad window beside the VIA window, checks the keys, their tooltip and
colours, selects rows with the pins of the VIA, holds and locks keys (also
Enter on the computer's keyboard), presses NM and RS, and compares a phantom
key with and without `GHOSTING`. Run it alone with `cargo test -p sbc-emu
ui14_keypad`.

## UI-15: Seven-segment display (plan step 30)

Steps 1, 3-8 and 10-13 are done by the test robot (plan step 37): the test
`ui15_seven_segment_display` in `crates/sbc-emu/src/main_window/checks/`,
which starts `crates/sbc-emu/tests/data/display/display.cfg`, checks the
`--check` summary, the codes of `6502 -SbC.`, the tooltips (the share of
time each digit is selected), the scale, the second display and its code
from the switches, the slow scanning (one or two digits lit, moving to the
right, also at maximum speed), the picture while paused, and the look after
a restart. Run it alone with `cargo test -p sbc-emu
ui15_seven_segment_display`.

What needs a person: how the digits look. The test machine
`crates/sbc-emu/tests/data/display/display.cfg` runs `scan.s`: eight digits
on the VIA show `6502 -SbC.`; switch D1 of `PORT_IN` writes the segments
before the digit (ghosts). Start it and choose *View → Reset layout*.

| # | Action | Expected result |
| --- | --- | --- |
| 2 | The tab *Display 1 (6522 VIA ($8000-$80FF))* | `6502 -SbC.` in red, slanted, in two groups of four with a gap; the unlit segments dark red, the decimal point after C lit; steady, no flicker |
| 9 | In the *PORT_IN* window switch D1 on | Faint ghosts: a digit shows weakly the segments of the digit to its right that it lacks (e.g. a faint middle segment g in the `0`, faint c and g on the `C`) |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | steps 2 and 9 passed; the LED display of the KIM-1 looks right too |

## UI-16: 6530 RRIOT and `MIRROR` (plan step 31)

All steps are done by the test robot (plan step 37): the test `ui16_rriot`
in `crates/sbc-emu/src/main_window/checks/`, which starts
`crates/sbc-emu/tests/data/riot/riot.cfg`, checks the `--check` summary, the
window of the 6530 (port A counting, the timer counting down, PB6 a chip
select), records PB7 in the logic analyser (its pulses four times a second;
without a trigger it records all the time, *Arm* is not needed), reads the
count and the vectors in the memory panel, writes through the mirror and
resets. Run it alone with `cargo test -p sbc-emu ui16_rriot`.

## UI-17: KIM-1 (plan step 32)

`machines/KIM-1/kim1.cfg` with the original ROMs (`machines/KIM-1/README.md`).
Start it and choose *View → Reset layout*; drag the tabs *Display 1* and
*Keypad 1* out of the dock, so that both are seen.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | `sbc-emu machines/KIM-1/kim1.cfg --check` | The memory map of the README, `Program: vectors.com: 2 segments, 4 bytes`, `Labels: 205`, the keypad (3x7, 21 keys, 2 extra) and the display (6 digits), `Reset vector: $1C22` |
| 2 | Look at the display and the disassembly | `0000 00`, steady; the disassembly in the monitor with its labels (e.g. `SCAND`, `GETKEY`, `ONEKEY`) |
| 3 | Click `AD`, `0`, `2`, `0`, `0` | `0200 00` |
| 4 | Click `DA`, then (window focused) type `A` `9` on the keyboard | `0200 A9`; the memory panel shows `$A9` at `$0200` |
| 5 | Press `+` on the numeric keypad | `0201 00` |
| 6 | Enter a program: `AD 0 2 0 0 DA` then `E 6 +` `0 0 +` `4 C +` `0 0 +` `0 2` (`INC $00; JMP $0200`) | Each byte appears as it is typed; the address goes up with `+` |
| 7 | `AD 0 2 0 0`, Enter (GO) | The display goes dark (the program runs); the memory panel shows `$0000` counting |
| 8 | F7 (ST) | The display shows `0202 4C` or `0200 E6` (where the program was) |
| 9 | F8 (RS) | The monitor starts again with the same address on the display |
| 10 | *Machine → Power cycle* (Ctrl+Shift+F5) | `0000 00` again (the RAM is cleared); the vectors are set again: steps 7-8 work as before |
| 11 | While it runs (*Follow PC* on), move the mouse over the disassembly, scroll to `$1F5B` (`CONVD1`) and click its left margin | The view stands still while the mouse is over it; the red dot appears and the program stops at `$1F5B` (added after a bug report, 2026-12-16); click the dot again and press F5 |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | all steps passed, step 11 after the fix of the item IDs (`###`) |

## UI-18: Options and debug setups

All steps are done by the test robot (plan step 37): the test
`ui18_options_and_debug_setups` in `crates/sbc-emu/src/main_window/checks/`,
which copies the G3 test machine into a temporary directory, changes
*Follow PC*, the disassembly, the memory panel, *Maximum speed*, the *Stack*
panel and a stop and finds them kept after a restart; sets points, saves
them as a debug setup (twice: the second Save replaces), deletes them,
opens the setup, and opens it again after a restart; and turns the mouse
wheel over the *Scale* of the VGA window and the *Size* of the font window.
Run it alone with `cargo test -p sbc-emu ui18_options_and_debug_setups`.

## UI-19: Colours (plan step 42)

The choice is checked by the test robot: the test
`the_colours_are_chosen_in_the_view_menu_and_kept` in
`crates/sbc-emu/src/main_window/tests.rs` chooses *Light*, *System* and
*Dark* in *View → Colours*, checks the colours of the texts, the PC line
and a switch, follows a desktop that turns light and dark, and finds the
choice saved and kept after a restart. The unit tests of `theme.rs` check
that the texts of both schemes can be read on their windows (contrast), and
how the scheme is read from the GTK theme. Run them with
`cargo test -p sbc-emu colour` and `cargo test -p sbc-emu theme`.

What needs a person: how the colours look, and the real desktop. Start the
test machine of UI-7 (`crates/sbc-emu/tests/data/ports/ports.cfg`) and
choose *View → Reset layout*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | *View → Colours → Light*; open every tab and the logic analyser, record a few pins (*Record in analyser* on `PA0` and `CB2` of the VIA, F5) | Dark texts on light windows, every text and waveform can be read; the colours mean the same as in the dark scheme (errors red, the PC line a grey bar with a blue frame, amber while the program runs, inputs blue, outputs orange) |
| 2 | *View → Colours → Dark* | As in the earlier versions |
| 3 | *View → Colours → System*; in Xfce *Settings → Appearance → Style* choose *Adwaita-dark* (GNOME: *Settings → Appearance → Dark*) | Within 2 seconds the emulator turns dark |
| 4 | Choose *Adwaita* (GNOME: *Light*) | Within 2 seconds it is light again |
| 5 | Start the KIM-1 (`machines/KIM-1/kim1.cfg`) in *Light*; lock a key (right-click) | The keypad and the seven-segment display look as in the dark scheme (as the hardware); the locked key has an amber frame |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS (author) | all steps passed |

## UI-20: Configuration window (plan step 43)

The window is checked by the test robot: the tests
`the_configuration_window_changes_the_machine` and
`the_configuration_window_adds_files_and_displays` in
`crates/sbc-emu/src/main_window/tests.rs` open it by Ctrl+K and from the
menu, add a VIA in the form, see an overlap reported and saving refused,
save (the file keeps its comments, the machine has the new VIA), change and
revert the clock, close with a change (Cancel, Discard), select an item in
the bar, add a file of labels with the file chooser, and add a display as
text with a mistake and its correction; and
`the_configuration_window_changes_a_keypad_and_a_display_in_their_forms`
(plan step 44) changes a key of the keypad of a copy of the KIM-1 (the file
changes only there), fills the columns from `PA0`, adds an extra key and
makes the layout from the matrix, and colours the display green, also
through the text; and
`the_configuration_window_previews_a_keypad_and_a_display` (plan step 46)
checks the previews (the keycaps and their tooltips, the note of an error,
the display in its colour, the tooltip of a digit); and
`the_same_rom_chosen_again_changes_nothing` does step 2 with the KIM-1
started by a relative path. The unit tests of
`sbc_core::config::document` keep every configuration of the repository
unchanged. Run them with `cargo test -p sbc-emu configuration` and
`cargo test -p sbc-core config::`.

What needs a person: how the window looks with the real machines, and a
real serial adapter. Work on a copy of the machine (or undo with git).
All the steps are done in the window *Configuration* (Ctrl+K), not in the
panels of the debugger: the panel *Memory* shows a ROM grey, as it cannot
be changed there.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Start the KIM-1 (`machines/KIM-1/kim1.cfg`), Ctrl+K | The bar shows the RAM, the parts of the 6530s and the mirror; the table lists the items sorted by address with their comments |
| 2 | In the window *Configuration*, tab *Memory map*, click the row `$1C00` - `$1FFF` of the table; in the form under the table click *Browse...* next to *File*; `6530-002 fillerbyte00.bin` is filled in already, click *Choose* | *File* shows `6530-002 fillerbyte00.bin` without a directory; the line at the bottom says `As in the file.` and *Revert* is greyed out, as nothing changed |
| | *Browse...* again, choose `6530-003 fillerbyte00.bin`; then *Revert* (do not save) | `Changed; not saved yet.`; after *Revert* the row `$1C00` has `6530-002 fillerbyte00.bin` again and the line says `As in the file.` |
| 3 | Start the G3 (`machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`) with the USB serial adapter plugged in; select the ACIA, *Devices...* | The adapter is listed under `/dev/serial/by-id/`; choosing it keeps the line as in the file |
| 4 | Change the clock to `3MHz`, *Save and power cycle*; look at the file in a text editor; change it back | Only the `CLOCK` line changed (its comment kept); the status bar shows 3 MHz |
| 5 | In the KIM-1, *Keypads and displays*: select the keypad, look at its tabs; select the display | The pins, keys, extra keys and layout are as in the file; the lists of pins and keys fit and can be read; the previews look like the windows of the keypad and the display |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-19 | Xubuntu 26.04.1 LTS (author) | all steps passed |

## UI-21: Machines (plan step 45)

The menu *Machine* is checked by the test robot: the tests in
`crates/sbc-emu/src/main_window/machine_tests.rs` open another
configuration (Ctrl+Shift+O), refuse one that cannot be built, open a
recent one with a draft (Cancel, Discard), make a new configuration as a
copy of the KIM-1 and an empty one, and save as another name with and
without a draft; `without_running_after_the_start_the_machine_waits_at_the_reset_vector`
in `tests.rs` checks *Run → Run after start*. The program without a
configuration is run by `tests/main_window.rs`. Run them with
`cargo test -p sbc-emu machine_tests`.

What needs a person: the real desktop.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Start the G3 (`machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`), move the main window; *Machine → Open configuration...*, `machines/KIM-1/kim1.cfg` | The window closes and opens again where it was, with the KIM-1 and its layout; the title says `kim1.cfg` |
| 2 | *Machine → Open recent* → the G3 | The G3 again, its windows where they were left |
| 3 | Close the emulator; start it without an argument (`cargo run -p sbc-emu`) | The G3 (the last one) starts |
| 4 | The KIM-1: *Run → Run after start* off; *Machine → Power cycle*; close and start the KIM-1 again | Both times the machine waits (*Paused*, PC at the reset vector); F5 runs it; switched on again afterwards |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-19 | Xubuntu 26.04.1 LTS (author) | all steps passed |

## UI-22: Source (plan steps 47-52)

The test robot checks the panel with the test ROM of the G3 and its debug
file: `the_source_panel_follows_the_pc_and_the_disassembly_shows_source_lines`
in `crates/sbc-emu/src/main_window/tests.rs` (the line of the PC marked and
followed while stepping, the source lines of the disassembly switched off
and on, the note of a changed source after a power cycle), and
`source_lines_take_breakpoints_and_f11_f10_step_by_lines` (plan step 48:
F11 into a subroutine, F10 over a call, F9 on a comment and on a line, a
breakpoint in the interrupt handler, a line without code after a rebuild,
Ctrl+F10 on a line), and `a_program_of_zapc_is_shown_and_stepped_by_its_zap_lines`
(plan step 49: the test program `crates/sbc-emu/tests/data/zap` stepped by
its `.zap` lines, F9 on a line without code, the level *Assembly* kept in
the layout). For plan step 50:
`a_step_shows_the_pc_also_after_a_file_was_chosen` (a file chosen keeps
*Follow PC* on, F11 goes back to the PC, also without *Follow PC*),
`code_without_a_zap_line_or_a_source_is_shown_in_the_assembly_or_disassembly`
(the start of a procedure, a block `asm` in the assembly, a routine without
a source as disassembly with F9 on it), and in the panel *Disassembly*
`go_to_keeps_follow_pc_on_and_a_step_goes_back_to_the_pc` and
`the_wheel_scrolls_whole_lines_and_keeps_follow_pc_on`.
`f10_steps_by_source_lines_after_a_click_in_the_toolbar` (found by step 7)
checks which panel F10 and F9 act on after *Reset* in the toolbar. For plan
steps 51 and 52 `code_without_a_zap_line_or_a_source_is_shown_in_the_assembly_or_disassembly`
goes through the instructions of a `.zap` line, and the tests of the session
`stepping_into_a_line_without_a_call_goes_through_its_instructions`,
`a_return_into_the_middle_of_a_line_is_shown` and
`stepping_over_a_call_made_as_a_jump`. The colours of the lines:
`the_line_of_the_pc_stands_out_also_under_the_mouse` and
`the_assembly_is_shown_in_the_colours_of_its_syntax`,
`a_zap_source_is_shown_in_the_colours_of_its_syntax` and
`the_disassembly_is_shown_in_the_colours_of_its_syntax`; the lines between
the columns: `faint_lines_stand_between_the_columns_of_the_source`. Run them with
`cargo test -p sbc-emu stepping`, `cargo test -p sbc-emu source`, `cargo test -p sbc-emu zap` and
`cargo test -p sbc-emu follow_pc`.

What needs a person: the real BIOS.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Build the BIOS (`make` in `~/src/Ex65C02SBC_G3/BIOS`), start the G3 (`machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`), open the tab *Source*, choose the level *Assembly*; pause (F6), step (F11) | `./src/bios.s` with the addresses of its lines; the line of the PC marked and followed; the disassembly has the lines of `bios.s` above the instructions |
| 2 | Choose another file in the list; scroll; F11 | The view stays where it was put, *Follow PC* stays ticked; F11 brings it back to the PC (plan step 50) |
| 3 | Change `src/bios.zap` and run only `zapc` (or edit `src/bios.s`); *Machine → Power cycle* | The note *changed since the program was built*; after `make` and a power cycle it is gone |
| 4 | Pause; click a line of `bios.s` with a `JSR`, *Set PC here*; F10, F11, F10 | F10 goes over the call to the next line; F11 into the subroutine, at its first line; the disassembly follows |
| 5 | Set a breakpoint on a line of the main loop (a click on the margin), F5; then *Machine → Power cycle* after `make` | It stops there (a red dot); after the power cycle the breakpoint is on the same line, at its new address (panel *Breakpoints*) |
| 6 | Choose the level *Zap*; pause; F10 several times, F11 on a line that calls a procedure; set a breakpoint on a `.zap` line, F5; choose *Assembly* | The files `CIO.zap`, `bios.zap`, `system.zap`, `vga.zap`; F10 goes by `.zap` lines (`system.zap:63`, `66`, `67`, …), F11 into the procedure at its first `.zap` line; the disassembly shows `; system.zap:66`…; it stops at the breakpoint; in *Assembly* the dot is on the assembly line of that code; the level is kept after closing and starting again |
| 7 | Level *Zap*: choose `vga.zap` in the list, set a breakpoint on line 251 (`set_2k_mem(0, $68)`), power cycle (the BIOS calls it at the start); F11 several times; with *Follow PC* off too | F11 into `set_2k_mem` shows `./src/bios.s` (line 150 and on) with the note *The assembly of code without `.zap` lines*, steps by its lines through the block `asm`, then back in `vga.zap`; *Follow PC* is never switched off by itself (plan step 50) |
| 8 | Level *Zap*, paused: *Reset* in the toolbar, then F10 again and again without a click in the panel | Every press moves the marked line: `./src/bios.s:406`-`409`, `system.zap:63`, `66`, …, `./src/bios.s:441`, `442`, `vga.zap:19`, `20`, `21`, `26`, …, `CIO.zap:171`, `./src/bios.s:130` (`JSR _MAIN`; F10 there runs `main`, which does not return: F11 goes into it) |
| 9 | Level *Zap*: a breakpoint on `vga.zap:202` (`bg_ptr^ = VGA_BG`), *Reset*, F5; F11 three times. Then the same with a breakpoint on 190 (`cpy_2k_mem($F0, page)`) and F10 once | From 202 the first F11 only shows `./src/bios.s:280` (`LDA _VGA_BG`) with the note *The instructions of vga.zap:202* (the cycles do not change), then 281 (`STA (_BG_PTR)`), then `vga.zap:204`; from 190 F10 goes to `vga.zap:181` (`CLS()`), not into `cpy_2k_mem` |
| 10 | Level *Zap*: a breakpoint on `bios.zap:32` (`if ACIA_IsByte()`), *Reset*, F5; F11 until the function returns | Into `system.zap:136`, through its instructions; after the `RTS` (`./src/bios.s:498`) it stops at `./src/bios.s:762` (`BEQ`) with the note *The instructions of bios.zap:32*, then `bios.zap:38` |
| 11 | Paused, in *Source* and in *Disassembly*, in the light and in the dark colours: move the mouse over the lines and over the line of the PC, click a line and the line of the PC; then F5 | The line of the PC (a grey bar with a blue frame) is the most striking one, the line under the mouse faintly grey, the selected one a little more; the mouse on the line of the PC only changes the shade of the bar; a breakpoint's dot can be seen on it; while the program runs no bar flickers |
| 12 | Level *Assembly*, in the light and in the dark colours: look through `./src/bios.s`, also at the line of the PC while stepping | Comments, instructions, directives, labels, numbers and strings each in a colour, all of them readable, also on the bar of the PC |
| 13 | Level *Zap*, in the light and in the dark colours: look through `vga.zap` and `CIO.zap` | Keywords, types, calls, attributes (`#keep`), comments, numbers and strings as in Visual Studio Code; the block `asm` of `set_2k_mem` (from `vga.zap:56`) in the colours of the assembly, the code after its `end` in those of Zap again; the comment `/* ... */` from `vga.zap:371` green on all its lines |
| 14 | The panel *Disassembly*, in the light and in the dark colours, also while stepping | Instructions, numbers and labels in the colours of the assembly, the address and the bytes in the usual colour, the lines of the source (`; vga.zap:202 …`) grey |
| 15 | *Source* with a `.zap` file and with `bios.s`, in the light and in the dark colours | Two very faint vertical lines, between the number of the line and the address and between the address and the source, unbroken over all the lines, also over the bar of the PC |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-18 | Xubuntu 26.04.1 LTS, the real BIOS (author) | steps 1-6 passed; found: after F11 into another file nothing was shown, *Follow PC* having been switched off by choosing a file (plan step 50) |
| 2026-12-19 | Xubuntu 26.04.1 LTS, the real BIOS (author) | step 7: the breakpoint on `vga.zap:251` stopped the program and showed the line; found: after *Reset* in the toolbar F10 stepped by instructions, so `vga.zap` lines 19-21 took several presses each (fixed; step 8 added); F11 on `vga.zap:202` did not show the assembly (plan step 51; step 9 added); the first instruction of the line was executed without being shown (plan step 52; step 10 added); the line under the mouse outshone the line of the PC (changed; step 11 added); step 12 added with plan step 53 |
| 2026-12-19 | Xubuntu 26.04.1 LTS, the real BIOS (author) | steps 7-11 passed, in a shortened run: the author had tried some of them before in other ways; before plan step 53 (the bar of the PC was still blue); step 12 not run yet |
| 2026-12-19 | Xubuntu 26.04.1 LTS, the real BIOS (author) | steps 12 and 13 passed (the assembly and the `.zap` sources in colours); step 14 not run yet |
| 2026-12-19 | Xubuntu 26.04.1 LTS, the real BIOS (author) | step 14 passed (the disassembly in colours); step 15 not run yet |
| 2026-12-19 | Xubuntu 26.04.1 LTS, the real BIOS (author) | step 15 passed (the faint lines between the columns) |

## SER-1: Serial device with the ESP32 peripheral (plan step 15)

Needs the ESP32 peripheral connected through a USB serial adapter. The tests
only ask the peripheral's system plane (`1??S`: alive, `1??XRv`: firmware
version), which changes nothing on it.

Find the adapter's name:

```bash
ls -l /dev/serial/by-id/
```

Run the hardware tests with that name (one test at a time, as the device
can be open only once):

```bash
SBC_ESP32=/dev/serial/by-id/usb-...-port0 \
    cargo test -p sbc-host --test esp32 -- --ignored --nocapture --test-threads=1
```

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Run the hardware tests | `2 passed`; the output shows `ESP32 firmware version: …` |
| 2 | Run `cargo run -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg --check` | The summary, with the ACIA line naming the adapter |
| 3 | Run the hardware tests twice at the same time (two terminals) | One of them fails with `is in use by another program` |
| 4 | Unplug the adapter and repeat step 2 | `does not exist; is the USB serial adapter plugged in?` and the list of devices connected now |
| 5 | Plug the adapter in, run `cargo run -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`, open the *6551 ACIA* window, then *Machine → Power cycle* (plan step 19) | `connected` before and after the power cycle, no error (the old machine closes the device before the new one opens it) |
| 6 | Unplug the adapter, power cycle | The window *Power cycle failed* says the device does not exist and that the machine was powered on without it; the ACIA window says `not connected (power cycle to try again)` |
| 7 | Plug it in again, power cycle | `connected` again |

The first test sends `1??S` from the host directly; the second runs a test
ROM (`crates/sbc-host/tests/data/esp32/`) on the emulated machine, which asks
through the emulated ACIA.

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS, Prolific USB serial adapter, ESP32 firmware `esp32_if 0.1` | steps 1–3 passed (run by Claude; step 3 happened when the two tests ran in parallel); step 4 not run |
| 2026-12-18 | Xubuntu 26.04.1 LTS, Prolific USB serial adapter, ESP32 (author) | passed: the steps without problems; step 3 (two runs at the same time) could not be run by the author, it passed on 2026-12-16; accepted by the author |

## BIOS-1: The real BIOS with the ESP32 (plan step 20)

Needs the BIOS built in `~/src/Ex65C02SBC_G3/BIOS` (`out/bios.0`,
`out/bios.lbl`) and the ESP32 peripheral on the USB serial adapter. The
expected results are those of the BIOS of 2026-12-15 (screen cleared, a
blinking cursor; it does not talk to the ESP32 yet, its requests in
`CIO_Init` are commented out); a newer BIOS may show more.

```bash
cargo run --release -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg
```

Choose *View → Reset layout* first.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | The VGA picture is dark teal with an orange-red cursor block at the top left, blinking (about 0.55 s on, 0.35 s off); the status bar shows `Running` and `6.125 MHz (100 %)`; *Messages* stays empty |
| 2 | Open the *6551 ACIA* tab | `Line 19200 baud, 8N1`; `Device /dev/serial/by-id/usb-Prolific…: connected, 19200 baud, 8N1` |
| 3 | Open the *6522 VIA* and *MBANK* tabs | VIA: `ACR $40`, `IER $C0`, `T1L $EF40`, the counter `T1C` changing; MBANK: `Selected bank 7 of 8` (the BIOS writes `$FF` to the register) |
| 4 | *Breakpoints*: add `_IRQ_HANDLER`, press F5 | Stops within 10 ms: `Paused: breakpoint at $855A _IRQ_HANDLER` (the address may differ in a newer BIOS) |
| 5 | Press *Reset* of the stopwatch, then F5 | Stops again after about 61 250 cycles = 10 000 µs (the 100 Hz system timer) |
| 6 | Press Shift+F11 | Back in the main loop (`_MAIN`), paused |
| 7 | Delete the breakpoint; add a watchpoint `_SYS_TMR`, kind *write*; F5 | Stops after `INC _SYS_TMR` in the interrupt handler; delete the watchpoint |
| 8 | Add a breakpoint `_RESET_HANDLER`, press F5, then *Reset* | Stops at `_RESET_HANDLER`; F5 runs the BIOS again (the screen is cleared again); delete the breakpoint |
| 9 | In the BIOS directory run `make`, then press Ctrl+Shift+F5 | The BIOS starts again without an error; the ACIA is `connected` again |
| 10 | Run the BIOS for a few minutes | Still 100 %, no messages; the cursor keeps blinking |

Problems found go to [todo.md](../todo.md).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS, offscreen, ESP32 connected (run by Claude) | step 1 checked in a screenshot (teal screen, cursor, 6.125 MHz, no messages after 10 million cycles); the other steps need the author |
| 2026-12-16 | Xubuntu 26.04.1 LTS, Prolific USB serial adapter, ESP32 (author) | passed |
| 2026-12-18 | — (author) | confirmed: the run of 2026-12-16 stands; the BIOS only initialises so far, thorough tests come with the work on the BIOS |
