# Manual checks

Checks that automated tests cannot do, because they need a person to look at
the screen or to handle real hardware. Each check names the plan step that
introduced it. Run the relevant checks after changes to the user interface,
and all of them before a release.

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
| 2 | Look at the status bar | `Running`, a PC, cycles growing, `6.125 MHz (100 %)` (give or take a little) |
| 3 | Press F6 (or *Pause*) | `Paused`; the cycles stop; *Pause* greyed out, *Run* and the steps available |
| 4 | Press F11 a few times | The PC changes with every press; the status bar stays `Paused` |
| 5 | Press F10 and Shift+F11 | F10 steps; Shift+F11 shows `Stepping out` (the main loop of the test program never returns); press F6 |
| 6 | Press F5 | `Running` again, the speed back at about 100 % |
| 7 | Tick *Maximum speed* | The speed rises far above 100 % (`… MHz (… %)`); untick it: about 100 % again |
| 8 | Press *Reset* | The program starts again (the cycles keep counting), still `Running` |
| 9 | Hold *IRQ*, press *NMI* | Nothing breaks; the program keeps running |
| 10 | Open *Stops and warnings* in the messages panel | All events listed; the stop of the invalid opcode cannot be changed |
| 11 | Drag the *Messages* panel out of the main window, then back | It becomes a separate desktop window with the desktop's frame, then docks again |
| 11a | Resize the dragged-out panel by its edges and corners, also to the smallest size and back | The size follows the mouse; it cannot become smaller than about 320 × 120 and can always be enlarged |
| 12 | Move the panel somewhere else, close the window with its close button, start again | The panel is where it was left |
| 13 | *View → Reset layout* | The panel is back at the bottom |
| 13a | Move and resize the main window, close it, start again | The window opens at the same place and size |
| 13b | With an external monitor: put the window on it, close, disconnect the monitor, start again | The window opens fully visible on the remaining screen |
| 14 | *View → Messages* | The panel hides and shows again |
| 15 | Press Ctrl+Q | The emulator ends |

The same with the real BIOS and the ESP32: `cargo run -p sbc-emu --
machines/Ex65C02SBC_G3.cfg` (step 20 checks the BIOS itself).

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS (author) | all passed except 12: the undocked panel was docked again after a restart; fixed, step 12 to be checked again |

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
| 2 | Run `cargo run -p sbc-emu -- machines/Ex65C02SBC_G3.cfg --check` | The summary, with the ACIA line naming the adapter |
| 3 | Run the hardware tests twice at the same time (two terminals) | One of them fails with `is in use by another program` |
| 4 | Unplug the adapter and repeat step 2 | `does not exist; is the USB serial adapter plugged in?` and the list of devices connected now |

The first test sends `1??S` from the host directly; the second runs a test
ROM (`crates/sbc-host/tests/data/esp32/`) on the emulated machine, which asks
through the emulated ACIA.

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-16 | Xubuntu 26.04.1 LTS, Prolific USB serial adapter, ESP32 firmware `esp32_if 0.1` | steps 1–3 passed (run by Claude; step 3 happened when the two tests ran in parallel); step 4 not run |
