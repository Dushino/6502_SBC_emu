# Manual checks

Checks that automated tests cannot do, because they need a person to look at
the screen or to handle real hardware. Each check names the plan step that
introduced it. Run the relevant checks after changes to the user interface,
and all of them before a release.

| Check | What | Last run |
| --- | --- | --- |
| [UI-1](#ui-1-user-interface-libraries-plan-step-2) | SDL, OpenGL, Dear ImGui docking and desktop windows | 2026-12-15, passed |
| [UI-2](#ui-2-main-window-plan-step-16) | Main window, run control, layout | 2026-12-16, passed after fixes |
| [UI-3](#ui-3-debugger-panels-plan-step-17) | Debugger panels | 2026-12-16, partly run |
| [UI-4](#ui-4-peripheral-windows-plan-step-18) | Peripheral windows | not run yet |
| [UI-5](#ui-5-loading-a-program-and-power-cycle-plan-step-19) | Loading a program, power cycle | not run yet |
| [UI-6](#ui-6-via-control-lines-plan-step-21) | VIA control lines | not run yet |
| [UI-7](#ui-7-input-and-output-ports-plan-step-22) | Input and output ports | not run yet |
| [UI-8](#ui-8-pia-window-plan-step-23) | PIA window | not run yet |
| [UI-9](#ui-9-cia-window-plan-step-24) | CIA window | not run yet |
| [BUILD-1](#build-1-the-program-as-one-file) | The program as one file | 2026-12-16, steps 1-3 passed (Claude) |
| [UI-10](#ui-10-font) | Font and its size | not run yet |
| [UI-11](#ui-11-pin-points) | Pin points | not run yet |
| [UI-12](#ui-12-logic-analyser-plan-step-26) | Logic analyser | not run yet |
| [UI-13](#ui-13-pattern-generator-plan-step-28) | Pattern generator | not run yet |
| [UI-14](#ui-14-keypad-matrix-plan-step-29) | Keypad matrix | not run yet |
| [UI-15](#ui-15-seven-segment-display-plan-step-30) | Seven-segment display | not run yet |
| [UI-16](#ui-16-6530-rriot-and-mirror-plan-step-31) | 6530 RRIOT and `MIRROR` | not run yet |
| [UI-17](#ui-17-kim-1-plan-step-32) | KIM-1 | 2026-12-16, passed |
| [UI-18](#ui-18-options-and-debug-setups) | Options and debug setups | not run yet |
| [SER-1](#ser-1-serial-device-with-the-esp32-peripheral-plan-step-15) | Serial device with the ESP32 | 2026-12-16, steps 1-3 passed |
| [BIOS-1](#bios-1-the-real-bios-with-the-esp32-plan-step-20) | The real BIOS with the ESP32 | 2026-12-16, passed |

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

The same with the real BIOS and the ESP32: `cargo run -p sbc-emu --
machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg` (step 20 checks the BIOS itself).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | all passed except 12: the undocked panel was docked again after a restart; fixed |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | 12, 11a, 13a, 13b passed after the fixes (layout, main window geometry, frames of dragged-out panels) |

## UI-3: Debugger panels (plan step 17)

Start the test machine as for UI-2 and choose *View → Reset layout* first
(a layout saved by an older version does not dock the new panels):

```bash
cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg
```

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | *Registers* and *Stack* on the left, *Disassembly* in the middle, *Memory* on the right, *Breakpoints, Trace, Messages* as tabs at the bottom |
| 2 | Look at *Disassembly* while running | The code around the PC with labels (`main:`, `check:`), the PC line marked `>` and highlighted |
| 3 | Press F6, then F11 a few times | The `>` line moves; *Registers* and *Trace* follow each step |
| 4 | Click a register value, type `55`, press Enter | The register shows `55` |
| 5 | Click the flag `C` | It toggles |
| 6 | In *Disassembly* click the left margin of a line | A red dot appears; click again: it goes away |
| 7 | *Go to* `irq`, select the first line under `irq:`, press F9, then F5 | The program stops there within 10 ms (the timer interrupt); the status bar says `Paused: breakpoint at $852D irq`; press F9 again to remove it |
| 8 | Right-click a line → *Run to cursor* | The program runs to that line |
| 9 | *Memory*: type `RX_BUF` into *Go to*, press Enter | The view jumps to `$500E` |
| 10 | While paused, click a byte in `$0300`, type `AB`, press Enter, type `CD`, Enter | `$0300` is `AB`, `$0301` is `CD`; the *Messages* panel stays empty |
| 11 | Try to change a byte at `$8400` | It is grey and cannot be clicked |
| 12 | *Memory*: choose `Bank 1`, go to `$0300` | `$0300` shows `B1` (the marker the test program wrote into bank 1); in the *CPU view* it shows bank 0 |
| 13 | *Breakpoints*: add a watchpoint `TICKS`, kind *write*, press F5 | The program stops after the instruction that wrote the tick counter |
| 14 | *Registers*: press *Reset* of the stopwatch, press F5, stop at the watchpoint again | The stopwatch shows about 61 250 cycles = 10 000 µs (one tick of the 100 Hz timer) |
| 15 | Look at *Stack* | `S>` at the position of S; the bytes above it are white |
| 16 | Scroll the disassembly with the mouse wheel; tick *Follow PC* | It scrolls; with *Follow PC* the PC comes back into view |
| 17 | *Disassembly*: type `ac` into *Go to* | A list under the field: `acia_write $851F`, `@acia $853F` (added 2026-12-16) |
| 18 | Click `acia_write` | The view goes to `$851F`, the list closes |
| 19 | Type `c` | No list (one character finds only a label named `c`) |
| 20 | *Breakpoints*: type `IR`, press Down, Enter | Down highlights `irq` in the list; Enter takes it and adds the breakpoint at `irq` |
| 20a | Type `ma`, click `main` in the list, press Enter | The click puts `main` into the field (the cursor stays there); Enter adds the breakpoint |
| 21 | *Memory*: type `rx_buf`, press Enter | The view jumps to `$500E` (`RX_BUF`; the case does not matter) |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | not all steps run; what was tried looks good |

## UI-4: Peripheral windows (plan step 18)

Start the test machine as for UI-2 and choose *View → Reset layout* first
(a layout saved by an older version does not dock the new windows):

```bash
cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg
```

The test program uses a computed font, not a readable one: its characters
on the VGA picture are patterns.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | *VGA4 (320 x 240)* in front of *Memory* on the right; at the bottom the tabs *Messages* (in front), *6551 ACIA ($8100-$81FF)*, *6522 VIA ($8000-$80FF)*, *MBANK ($8200-$82FF)*, *Trace*, *Breakpoints* |
| 2 | Look at the VGA picture | Top left the title `G3 TEST` as yellow-on-blue patterns, the rest of the screen light patterns on dark teal; the pixels are sharp squares |
| 3 | Move *Scale* to 1, then to 4 | The picture shrinks to 320 × 240 pixels, then grows to 1280 × 960 (scroll bars appear) |
| 3a | Close the emulator and start it again | *Scale* is still 4 (added after a bug report, 2026-12-16) |
| 4 | Drag the VGA tab out of the main window and enlarge it | A separate desktop window with the picture, still updated |
| 5 | Open the *6551 ACIA* tab | Registers, `Line 19200 baud, 8N1`, `Device terminal`, an empty text area and the input line |
| 6 | Click the input line and type `Hello` | `Hello` appears in the text area (the echo of the test program), the input line stays empty; five new patterns appear in row 2 of the VGA picture |
| 7 | Press Enter, type `ab` | `abllo`: CR returned to the start of the line |
| 8 | With the input line still active, press F6, type `x`, press F5 | F6 pauses the program, `x` does not appear while paused; after F5 it appears |
| 9 | Type `č` | `?` appears |
| 10 | Press *Clear* | The text area is empty |
| 11 | Open the *6522 VIA* tab | `IRQ: inactive`, ports A and B with eight `In` pins each, all dots green, `$FF` next to each port; `ACR $40`, `IER $C0` |
| 12 | Click the dot under `PA0`; hover over it | The dot turns grey, port A shows `$FE`; the tooltip says `PA0: input, 0; click to switch` |
| 13 | Click it again | Green again, `$FF` |
| 14 | Make the window narrow | Port B moves under port A |
| 15 | Set a breakpoint at `irq` (*Disassembly*: *Go to* `irq`, select the first line, F9), press F5 | The program stops at `irq`; the VIA window shows `IRQ: active` and `IFR $C0`. Press F11 five times: after `LDA VIA_T1CL` it shows `IRQ: inactive`. Remove the breakpoint (F9) |
| 16 | Open the *MBANK* tab | `Selected bank 0 of 8`, `Register $8200-$82FF, window $0000-$3FFF`, `Banks [0] 1  2 ...` |
| 17 | Press F6, then *Reset*, then F11 repeatedly | After the first `STX MBANK` the MBANK window shows bank 7, then 6, 5, … as the program writes its markers |
| 18 | *View*: untick *6522 VIA*, then tick it again | The window disappears and comes back at its place |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-5: Loading a program and power cycle (plan step 19)

Work on a copy of the test machine, so that its files can be changed, with
the test program of the file formats next to it:

```bash
rm -rf /tmp/g3 && cp -r crates/sbc-core/tests/data/g3 /tmp/g3
cp crates/sbc-core/tests/data/formats/program.com /tmp/g3/
mkdir /tmp/g3/sub
cargo run -p sbc-emu -- /tmp/g3/g3.cfg
```

`program.com` has the segments `$0300-$030B` (`A9 42 8D 0B 03 4C 05 03 53
42 43 00`), `$4800-$4803` (`01 02 03 04`) and `$02E0-$02E1` (`00 03`).

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Open *File* while running | *Load program...* is greyed out, *Power cycle* is not |
| 2 | Press F6, then Ctrl+O | The window *Load program* in the middle, showing `/tmp/g3` with `sub/` and `program.com`; *Bank* offers `bank 0` |
| 3 | Tick *All files* | Also `g3.cfg`, `g3test.bin`, `g3test.s`, … appear; untick it again |
| 4 | Double-click `sub/`, then press *Up* | `/tmp/g3/sub` (empty: `(no programs: .com, .xex)`), then `/tmp/g3` again |
| 5 | Choose `bank 3`, double-click `program.com` | The window closes; *Memory* in `Bank 3` shows the program at `$0300` and `00 03` at `$02E0`; the *CPU view* shows `B0` at `$0300` (bank 0) and `01 02 03 04` at `$4800` (the `RAM BANK 0` area keeps bank 0) |
| 6 | Ctrl+O, tick *All files*, select `g3test.s`, press *Load* | A red error naming the file under the list; the dialog stays open; the same message in *Messages* |
| 7 | Type `nothing.com` into the directory field, press Enter | `` `nothing.com` does not exist `` |
| 8 | Press F5 with the dialog open | *Load* is greyed out, `Pause the program (F6) to load.`; press *Cancel* |
| 9 | Type `abc` into the ACIA terminal, then press Ctrl+Shift+F5 | The machine starts again and runs: the cycle count starts again from 0, the trace is empty, `Bank 3` shows `B3` at `$0300` again (the loaded program is gone); the terminal still shows `abc`; the messages stay |
| 10 | In a terminal: `mv /tmp/g3/g3test.bin /tmp/g3/x.bin`, then *File → Power cycle* | The window *Power cycle failed* names `g3.cfg`, the line and `g3test.bin`, and says nothing was changed; the machine runs on; the message is in *Messages* too. *Close* |
| 11 | `mv /tmp/g3/x.bin /tmp/g3/g3test.bin`; in `/tmp/g3/g3.cfg` change `CLOCK 6.125MHz` to `CLOCK 1MHz` and delete the `VIA` line; power cycle | No error; the status bar shows about `1 MHz`; the *6522 VIA* window is gone; *Messages* reports accesses to unmapped addresses (the test program still uses the VIA) |
| 12 | Restore the `CLOCK` and `VIA` lines, power cycle | 6.125 MHz again; the VIA window is back at its place |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-6: VIA control lines (plan step 21)

Start the test machine as for UI-4 and open the *6522 VIA* tab. The test
program enables only the timer 1 interrupt and never reads the ports, so
the flags of the control lines stay set; their logic (edges, handshakes,
latching, shift register) is checked by the automated tests.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look under the ports | `CA1`, `CA2` under port A and `CB1`, `CB2` under port B, all `In` with green dots; next to them `CA1: falling edge`, `CA2: input, falling edge`, `CB1: falling edge`, `CB2: input, falling edge` |
| 2 | Hover over the dot of `CA2` | `CA2: input, 1; click to switch` |
| 3 | Click the dot of `CA1` | The dot turns grey; `IFR $02` (the CA1 flag; the IRQ stays inactive, as the program does not enable it) |
| 4 | Click it again | Green again; `IFR` stays `$02` (the rising edge is not active) |
| 5 | Click the dot of `CB2` | `IFR $0A` (CA1 and CB2) |
| 6 | Press *Reset* | `IFR $00`; the dots keep their levels (they are outside the VIA) |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-7: Input and output ports (plan step 22)

The test machine with a `PORT_IN` at `$8300` and a `PORT_OUT` at `$8301`
(the test program uses neither):

```bash
cargo run -p sbc-emu -- crates/sbc-emu/tests/data/ports/ports.cfg
```

Choose *View → Reset layout*, then open the tabs *PORT_IN ($8300-$8300)* and
*PORT_OUT ($8301-$8301)*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at *PORT_IN* | `$00  %00000000`; eight switches D7-D0, all off (grey, knob left), each with `SW` and `0` |
| 2 | Click the switch of D7, then of D0 | They turn blue (knob right), `1`; `$81  %10000001` |
| 3 | *Memory*: go to `$8300` | `81` (the memory view shows the port) |
| 4 | Click `SW` under D1 (it becomes `PUSH`), then hold the mouse button on the switch of D1 | While held: D1 `1`, `$83`; released: `$81` again |
| 5 | Make D0 a push-button too (click `SW` under D0), hold its switch | While held: D0 `0`, `$80` (it inverts the switch's level) |
| 6 | *Memory*: look at `$8301` | `FF`, grey (the output port cannot be read) |
| 7 | Look at *PORT_OUT* | `$00  %00000000`, eight dark LEDs |
| 8 | *File → Power cycle* | *PORT_IN* keeps its switches and modes (`$81`) |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-8: PIA window (plan step 23)

The machine of UI-7 also has a PIA at `$8304-$8307` (the test program does
not use it):

```bash
cargo run -p sbc-emu -- crates/sbc-emu/tests/data/ports/ports.cfg
```

Choose *View → Reset layout*, then open the tab *6520 PIA ($8304-$8307)*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | `IRQA: inactive  IRQB: inactive`; ports A and B with eight `In` pins each and green dots; `CA1`, `CA2`, `CB1`, `CB2` as inputs; the texts `CA1: falling edge, IRQ off`, `CA2: input, falling edge, IRQ off`, `DDRA selected` (and the same for B); `ORA $00  DDRA $00  CRA $00` |
| 2 | Click the dot of `CA1` | Grey; `CRA $80` (the CA1 flag); IRQA stays inactive (not enabled) |
| 3 | Click the dot of `CB2` | Grey; `CRB $40` (the CB2 flag) |
| 4 | Click the dot of `PA3` | Grey; port A shows `$F7` |
| 5 | Press *Reset* | `CRA $00`, `CRB $00`; the dots keep their levels |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-9: CIA window (plan step 24)

The machine of UI-7 also has a CIA at `$8310-$831F` (the test program does
not use it):

```bash
cargo run -p sbc-emu -- crates/sbc-emu/tests/data/ports/ports.cfg
```

Choose *View → Reset layout*, then open the tab *6526 CIA ($8310-$831F)*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the window | `IRQ: inactive`; ports A and B with eight `In` pins each; `CNT`, `SP` under port A and `PC` (`Out`, amber) and `FLAG` under port B; the texts `CNT: input`, `SP: serial in, 0 of 8`, `TA: stopped, continuous, clock`, `PC: low after port B access`, `FLAG: falling edge`, `TB: stopped, continuous, clock`; `TA $0000 (latch $FFFF)` |
| 2 | Watch `TOD` | It counts tenths of seconds from `1:00:00.0 AM` |
| 3 | Click the dot of `FLAG` | Grey; `ICR $10` |
| 4 | Set `SP` low (click), then click `CNT` twice (low, high) | `SP: serial in, 1 of 8` |
| 5 | Press *Reset* | `ICR $00`, `TOD` starts again at `1:00:00.0 AM`; the dots keep their levels |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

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

## UI-10: Font

Start the test machine as for UI-2.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | *View → Font...* | A window with `Built-in (ProggyClean)` selected and the monospaced fonts of the system (e.g. `DejaVu Sans Mono`, `Liberation Mono`, `Noto Mono`), `Size (pixels)` 13 and three preview lines |
| 2 | Click `DejaVu Sans Mono` | The whole window changes to that font at once; `µs × ±` in the preview are shown |
| 3 | Move the size to 18 | Texts, fields, buttons, table columns (*Messages*, *Trace*, *Breakpoints*) and the pins of the VIA window grow; nothing overlaps |
| 4 | Close the emulator, start it again | DejaVu Sans Mono at 18 px; `~/.config/sbc-emu/settings` holds `font=…DejaVuSansMono.ttf` and `font_size=18` |
| 5 | Start another configuration (e.g. `crates/sbc-emu/tests/data/ports/ports.cfg`) | The same font: it holds for the whole program |
| 6 | *View → Font...*, *Default* | Back to the built-in font at 13 px |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-11: Pin points

Start the test machine of UI-7 (`crates/sbc-emu/tests/data/ports/ports.cfg`),
choose *View → Reset layout* and open the tab *6522 VIA ($8000-$80FF)*. The
test program runs the 100 Hz timer of the VIA with its interrupt.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Right-click the dot of `PA0` | A menu: `Pin PA0`, *Stop on rising edge*, *Stop on falling edge*, *Stop on any change*, *Do not stop* (grey) |
| 2 | Choose *Stop on falling edge*; hover over the dot | A red ring around the dot; the tooltip `PA0: input, 1; click to switch` and `Stops the program on a falling edge` |
| 3 | Click the dot (the program runs) | The program pauses: `Paused: pin PA0 of 6522 VIA ($8000-$80FF) went low (changed from outside)` |
| 4 | F5, click the dot again (rising edge) | The program keeps running |
| 5 | F6, click the dot (falling edge while paused), F5 | The program keeps running (changes made while paused do not stop) |
| 6 | Right-click `IRQ: …` at the top, choose *Stop on falling edge (becomes active)* | A red frame around the IRQ text; the program pauses: `Paused: pin IRQ of 6522 VIA ($8000-$80FF) went low (active)` |
| 7 | *Registers*: *Reset* of the stopwatch; F5 | It stops again after about 61 250 cycles (one tick of the 100 Hz timer) |
| 8 | *Breakpoints*, section *Pins* | Both points: `6522 VIA ($8000-$80FF)`, `PA0`, `falling` and `IRQ`, `falling` |
| 9 | Uncheck *On* of the IRQ point; F5 | The frame turns grey; the program runs |
| 10 | In *Pins* choose `PORT_IN ($8300-$8300)`, `D0`, `any change`, *Add*; open the *PORT_IN* tab | A red frame around the switch of D0; click the switch: `Paused: pin D0 of PORT_IN ($8300-$8300) went high (changed from outside)` |
| 11 | *File → Power cycle* | The three points stay in *Pins*; the rings and frames are back in the windows |
| 12 | Right-click the dot of `PA0`, *Do not stop*; *Delete* the other two in *Pins* | The ring is gone, the list is empty |
| 13 | Set *Stop on any change* on `CB2` (never changes), F5 | The status bar shows the speed at 100 % as without the point |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-12: Logic analyser (plan step 26)

Start the test machine of UI-7 (`crates/sbc-emu/tests/data/ports/ports.cfg`),
choose *View → Reset layout* and open the tab *6522 VIA ($8000-$80FF)*. The
test program runs the 100 Hz timer of the VIA with its interrupt. For steps
11 and 12 install GTKWave and PulseView (development setup, section 11).

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Right-click `IRQ: …` at the top of the VIA window, choose *Record in analyser* | A light blue frame around the IRQ text; the tab *Logic analyser* opens with the lane `IRQ  VIA $8000` |
| 2 | Drag the tab out of the main window and make it large; zoom out with the wheel until several pulses show | Short low pulses of IRQ, about 10 ms apart (narrow ones as light bars) |
| 3 | Zoom in on one pulse with the wheel over it, then hover over its falling edge and its rising edge | The pulse is 19 cycles wide; the tooltips: the cycle, `IRQ = 0` or `1`, `IRQ fell at cycle …` `by the device, during … at $84FF check` (the CPU waits there after `WAI`), and `IRQ rose …` `by the program: LDA $8004 at $8534 irq+7` (the handler reads the timer) |
| 4 | Click at a falling edge, Shift+click at the next one (zoom out between) | A yellow and a violet line; under the lanes `B - A: +61250 cycles (+10.00 ms)` (or close to it, as precise as the clicks) |
| 5 | Click the name `IRQ`, then *Edge >* twice | Cursor A jumps to the next changes of IRQ (rising, then falling) |
| 6 | *Channels*: choose `PB (bus of 8 pins) - 6522 VIA ($8000-$80FF)`, *Add*; in the VIA window click the dot of `PB0` | A lane `PB` with `$FF`, then `$FE`; light blue rings around PB0-PB7 in the VIA window; the tooltip of the change says `from outside` |
| 7 | *Channels*: choose `6522 VIA ($8000-$80FF)`, *Add registers*; zoom in on an IRQ pulse | A lane `Registers` with two blue marks of the handler: `RD=C0` (IFR) and `R4=…` (timer 1) where the pulse ends |
| 8 | *Trigger*: *Pins*, edge `IRQ - VIA $8000`, `falling`; *Record after the trigger* `2` `ms`, *Stop the program then*; *Arm* | `Armed: waiting for the trigger`, then within 10 ms `Complete: trigger at cycle …`; the program pauses with `Paused: the logic analyser's capture is complete (trigger at cycle …)`; the capture fills the window with a red line `T` at the falling edge and 2 ms after it |
| 9 | F5, *Trigger*: *Register access*, address `$8004`, `read`, empty value; *Arm* | Complete again: the trigger is the read of the timer in the handler (a blue mark of the register lane at the red line) |
| 10 | *Export VCD...*, *Save* | `Exported … entries to …/ports-analyser.vcd` |
| 11 | In a terminal: `gtkwave crates/sbc-emu/tests/data/ports/ports-analyser.vcd`; open the scope `sbc` / `6522_VIA_8000`, add the signals | IRQ, PB0-PB7 and `trigger`; the IRQ pulses 10 ms apart, `trigger` high from the trigger on |
| 12 | PulseView: *Open* (the arrow next to it) → *Import Value Change Dump data...*, the same file | The same waveforms |
| 13 | Quit the emulator and start it again with the same configuration | The analyser opens with the lanes IRQ, PB and Registers; the trigger fields are as set |
| 14 | Right-click the name `PB`, *Remove* | The lane and the light blue rings in the VIA window are gone |
| 15 | With the channels recorded, look at the status bar | The speed stays at 100 % |

Delete the exported file afterwards (`rm crates/sbc-emu/tests/data/ports/ports-analyser.vcd`).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-13: Pattern generator (plan step 28)

Start the test machine of UI-7 (`crates/sbc-emu/tests/data/ports/ports.cfg`)
and choose *View → Reset layout*. Its VIA runs a 100 Hz timer interrupt;
`PORT_IN` is at `$8300`.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | *View → Pattern generator*, *New* | A table with a comment and `$device` `6522 VIA ($8000-$80FF)`; `File …/new.stim` |
| 2 | *+ Line*, *Command* `set`; *Arguments*: `PA`, `=`, click the value, type `$41`, Enter | The line `PA = $41`, *Device* `VIA $8000` |
| 3 | *+ Line* `# delay`, value `20`, unit `ms`; *+ Line* `set`: `PA`, `=`, `$00` | `#20ms` and `PA = $00` |
| 4 | *Start* | `Running`, `new.stim, line …: waiting until cycle …`; in the VIA window port A shows `$41`, then after 20 ms `$00` (the inputs), and the window says `Stopped (or the file ended)` |
| 5 | Change the value of line 2 to `x`, Enter | A red message `line 2: … is not a number`; the field stays to be corrected; Escape keeps `$41` |
| 6 | Add the lines `$repeat` (count empty: `for ever`), `$wait IRQ fall`, `set CA1 ^= 1`, `$endrep` (right-click a number to insert or move lines); *Start* | `waiting for IRQ fall`, the marker `>` on the `$wait` line; CA1 in the VIA window changes 100 times a second (its tooltip: `driven by the pattern generator (new.stim)`) |
| 7 | Click the dot of CA1 in the VIA window | Nothing changes: the generator drives it |
| 8 | Add `$device $8300` and `set D0 = 1` before `$repeat`; *Restart*; open the *PORT_IN* tab and click the switch of D0 | D0 stays 1; the tooltip of its switch: `Driven by the pattern generator (new.stim): the switch waits` |
| 9 | *Stop* | The switch of D0 works again; CA1 can be clicked again |
| 10 | *Save as...*, a file in the project's `crates/sbc-emu/tests/data/ports/`, e.g. `try.stim`; open the file in a text editor | The text of the table, indented within the repeat, comments after `//` |
| 11 | In the editor add a line `PA0 = x` and save; *Reload* | The line in red as written; its tooltip: `` `x` is not a number ``; click it, correct it to `PA0 = 2`, Enter: no longer red (the format reads it) |
| 12 | *Start* | Not started: `try.stim, line …: `PA0` is a pin: 0 or 1` (the machine's check) |
| 13 | Delete the line (right-click its number, *Delete*), *Save*; add `STIMULI try.stim` to a copy of `ports.cfg` next to it, start the emulator with the copy | The generator window opens, `Running`, the table shows `try.stim` |
| 14 | *File → Power cycle* | The file starts again from its first line |
| 15 | Remove the test files (`try.stim` and the copy of the configuration) | |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-14: Keypad matrix (plan step 29)

Copy `crates/sbc-emu/tests/data/ports/ports.cfg` to `try-keypad.cfg` in the
same directory and add at its end:

```
KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \
       KEYS "1 2 3 A" "4 5 6 B" "7 8 9 C" "E 0 F D:Enter" EXTRA NM:NMI RS:RESET
```

Start the emulator with the copy. The test program does not use port B,
so its pins are inputs: clicking PB0-PB3 in the VIA window selects the rows
by hand (a key pressed takes effect at once; a click on a row pin alone is
not followed until the program writes to the VIA).

| # | Action | Expected result |
| --- | --- | --- |
| 1 | `sbc-emu try-keypad.cfg --check` | A line `Keypad: 4x4, 16 keys, 2 extra: a row is active while its pin (PB0, PB1, PB2, PB3) of 6522 VIA ($8000-$80FF) is low; a column (PB4, …) is low while a pressed key connects it to an active row, otherwise high` |
| 2 | The window *Keypad 1 (6522 VIA ($8000-$80FF))* (also in *View*) | 16 grey keys in 4 lines, then NM and RS in red; the rule of the wiring under them |
| 3 | Hover over `D` | `D: row 3 (pin PB3), column 3 (pin PB7)`, `Keys of the computer: Enter` |
| 4 | In the VIA window hover over PB4, click it | `PB4: input, 1; driven by keypad 1`; the click changes nothing |
| 5 | Click PB0 in the VIA window (to 0) | The labels of `1 2 3 A` turn blue (row 0 selected) |
| 6 | Hold `2` with the left mouse button | PB5 is 0 while it is held, 1 again after |
| 7 | Right-click `A`, then move the mouse away | `A` stays pressed with a yellow frame; PB7 is 0; right-click `A` again: released, PB7 is 1 |
| 8 | Click into the keypad window, press and hold Enter | Nothing (D is in row 3, not selected); click PB3 to 0 as well, hold Enter again: PB7 is 0 while it is held |
| 9 | Pause (F6), click `NM`, then F11 | The NMI is entered: the disassembly is at `nmi` (the handler of the test program) |
| 10 | Click `RS` | The machine resets (as *Reset*): the disassembly is at the reset vector |
| 11 | Add ` GHOSTING` to the end of the keypad's second line, start again; click PB0 to 0; lock `1`, `4` and `5` with right clicks | PB4 (key 1) and also PB5 are 0: key 2 is not pressed, but column 1 reaches row 0 through 5, row 1 and 4, 1 (a phantom key); without `GHOSTING` only PB4 |
| 12 | Delete `try-keypad.cfg` | |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-15: Seven-segment display (plan step 30)

The test machine `crates/sbc-emu/tests/data/display/display.cfg` runs
`scan.s`: eight digits on the VIA (segments PA0-PA7, digits through a
decoder on PB0-PB2) show `6502 -SbC.`, one digit on `PORT_OUT` shows the
low four bits of the switches of `PORT_IN` in hex. Switch D0 makes the
scanning slow, D1 writes the segments before the digit (ghosts), D2 keeps
digit 0 four times as long. Start it and choose *View → Reset layout*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | `sbc-emu crates/sbc-emu/tests/data/display/display.cfg --check` | Two lines `Display: 8 digits, 8 segments: digit d is selected while PB0, PB1, PB2 of 6522 VIA ($8000-$80FF) (bit 0 first) hold 0 + d; …` and `Display: 1 digit, 8 segments: the one digit is always selected; …` |
| 2 | The tab *Display 1 (6522 VIA ($8000-$80FF))* (also in *View*) | `6502 -SbC.` in red, slanted, in two groups of four with a gap; the unlit segments dark red, the decimal point after C lit; steady, no flicker |
| 3 | *Show codes* | Under the digits `$7D $6D $3F $5B $40 $6D $7C $B9` |
| 4 | Hover over the `2` | `Digit 3: selected by decoder output 3 of PB0, PB1, PB2`, `Selected` about 12 % `of the last 20 ms`, `Code $5B: a b d e g` |
| 5 | *Scale* to 4 | The digits twice as big as at 2 (enlarge the window to see them all) |
| 6 | The tab *Display 2 (PORT_OUT ($8301-$8301))* | A green `0`; its tooltip: `always selected`, `Selected 100.0 %` |
| 7 | In the `PORT_IN` window switch D0 and D2 on | Display 2 shows `5` |
| 8 | Switch D0 off (D2 stays on) | Display 1: digit 0 (`6`) as bright as before, the others a little dimmer; the tooltip of `6`: about 36 %, the others about 9 % |
| 9 | Switch D2 off, D1 on | Faint ghosts: a digit shows weakly the segments of the digit to its right that it lacks (e.g. a faint middle segment g in the `0`, faint c and g on the `C`) |
| 10 | Switch D1 off, D0 on | The scanning is slow (16 ms per digit): the digits flicker, one or two lit at a time, running from left to right |
| 11 | Pause (F6) | The picture stays as it was |
| 12 | Run again (F5), *Maximum speed* on | It still flickers: the brightness counts emulated time, not frames |
| 13 | Quit and start again | Display 1 opens with scale 4 and the codes shown |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

## UI-16: 6530 RRIOT and `MIRROR` (plan step 31)

The test machine `crates/sbc-emu/tests/data/riot/riot.cfg` has one 6530
"A" (ports and timer at `$1740`, RAM at `$17C0`, ROM `riot.s` at `$1C00`,
PB6 a chip select, PB7 wired to IRQ) and `$2000 - $FFFF MIRROR $0000 -
$1FFF`. Its timer interrupts four times a second; the handler counts in the
RAM of the chip and shows the count on port A. Start it and choose
*View → Reset layout*.

| # | Action | Expected result |
| --- | --- | --- |
| 1 | `sbc-emu crates/sbc-emu/tests/data/riot/riot.cfg --check` | `$1740-$177F  6530 RRIOT A: ports and timer, PB6 chip select, PB7 to IRQ`, `RAM, 64 bytes`, `ROM riot.bin`, `$2000-$FFFF  MIRROR of $0000-$1FFF`, `Reset vector:  $1C00` |
| 2 | The tab *6530 RRIOT A ($1740-$177F)* (also in *View*) | Port A: 8 outputs counting up 4 times a second; port B: 8 inputs, high; `Timer: count $…, divide by 1024` with the count going down; `Interrupt flag clear, enabled; PB7 wired to IRQ` |
| 3 | Hover over PB6, click it | `PB6: input, 1; driven by the address decoder (a chip select of the 6530)`; the click changes nothing |
| 4 | Click PB0 | PB0 goes to 0 (`$FE` next to *Port B*); click again: 1 |
| 5 | Right-click the dot of PB7, *Record in analyser*; in the tab *Logic analyser* choose *Arm* | Short low pulses of PB7 four times a second (the interrupt, until the handler starts the timer again) |
| 6 | Memory panel at `$17C0` | The count, the same as port A |
| 7 | Memory panel at `$FFFA` | The same six bytes as at `$1FFA` (the vectors through the mirror) |
| 8 | Pause (F6); in the memory panel write `$55` to `$37C0` | `$17C0` shows `$55` too (the mirror reaches the RAM of the chip) |
| 9 | Reset | Port A all inputs again (`In`), then outputs counting from 0 |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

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
| 10 | *File → Power cycle* (Ctrl+Shift+F5) | `0000 00` again (the RAM is cleared); the vectors are set again: steps 7-8 work as before |
| 11 | While it runs (*Follow PC* on), move the mouse over the disassembly, scroll to `$1F5B` (`CONVD1`) and click its left margin | The view stands still while the mouse is over it; the red dot appears and the program stops at `$1F5B` (added after a bug report, 2026-12-16); click the dot again and press F5 |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | all steps passed, step 11 after the fix of the item IDs (`###`) |

## UI-18: Options and debug setups

Start the test machine of UI-2 (`crates/sbc-core/tests/data/g3/g3.cfg`).

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Untick *Follow PC*, scroll the disassembly to another place; in the memory panel go to `$0200`; tick *Maximum speed*; close the *Stack* panel (*View → Stack*); in *Stops and warnings* tick *Stop* at *Write to ROM*; quit and start again | All as left: *Follow PC* off at the same address, memory at `$0200`, *Maximum speed* on, no *Stack*, *Write to ROM* stops |
| 2 | Set a breakpoint at `_RESET` (or any label) and one at an address, disable the second; a watchpoint; a pin point at `IRQ` of the VIA | Listed in *Breakpoints* |
| 3 | *File → Save debug setup...*, name `try`, *Save* | `try.debug` next to `g3.cfg`; the dialog closes |
| 4 | *File → Save debug setup...* again, `try`, *Save* | `The file exists: press Save again to replace it.`; a second *Save* saves |
| 5 | Delete all points in *Breakpoints*; *File → Open debug setup...*, double-click `try.debug` | The points are back, the second breakpoint disabled |
| 6 | Quit and start again | No points (they are not kept with the layout); *Open debug setup* brings them back |
| 7 | Delete `crates/sbc-core/tests/data/g3/try.debug` | |
| 8 | Over the *Scale* slider of the VGA window turn the mouse wheel up, then down; the same over *Size* in *View → Font...* | Up adds one, down takes one away, within the limits; the window does not scroll meanwhile |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| | | not run yet |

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
| 5 | Plug the adapter in, run `cargo run -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`, open the *6551 ACIA* window, then *File → Power cycle* (plan step 19) | `connected` before and after the power cycle, no error (the old machine closes the device before the new one opens it) |
| 6 | Unplug the adapter, power cycle | The window *Power cycle failed* says the device does not exist and that the machine was powered on without it; the ACIA window says `not connected (power cycle to try again)` |
| 7 | Plug it in again, power cycle | `connected` again |

The first test sends `1??S` from the host directly; the second runs a test
ROM (`crates/sbc-host/tests/data/esp32/`) on the emulated machine, which asks
through the emulated ACIA.

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS, Prolific USB serial adapter, ESP32 firmware `esp32_if 0.1` | steps 1–3 passed (run by Claude; step 3 happened when the two tests ran in parallel); step 4 not run |

## BIOS-1: The real BIOS with the ESP32 (plan step 20)

Needs the BIOS built in `~/src/Ex65C02SBC_G3/BIOS` (`out/bios.0`,
`out/bios.lbl`) and the ESP32 peripheral on the USB serial adapter. The
expected results are those of the BIOS of 2026-12-15 (screen cleared, a
blinking cursor, then waiting for the ESP32); a newer BIOS may show more.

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
