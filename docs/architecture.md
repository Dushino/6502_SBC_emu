# Architecture

Developer documentation: how the code is organised and how the parts work
together. The document grows with every step of the
[implementation plan](plan.md); the areas and decisions it follows are in
[areas.md](areas.md).

## Repository layout

| Path | Contents |
| --- | --- |
| `Cargo.toml` | Workspace: member crates, shared package data, dependencies and lints |
| `Cargo.lock` | Exact versions of all dependencies (versioned, as for every program) |
| `rust-toolchain.toml` | Toolchain: stable Rust with `rustfmt` and `clippy` |
| `crates/sbc-core/` | Emulation core (library) |
| `crates/sbc-host/` | Host connections (library) |
| `crates/sbc-emu/` | The program `sbc-emu` |
| `scripts/check.sh` | All checks: test data, formatting, Clippy, tests |
| `scripts/fetch-test-data.sh` | Downloads the SingleStepTests into `test-data/` (not versioned) |
| `docs/` | Documentation |
| `work/` | Author's working materials |

## Crates

```text
sbc-emu  (program: user interface, command line)
   |
   +--> sbc-core  (library: emulation)
   |
   '--> sbc-host  (library: operating system)
           |
           '--> sbc-core
```

| Crate | Responsibility | Rules |
| --- | --- | --- |
| `sbc-core` | CPU, bus, memory, peripherals, configuration, file formats, debugger core | No dependency on the user interface or the operating system; `unsafe` code is forbidden |
| `sbc-host` | Serial ports and other operating-system specific parts | Implements interfaces defined in `sbc-core` |
| `sbc-emu` | User interface, command line, wiring of the parts | Contains no emulation logic |

A crate is added to the dependencies of another one only when it is really
used: cargo reports unused dependencies, and the check treats that as an
error.

### sbc-core

| Module | Purpose |
| --- | --- |
| `lib.rs` | `VERSION` of the emulator |
| `address.rs` | `AddressRange`: an inclusive, never empty range such as `$8000-$80FF` |
| `bus/` | The address space: `Bus`, `BusBuilder`, the `Device` trait, bus events and layout errors |
| `cpu/` | The CPU: `Cpu`, the `CpuBus` trait, opcode tables, `FlatMemory` for tests |
| `machine/` | The machine: `Machine` (CPU + bus wired together), `Pacer` and `SpeedMeter` for real time |
| `debugger/` | The debugger core: `Debugger` (execution control), `Breakpoints`, `Watchpoints`, `PinPoints`, events and `Messages`, `Trace`, `Stopwatch`, the logic analyser (`analyzer/`: `Analyzer`, `Recording`, the trigger, `write_vcd`), the disassembler, `Location` (an address, a label or a source line entered by the user; `Resolve` gives the addresses: `Labels` alone, or `config::Symbols` with the debug files, where a source line has the start of each place of its code), `LineStarts` and the commands `StepLine` / `StepOverLine` (run until the PC reaches the start of a source line; with *over* a call or an interrupt is waited out; an interrupt before the first instruction does not end the step: `resume`; `set_jump_calls` gives the jumps that are calls: with *over* the return of the caller, read from the stack by `return_of`, is waited for) |
| `formats/` | File formats: ROM images, Atari `.com` files, ld65 label files, debug files of ld65 (`debug_info`: `DebugInfo` with the source files, the address ranges of each source line from its spans and segments, `line_at`, `line_starting_at`, the labels), the `.zap` lines of `zapc` (`zap`: `zap_lines` gives the code after each comment `; <path>.zap <line>:` of an assembly file to that line, the start of a procedure to its first line, a block `; ASM_BLOCK_BEGIN` and the call of `main` (`; Call MAIN`) to none; `zap_calls` finds the calls in that code, also those made as jumps to another procedure; `zap_debug_info` makes a `DebugInfo` of them), fonts, stimuli files of the pattern generator (`stimuli`) |
| `generator/` | The pattern generator: `Generator` (stimuli files bound to the machine, running files, events) |
| `keypad.rs` | Keypad matrices on the pins of devices: `Keypad` (`KeypadSetup` bound by `bind` from the configuration's `KeypadConfig`; keys and extra keys, rows straight or through a decoder, columns driven by `Device::drive_pin`, ghosting, deterministic contact bounce), `canonical_key`, `keys_of_label` |
| `display7.rs` | Seven-segment displays on the pins of devices: `Display7` (`Display7Setup` bound by `bind` from `Display7Config`; looks at its pins after writes to their devices, keeps the spans of the last `PERSISTENCE_MS`, `picture` gives brightness, share selected and code per digit), `SEGMENT_NAMES` |
| `wiring.rs` | What keypads and displays share: `Pins` (pins of a device, bound), `Selection` (lines selected by pins straight or through a decoder, up or down: `selected`, `rule`, `line_rule`), `bind_pins`, `bind_selection` |
| `config/` | The configuration file: `parse_config`, `parse_item` (one item alone, for the configuration window), `power_on` (builds the machine; the debug files of `DEBUGINFO` and `--dbg` as `LoadedDebugInfo`, their labels joined), `summary`; `line_stops` (where stepping by lines stops: the starts of the lines and every address without a line); `document`: the text of the file as items with their lines (`ConfigDocument`: `set_item`, `set_lines`, `remove`, `add_item`, `text`, `item_at_line`), changed while the comments and order of the rest stay |
| `devices/` | Peripheral chips: `Pia` (6520), `Via` (6522), `Cia` (6526), `Acia` (6551), `Riot6530` (the ports and timer of a 6530), the ports `PortIn` and `PortOut`; the VGA4 adapter `Vga` (video RAM and picture); `lines`: the control lines CA1-CB2 shared by the PIA and the VIA (`ControlLine`, `LineState`) |
| `serial.rs` | Serial lines: `SerialLink` (what the ACIA is connected to), `LineSettings`, `BaudRate`, the terminal (`TerminalLink`, `TerminalBuffer`), `OfflinePorts` / `OfflineLink` (a device left unconnected) |
| `test_support.rs` | Helpers for unit tests only, e.g. `FakeDevice` |

### sbc-host

| Module | Purpose |
| --- | --- |
| `serial.rs` | Real serial ports on the `serialport` crate (D4): `PortLink` implements `SerialLink`, `HostSerialPorts` implements `SerialPorts` for `power_on` |

#### Serial ports (`sbc-host::serial`)

Specification, section 7.6. The core does not depend on the operating
system, so `power_on` gets the serial devices through the `SerialPorts`
trait of `sbc-core::serial` (`open(path, fixed_baud)`); `sbc-emu` passes
`HostSerialPorts`, the tests a fake or `NoSerialPorts`.

`PortLink::open` opens the device in exclusive mode at 19200 baud 8N1 (or
the fixed rate) with a read and write timeout of zero, so nothing waits:

| Part | How |
| --- | --- |
| Receive | `receive` reads what the device has (up to 256 bytes at a time) into an input queue and returns one byte. |
| Send | `send` puts the byte into an output queue (at most `OUTPUT_LIMIT`, 64 KiB; then bytes are dropped and reported once) and writes as much as the device takes. Bytes are written one at a time: a write to a terminal device on Linux waits until all its bytes are taken, while the readiness check only promises room for one. The queue is also emptied by `receive` and `take_error`, which the ACIA calls regularly. |
| Settings | `configure` sets the usual rates (unless fixed), data bits, none/odd/even parity and 1 or 2 stop bits; it returns a warning for what the device cannot do and keeps the previous setting there. |
| Errors | An I/O error (e.g. the adapter unplugged) disconnects the link: the message waits for `take_error`, which the ACIA turns into a `SerialDeviceError` warning; afterwards the link does nothing until a power cycle opens the device again. |
| Open errors | Mapped to messages for people: does not exist (with the devices in `/dev/serial/by-id/`), permission denied (`dialout`), in use by another program. |

Tests: `serial/tests.rs` runs the link over pseudo terminal pairs (a pty
keeps the rate and stop bits, but Linux always reports 8 data bits without
parity on it). `tests/esp32.rs` runs a ca65 test ROM on a machine whose ACIA
is on a pseudo terminal, with the test playing the ESP32; the same ROM runs
against the real peripheral in the ignored hardware tests (manual check
SER-1).

### sbc-emu

| Module | Purpose |
| --- | --- |
| `main.rs` | Entry point: gets an `Action` from `cli::parse` and carries it out, sets the exit code |
| `cli.rs` | Command-line handling as a pure function `parse(args) -> Action`, so it can be tested without a process; `check` (`--check`) |
| `platform.rs` | SDL3 window, OpenGL, Dear ImGui with docking and multi-viewport, the frame loop; runs an `App` (`start`, `frame`, `stop`); textures for pictures (`create_texture`, `update_texture`, `sharp_image`); the colour scheme asked of the `App` before every frame (`scheme`, given the scheme of the desktop by `SystemScheme` only when it needs it: the XDG portal through SDL, then the GTK theme) and the style changed between frames; `StartupFocus`: the main window keeps the keyboard focus while the desktop windows of dragged-out panels appear at the start (on X11 the window manager focuses them although Dear ImGui asks not to); the fonts (`load_fonts`, `Fonts`, `FontsLoaded`): the font of the values (the built-in one as bitmap at 13 px, scalable at other sizes, or a TTF read from its file) and that of the texts (a TTF, or the font of the values), the only fonts in the atlas (cleared at once when they change, as removing a font makes all handles stale); the font of the texts is pushed for every frame, `panel::set_fonts` gives both to the panels; the style scaled from its unscaled base (`scale_all_sizes`, `set_font_size_base`); a change asked for by the `App` (`font_request`) is loaded between frames, and only the size changes when the font can stay (`reload_needed`) |
| `theme.rs` | The colour schemes: `Scheme` (dark, light), `SchemeChoice` of *View → Colours* (system, light, dark; key `colours` of the settings file), the style of Dear ImGui of each (`apply_style`: Dear ImGui's dark or light style, frames with a border), the program's own colours of each (`Palette`, `DARK`, `LIGHT`; `palette()` gives those of the frame being drawn, set by the platform with `set_scheme`), the scheme of the GTK theme (`GTK_THEME`, `xfconf-query`, `gsettings`; `scheme_of_theme`: dark if the name says so) and `GtkWatcher`, a thread that asks for it again every 2 s. The colours of the hardware (seven-segment displays, LEDs, keycaps, the VGA picture) stay with their windows; `Palette::line` gives the colours of a line of code (`PcLine`: elsewhere, passing at full speed, standing there; the selection and the mouse are thin greys laid over the bar of the PC, which has a frame); `SyntaxColors` the colours of the kinds of `syntax` |
| `fonts.rs` | The font settings of the program (`FontSettings`: the font of the values, the size, `TextFont` of the texts: the system's, the values', a file; file `~/.config/sbc-emu/settings`, keys `font`, `font_size`, `text_font`), the monospaced fonts of the system and those with Czech letters (`fc-list`, `parse_fc_list`: the regular cut of each family, a static file rather than a variable one), the proportional font of the system (`fc-match sans-serif:lang=cs`, `system_text_font`) |
| `main_window/machines.rs` | The machines of the main window: *New configuration*, *Open configuration*, *Open recent*, *Save configuration as*; a machine is checked (`power_on` without serial devices) before it is opened; `Switch`: the window closes and `run` (or the robot's `switched`) starts the new machine; a draft with changes in the configuration window is asked about first (`pending_switch`); *Save as* goes on with the new file in place (`startup`, `layout_path`, the title through `App::title`) |
| `machine_files.rs` | The files of the machines: `Recent` (the last 10 configurations, `recent=` in the settings), `EMPTY_CONFIG` and `empty_config` (`~/.config/sbc-emu/empty.cfg`), `moved_config` (a configuration for another directory: relative paths of its items written for the new place), `machines_dir`, `absolute` |
| `machine_dialog.rs` | The dialog of *New configuration* (the empty machine or a copy) and *Save configuration as*: a browser of `.cfg` files, the name, a second press to write over a file |
| `source_files.rs` | The source files of the debug files (`Sources`, read at power-on and power cycle by the session): found next to the debug file or above it (`find_source`), a note when missing or changed since the build; a source line is a `SourceRef` (file, line); the `.zap` level of a program of `zapc` (`SourceLevel`, `zap_level`: a debug file of the `.zap` lines made by `formats::zap`, the `.zap` files found at the path of the comments or by name next to the assembly and above it; `with_assembly` adds the assembly of the code without `.zap` lines, all assembly files marked `fallback`) |
| `syntax.rs` | The syntax of the sources in colours, without drawing: `pieces` gives the coloured pieces (`Piece`: a `Kind` and its bytes) of each line of a file after its extension, once when `source_files` reads it, `instruction` those of a line of the disassembly; `runs` cuts a line into them; `syntax/ca65.rs` scans a line of assembly, `syntax/zap.rs` the lines of a `.zap` file (a `State` goes from line to line: code, a comment `/* */`, a block of assembly given to `ca65`) |
| `source_panel.rs` | The panel *Source*: a file around the PC, line numbers and addresses, the PC line marked, *Follow PC* (`top_with`, `shows`, `expand_tabs`); code without a source line as disassembly (`draw_code`, with the functions of `disassembly_panel`); breakpoints on lines (the margin, a double click, the menu), run to a line, set the PC there; the selected line is a `Cursor` (a source line or an address); `has_focus` and `is_shown` (as those of `disassembly_panel`) tell `main_window` whether F11, F10, F9 and Ctrl+F10 go to it (`Session::step_line`, `toggle_breakpoint`, `run_to_cursor`); the level *Zap / Assembly* for a program of `zapc`; `line_head` is what stands before the text of a line, `COLUMNS` where the faint lines between the columns go |
| `config_window.rs` | *Machine → Configuration...*: a draft of the configuration file (`ConfigDocument`), checked after every change by `power_on` with the draft in place of the file (`DraftFiles`) and `OfflinePorts` (`Problem`: the error and its item, by the line); the tabs *Memory map* (the bar, the table, the form of the item selected), *System and files*, *Keypads and displays* (text); *Save and power cycle* writes the file (a file changed meanwhile only at the second press) and asks the main window for the power cycle; closing with changes asks |
| `device_form.rs` | The forms of `KEYPAD` and `DISPLAY7` (plan step 44): `PinsForm` (an address of the device and a pin per line; `fill`), `SelectForm` (one pin per line or a decoder), `KeypadForm` (`lines`: the normal form on several lines), `DisplayForm` (`text`: one line), `pin_ranges` (pins that follow one another as `PB0-PB3`) |
| `device_fields.rs` | The fields of those forms: `DeviceChoice` (a device with pins of the draft), the device and pin lists, *Fill up* / *Fill down*, the selection of rows and digits, the keys grid, the extra keys, the layout (`keypad_fields` in four tabs, `display_fields`); `Preview`: the keypad or display of the machine the check built last (`keypad_window::draw_preview`, `display7_window::draw_preview`), with a note while the draft has an error |
| `config_form.rs` | The forms of the configuration window: `MapForm` (the fields of an address item by its `MapType`, as typed; `of` an item, `text` in the normal form), `FileForm` (`LABELS`, `LOAD`, `STIMULI`), `quote_path`, `relative_path` (files written relative to the configuration), `free_range` |
| `file_chooser.rs` | A window that chooses a file with a `FileBrowser` (for the configuration window) |
| `font_window.rs` | *View → Font...*: the lists of the fonts of the texts and of the values, the size, a preview of each; a change is a request to the platform, saved by the main window; a font that could not be loaded is replaced (`loaded`) |
| `main_window.rs` | The main window (`App`): menu, toolbar, dockspace with the default layout, status bar, the window of a failed power cycle; `Panels::code` is the panel with the code in use (*Source* or *Disassembly*: the one shown, of both the one that had the keyboard focus last), which the keys of stepping and breakpoints act on; `run` starts it from the command line (the configuration given, the last one of `Recent`, or the empty machine) and again for every machine the window switches to (`run_machine` runs one window; the layout of each machine is saved when its window closes; `--load`, `--labels` and `--layout` hold for the first one), `restore` takes over the saved layout and `layout_file` makes the one to save (both also for the test robot); `draw` draws a frame with or without OpenGL (without it the VGA window keeps the place of its picture empty); the time comes from a `Clock`: real time, or in tests a time the test sets (`Clock::Set`, which within one frame at maximum speed lets 1 ms pass per reading, so the frame ends) |
| `main_window/robot.rs` | Tests only: the test robot (`Robot`, plan steps 33-39) |
| `main_window/tests.rs` | Tests only: features of the main window driven by the robot (the speed and its keys) |
| `main_window/checks/` | Tests only: the manual checks done by the robot, one module and one test per check (`ui6_via_control_lines`, …), the steps numbered as in [manual-checks.md](manual-checks.md); `mod.rs`: `ports_copy` (the test machine of UI-7 with more lines, in a temporary directory), `enlarge_bottom` |
| `session.rs` | The emulation behind the window, without drawing: `MachineSetup`, `Debugger`, `Pacer`, `SpeedMeter`, the speed (`speed`, `set_speed`: the slowdown of the pacer, and a window of the meter of at least 100 cycles, 1 to 30 s; kept through a power cycle); `frame` runs the cycles of one frame, `apply` carries out a control, `status` gives the status bar; `power_cycle`, `load_program`; the sources at two levels (`load_sources`: the assembly of the debug files and its `.zap` level; `source_level`, `set_source_level`; `sources`, `source_line_at` and the stepping by lines follow the level shown (the level *Zap* with the assembly of the code without `.zap` lines, `zap_level_infos`; the debugger stops at `line_stops`; F11 on a `.zap` line without a call (`rest_without_call`) first only sets `inside_line`, without a command for the debugger, then adds the assembly lines in it to the stops; F11 on a return is `StepInto`; where F11 stands inside a `.zap` line (`inside_line`: the PC and the cycle), `pc_line` is the line of the assembly and `stepped_line` the `.zap` line), while locations of breakpoints resolve at both: `symbols`; the dot of a line marks breakpoints at any address of its code: `line_code`) |
| `controls.rs` | The controls of the menu, toolbar and keyboard (`Control`), when they are enabled, the shortcuts; `Speed` (maximum, 1×, 10× … 1 000 000× slower: its label, its key in the layout file, `slower` and `faster` for `Control::Slower` and `Faster`, Ctrl+PgDn / PgUp and Ctrl with minus / plus of the keypad) |
| `status.rs` | Texts of the status bar: cycles, speed, address with label, command, reason of a stop; `StatusDisplay`: what the bar shows, refreshed `STATUS_REFRESH` (250 ms) apart while running, at once on a new state, with `WAI` as the share of cycles waited since the last refresh (`Machine::waiting_cycles`) |
| `messages_panel.rs` | The messages panel and the settings of the automatic stops and warnings |
| `panel.rs` | What the panels share: their window (`PanelWindow`: closable, `PANEL_MIN_SIZE`, the size given back after being collapsed, as Dear ImGui takes the size the window manager reports for a collapsed desktop window as its full size), `slider` (whole numbers, also by the mouse wheel, which it then owns so that the window does not scroll; `wheel_step`), `parse_hex` for values, cell editing (`Editing`, `edit_field`); `px`: a pixel size meant for the built-in 13 px font, at the size of the current font (all fixed widths of the panels go through it); `values_font` and `text_font`: the font of values and code for the places that show them (the window is drawn in the font of the texts), and that of the texts for a menu among values |
| `registers_panel.rs` | Registers and flags (editable while paused), cycles and stopwatch |
| `disassembly_panel.rs` | Disassembly around the PC or a chosen address: `lines`, `fitting` (labels take rows), `top_with`, `scroll`; breakpoint markers (`marker_at`), cursor, context menu; when the view goes to the PC (`PcWatch` notices a new stop, `moves_to_pc`; also for the panel *Source*); `code_line` draws a line of code for this panel and *Source* (an item without a text for the click and the background, over it the pieces of the text, each in its colour), `pc_line` tells whether the PC stands there or only passes |
| `memory_panel.rs` | Hex and ASCII dump of the CPU view or a bank (`View`, `read`, `write_bank`); RAM editing through `Session::poke` |
| `stack_panel.rs` | Page 1 around S (`rows`) |
| `points_panel.rs` | Breakpoints, watchpoints and pin points: lists and entry fields (`pin_point_cells`; the device and pin from `Session::devices_with_pins`) |
| `pin_watch.rs` | Pin points and analyser channels in the device windows: `PinMarks` (the point at a pin and whether it is recorded, `marks_at`), the right-click menu (`context_menu` → `PinRequest` with a `MenuChoice`: stop on an edge or record, carried out by `apply` through `Session::set_pin_point` or `Session::record_pin`), the rings or frames around a watched (red) or recorded (light blue) pin, the tooltip lines |
| `analyzer_view.rs` | What the logic analyser's window shows, without drawing: `Lane` (a pin, a bus of pins, the registers of a device) and `sync_lanes` (the lanes follow the analyser's channels), `ports` (the 8-pin ports of a device), `TimeView` (start and cycles per pixel; zoom, pan, fit, follow), the axis (`ticks`, `nice_step`, `format_time`, `format_span`), `waves` (one pass over the recording: each lane's value at the left edge and at most one change per pixel column, `busy` where more fell into one), `accesses` (register marks per column), `next_change`, `previous_change`, `entry_near`, `value_at` |
| `analyzer_settings.rs` | The settings of the analyser's window (`AnalyzerSettings`: buffer size, units, lanes as `SavedLane`, the trigger as entered, `TriggerForm`), saved per configuration in the `.layout` file; devices named as people see them, so the file fits after the configuration's items are reordered; `TriggerForm::trigger` makes the analyser's `Trigger` (pins found, label resolved, time in cycles) |
| `stim_table.rs` | The pattern generator's table without drawing: `Table` (rows of `StimLine`s, a row's error, insert / duplicate / move / delete, a changed row written canonically and indented by its repeats, the device of every row by the `$device` lines above), `Kind` (the command list and new commands), `PinDevice` (a device with its pins and its drivable `targets`), the fields of a row (`delay_fields` / `delay_of`, `value_text` / `value_of`, `count_text` / `count_of`) |
| `generator_window.rs` | *View → Pattern generator*: Start / Restart / Stop through `Session::start_generator` (the table's text, other files from disk), the running files and the marked line, the mistakes; New / Open / Reload / Save / Save as with a file name window and "drop the changes?"; the table drawn with combos and text cells (`panel::edit_text_field`); `follow` opens the window with the file of `STIMULI` |
| `analyzer_window.rs` | *View → Logic analyser*: the state, *Arm* / *Disarm* / *Clear*, the view buttons, the sections *Channels* and *Trigger*, the axis and the lanes drawn with the window's draw list (one invisible button over the waveforms takes the wheel, drags and clicks), the cursors, the tooltip with the instruction that caused a change (`place`: label + offset), the lane menu, *Export VCD...* (`export_file`); a new channel (e.g. from a device's window) opens it |
| `trace_panel.rs` | The trace as rows (`rows`), newest at the bottom |
| `peripherals.rs` | The windows of the peripherals the machine has (`Peripherals`): found among `Bus::devices`, the VGA and the `MBANK` item of the configuration; their keys for the default layout and the *View* menu; `renew` after a power cycle keeps what the user set |
| `file_browser.rs` | The file browser of *Load program* without drawing (`FileBrowser`, `read_entries`, `is_program`): sorting, filtering, moving between directories, typed paths |
| `debug_setup.rs` | The debug setup (`DebugSetup`): breakpoints, watchpoints and pin points as entered, `PORT_IN` switches and locked keypad keys, as a text file (`.debug`); `collect` from the session and the windows, `apply` (replaces the points, lists what does not fit) |
| `setup_dialog.rs` | *File → Save / Open debug setup*: the file browser of `.debug` files (`FileBrowser::with_extensions`), the name (`setup_path` adds the extension), a second press to save over a file (`press`), the problems of a load |
| `load_dialog.rs` | The *Load program* window: draws the browser, the bank, *Load*; loads through `Session::load_program` |
| `vga_window.rs` | The VGA picture: `Vga::render` into a texture when the video RAM changed (`Vga::changes` counts real changes; `needs_drawing`), scaled by a whole factor (`picture_size`) |
| `acia_window.rs` | ACIA registers, line settings and device; the terminal: `TerminalScreen` (bytes sent as text), typed keys through a character filter (`TypedBytes`) into the `TerminalBuffer` |
| `port_view.rs` | What the PIA, VIA and CIA windows share: the pins of a port and its lines (`PortView<L>`, generic over the chip's line type; `pins`, `line_pin`, `level_color`; `mark_watches` gives them their pin points), drawing both ports side by side and the IRQ outputs (`draw_irq`), clicks (`Click<L>`, `toggled`) carried out through the `PortChip` trait on the chip reached by `Session::device_mut`, and pin menu choices (`Click::Watch`) |
| `via_window.rs` | The VIA window: what its control lines and the shift register do (`line_texts`), registers, IRQ |
| `pia_window.rs` | The PIA window: what its control lines do (`line_texts`), registers, IRQA and IRQB |
| `cia_window.rs` | The CIA window: CNT, SP, PC, FLAG under the ports, what the timers and the serial port do (`line_texts`, `timer_text`), the time of day (`tod_text`), registers |
| `riot_window.rs` | The 6530 window: the ports through `port_view` (no control lines; chip selects marked as driven), `timer_text`, `interrupt_text` |
| `port_window.rs` | `PORT_IN`: switches and push-buttons (`input_value`: a held push-button inverts its switch), set into the port every frame, also while the window is hidden; `PORT_OUT`: LEDs |
| `mbank_window.rs` | The selected bank (`bank_row`) |
| `keypad_window.rs` | The window of a keypad: keycaps (`draw_key`), keys held by the mouse, locked by the right button, by the keys of the computer while focused (`imgui_key`), `key_tooltip` |
| `display7_window.rs` | The window of a seven-segment display: the panel with slanted digits (`segment_polygon`, `digit_offset`, `panel_size`), brightness with gamma (`perceived`), glow, codes (`code_text`), `digit_tooltip`; scale and *Show codes* (`DisplayLook`) |
| `label_field.rs` | The field for an address or a label with the list of matching labels (`LabelField`; `search`, `fix_case`, `with_name` without drawing), used by the disassembly, memory and breakpoints panels |
| `layout.rs` | Where the windows of a configuration are kept: one file next to it with the extension `layout` (`layout_path`; `--layout` names another), `LayoutFile`: sections `[sbc-emu][window]` (`WindowFile`: position, size and maximised state of the main window, `WindowGeometry`, the VGA scale with `VGA_SCALE` at the time, `SavedScale`, the looks of the seven-segment displays, `DisplayLook`), `[sbc-emu][options]` (`Options`: lines `<key>=<value>` from the `save_options` / `load_options` of the main window, the panels, the peripherals, the analyser and *Load program*), `[sbc-emu][analyzer]` (the text of `AnalyzerSettings`), `[sbc-emu][generator]` (the stimuli file, relative to the layout when it lies in its directory), then the INI text of Dear ImGui; `from_old_files` takes over the four files of earlier versions in `~/.config/sbc-emu/layouts/` (by the hash of the path, or the only one of the name); whether a saved position lies on a screen; which VGA scale to start with (`SavedScale::choose`) |
| `ui_test.rs` | `--ui-test`: window that checks the user interface libraries (docking, multi-viewport, a texture updated every frame); its colour pattern uses the VGA palette `sbc_core::devices::vga::rgba` |

The logic of the window lives in modules without drawing (`session`,
`controls`, `status`, `layout`) or in plain functions of the panel modules
(formatting rows, parsing input, what may be edited), so it is
unit-tested; the drawing is checked by smoke tests (`tests/main_window.rs`,
SDL's `offscreen` driver), by the test robot and by the manual checks. With
`--frames n --screenshot file.ppm` the emulator saves the picture of its last
frame (read back with `glReadPixels`), so the drawing can also be looked at
without a screen.

The panels change the machine only through `Session`: `set_registers` and
`poke` work only while paused; `poke` writes through `Bus::load` (one-byte
segment), so it records no bus events, reaches the VGA video RAM and refuses
ROM, device registers and unmapped addresses (`Bus::is_ram` tells them apart
for drawing). Breakpoints, watchpoints and pin points are added through
`Session` too, which passes the labels and the bus; so are the logic
analyser's channels (`record_pin`, `analyzer_and_machine`: the analyser
needs the machine for the levels and the cycle of now) and the pattern
generator (`start_generator`, `stop_generator`, `pin_devices`). While the
generator runs, `generator_driven(item)` gives the pins it has driven: the
port views (`PortView::mark`, `Pin::driven`) ignore clicks on them, and the
`PORT_IN` window leaves those bits as the generator set them. The windows name a pin
exactly as its device does (`Device::pin_names`), which their tests check,
so a pin point set from a window always finds its pin. Run to cursor and F9 need the
disassembly's cursor, so the main window carries them out.

The peripheral windows read their device through `Bus::devices` (by its
`ItemId`) and change it only through `Session::device_mut` (the VIA's outside
input levels). The terminal of an ACIA shares the `TerminalBuffer` with the
`TerminalLink` (`Rc<RefCell<…>>`): the window takes the bytes sent and queues
the keys typed; the ACIA receives them at the pace of its baud rate.

Dear ImGui orders the tabs of a dock node by the frame each window was first
drawn in, and of those drawn in the same frame by drawing order; it shows
the first one, unless the window with the keyboard focus is in that node
(new windows take the focus, so the last one drawn has it). The main window
therefore draws the windows in the order of their tabs (VGA before Memory,
Messages first at the bottom) and the disassembly, alone in its node, last.

#### The run loop (decision D3)

`platform::run` calls `MainWindow::frame` once per frame (VSync, about 60
per second):

1. Keyboard shortcuts are carried out first, so a step starts in the same
   frame.
2. `Session::frame` runs the emulation: in real time the cycles the `Pacer`
   owes since the last frame (the backlog is limited to 100 ms, so a slow
   frame makes the emulation slower, not jerky; slowed down, a frame may
   owe nothing, and the debugger then only looks at the pins); at maximum
   speed slices of 20,000 cycles until 10 ms of the frame are used. Both go
   through `Debugger::run`, which stops at breakpoints and writes messages;
   while paused, pending events are only turned into messages.
3. The menu, toolbar, dockspace, status bar and panels are drawn; their
   controls are carried out after drawing. The IRQ button is held while
   the mouse button is down on it.

The main window's geometry is read before the window is created and turned
into a `Placement` against the usable areas of the screens connected now
(SDL's usable display bounds), so that the window is fully visible: the
saved position only if the top left corner and the left 200 pixels of the
top edge lie on one screen, the size shrunk to fit that screen; otherwise no
position (the desktop places the window) and the size shrunk to the primary
screen; maximised if it was. `platform::run`
returns the geometry when the window closes (none if minimised), and it is
written back.

Starting a command, changing the speed or a reset while running restarts
the pacing, so the time spent paused is not caught up. The window opens
with the machine running (the author's choice); `--frames n` closes it after
n frames and prints the state, for the smoke test.

The dockspace lies in a host window covering the main viewport, between
the toolbar and the status bar, with an explicit root ID. Its default
layout (`DockLayout`) puts the messages at the bottom and leaves the centre
free. It is applied only when the layout file had no part of Dear ImGui at
start, or on *View → Reset layout*. Dear ImGui keeps no file itself
(`set_ini_filename(None)`): its INI text is loaded before the first frame
(`load_ini_settings`) and returned when the window closes
(`save_ini_settings`, `Finished::layout`), and the main window writes it
into the layout file with its own sections.

Every frame, before Dear ImGui's frame, `platform::release_lost_buttons`
asks the desktop for the real state of the mouse buttons
(`SDL_GetGlobalMouseState`, on X11 `XQueryPointer`; only on the drivers x11,
windows and cocoa): a button Dear ImGui holds but the desktop reports up is
released. Dear ImGui moves the windows it drags out of the main window
while the button is held; a release lost while the new desktop window takes
the pointer would otherwise leave the window following the mouse (author's
bug report, 2026-12-16). Whether a layout was saved cannot be told from the dock
tree: at start Dear ImGui drops a saved dockspace that holds no window
(`DockContextPruneUnusedSettingsNodes`), e.g. after its only panel was
dragged out, and "apply if the dockspace is missing" would dock the panel
again (found by the manual check UI-2; `tests/main_window.rs` repeats the
case).
Panels are created with a `WindowKey`, so their identity in the saved layout
does not depend on their titles.

Exit codes: `0` success, `1` error while running, `2` wrong command-line
arguments.

## The emulation core as a whole

The parts of `sbc-core`, from the configuration file to a running machine
under the debugger. The following sections describe each part.

```text
configuration file ---parse_config---> Config
                                         |
                    power_on: reads ROM, font, program and label files
                                         v
       BusBuilder: RAM, ROM, MBANK, RAM BANK, devices (VIA, ACIA), VGA areas
                                         |  build: checks the layout
                                         v
       MachineSetup { Machine { Cpu, Bus }, Config, Labels, programs }

every frame of the user interface (sbc-emu: Session::frame):
       Pacer: cycles owed --> Debugger::run(machine, cycles)
                                 |  per step, see below
                                 v
       windows read the state: Bus::peek, Vga::render, TerminalBuffer,
       Debugger (breakpoints, watchpoints, messages, trace, stopwatch)
```

### One step

1. **Debugger, before:** stops at a breakpoint or the run to cursor target
   if an instruction is about to be executed (`Machine::next_step`);
   remembers registers, bank and instruction bytes for the trace.
2. **Machine:** sets the CPU's IRQ input from the wired AND of the device
   outputs and the IRQ button, then `Cpu::step`: an instruction, an
   interrupt sequence, or one cycle of waiting after `WAI`/`STP`.
3. **CPU and bus:** the CPU fetches the instruction (`CpuBus::fetch`) and
   reads and writes data (`read`, `write`). The bus decodes every address by
   its table: RAM, ROM, the banked window, a device register (the device may
   react, e.g. the ACIA clears its status). A write into a VGA area also
   goes to the VGA video RAM. Unmapped accesses and ROM writes become bus
   events; data accesses go to the access log while watchpoints need it.
4. **Machine, after:** all devices advance by the step's cycles (VIA
   timers, ACIA bit times, which may request an interrupt for the next
   step); devices with watched pins advance one cycle at a time and their
   pins are compared after each one; bus events and device warnings get the
   PC and cycle count.
5. **Debugger, after:** records the trace entry, checks the access log
   against the watchpoints and the pin changes against the pin points,
   turns events into messages and stops, checks the goal of the command
   (step into, over, out).

Time is counted only in CPU cycles: devices derive their timing from them,
and the core never reads the wall clock. Real time is the user interface's
job: it asks the `Pacer` how many cycles are owed and gives them to
`Debugger::run`.

A **power cycle** is `power_on` again (everything is read anew, RAM and
video RAM start empty) followed by `Debugger::power_cycled` with the new
labels; breakpoints, watchpoints, pin points and settings stay.

A serial device can be open only once, so the old machine must close it
before the new one opens it; but if anything else fails, the old machine
should be kept. `Session::power_cycle` (sbc-emu) therefore calls `power_on`
twice when the configuration has serial devices: first with
`OfflinePorts`, which opens nothing (errors there leave the old machine
untouched), then, after the old machine was dropped, with the real ports.
If only that second call fails, the first machine is used, its ACIA on an
`OfflineLink`. Errors of a power cycle and of *Load program* become
messages through `Debugger::report_load_failure` (event `LoadFailed`,
detail `Detail::Text`), which never stops the program.

The end-to-end test `crates/sbc-core/tests/g3_machine.rs` runs this chain
on the reference machine: a test ROM built by ca65 (`tests/data/g3/`) sets
up banks, VGA4, the VIA timer and the ACIA like the BIOS, and the test
checks memory, ticks, the picture, the terminal echo and the debugger on
it.

## The bus (`sbc-core::bus`)

The bus is the 16-bit address space of the machine (specification,
sections 4.3, 6, 7.1 and 7.9).

### Building

`BusBuilder` collects the items of the address space in the order they come
from the configuration: RAM, ROM, the bank switch `MBANK`, `RAM BANK <n>`
areas, devices and VGA areas. Adding never fails and returns an `ItemId` (the position
in the order of adding). `build()` checks the whole layout and returns the
first error in that order as a `MapError` with the `ItemId`, so the
configuration can report the line. Checks:

- ROM content fills its range exactly; repeated ROM (`add_repeated_rom`, a
  6530's 1 KB) and repeated RAM (`add_repeated_ram`, its 64 bytes) are
  aligned to their size and repeat over the range.
- A `MIRROR` (`add_mirror`) does not repeat its own range or another
  mirror (`MirrorOfItself`, `MirrorOfMirror`).
- `set_name` names an item for the messages, e.g. `RAM of 6530 K002`.
- A device has a power-of-two register count, its range starts on a multiple
  of that count and its size is a multiple of it. The same holds for a VGA
  area with its size `$800`.
- Items do not share addresses. Exceptions, in either order of adding: the
  `MBANK` window may lie over RAM (the window wins); a VGA area may lie over
  RAM, the window, `RAM BANK` or ROM.
- Each VGA area at most once (`SecondVgaArea`).
- At most one `MBANK`; its mask is of the form 2^n − 1.
- A `RAM BANK <n>` needs an `MBANK`, an existing bank n and the size of the
  window.

### Decoding

```text
address --> map[address] --> region index --> regions[index]: start + kind
```

`map` has 65536 entries, so every access is one table look-up whatever the
layout. Region 0 is "unmapped". The offset into a region is
`address - start`. With incomplete decoding (a `MIRROR`, repeated RAM) a
second table `alias` gives the address an access reaches (`Bus::decode`):
a mirrored address gets the region and the alias of its target address, an
address of repeated RAM the address in its first bytes; offsets, device
registers and VGA areas use the decoded address, events and the access log
the address of the CPU. Without such items the table does not exist. The
kinds of region:

| Kind | Read | Write |
| --- | --- | --- |
| RAM | its memory | its memory |
| ROM | its content | ignored, `RomWrite` event |
| `MBANK` register | `$FF`, `UnmappedRead` event (write-only) | selects bank `value & mask` |
| `MBANK` window | selected bank | selected bank |
| `RAM BANK <n>` | bank n | bank n |
| Device | `Device::read(address & (registers − 1))` | `Device::write(...)` |
| Unmapped | `$FF`, `UnmappedRead` event | ignored, `UnmappedWrite` event |

All banks are one block of memory, bank after bank, so the window and a
`RAM BANK` mirror of the same bank are really the same bytes.

VGA areas are not regions: they do not change what is read. They are
listeners kept beside the map (`VgaPort`): a second table of 65536 entries
names the VGA area listening at each address, if any. `Bus::write` first
passes the byte to the `Vga` (offset `address & $7FF`, the areas being
aligned), then writes the region as above. A write heard by a VGA area
records no `RomWrite` or `UnmappedWrite` event, so the BIOS's font copy
through ROM (`$F000-$F7FF` read and written back) is silent.

### Other operations

| Operation | Purpose |
| --- | --- |
| `peek`, `peek_in_bank` | Read without side effects and without events, for the debugger; `peek_in_bank` shows a chosen bank in the window |
| `fetch` | Like `read`, for the instruction stream: not a data access |
| `set_access_log(on)`, `accesses()`, `clear_accesses()` | Log of the CPU's data accesses (`Access`: read or write, address, value, selected bank), kept only while the debugger has watchpoints; `peek`, `fetch` and `load` are not logged |
| `tick(cycles)` | Advances all devices |
| `tick_others(items, cycles)`, `tick_device(item, cycles)`, `device(item)` | Advance all devices but `items`, or one device; read one device (for watching its pins) |
| `irq()` | True while any device requests an interrupt (wired AND of active-low outputs) |
| `reset()` | RES line: resets devices, selects bank 0; memory and video RAM keep their content |
| `bank_window()`, `bank_count()`, `selected_bank()` | The `MBANK` window, number of banks and the selected bank, for the debugger |
| `vga()`, `vga_area_at(address)` | The VGA adapter (`None` without VGA areas) and the area listening at an address, for the VGA window and the debugger |
| `take_events()` | Returns and clears the recorded events; the machine adds PC and cycle count |

### Devices

A peripheral chip implements the `Device` trait: `name`, `register_count`,
`read` (may have side effects), `peek` (none), `write`, `as_any` and
`as_any_mut`, and optionally `tick`, `irq`, `reset`, `readable`,
`pin_names`, `pin_levels`, `input_pins`, `output_pins` and `drive_pin`. The bus
passes the register number, already reduced by the low address bits. A
register that is not `readable` (the output port) is read like an unmapped
address: `$FF` and an `UnmappedRead` event, without calling the device.

A device may report warnings (`take_warnings`, a `DeviceWarning` with a
`DeviceWarningKind` and a message), e.g. the ACIA's transmit overrun. The
machine collects them after every step together with the bus events.

`pin_names` lists the pins the debugger can watch (`PA0`-`PA7`, `PB0`-`PB7`,
the control lines, `IRQ`; `D0`-`D7` of the simple ports) and `pin_levels`
gives their levels as bits (bit n = pin n, 1 = high). The levels are those
of the chip's pins: an `IRQ` output is active low, 0 while the device
requests an interrupt. `devices::lines::PORT_PIN_NAMES` and
`port_pin_levels` give the 16 port pins the VIA, PIA and CIA share.

`input_pins` is the mask of the pins that can be driven from outside (also
those the program can switch to outputs), `output_pins` the mask of those
the device drives now (by its direction registers and modes, and the
`IRQ` outputs always). `drive_pin(pin, high)` sets the level driven from
outside on one pin, by its number, as the device's window does for a click
(e.g. `Via::set_port_a_input` for one bit, `set_control_input` for CA1):
the one way the pattern generator drives every chip. It returns false for
a pin that cannot be driven.

`Bus::devices()` lists the devices with the `ItemId` that added them and
their address range; `Bus::device_mut(item)` gives access to one. To reach
the concrete chip (e.g. for its window), downcast:
`entry.device.as_any().downcast_ref::<Via>()`.

### Loading programs

`Bus::load(segments, bank)` writes program segments into RAM as if `bank`
were selected, without changing the bank register and without recording
events. It checks everything first: a segment touching ROM, a device, the
`MBANK` register or an unmapped address rejects the whole program
(`LoadError`). The bank must be given exactly when the machine has `MBANK`.
`RAM BANK` areas keep showing their own bank. A byte in a VGA area reaches
the VGA video RAM too; the checks look only at the memory under the area,
so a segment in `VGA_FONT` over ROM is rejected.

## The CPU (`sbc-core::cpu`)

Specification, section 5.

### Interface

| Item | Purpose |
| --- | --- |
| `Cpu::new(kind)` | Power-on state: registers zero, interrupts disabled |
| `reset(bus)` | Reset sequence: PC from `$FFFC`, I set, S − 3; 7 cycles |
| `step(bus)` | Serves a pending NMI or IRQ, or executes one instruction; returns a `Step` |
| `next_step(irq_line)` | What `step` will do (`NextStep`: `Instruction`, `Interrupt(kind)` or `Halted(halt)`) if the IRQ input has that level; `step` itself decides by it, so the prediction cannot differ |
| `set_irq(level)`, `set_nmi(level)` | Interrupt inputs; IRQ is level-triggered, NMI edge-triggered |
| `registers()`, `set_registers()` | A, X, Y, S, P, PC for the debugger |
| `cycles()` | Cycles since power-on |

`Step` is one of: `Instruction` (address, opcode, cycles), `Interrupt`
(kind, 7 cycles), `InvalidOpcode` (nothing executed, PC still on the
opcode) or `Halted` (65C02 after `WAI` or `STP`: one cycle passes, so the
machine can keep the peripherals running). `halt()` tells whether the CPU
is halted.

`CpuKind` selects the CPU: `Nmos6502` or `Wdc65c02`.

The CPU reaches memory only through the `CpuBus` trait (`read`, `write`,
`fetch`). Opcodes and operand bytes, also an immediate operand, are read by
`fetch`, data by `read`; `fetch` defaults to `read`, the machine's `Bus` tells
them apart for the watchpoints. `FlatMemory` (64 KiB of plain RAM)
implements the trait for tests.

### Instruction tables

`cpu/opcodes.rs` holds one table of 256 entries per CPU. An entry gives the
mnemonic, the addressing mode, the base cycle count and whether a page
crossing of an indexed access adds a cycle. Undocumented and reserved
opcodes have no entry, which is how they are detected. The disassembler
(step 12) will use the same tables.

The NMOS 6502 table has 151 opcodes. The 65C02 table is built from it plus
a list of 66 changes: 61 new opcodes (212 in total) and new cycle counts for
`JMP ($nnnn)` and the shifts and rotations with `$nnnn,X`.

### Execution

`cpu/execute.rs` computes the effective address for the addressing mode,
then performs the operation. Cycles are the base count plus the page
crossing penalty and, for branches, 1 when taken and 1 more when the target
is on another page.

Details that follow the real chip:

- `JMP ($xxFF)` takes the high byte from `$xx00` (NMOS bug; fixed on the
  65C02).
- `JSR` reads the high byte of the target after pushing the return address.
- Decimal mode of the NMOS 6502 for all inputs, including invalid BCD:
  `ADC` takes Z from the binary sum and N, V from the intermediate result;
  `SBC` keeps all flags of the binary subtraction (Bruce Clark, "Decimal
  Mode", 6502.org).
- Decimal mode of the 65C02: one more cycle for `ADC` and `SBC`; N and Z
  from the decimal result.
- The 65C02 clears decimal mode on reset, interrupts and `BRK`; `BIT #imm`
  changes only Z.
- `CLI`, `SEI` and `PLP` change the interrupt mask one instruction late.
- `WAI` halts until an interrupt is requested; with a masked IRQ the CPU
  continues with the next instruction. `STP` halts until reset.
- P has no B bit: `PHP` and `BRK` push it as 1, interrupts as 0; the unused
  bit 5 always reads as 1.

Not emulated: dummy bus accesses inside instructions (e.g. the double write
of read-modify-write instructions), and the interrupt delay after a taken
branch that does not cross a page.

### Tests of the CPU

| Test | Where | What |
| --- | --- | --- |
| Unit tests | `cpu/tests.rs` | Reset, interrupts, cycle counts, decimal examples, special cases |
| Klaus Dormann's functional tests | `tests/klaus_functional.rs` | Programs testing every documented instruction: the 6502 test on both CPUs, the 65C02 extended opcodes test on the 65C02. Binaries, listings and notes in `tests/data/klaus2m5/` (GPL-3.0) |
| SingleStepTests | `tests/single_step.rs` | 10,000 random cases per documented opcode (151 for the 6502, 210 for the 65C02 without `WAI` and `STP`): registers, memory and cycle count after one instruction. Data downloaded to `test-data/` by `scripts/fetch-test-data.sh` (MIT), pinned to one commit |

## The machine (`sbc-core::machine`)

Specification, sections 7.1 and 8.

### Machine

`Machine` owns the CPU and the bus and wires them together.

| Item | Purpose |
| --- | --- |
| `Machine::new(kind, bus)` | Power-on: the bus must already hold ROM and programs, because the reset reads the reset vector |
| `step()` | One CPU step, then all devices advance by its cycles |
| `next_step()` | What `step()` will do, with the IRQ input as `step()` will set it |
| `run(budget)` | Steps until at least `budget` cycles passed (the last instruction may run over) or an invalid opcode stops it (`StopReason`) |
| `reset()` | RES line: devices and bank switch, then the CPU; memory kept |
| `trigger_nmi()` | NMI button: one edge |
| `set_irq_button(pressed)` | IRQ button |
| `take_events()` | Bus events and device warnings as `MachineEvent`s (`EventKind::Bus` or `EventKind::Device`) with the instruction address and the cycle count |
| `set_pin_watches(&[(item, mask)])` | Watch the pins `mask` of these devices (replaces the earlier watches; a device watched already keeps its last levels) |
| `sync_pins()`, `poll_pins()` | Take the levels of now as the last look (when the program starts again: changes made while paused do not count); record changes since the last look as made from outside |
| `take_pin_edges()` | The recorded `PinEdge`s (device, pin, new level, cycle, `origin`: machine, outside or generator), oldest first |
| `set_generator`, `generator`, `start_generator`, `stop_generator` | The pattern generator (section *The pattern generator*) |

**Watched pins.** Without watches `step()` advances all devices by the
step's cycles at once, as before. With watches it first compares the
watched pins (changes made by the instruction's register accesses, at the
cycle the instruction started), advances the other devices at once and the
watched ones one cycle at a time, comparing their pins after every cycle;
so a pulse of one cycle (CA2 in pulse mode) gives two edges, and only the
watched devices cost more time. Measured on the development machine (a
loop of `NOP`s, one VIA): about 15 ns per cycle without watches, 28 ns with
a watched VIA pin; the comparison walks only the changed bits. The pin
points and the logic analyser share the watching. The cost depends on the
program: a loop of short instructions (`INX`, `LDA zp`, `BRA`) with the VIA
timer running took 18 ns per cycle without watches and 34 ns with a
recorded VIA pin.

Before every step the CPU's IRQ input is set from the wired AND of all
device IRQ outputs and the IRQ button (`irq_active()`). Devices are
advanced after the instruction, by its cycle count; a CPU halted by `WAI` or
`STP` lets one cycle pass per step, so timers keep running.

### Timing

Both helpers take "now" as a `Duration` from any fixed origin, so their
tests use simulated time.

`Pacer` keeps the emulation in real time. It remembers a starting point
(time, cycle count); at any moment the machine should have reached
`start cycles + elapsed time × clock`. `cycles_owed(now, cycles)` returns the
difference, zero when the machine is ahead; `time_ahead` tells how long to
wait then. A run that went over by part of an instruction is simply owed
less next time. If the machine falls behind by more than 100 ms
(`DEFAULT_MAX_LAG`), the backlog is dropped: a slow computer makes the
emulation slower, not jerky. `restart` starts afresh after a pause or after
running at maximum speed. `set_slowdown` makes the clock run 10×, 100×, …
slower than real time: the cycles owed are those of the slower clock
(computed from nanoseconds, so a frame may owe less than a cycle and the
fractions add up), and the wait while ahead is as many times longer; the
backlog limit stays in the time of the machine.

`SpeedMeter` records (time, cycles) samples and reports the effective clock
frequency over a window (a second; `set_window` makes it longer), and the
percentage of the configured clock, for the status bar.

## Peripheral chips (`sbc-core::devices`)

Each chip contains only its logic; windows and the operating system are
elsewhere. The configuration creates chips through `DeviceKind`; the VGA
areas are `MapItem::Vga` items instead, as VGA4 is not a chip with
registers.

### 6520 PIA (`devices/pia/`)

Specification, section 7.2: the programming model shared by the 6520, the
MC6821 and the W65C21 (no data sheet of them is in the author's projects;
the model is the well-known one). Each port is a `Port` with its output
register, DDR, control register bits 5-0, the two flags, the outside levels
of its pins and control lines, and the C2 strobe state. A flag is set by an
active edge whatever the interrupt enable; enabling the interrupt later
requests it at once. A C2 strobe in pulse mode lasts until the next `tick`,
like the pulse outputs of the VIA.

### 6530 RRIOT (`devices/riot6530/`)

Specification, section 7.5. `Riot6530` is only the I/O part (16 registers):
the ports with their DDRs and outside levels, the chip selects (bits of
port B that read high and cannot be driven), the timer (`count`, `divider`,
`until`: cycles to the next decrement, `timed_out`: one per cycle after
passing zero, `flag`, `enabled`) and where PB7 goes (`InterruptLine`).
`irq()` / `nmi()` are the level of the PB7 wire (low by the interrupt or by
the program). The ROM and the RAM of the chip are bus memory: the
configuration adds them as repeated ROM and RAM named after the chip
(`MapItem::Riot6530` with a `RiotPart`). `Device::nmi` and `Bus::nmi` give
the NMI input; the machine passes changes to the CPU before each step
(`update_nmi`), and the NMI button does nothing while a device holds it.

### 6526 CIA (`devices/cia/`)

Specification, section 7.4, as the MOS 6526 behaves (no data sheet is in
the author's projects). Two `Timer`s (counter, latch, control, output
level and pulse), the `Tod` clock (BCD time, alarm, running, the latch of a
read in progress, a cycle divider of `CLOCK / 10`), the serial port (the
shift register, bits to go, a byte waiting in SDR, the half of a bit), the
interrupt flags and mask, and the lines CNT, SP, FLAG (outside levels) and
PC. Per cycle (`tick`): pulses end, timer A counts (the clock, unless it
counts CNT), its underflow sets the flag, clocks timer B (in its timer A
modes) and the serial port (shifting out: one half bit per underflow),
timer B counts the clock, and the TOD divider runs. CNT edges from outside
reach the timers and the serial port at once.

Choices that may differ from the chip: a timer counts from the cycle after
it is started (the chip two cycles later); the TOD runs from power-on.

### 6522 VIA (`devices/via/`)

Specification, section 7.3; the reference is the WDC W65C22 data sheet
(the G3 board has no VIA chip: its VIA will be part of the FPGA design).

| Part | State |
| --- | --- |
| Ports A, B, data direction registers | Done. Output pins show the output register, input pins the level set from outside (`set_port_a_input`, `set_port_b_input`; default `$FF`). `port_a_pins`, `port_b_pins`, `port_*_outputs` give the view for the window. |
| Timer 1 | Done: one-shot and free-run; PB7 output (ACR bit 7) drives PB7 regardless of DDRB. |
| Timer 2 | Done: one-shot, and counting falling edges of PB6 (as input). |
| IFR, IER, IRQ | Done. |
| CA1, CA2, CB1, CB2 | Done. Driven from outside by `set_control_input`; `control_line` gives direction and level. Edges take effect at once: interrupt flag, latching, end of a handshake, shift clock. |
| Handshakes | Done: CA2 handshake and pulse output on reading or writing register 1, CB2 on writing register 0; manual low/high outputs. Register 15 has no handshake. |
| Flag clearing | Done: reading or writing ORA (register 1) clears the CA1 flag and the CA2 flag (not in independent mode), ORB likewise CB1/CB2; reading or writing SR clears the SR flag. |
| Input latching | Done (ACR bits 0, 1): the pins are latched at the active CA1/CB1 edge; port B only its inputs. As the W65C22 data sheet says, the input register is transparent again after it was read. |
| Shift register | Done, all 8 modes: the VIA's own clock (timer 2: CB1 changes every N + 2 cycles, N = timer 2 latch low byte; system clock: every cycle) or CB1 from outside. Data goes out on CB2 at the falling CB1 edge (bit 7 first, rotated into bit 0), comes in at the rising edge into bit 0. After 8 bits the flag is set and the own clock stops (not in free-run mode `100`); with the outside clock counting goes on. |

Timer model, per CPU cycle (`tick`):

- Timer 1 counts down; the step from `$0000` to `$FFFF` is the time-out: the
  flag is set (free-run always, one-shot once after each start), PB7 toggles
  (free-run) or goes high (one-shot), and in the next cycle the counter is
  reloaded from the latch. A free-running period is therefore N + 2
  cycles, as on the real chip; the BIOS relies on it
  (`CPU_FREQ / 100 - 2`).
- Timer 2 counts down without reloading; its time-out sets the flag once
  after each start.
- Reading the low counter byte clears the timer's flag; writing the high
  counter byte starts the timer and clears the flag; writing `T1L-H` clears
  the timer 1 flag.

The CPU's register access takes effect before the cycles of its
instruction are counted, so a value read from a counter can differ from the
real chip by a few cycles; periods are exact. RES clears all registers
except the timer counters and latches and the shift register.

Simplifications (the data sheet leaves them open): while the shift
register is enabled, CB1 and CB2 belong to it, so their PCR functions
(interrupts, handshake, port B latching) are off; the clock the VIA makes on
CB1 sets no CB1 flag; in the timer 2 shift modes timer 2 itself keeps
counting as in one-shot mode; the first shift clock edge comes half a
period after the access to SR (the data sheet shows a delay of about one
or two cycles more).

`via_timer.rs` runs the BIOS's timer set-up on the whole machine and checks
101 interrupts spaced 61,250 ± 3 cycles (the ± comes from the 3-cycle wait
loop).

### 6551 ACIA (`devices/acia/`)

Specification, section 7.6.

The ACIA reaches the outside world only through a `SerialLink`
(`send`, `receive` without blocking, `configure`, `take_error`). The
configuration connects it to a `TerminalLink` (no device given) or to the
link `SerialPorts::open` returns for the device (`PortLink` of the host
crate).

| Part | Model |
| --- | --- |
| Line settings | From the control register: `LineSettings` (baud rate, data bits, stop bits; parity always none, the W65C51N has none). Selection `0000` is the generator at divisor 1, 115200 baud. On a change the link is told (`configure`); a link that cannot follow returns a message, which becomes an `AciaUnsupportedSettings` warning. |
| Commands not allowed | A write to the command register is checked by `command_problems` (WDC data sheet pp. 13-14): bits 2-3 = `01` (transmitter interrupt, "Do not use"; not emulated), echo (bit 4) with bits 2-3 not `00`, parity (bit 5); each is an `AciaCommandNotAllowed` warning. |
| Link errors | After every tick the ACIA asks the link for an error (`take_error`); one becomes a `SerialDeviceError` warning. |
| Frame time | `BaudRate::cycles_for_half_bits`: the 6551 generator runs at 1.8432 MHz / 16 / divisor; frame bits × divisor × CPU clock / 115200, rounded up. 19200 baud 8N1 at 6.125 MHz: 3191 cycles. The CPU clock is the configured `CLOCK`, or 1 MHz without it. |
| Transmitter | A written byte goes to the link at once (masked to the data bits); the transmitter stays busy for one frame time. A write while busy is an `AciaTransmitOverrun` warning; the byte is still sent. The status bit TDRE always reads 1 (W65C51N). |
| Receiver | While DTR is on, the link is asked for a byte (when idle, every quarter frame); the byte is complete one frame time later. RDRF set; if it was already set, the overrun bit is set and the new byte lost. The receiver interrupt sets the IRQ status bit, cleared by reading the status. |
| Resets | Programmed reset (write to the status register): command bits 0-4 and overrun cleared. RES: command and control registers zero. |

The terminal is a `TerminalLink` sharing a `TerminalBuffer` (bytes the ACIA
sent, keys typed) through `Rc<RefCell<…>>` with the future window; reach it
from the ACIA with `acia.link().as_any().downcast_ref::<TerminalLink>()`.

### VGA4 (`devices/vga/`)

Specification, section 7.9.

`Vga` holds the four 2 KiB areas of video RAM (`VgaArea`: `Text`,
`Foreground`, `Background`, `Font`) with their power-on content (text
`$00`, foreground `$FF`, background `$00`, font `$00`). The bus writes them
(`Vga::write`); a font file replaces the font at power-on
(`BusBuilder::add_vga_area` with content).

| Item | Purpose |
| --- | --- |
| `area(area)`, `set_area(area, content)` | Read or replace a whole area |
| `pixel(x, y)` | Colour byte `BBGGGRRR` of one pixel of the 320 × 240 picture |
| `render(frame)` | The whole picture as RGBA, 4 bytes per pixel, row by row; for the VGA window texture |
| `rgba(color)` | Colour byte to RGBA; levels spread evenly (red and green 0–7, blue 0–3, scaled to 0–255); `render` uses a table made from it at compile time |

The picture follows the hardware (`~/src/VGA4`, `vga4-top.v`): cell
`row × 40 + column` of the text and colour areas; font byte
`code × 8 + pixel row`; bit 7 is the leftmost pixel; a set bit shows the
foreground colour, a clear bit the background colour. Bytes `$4B0-$7FF` of
the text and colour areas are stored but not shown.

`tests/vga.rs` builds the reference machine from a configuration, runs the
BIOS's font copy loop (`cpy_2k_mem($F0, $F0)`) and writes characters and
colours with the CPU, then checks the video RAM, the absence of ROM write
events and the picture pixel by pixel.

## The debugger core (`sbc-core::debugger`)

Specification, section 9. The core contains the logic only; the panels
come in step 17.

### Execution control

`Debugger` carries out one `Command` at a time: `Run`, `StepInto`,
`StepOver`, `StepOut` or `RunTo { address, bank }`. `start(command,
machine)` records the goal from the machine's state; `run(machine, budget)`
executes steps until the budget of cycles is used or the command stops, and
returns a `RunReport` (cycles, `Stop`). The user interface calls `run` every
frame with the cycles the `Pacer` allows, so a long step over takes several
frames; `pause()` abandons the command. A stop pauses the debugger. `Stop`
is `Done` (the goal was reached), `Breakpoint`, `InvalidOpcode`,
`CpuStopped` (a step cannot complete after `STP`), `Watchpoint`, `Pin`,
`Capture` (the logic analyser's capture is complete) or `Event`.

Around every step `run` also records the trace entry, checks the
watchpoints against the bus's access log, gives the accesses and the pin
changes to the logic analyser and turns the machine's events and the step
itself (invalid opcode, `STP`, `BRK`) into messages. When several stops
come from one step, the invalid opcode wins, then a watchpoint, then a pin
point, then the analyser's capture, then an event, then the goal. A step
without logged accesses and without pin changes skips all of this, so
neither costs time while unused.

Before each step the debugger asks `Machine::next_step()`: breakpoints and
the run to cursor target count only when an instruction is about to be
executed, not when an interrupt is served first or the CPU waits.

| Command | Goal |
| --- | --- |
| Run | none: until a breakpoint or a pause |
| Step into | the first `Instruction` or `Interrupt` step (`Halted` steps of `WAI` do not count) |
| Step over `JSR` / `BRK` | after an instruction, PC = address behind the call (+3 / +2) at the starting level |
| Step over another instruction | the instruction at the starting PC executed at the starting level (an interrupt coming first runs as a whole) |
| Step out | an `RTS` or `RTI` at the starting stack that is not matched by a `JSR`, `BRK` or interrupt seen meanwhile |
| Run to cursor | the address (and bank) is about to be executed |

A *level* (`Frame`) is the stack pointer plus, when the stack page lies in
the `MBANK` window, the selected bank: then each bank has its own stack
(one process per bank), and code of another process at the same address
and stack pointer is not taken for the stepped one. Step out counts the open
calls and interrupts per stack for the same reason. A command remembers the
instruction and level it started at (`resume`): until that instruction has
executed, a breakpoint or the run to cursor target there does not stop the
command, even when an interrupt returns to it first.

### Breakpoints

`Breakpoints` keeps the list in the order of adding; each breakpoint has a
`BreakpointId`, the `Location` as entered, an optional bank, the enabled
flag and the resolved address. `add` checks the label, the bank (the machine
has `MBANK`, the bank exists, the address lies in the window) and
duplicates. `resolve(labels)` finds the addresses of label breakpoints again
after a power cycle and returns those whose label is gone; they stay listed
but never stop. `hit(address, bus)` finds the first enabled breakpoint that
stops there with the current bank.

### Addresses entered by the user

`parse_location` reads `$8400`, `%1000`, `33792` (as in the configuration),
or a label with an optional offset (`_CH_PTR+1`). `Location::resolve`
gives the address with the current labels.

### Watchpoints

`Watchpoints` works like `Breakpoints`, with a range (`start` and an
optional `end`, both `Location`s) and a `WatchKind` (`Read`, `Write`,
`Access`). While any watchpoint is active, `run` turns on the bus's access
log; after each step it looks for the first logged access a watchpoint
waits for (`hit`, with the bank at the time of the access) and stops with
the access. Instruction fetches are not logged, so a read watchpoint over
code does not fire when the code runs.

### Pin points

`PinPoints` (`debugger/pins.rs`) keeps `PinPoint`s: the device's `ItemId`,
the device for people (`6522 VIA ($8000-$80FF)`), the pin by name, the
`Edge` (`Rising`, `Falling`, `Any`), the enabled flag and the position of
the pin in `Device::pin_names` (`None` when lost). `add` on a pin with a
point already changes its edge and enables it; `at(item, pin)` finds the
point of a window's pin; `watches()` gives the machine the mask per device;
`hit(edge)` finds the first enabled point a `PinEdge` triggers.

`run` gives the machine the watches of the enabled points (together with
those of the logic analyser) before it steps.
When a command starts, it syncs the levels (changes made while paused do
not stop); otherwise it polls them, so a change made from outside between
two frames (a switch in a window) stops before the next instruction
(`Stop::Pin` with `outside`). After each step the edges of the step are
checked: the program stops after the instruction during which the pin
changed. `power_cycled` resolves the points again: a point whose device
(type and range) or pin is gone stays listed, does not stop, and is
returned in `Lost::pins`.

### Events and messages

`Event` lists the automatic stops and warnings of the specification
(section 9.3); `EventSettings` holds for each whether it writes a message
and whether it stops (the invalid opcode always does both). Bus events
(unmapped read or write, ROM write) and device warnings come from
`Machine::take_events`; the device warning's text is prefixed by the
device's name and range. `Messages` keeps the last 1000 `Message`s
(event, PC, first and last cycle, count, `Detail`); a message equal in
event, PC and details to one of the last eight is counted there instead,
and so is an access next to the addresses of that message, which grow by it
(`Detail::including`, `AddressRange::including`).
`collect_events` turns events that happened outside `run` into messages.
The pattern generator's events (`EventKind::Generator`) become
`GeneratorBreak`, `GeneratorError` and `GeneratorDrivesOutput`, with the
file and line in the text.

### Trace and stopwatch

`Trace` keeps the last 1000 `TraceEntry`s: cycle, registers and selected
bank before the step, and either the instruction bytes (read before the
step, so self-modifying code shows what was executed) or the interrupt
kind; `instruction(cpu)` disassembles an entry. Waiting after `WAI` is not
traced. `Stopwatch` counts cycles from its reset; `Stopwatch::micros`
converts cycles at a clock.

`power_cycled(labels, machine)` is called with the new labels and machine
after a power cycle: it pauses, resolves breakpoints, watchpoints and pin
points again (returning those lost), empties the trace, starts the
stopwatch at 0 and the logic analyser's new recording.

### Logic analyser

Specification, section 9.6. `Analyzer` (`debugger/analyzer/`) belongs to
the `Debugger` (`analyzer()`, `analyzer_mut()`); it records what the
debugger gives it, so it records only while the program runs, and the
recorded time is the machine's cycles.

| Item | Purpose |
| --- | --- |
| `DevicePin` | A pin chosen by the user (`find(bus, item, "PA0")`): item, device for people, pin name, position (`None` while lost); found again by its names after a power cycle, like a pin point |
| `RegisterDevice` | A device whose register accesses are recorded: item, device for people, range (`None` while lost) |
| `add_channel`, `remove_channel`, `add_register_device`, `remove_register_device`, `set_capacity` | What is recorded; every change starts a new recording |
| `Trigger` | `Condition` (`Pins { edge, pattern }` or `Access { address, kind, value }`), `after` (cycles), `stop` |
| `set_trigger`, `arm`, `disarm`, `restart` | The trigger and the `State`: `Recording`, `Armed`, `Triggered { at, end }`, `Complete(Capture)` |
| `Recording` | Channels and devices recorded, `start` with the `initial_levels`, `entries` (oldest first), `end`, `trigger` |
| `Entry` | 16 bytes: `cycle`, `pc`, `What` (`Pin { channel, high, cause }`, `Read`, `Write`); `Cause`: `Program` (an access of the instruction, at its first cycle), `Device` (a timer, a pulse), `Outside` (a window, RES) |
| `write_vcd(recording, clock_hz, out)` | The export (`debugger/analyzer/vcd.rs`) |

**Flow.** `Debugger::run` merges `Analyzer::watches()` (the channels, and
while armed the pins of the trigger) with the pin points' watches for the
machine and turns on the access log when `wants_accesses()` (devices with
recorded registers, or an armed access trigger). After each step it gives
the analyser the logged accesses (`record_accesses`, with the cycle at which
the step began and the PC) and the machine's `PinEdge`s (`record_pins`);
`Cause` is `Program` when an edge has the step's first cycle (the machine
compares the pins right after the instruction), `Device` for the later
cycles. `collect_events`, called by `run` and by the user interface every
frame while paused, calls `poll`: the analyser compares the pins of its
devices with the levels it saw last and records the differences as
`Outside` at the current cycle. So changes made while paused, and by the
RES line (which the machine itself does not report), are recorded too.
The analyser keeps the levels of all pins of its devices, ignores an edge
that does not change them (the machine and `poll` can see the same change)
and applies the edges of one cycle together before checking the trigger.

**Ring buffer.** `Recording` is a `VecDeque<Entry>` of at most `capacity`
entries (default `DEFAULT_CAPACITY`, 1 M = 16 MB; it grows only as far as
used). A full buffer drops its oldest entry and moves `start` to it,
applying a dropped pin change to `initial_levels`, so the levels at `start`
are always known. After the trigger it never drops the trigger or anything
later: when it would have to, the capture is complete with `full`.

**Trigger.** `arm` remembers whether the pattern holds now, so a pattern
fires only when it becomes true. A pin condition fires on its edge if the
pattern holds after the changes of that cycle, a pattern alone when it
becomes true, an access condition on the first matching logged access. The
analyser is then `Triggered { at, end = at + after }`; `advance(now)`,
called after every step while `awaits_time()`, completes the capture once
`now >= end`, and the debugger takes the `Capture` (`take_capture`) and
stops with `Stop::Capture` if the trigger's `stop` is set. While complete,
nothing is watched or recorded until `arm` (a new recording) or `restart`.
A capture completed while paused (a click in a window) does not stop the
next run.

**VCD.** `write_vcd` writes the scope `sbc` with one scope per device
(`6522_VIA_8000`), a 1-bit wire per channel named by its pin and, with a
trigger, a wire `trigger` (low before it, high from it on). `$timescale 1 ns`;
time 0 is `start`, the times are rounded from the cycles at the clock
(163.27 ns a cycle at 6.125 MHz), a `$comment` names the clock, the cycles
and the trigger. Register accesses are not exported.

The window of the user interface (`sbc-emu`: `analyzer_view`,
`analyzer_settings`, `analyzer_window`) reads the `Recording` every frame and
changes the analyser only through `Session` (`record_pin`,
`analyzer_and_machine`).

### Disassembler

`disassemble(kind, address, read)` decodes one `Instruction` from a reader
function (normally `Bus::peek`, which has no side effects); `text(labels)`
writes it in ca65 syntax with labels instead of operand addresses;
`target()` is the address the operand names (also for indexed and indirect
modes, and branch targets). `disassemble_from` decodes a sequence,
`disassemble_around` the code around the PC: it guesses where earlier
instructions start by trying start addresses up to three bytes per line
back and taking the farthest one that decodes exactly onto the PC without
an unknown opcode.

`tests/disassembler.rs` checks every opcode of both CPUs against ca65: the
test data (`tests/data/disasm/`) are sources written as the disassembler
shows each instruction, assembled by ca65; disassembling the binaries must
give the source lines again.

## The pattern generator (`sbc-core::generator`)

Specification, section 9.7; the format: `docs/stimuli.md`.

**Loading.** `Generator::load(path, files, bus, clock_hz)` (or `from_text`
with the text of the first file) reads the first file and every file it
names in `$stimulate` (relative to the first file's directory, each once),
parses them (`formats::stimuli`) and binds them to the machine: `$device`
lines choose the device of the lines below them (or the only device with
pins), names become pin numbers or the eight pins of a port, values are
checked (0 or 1 for a pin, at most `$FF` for a port), targets must be in
`Device::input_pins`, delays become cycles at the clock, and each `$repeat`
learns its `$endrep`. All errors come back as `LoadError`s (file, line,
message). The result holds per file a list of bound commands (`Op`), and
the devices (`items`) the files drive or watch.

**Running.** `start(cycle)` starts the first file as a process (a place in
its file, its open repeats, its state: ready, sleeping until a cycle,
waiting for a pin, done); `stop()` ends all. `run(cycle, bus)` does
nothing unless a process is due (`wake`) or waits for a pin; otherwise each
waiting process compares its pin with the level seen last (`rise`, `fall`,
`change`) or looks at the level (`high`, `low`), and each ready process
carries out its commands until a delay, a wait, `$quit` or its end; a
process started by `$stimulate` runs in the same call. An assignment reads
the present levels (`Device::pin_levels`) for `|=`, `&=`, `^=` and `*`, and
calls `Device::drive_pin` for each pin; a pin in `output_pins` driven to the
other level gives a `DrivesOutput` event. More than `MAX_COMMANDS_AT_ONCE`
commands in one call end the process with an error; at most
`MAX_PROCESSES` run. `processes(bus)` describes the running files and
`driven()` the pins driven since the start, for the user interface.

**Configuration.** `STIMULI <file>` (`Config::stimuli`) is loaded by
`power_on` after the machine is built and started at once; its mistakes
are a `ConfigError` at the line of the item.

**In the machine.** `Machine::set_generator`, `start_generator`,
`stop_generator`. While the generator runs, `step()` lets it act at the
cycle the step begins (before the CPU), then advances the devices of the
pin watches and of the generator one cycle at a time (`exact_items`),
letting the generator act after the instruction's changes and after every
cycle. The pins it changed are found by `check_pins` with
`Origin::Generator`, so pin points and the logic analyser see them as the
generator's (`Cause::Generator`). Its events are collected with the bus
events after every step. While it does not run, nothing changes in the
machine's loop.

## Keypads (`sbc-core::keypad`)

Specification, section 7.10. `config/keypad.rs` parses the `KEYPAD` item
(`KeypadConfig`: size, `LineSelect`, column pins and level, `KeyLabel`s,
layout, `ExtraKey`s, ghosting, bounce in µs); the configuration parser joins
lines ending with `\` first; `config/words.rs` holds what `KEYPAD` and
`DISPLAY7` share (quoted words, pin ranges, levels, `line_select` for
`HIGH|LOW|DECODER <first>[-<last>]`). `power_on` binds every keypad
(`keypad::bind`: devices by address, pin names to numbers through
`wiring::bind_pins` and `bind_selection`, the columns must
be in `Device::input_pins` and in no other keypad, the bounce in cycles) and
adds it to the machine (`Machine::add_keypad`).

`Keypad::update(now, bus)` lets bouncing contacts chatter, finds the active
rows (`active_rows`: `wiring::Selection::selected`, the levels of the row
pins or the decoder's number),
the active columns (without ghosting the columns of closed keys in active
rows; with ghosting what is connected to an active row through closed keys
and floating rows) and drives the changed column pins. The machine calls it
after a step only when `wants_update`: the program wrote to the device of
the rows since (`Bus::device_writes`, a count per device) or a contact
bounces; then `check_pins` records the changes with `Origin::Keypad`.
`Machine::press_key` and `hold_extra` change the keys from the window. The
column pins are passed to the generator (`Generator::run(…, owned)`), which
reports driving one (`GeneratorEventKind::DrivesKeypad`).

In the user interface `keypad_window.rs` draws the keycaps and collects the
keys held (mouse, locked by the right button, keys of the computer while
focused, `imgui_key`); `Session::press_key`, `hold_extra` (RES resets, NMI
gives an edge, IRQ holds the input together with the toolbar's button) and
`pin_owners` (the generator and the keypads, for the port views and the
`PORT_IN` window) connect it.

## Seven-segment displays (`sbc-core::display7`)

Specification, section 7.11. `config/display7.rs` parses the `DISPLAY7`
item (`Display7Config`: digits, segment pins and level, `LineSelect` of the
digits or none, groups, `DisplayColor`); `power_on` binds it
(`display7::bind`, through `wiring`; the persistence of 20 ms in cycles) and
adds it to the machine (`Machine::add_display`), which lets it look at its
pins at once, at reset and after a step when `wants_update` (the program
wrote to the device of the segments or of the digits: `Bus::device_writes`).

`Display7::update(now, bus)` reads the selected digits and the lit segments
(logical, bit 0 = a) and starts a `Span` when they changed; the spans older
than the persistence time are dropped, so a display keeps at most what the
program changed in the last 20 ms. `picture(now)` adds up, per digit and
segment, the cycles lit in the last 20 ms (or since power-on) into
`DigitView`s: brightness (share × digits, at most 1), the share selected,
the code shown longest. Nothing changes while the machine stands, so the
picture stays.

In the user interface `display7_window.rs` draws the panel
(`segment_polygon`: slanted hexagons; `perceived`: gamma 2.2; the glow a
larger, transparent polygon), the codes and the tooltip (`digit_tooltip`);
its scale and *Show codes* (`DisplayLook`) are saved in the window section
of the layout file.

## File formats (`sbc-core::formats`)

The functions work on the bytes or text of a file; reading the file and
naming it in messages is the caller's job (the configuration, step 8).

| Function | Format | Result |
| --- | --- | --- |
| `rom_content(file, offset, size)` | Binary ROM image, used from `offset` | The content, which must fill the ROM range exactly |
| `parse_com(file)` | Atari binary file: `$FFFF`, then segments (start, end, data); `$FFFF` may repeat before a segment | `Vec<Segment>`; the run address `$02E0` is plain data |
| `parse_labels(text)` | `ld65 -Ln`: lines `al 008400 .name` | `LabelFile`: the `Labels` (names by address and addresses by name; `__` symbols skipped) and `LabelWarning`s for values above `$FFFF` (constants such as `CPU_FREQ`), which are left out |
| `parse_font(file)` | 2048 bytes: 256 characters × 8 rows | The font |
| `parse_stimuli(text)` | Stimuli files of the pattern generator (`docs/stimuli.md`): one command per line | `Stimuli` (lines with their text, `StimCommand` and comment); all errors by line; `$repeat` / `$endrep` paired. `parse_line` reads one line, `StimCommand::to_text` writes one |

Every error names the problem precisely (offsets in the file, line numbers
in label files). Test data built by ca65/ld65 are in
`crates/sbc-core/tests/data/formats/`, with `build.sh` to rebuild them.

## Configuration (`sbc-core::config`)

Specification, sections 3, 4 and 12; user manual, section 2.

### Parsing

`parse_config(text, file)` reads the configuration line by line. A comment
(`;` outside double quotes) is cut off first. A line starting with a number
is an address item, otherwise a keyword. A small cursor reads each line
character by character: numbers (`$`, `%`, decimal) end at a space or a
`-`, so ranges may be written with or without spaces around the `-`, while
paths (any run of non-space characters, or quoted) may contain `-`.
Relative paths are resolved against the directory of the configuration
file; `ConfigPath` keeps the written form for messages.

The result is a `Config`: CPU, clock, VGA scale, and the lists of labels,
loads and address items (`MapItem`), each `Located` with its line number.
The VGA areas are `MapItem::Vga` with the `VgaArea` and, for `VGA_FONT`,
the optional font file.
Types of later plan steps are recognised and reported as not implemented
yet, with the step that brings them.

`parse_item(text, file)` reads one item alone (a `ParsedItem`), with the
same code; what only the whole file can tell (overlaps, a part of a 6530
given twice) is left to `power_on`.

### Editing the file (configuration window)

A form writes a whole item; `set_item_lines` writes one of several lines
(a `KEYPAD`), with its comment on the first.

`config::document::ConfigDocument` holds the lines of the file and its
items (an item with its continuation lines; `ItemKind` after its first
word). Items keep their number (`ItemId`) while the document changes, so
the window can keep a selection and map the line of an error back to an
item (`item_at_line`). The text is rendered from the original lines:

- an unchanged item keeps its lines; a changed one is written as given
  (`set_item`: one line, its comment where its `;` was; `set_lines`: the
  lines of a `KEYPAD` as typed);
- a removed item goes with its lines; a paragraph (lines between empty
  lines) whose items are all removed goes as a whole, with the empty lines
  before it, so its comments do not stay behind;
- a new item goes after the last item of its kind, otherwise after the
  last of its group (system items, address items, files, keypads and
  displays); a system item without its group goes before the first item,
  any other at the end of the file after an empty line.

Every configuration of the repository renders back unchanged, and each of
its items read alone equals the item of the whole file (a test of
`config/tests.rs`).

### Building the machine

`power_on(options, files, serial)` is the power-on and also the power
cycle:

1. reads and parses the configuration file,
2. adds the address items to a `BusBuilder` (reading ROM and font files,
   opening serial devices through `serial`) and builds the bus; a
   `MapError` is mapped back to the line of its item,
3. loads the programs: `LOAD` items, then `--load` arguments,
4. reads and merges the label files: `LABELS` items, then `--labels`,
5. creates the `Machine`, which performs the reset.

It returns a `MachineSetup` (machine, configuration, labels, loaded
programs, and the warnings of the label files: what was left out, by file
and line). `sbc-emu --check` writes the warnings to standard error, the
main window at the start too, and `Session` turns them into messages of the
event `LoadWarning` (never stops) at the start and after every power
cycle. Every error is a `ConfigError` with its `Origin`: a line of the
configuration file (or the file as a whole) or a command-line argument.

Files are read through the `FileSource` trait: `DiskFiles` for the
emulator, files in memory for the tests.

`summary(setup)` describes the machine for `sbc-emu --check`.

## User interface libraries

Decision D1 in [areas.md](areas.md). Versions are pinned exactly in the
workspace `Cargo.toml`, because this family of crates changes quickly;
upgrades are done deliberately, with the manual checks.

| Crate | Version | Purpose |
| --- | --- | --- |
| `dear-imgui-rs` | 0.24.0 | Dear ImGui 1.93.1 (docking branch); feature `multi-viewport` |
| `dear-imgui-sdl3` | 0.24.0 | Official SDL3 platform backend and OpenGL3 renderer; features `opengl3-renderer`, `multi-viewport` |
| `sdl3` | 0.22.1 | SDL 3.4.22, compiled from source by CMake on Linux and Windows and linked statically (feature `build-from-source-static`), so `sbc-emu` is one file that does not depend on the system's SDL3 (`scripts/build.sh`; SDL itself loads X11, Wayland and the sound libraries at run time). CMake caches what it finds; after installing system packages, rebuild SDL with `cargo clean -p sdl3-sys` |
| `glow` | 0.18 | OpenGL calls of our own, e.g. creating and updating textures |

How a frame is drawn (see `platform.rs`):

1. SDL events are passed to the backend (`process_event`).
2. `new_frame`, then `begin_frame` gives the `Ui` for building the windows.
   The dockspace over the main window is submitted before the other windows.
3. `prepare` renders the windows outside the main window (multi-viewport),
   `render_main` renders the main window, then the buffers are swapped.

Windows dragged out of the main window get the window manager's frame
(`ConfigViewportsNoDecoration` off). Without it Dear ImGui resizes them
itself from the mouse and window positions, which is jerky on X11 because
the window manager applies sizes and positions asynchronously, and a window
could become too small to grab (found in the manual check UI-2). Panels that
are not docked keep at least `PANEL_MIN_SIZE` (320 × 120).

A texture (for example the VGA picture) is a `glow::Texture` updated with
`tex_sub_image_2d` and shown with `platform::sharp_image`. The OpenGL
renderer of Dear ImGui samples every texture through a sampler object of its
own (linear filtering), which overrides the texture's `NEAREST` filter;
`sharp_image` therefore puts the renderer's standard callbacks *nearest
sampler* before the picture and *linear sampler* after it into the draw
list. The smoke test checks that the VGA colours in the screenshot are exact.
Textures are shared between the OpenGL contexts of all desktop windows, so a
window with a texture can be dragged out of the main window.

`unsafe` code in `sbc-emu` is limited to OpenGL calls and the backend
initialisation; every `unsafe` block has a `SAFETY` comment explaining why it
is sound.

## Code rules

- Code comments and documentation comments are in English.
- Every public item has a documentation comment (`missing_docs` lint).
- Formatting by `rustfmt` with default settings.
- Clippy's default lint set; warnings are errors in the check.
- A Dear ImGui item whose text changes while it is shown (a disassembly line
  with the PC marker, a byte, a register) gets its ID by `###`
  (`"{text}###{address}"`): with `##` the ID is made of the whole label and
  changes with the text, so a click (taken on release) and the item's menu
  are lost while the program runs (author's bug report, 2026-12-16).

## Tests

| Kind | Where | Example |
| --- | --- | --- |
| Unit tests | `#[cfg(test)] mod tests` at the end of each source file | `crates/sbc-emu/src/cli.rs` |
| User interface unit tests | Dear ImGui frames without a window (`crates/sbc-emu/src/test_support.rs`: `headless_context`; `imgui_lock`, as Dear ImGui allows contexts on one thread at a time; `TempDir`, a directory of a test removed at its end), with simulated mouse and keys | `label_field.rs`: a click on a listed label, Down and Enter |
| Integration tests | `tests/` directory of a crate | `crates/sbc-emu/tests/cli.rs` starts the real program |
| CPU test suites | `crates/sbc-core/tests/klaus_functional.rs`, `single_step.rs` | Every documented instruction against public test suites (see the CPU section) |
| Disassembler against ca65 | `crates/sbc-core/tests/disassembler.rs` | Every opcode of both CPUs |
| Machine tests | `crates/sbc-core/tests/via_timer.rs`, `vga.rs` | The BIOS's timer set-up; the font copy and the picture |
| End-to-end test | `crates/sbc-core/tests/g3_machine.rs` | The reference machine from its configuration file with a ca65 test ROM, run through the debugger |
| KIM-1 | `crates/sbc-core/tests/kim1.rs` | `machines/KIM-1/kim1.cfg` with the original ROMs: the monitor worked by the keypad and read from the display (AD, DA, +, GO, ST) |
| User interface smoke test | `crates/sbc-emu/tests/ui_smoke.rs` | Runs `--ui-test` with SDL's `offscreen` video driver: no window appears, but SDL, OpenGL and Dear ImGui really run |
| Test robot | `crates/sbc-emu/src/main_window/robot.rs`, the checks in `main_window/checks/` | The whole main window with a machine, driven like a person: see below |
| Manual checks | [manual-checks.md](manual-checks.md) | What a person must look at on the screen |

### The test robot

`Robot::start(config)` powers the machine on from its configuration (with
`DiskFiles`, no serial devices) and opens the `MainWindow` in a Dear ImGui
context without a window (1280 × 800, docking, the style of the program),
as `sbc-emu <config>` the first time (`Robot::start_with` takes a saved
`LayoutFile` too). The context loads its fonts as the platform does
(`platform::load_fonts`), and the robot takes new fonts the window asks
for between frames (building the atlas again, as its renderer is of the
old kind); `Robot::start_with_settings` reads the fonts from a file of
settings of its own, which the window then writes. Without one, the texts
are drawn in the font of the values (the checks read them as written for). Every `frame` moves the
clock by 1/60 s, so the machine runs the cycles of that time, and draws the
whole window without OpenGL. Nothing is written but that file: `restart`
closes the emulator and starts it again with the layout it would have saved
(`MainWindow::layout_file` and the settings of Dear ImGui, through the text
of the layout file), without a file.

- **Reading.** After each frame the robot reads the vertices Dear ImGui
  made. Every frame also draws each character of `sample_chars` in each
  font (of the values, of the texts) in a cell of its own on the background
  (hidden under the window, small enough for a narrow window): the part of
  the font texture a quad uses tells its character and font, also after the
  texture changed, and where the quad lies in its cell tells where the
  character cell and its line start; the width of each character and of a
  space in each font are measured too. The characters of the other draw
  lists, where their command's clip rectangle lets them be seen, are joined
  into `Text`s line by line, each character with its colour and place; the
  spaces are counted from the gap after the character before (also in a
  proportional font), and `Text::text_font` tells which font it is in. `shows`, `find` (exactly one), `find_all`, `find_near` (the one
  nearest to another text, e.g. a field of one panel), `expect`,
  `expect_not`, `below` (the texts in the column under a heading),
  `color_of` and `greyed` (disabled text, or faded as a disabled widget),
  `Text::words` with their colours and `Text::word_middle`, `above` (the
  text right above a name, e.g. `In` or `Out` of a pin), `find_line` and
  `shows_line` (texts one after the other in a line, e.g. a row of a table),
  and `screen` (all texts line by line, in the message of a failed test).
  The triangles of one colour that are not characters (filled shapes, and
  lines, which Dear ImGui draws with a texture at whole thicknesses;
  triangles without area are left out) give `color_at`, `colors_in` (e.g.
  the brightness of the segments of a display) and `shows_color_in` (e.g. a
  scroll bar, the ring of a pin point); `vertical_lines` finds the edges and
  bars of a waveform; `dot` tells the level of a pin by the colour of the
  dot under its name, `switch` and `led` the state of a switch of `PORT_IN`
  (colour and knob) and of an LED of `PORT_OUT`, `ticked` a check box by its
  check mark. `cell` is the size of a character of the last frame,
  `glyph_size` the size of the picture of one (two fonts of one size differ
  in it).
- **Doing.** `click` (an item: a part of a text two spaces or more from the
  rest, else the text containing it; fails if not unique), `click_menu` (a
  menu of the menu bar), `click_near`,
  `click_tab` (a text on the colour of a tab; its label may be cut short),
  `click_toolbar`, `click_dot`, `click_holding` (keys held, e.g. Shift),
  `right_click`, `right_click_dot`, `double_click`, `double_click_at`,
  `hover_at`, `hover_dot`, `drag`, `pick` and `pick_at` (an item of a combo
  box: of the texts that came with its list, which is turned with the
  wheel), `scroll_over`, `scroll_at`, `press`, `release`, `key`, `key_with`
  (modifiers), `key_down` and `key_up` (a key held), `type_text`, `resize`
  (the main window), `wait`. Like a person, the robot looks a moment after
  doing: a click draws two frames after the release (a window opened by it
  shows in the second), a key two before it is pressed and three after its
  release (a field that takes the focus back, after Enter or after a click
  on its list, has it only some frames later), typing two (a list the field
  opens shows in the second), `hover_at` one more (a tooltip shows in the
  second frame). The events go straight into
  Dear ImGui: SDL, X11 and the window manager are not tested (desktop
  windows, the focus of the window manager stay manual).
- **Limits.** The robot does not see the picture of the VGA window (a test
  can render the picture of the `Vga` itself) and does not know what a
  window covers: a text under another window counts as shown.

All automated tests run with `cargo test --workspace`, as part of
`scripts/check.sh`. The user interface smoke test needs the packages from
section 6 of [development-setup.md](development-setup.md) and working OpenGL
drivers.
