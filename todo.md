# TODO

Open tasks, bugs, new requirements and questions.
Every new bug or requirement is written here first and only then worked on.

## Next steps

- [ ] The plan is done: go on with new requirements (the author decides)

## Requirements

_None open._

## Environment

_Nothing pending._

## Open questions

_None open._

## Deferred

- [ ] RIOT 6532 (RAM-I/O-Timer: 128 B RAM, ports A and B, interval timer, PA7 edge
      interrupt): specify and implement it later. Decided by the author (2026-12-16): described
      by its parts like the 6530 (`RAM`, `IO` address items bound by the name of the chip)
      instead of RS on an address line (`RS A9` would be a special case of it)
      Deferred indefinitely by the author (2026-12-16)

## Bugs

_None open._

## Done

- [x] Manual check UI-22 step 15 (the faint lines between the columns) by the author: passed
      (2026-12-19); UI-22 is complete
- [x] Requirement (author, 2026-12-19): in the panel *Source* a very faint vertical line
      between the number of the line, the address and the source itself, for `.s` and `.zap`.
      Plan step 56
      Done in plan step 56; manual check UI-22 step 15
- [x] Manual check UI-22 step 14 (the disassembly in colours) by the author: passed
      (2026-12-19)
- [x] Manual check UI-22 steps 12 and 13 (the syntax of the assembly and of `.zap` files in
      colours) by the author: passed (2026-12-19)
- [x] Requirement (author, 2026-12-19): the syntax in colours in the panel *Disassembly* too.
      Plan step 55
      Done in plan step 55; manual check UI-22 step 14
- [x] Requirement (author, 2026-12-19): the syntax of `.zap` files in colours in the panel
      *Source* (the language of the compiler in `~/src/ZAP-compiler`). Plan step 54
      Decided by the author (2026-12-19) for both:
      1. the colours of the author's VS Code (Light+, Dark+ and the own colour of `#keep`)
      2. the line of the PC has the colours of the syntax too; its blue bar becomes a grey
         one, stronger than that of the mouse, so that they can be read on it
      3. the panel *Disassembly* in the same colours too (plan step 55)
      Done in plan step 54; manual check UI-22 step 13
- [x] Manual check UI-22 steps 7-11 by the author: passed (2026-12-19), in a shortened run, as
      some of them had been tried before in other ways
- [x] Requirement (author, 2026-12-19): the syntax of the 65(C)02 assembly (the syntax of ca65)
      in colours in the panel *Source*. Plan step 53
      Done in plan step 53; the bar of the PC is grey with a thin blue frame; manual check
      UI-22 step 12
- [x] Requirement (author, 2026-12-19): the line under the mouse in the source is highlighted so
      strongly that it outshines the line of the PC, which is confusing when debugging. The line
      of the PC is to be the striking one (as the line under the mouse is now), the line under
      the mouse only faintly marked (a grey background); think out how the line of the PC looks
      with the mouse over it
      Done, in *Source* and *Disassembly*: a blue bar for the line of the PC; a thin grey for
      the mouse and a stronger one for the selected line, laid over the bar on the line of the
      PC (its shade changes a little). While the program runs at full speed the line of the PC
      has no bar, it would flicker; its text is amber as before. Manual check UI-22 step 11
- [x] Requirement (author, 2026-12-19, manual check UI-22 step 9): F11 that goes from the `.zap`
      to the `.s` (or to another file in general) should first only show the instruction it is
      going to execute, and execute it with the next press. Now the first instruction of the
      line is executed by the press that switches the view, so it is never seen, and a line of
      one instruction is never shown in the `.s` at all. The author asks whether this makes
      sense and whether it is inconsistent with anything
      Found (the instructions of every F11 on the real BIOS): F11 executes instructions never
      shown in three places: the first one of a line without a call (`vga.zap:202`,
      `system.zap:70`); the parameters and the call of a line with a call (`vga.zap:251`:
      `LDA`, `LDX`, `JSR`; `vga.zap:190`: four); the rest of the line after the return from a
      procedure (`bios.zap:32`: `BEQ` after the `RTS`). Going to another file by a call or a
      jump loses nothing: the PC stands before the line shown (`bios.zap:15` → `vga.zap:180`)
      Decided by the author (2026-12-19), plan step 52; it may change again after some use:
      1. F11 on a line without a call first only shows its first instruction in the `.s`,
         without executing it; every next press executes the instruction shown
      2. F11 on a line with a call enters the procedure at once, as before (the parameters
         and the call are executed without being shown)
      3. F11 that returns into the middle of a `.zap` line stops there, in the `.s`
      Done in plan step 52; checked with the real BIOS; manual check UI-22 steps 9 and 10
- [x] Requirement (author, 2026-12-19, manual check UI-22 step 7): F11 on `vga.zap:202` of the
      real BIOS should show the place in the `.s`, but it goes to the next line as F10 does.
      Found: as designed in plan steps 48-50. The line (`bg_ptr^ = VGA_BG`) is `LDA`, `STA`
      without a call; F11 goes by whole `.zap` lines and only enters calls. And F10 on a call
      made as a jump (`vga.zap:190`, `BRA _CPY_2K_MEM`) goes into it instead of over it.
      Decided by the author (2026-12-19), plan step 51:
      1. F11 on a `.zap` line without a call goes through its instructions in the assembly up
         to the end of the line, then back in the `.zap`; on a line with a call it enters the
         procedure called, as before
      2. the first F11 executes the first instruction and shows the second one in the
         assembly; a line of one instruction goes on to the next line
      3. F10 goes over a call made as a jump too: it stops after the procedure returns
         (`vga.zap:190` → `181`)
      F10 in the middle of a `.zap` line finishes it; the level *Assembly* stays as it is
      Done in plan step 51; checked with the real BIOS; manual check UI-22 step 9
- [x] Bug (author, 2026-12-19, manual check UI-22 step 7): after a reset of the G3 with the
      real BIOS, F10 pressed again and again at the level *Zap* gets to `vga.zap` lines 19-21
      (`byte ^ch_ptr = $6800`, ...), where the emulator steps but nothing is seen to move: the
      panel stays in `vga.zap` and the next line takes several presses of F10. Every press has
      to be one visible step, in the current file or in the `.s`
      Found: *Reset* (or any button of the toolbar) takes the keyboard focus from the panel
      *Source*; F10 then steps by instructions, three for each of these lines
      Fixed: F11, F10, F9 and Ctrl+F10 act on the panel with the code in use (*Source* or
      *Disassembly*: the one shown, of both the one clicked last), not on the one with the
      keyboard focus (`Panels::code`); checked with the real BIOS from the reset on: every
      press moves the line; test `f10_steps_by_source_lines_after_a_click_in_the_toolbar`
- [x] Bug (found 2026-12-19 with the one above): at the level *Zap* the call of `main`
      (`; Call MAIN`, `JSR _MAIN` after the initial values of the variables) belongs to the
      last variable (`CIO.zap:171`), so F10 there runs the whole of `main` without a sign why
      Fixed: `; Call MAIN` ends the line; the call is shown and stepped in the assembly
- [x] Manual check UI-21 (machines) by the author: all steps passed (2026-12-19)
- [x] Manual check UI-20 (configuration window) by the author: all steps passed
      (2026-12-19); step 2 led to the bug of *Browse...* with a relative path (below)
- [x] Bug (found 2026-12-19, manual check UI-20 step 2): with the configuration given by a
      relative path (`sbc-emu machines/KIM-1/kim1.cfg`) a file chosen with *Browse...* (and
      *Add labels...* etc.) in the configuration window is written with its absolute path, not
      relative to the configuration: the file browser gives absolute paths, the directory of
      the configuration stays relative and `relative_path` finds nothing in common
      Fixed: the directory of the configuration is made absolute as the file browser does
      it (`file_browser::absolute`); tests for a relative path and for the KIM-1 in the
      window (`the_same_rom_chosen_again_changes_nothing`)
- [x] Documentation bug (author, 2026-12-19): manual check UI-20 step 2 does not say that
      `$1C00` is selected in the table of the configuration window (tab *Memory map*), not in
      the panel *Memory*, where the ROM is grey; *Revert* stays greyed out after the same file
      was chosen, as nothing changed
      Fixed: the step says where to click and what to expect
- [x] Manual check UI-12 (logic analyser) by the author: all steps confirmed (2026-12-19);
      the export of this day is of the Ex65C02SBC (IRQ and `trigger`)
- [x] Documentation bug (found 2026-12-19): the overview table of `docs/plan.md` still said
      *not run yet* for manual checks that passed (UI-4, UI-12, UI-19, UI-22 steps 1-6) or
      became automatic (UI-5 to UI-9, UI-13). Fixed after `docs/manual-checks.md`
- [x] Manual check BIOS-1 confirmed by the author (2026-12-18): the run of 2026-12-16 stands;
      the BIOS only initialises so far, thorough tests come with the work on the BIOS
- [x] Requirement (author, 2026-12-18, manual check UI-22): with a breakpoint on `bios.zap:16`
      (`CIO_Init()`) the program stops correctly, but after F11 nothing shows what happens.
      Stepping should go on in the `.zap` source if there is one, otherwise in the assembly
      source, and as the last resort in the disassembly.
      Found: the step itself is right (checked with the real BIOS: `bios.zap:16` →
      `CIO.zap:224` → `225` → `system.zap:221` → ...; `CIO_Init()` is a tail call, `BRA`).
      The panel stayed on `bios.zap` because *Follow PC* was off: choosing a file in the
      list switches it off, and a step then does not bring the PC into view. Code without a
      `.zap` line (the start of a procedure storing its parameters, a block `asm ... end`,
      `; ASM_BLOCK_BEGIN` in the assembly) is passed by F11 at the level *Zap* and not shown.
      Decided by the author (2026-12-18):
      1. after a step (F11, F10, Shift+F11) or a stop, a view that does not show the PC goes
         to its line once (also in another file), with *Follow PC* off too; the same in the
         panel *Disassembly*
      2. code without a `.zap` line is shown at the assembly level (with a note) and F11 steps
         it by assembly lines; back in code with `.zap` lines the panel shows those again
      3. the start of a procedure before its first line (storing the parameters) belongs to
         the first `.zap` line of the procedure: F11 into a procedure stops on that line
         (changes the decision of step 49)
      4. a block `asm ... end` is shown in the assembly by 2.
      5. code with no source at all: the panel *Source* shows the disassembly around the PC
         instead of a file until the PC is back in a source; F11 steps by instructions there
      Done in plan step 50 (`with_assembly`, `config::line_stops`, `zap_lines` with the start
      of a procedure and `; ASM_BLOCK_BEGIN`, `draw_code` in the panel *Source*); checked with
      the real BIOS (`set_2k_mem` at `bios.s:150`); manual check UI-22 step 7
- [x] Requirement (author, 2026-12-18): *Follow PC* never switches itself off (in the panels
      *Source* and *Disassembly*): not by the mouse wheel, *Go to* or choosing a file. It is
      confusing
      Done in plan step 50: `PcWatch` and `moves_to_pc` in both panels; while paused the view
      stays where it was put, a step or a stop brings it to the PC
- [x] Documentation bug (found 2026-12-18): the manual (section 3.4, *Source*) says the mouse
      wheel switches *Follow PC* off, but not that choosing a file in the list does too
      Fixed in plan step 50: nothing switches *Follow PC* off any more; the manual says so
- [x] Manual check SER-1 by the author: passed (2026-12-18); step 3 (two runs at the same
      time) could not be run by the author, it passed on 2026-12-16 (Claude); accepted
- [x] Manual check UI-22 steps 1-6 by the author: passed (2026-12-18); the step into another
      file with *Follow PC* off led to plan step 50 (above)
- [x] Manual check UI-19 (colour schemes) by the author: all steps passed (2026-12-18)
- [x] Manual check UI-12 steps 10-12 and 15 by the author (2026-12-18): passed with an export
      of the Ex65C02SBC (IRQ) in GTKWave (*Zoom Fit* works) and PulseView; the speed stays at
      100 %. The rest confirmed on 2026-12-19 (above)
- [x] Requirement (author, 2026-12-18): git ignores the VCD files the logic analyser exports
      (`*.vcd`); they are saved next to the configuration by default, e.g.
      `machines/Ex65C02SBC/Ex65C02SBC-analyser.vcd`, and must not get into a commit.
      Done: `*.vcd` in `.gitignore` (no VCD file was tracked); checked with
      `git check-ignore`
- [x] Bug (found in the manual checks, 2026-12-18): `scripts/check.sh` failed after manual
      check UI-4: the test `the_machine_runs_in_the_window_and_the_layout_is_saved`
      (`crates/sbc-emu/tests/main_window.rs`) asserted that no `g3.layout` exists next to the
      test configuration, but running the G3 test machine by hand (UI-4) writes one there
      (git-ignored, so allowed). Fixed: the test compares the file next to the configuration
      (content and time of change, or none) before and after the run.
- [x] Manual checks by the author (2026-12-18): UI-4 steps 2 and 4, BUILD-1 (all steps),
      UI-11 step 13, UI-12 step 2 and UI-15 steps 2 and 9 (the LED display of the KIM-1 looks
      right too) passed. GTKWave read an export of the Ex65C02SBC; it opens on the first
      nanoseconds, so step 11 and the setup guide (section 11) now say to click *Zoom Fit*.
- [x] Bug (author, 2026-12-18): the documentation says the BIOS talks to the ESP32
      peripheral; it does not yet. The communication protocol is the next work on the BIOS,
      after this emulator. The Ex65C02SBC used a PS/2 keyboard on the VIA (its BIOS waits at
      `KBD init..` for it, not for the ESP32); the Ex65C02SBC_G3 will use the ESP32. Wrong in
      `README.md`, `docs/manual.md` (section 4), `docs/specification.md`,
      `docs/manual-checks.md` (BIOS-1) and the item of `todo.md` on a screenshot of the
      Ex65C02SBC with the ESP32. Fixed: the documents say the BIOS does not talk to the ESP32
      yet; the screenshot item dropped (the emulator has no PS/2 keyboard, so the Ex65C02SBC
      stops at `KBD init..` in it anyway).
- [x] Bug (found in step 49, 2026-12-18): the dot of a breakpoint in the panel *Source* showed
      only on a line that *starts* at the address of the breakpoint, not on every line whose
      code has it (decision of step 49): a breakpoint on `BRA` of `prog.s` gave no dot on the
      `.zap` line `Twice()` that holds it, and F9 there added a second breakpoint instead of
      removing it. Fixed in step 49: the dot and F9 look at all addresses of the line's code.
- [x] Requirement (author, 2026-12-18): source-level debugging with the debug file of ld65
      (`.dbg`): the source lines of the program in the debugger, breakpoints on them,
      stepping by lines (plan, *Later*). Decided by the author (2026-12-18), plan steps
      47-49: both levels, the assembly lines of the `.dbg` and the `.zap` lines of the
      comments `zapc` writes into the assembly; a panel *Source* (the file around the PC,
      the current line, breakpoints in the margin, a list of the files) and the source lines
      as grey comments in the disassembly (can be switched off); a configuration item
      `DEBUGINFO <file.dbg>` (repeatable) and `--dbg` on the command line, its symbols also
      as labels; F11 and F10 step by source lines while the panel *Source* has the focus;
      breakpoints on lines kept as file and line, found again after a rebuild and a power
      cycle and kept in the debug setup; a note when a source file is newer than the build.
      Done in plan steps 47 (the debug file, the panel *Source*, the source lines in the
      disassembly), 48 (breakpoints on lines, stepping by lines) and 49 (the `.zap` level:
      the level *Zap / Assembly* in the panel *Source*)
- [x] Bug (author, 2026-12-18): stepping with F10 with *Follow PC* on in the disassembly has two
      problems: after the current place of the program leaves the window of the disassembly,
      the window is not scrolled to follow the PC; and sometimes *Follow PC* is switched off.
      Found: the view held still while the mouse was over the panel, also when a step (not
      the running program) moved the PC; and every touch of the mouse wheel (a touchpad or a
      smooth wheel sends parts of a notch) switched *Follow PC* off, also when it scrolled
      no line. Fixed: the mouse holds the view only while the program runs; parts of a notch
      add up, and only a whole line scrolled switches *Follow PC* off (also in the panel
      *Source*)
- [x] Requirement (author, 2026-12-18): a preview in the configuration window of how a
      keypad and a seven-segment display will look (the keycaps in their layout, the digits
      with their groups and colour), before *Save and power cycle*. Left out of plan step 44
      by the author. Decided by the author (2026-12-18), plan step 46: a tab *Preview* of the
      keypad, the preview of a display under its form; a display with all segments lit
      (`8.`), a tooltip of a digit with its pins; the keycaps as in the window of the keypad
      with the tooltip of each key, clicks do nothing; with an error in the draft, the last
      state that could be built, with a note. Done in plan step 46
- [x] Requirement (author, 2026-12-18): an option whether the emulation runs after the start
      (yes or no); now the machine always runs as soon as the window opens. Decided by the
      author (2026-12-18): for each configuration (kept in its layout, as the speed), chosen
      in *Run → Run after start*; it holds after a power cycle too (without it the machine
      waits at the reset vector); yes by default; done in plan step 45
- [x] Requirement (author, 2026-12-18): configure the computer and its peripherals from the
      user interface (not only by editing the configuration file). Decided by the author
      (2026-12-18), plan steps 43-45:
      - a window *Configuration*: the system items, a table of the memory map sorted by
        address with a bar of $0000-$FFFF coloured by type, and a form of the selected item
        with fields by its type (file choosers, the serial devices of `/dev/serial/by-id/`,
        the mask and window of `MBANK`, …); checked while typing by the parser;
      - the comments and the order of the file are kept: a changed item is written in a
        normal form on its own line, a new one goes after the last of its group;
      - *Save* writes the file and power cycles; with an error nothing is saved;
      - `KEYPAD` and `DISPLAY7` as text with checking first; forms with the pins of the
        devices in a later step;
      - *New configuration…* (empty, or after G3 or KIM-1), *Open configuration…* (another
        machine without restarting, with its layout), *Save configuration as…*, and
        `sbc-emu` without an argument (the last configuration, or a choice);
      - a menu *Machine*: *Configuration…* (Ctrl+K), *New…*, *Open…*, *Save as…*, *Power
        cycle* (moved from *File*, its shortcut stays)
      Done in plan steps 43 (the window: system items, files, memory map), 44 (forms of
      keypads and displays) and 45 (new, open, save as, start without a configuration)
- [x] Requirement (author, 2026-12-18): a light colour scheme besides the dark one, and the
      scheme chosen automatically after the scheme of the system (light or dark desktop).
      Decided by the author (2026-12-18): *View → Colours* with *System* (the default),
      *Light* and *Dark*, saved in the settings of the program; *System* asks the XDG
      portal through SDL first, then the name of the GTK theme (`dark` in it means dark,
      otherwise light), and follows changes while running; every colour of the program's
      own drawing gets a light variant with the same meaning, the seven-segment displays
      and the VGA picture stay dark like the hardware. Done in plan step 42 (without any
      answer of the desktop the colours are dark)
- [x] Bug (author, 2026-12-18): Run to cursor did not stop at the cursor when it was chosen
      while the program ran: the session ignored it while running (from the menu of a line
      of the disassembly and Ctrl+F10; the item of the menu *Run* was greyed out). Fixed:
      the running command gives way to the run to the cursor, which stops there next time;
      the item of *Run* is no longer greyed out while running
- [x] Requirement (author, 2026-12-18): a choice of a proportional font for the places that
      do not need a monospaced one (the tabs of the windows, labels, menus, buttons, …); the
      columns of values (memory, disassembly, registers, …) keep the monospaced font. Decided
      by the author (2026-12-18): the text font everywhere but values and code (menus,
      titles and tabs, buttons, check boxes, combo boxes, labels, tooltips, dialogs, headings
      of tables, explaining texts); the monospaced font for the disassembly, memory,
      registers, stack, the rows of the trace and messages, the terminal, the register lines
      and pin names of the device windows, the analyser, the stimuli table, the status bar
      and the fields of addresses and values. *View → Font...* has two lists, *Text* and
      *Values*, and one size for both; by default the text font is the proportional font of
      the system after fontconfig (`sans-serif`); the text fonts offered are those with
      Czech letters (fontconfig `lang=cs`). Plan step 41, done
- [x] Requirement (author, 2026-12-18): keyboard shortcuts for the speed (e.g. Ctrl+Minus one
      step slower, Ctrl+Plus one step faster). Decided by the author (2026-12-18): Ctrl and
      minus / plus of the numeric keypad, and Ctrl+PageDown / Ctrl+PageUp for keyboards
      without one (the same on every layout; F7 and F8 are keys of the KIM-1, and the
      backend gives minus and plus of the main keyboard by their place on a US keyboard);
      faster goes up to maximum speed, slower down to 1 000 000× slower, nothing at the
      ends; *Run → Speed* gets *Slower* and *Faster* with the shortcuts, and the tooltip of
      the combo box names them. Plan step 40, done
- [x] Requirement (author, 2026-12-18): run slowed down by powers of ten: 10×, 100×, 1000×,
      10 000×, 100 000× and 1 000 000× slower than the clock of the machine. Decided by the
      author (2026-12-18): a combo box *Speed* in the toolbar in place of the check box
      *Maximum speed* (Maximum speed, 1×, 10× slower … 1 000 000× slower) and a submenu
      *Run → Speed* with the same; no keyboard shortcuts yet (see below); greyed out without
      `CLOCK`; kept with the layout (`speed`; an old `max_speed=1` reads as maximum speed);
      the state says the slowdown (`Running 1000× slower`), the speed is shown down to Hz
      with the percentage; a serial device on a real port: only a note in the manual (it may
      time out). Plan step 39, done
- [x] Requirement (author, 2026-12-17): go through the manual checks UI-4 to UI-9, UI-11 to
      UI-16 and UI-18 and turn what can be checked without a screen into automatic tests; a
      short list of what needs a person or hardware stays for the author. Decided by the
      author (2026-12-17): plan phase 9, steps 33-38 (also UI-10 and the rest of UI-3); the
      steps made automatic are taken out of `docs/manual-checks.md`, which names the tests.
      Step 33 done: the robot; UI-6, UI-8, UI-9 automatic. Step 34 done: UI-5, UI-7 and
      UI-4 except its steps 2 and 4 automatic. Step 35 done: UI-11 except step 13, UI-12
      except steps 2, 11, 12, 15. Step 36 done: UI-13, UI-14 automatic. Step 37 done:
      UI-15 except steps 2 and 9, UI-16, UI-18 automatic; `docs/manual-checks.md`, *What
      needs a person*. Step 38 done: UI-3, UI-10 automatic; the plan's phase 9 is done
- [x] Found by the test robot (UI-3, 2026-12-18): in the memory panel, Enter after a byte
      moved the editing to the next byte, but it ended at once: typing `AB`, Enter, `CD`,
      Enter changed only the first byte. The field of every byte had the same ID (`##byte`):
      in the frame of Enter the new field took the ID of the field that was active, and Dear
      ImGui told it was deactivated, which cancelled the editing. Fixed: the field of a byte
      has an ID of its address
- [x] Found by the test robot (UI-7, 2026-12-18): while a push-button of a `PORT_IN` is held,
      the value at the top of its window (`$81  %10000001`) did not show it, though the level
      below the button, the port and the memory panel did (`$83`): the value was made before
      the window learned which button is held. Fixed: it shows the buttons held in the last
      frame (one frame later)
- [x] Found by the test robot (UI-5, 2026-12-18): in *Load program*, an error shown (e.g.
      `` `nothing.com` does not exist ``) hid `Pause the program (F6) to load.` while the
      program ran, so the dialog did not tell why *Load* is greyed out. Fixed: both are shown
- [x] Found by the test robot (UI-5, 2026-12-18): a machine of 1 MHz showed `1000.0 kHz` in
      the status bar instead of `1.000 MHz` (the speed measured is a little under 1 MHz and
      was rounded up in kHz). Fixed: from 999.95 kHz on it is shown in MHz
- [x] Requirement (author, 2026-12-17): the messages panel counts accesses of one instruction
      to adjacent addresses in one message (`write to ROM at $F800-$F8FF`, ×256). Found with
      the BIOS of the Ex65C02SBC: its `_setfont` copies nine pages instead of eight, and the
      256 writes to ROM filled the panel (a mistake of the BIOS; the emulator reports it right)
  Done: `Detail::Access` holds an `AddressRange`, `Messages::push` lets it grow by an access
  of the same kind, event and PC next to it; the same for reads and writes of unmapped
  addresses
- [x] Requirement (author, 2026-12-17): pictures in the documentation, at least in `README.md`:
      screenshots of the emulator running the KIM-1 and the Ex65C02SBC
  Done: `docs/images/` (the Ex65C02SBC, the KIM-1, its display and keypad, the logic
  analyser), shown in `README.md`, `machines/KIM-1/README.md` and the manual
- [x] Requirement (author, 2026-12-16): the sliders react to the mouse wheel: up adds, down
      takes away
  Done: `panel::slider` (also owns the wheel, so the window does not scroll) for the scales
  of the VGA window and the displays and the font size; manual check UI-18 step 8
- [x] Manual check UI-17 (KIM-1) by the author: passed (2026-12-16)
- [x] Bug (author, 2026-12-16): the fix did not help: on the program of UI-17 a breakpoint
      still cannot be set by the left margin while running (it can while paused) and the menu
      of a line vanishes at once. Cause found: the lines are `Selectable`s labelled
      `"{text}##{address}"`; with `##` Dear ImGui hides the rest but still makes the ID of the
      whole label, so the ID changes whenever the text does: the PC marker `>` moves every
      frame while running, so the press and the release (and the menu) belong to different
      items. The same with the memory panel (the byte), the registers (value, flags) and the
      generator's table. Fix: `###` (the ID only of what follows)
  Done: `###` in the disassembly, memory, registers and generator; a test presses on a line,
  moves the PC marker onto it and releases (it fails with `##`); the hold under the mouse
  stays, for programs whose PC jumps far
- [x] Bug (author, 2026-12-16): while the program runs, a breakpoint cannot be set (tried on
      the KIM-1 at $1F5B)
  Cause: with *Follow PC* the disassembly moved to the PC every frame; the PC of the KIM-1's
  monitor jumps between its routines, so the line moved away between pressing and releasing
  the button (Dear ImGui takes the click on release) and the menu of a line vanished. Fixed:
  while the mouse is over the panel or the menu of a line is open, the view does not follow
  the PC (`disassembly_panel::follows_pc`)
- [x] Found while checking the keypad window (2026-12-16): the test machine
      `crates/sbc-emu/tests/data/ports/ports.cfg` (used by the manual checks UI-7 to UI-13)
      gives more than 2000 *Write to ROM* messages at the start: its test ROM copies the
      font to `$F000-$F7FF`, where `g3.cfg` has `VGA_FONT` but `ports.cfg` only ROM. Either
      add the VGA areas to `ports.cfg` (then it also has a VGA window) or leave it. Decided by
      the author (2026-12-16): add them
  Done: the VGA areas of `g3.cfg` in `ports.cfg`; session test of no *Write to ROM* message
- [x] Requirement (author, 2026-12-16): the layout file of a machine keeps all the other
      options of the user interface too (e.g. *Follow PC* of the disassembly), generally all
      of them. Decided after the list:
  - kept in the layout file (automatically): which windows are open, *Maximum speed*,
    *Follow PC*, the view of the memory panel, the settings of stops and warnings, *Follow*
    of the analyser, switch or push-button of each `PORT_IN` bit, the directory, *All
    files* and bank of *Load program*, and where one looks: the address of the disassembly
    (without *Follow PC*), the position of the memory panel, the *Go to* fields (author: a);
  - not kept automatically (author): breakpoints, watchpoints, pin points, the positions of
    the `PORT_IN` switches and the locked keys of the keypads; *File* gets saving them into a
    file of their own and loading it back, for debugging different parts of the BIOS
  Done: `layout::Options` (section `options`), `save_options` / `load_options` of the
  windows; `debug_setup.rs`, `setup_dialog.rs`, *File → Save / Open debug setup*; the bank
  of *Load program* is not kept: it offers the bank selected when it opens; manual sections
  3.5 and 3.11, manual check UI-18
- [x] Bug (author, 2026-12-16): a panel dragged out of the main window, collapsed with the
      triangle of its title bar and expanded again, did not get its size back (e.g. the keypad
      came back at about 320 × 120). Dear ImGui takes every size the window manager reports
      for a desktop window as the window's full size (`PlatformRequestResize` →
      `SizeFull`), also the size of the collapsed window. Fixed for all panels in
      `panel::window` (`PanelWindow::build`): a panel that is not docked and comes back from
      being collapsed with another size gets the size it was last drawn with
- [x] Requirement (author, 2026-12-16): the saved state of the windows next to the
      configuration file, with the name of the `.cfg` and another extension, so that each
      emulated system has its own layout beside its configuration (the author changes the
      earlier decision). Today it is per configuration too, but in
      `~/.config/sbc-emu/layouts/<name>-<hash>` as four files: `.ini` (Dear ImGui), `.window`
      (main window, VGA scale, displays), `.analyzer`, `.generator`. Decided by the author:
      one file `<name>.layout` next to the `.cfg` with all four parts; versioned in git (a
      machine may bring its layout); when it does not exist yet, the old files of
      `~/.config/sbc-emu/layouts/` are taken over once (they stay there); the font settings
      stay global; a directory that cannot be written gives a warning
  Done: `layout.rs` (`LayoutFile`, `layout_path`, `from_old_files`), Dear ImGui's settings
  through memory, `--layout <file>`; the layouts of the test machines are ignored by git;
  manual section 3.5
- [x] Bug (author, 2026-12-16): after dragging the keypad window (and the display window) out
      of the main window, the release of the mouse button was not noticed: the window kept
      following the mouse. Dragging a tab out is done by Dear ImGui (it opens the desktop window
      and moves it while the button is held); its SDL3 backend knows the buttons only from SDL's
      events, so a release lost while the pointer grab and the focus move to the new window
      leaves the button "held". The author asks whether this can be left to X11. Decided: Dear
      ImGui keeps moving the windows it drags out (docking needs it), but X11 decides whether a
      button is held: every frame the real state (`SDL_GetGlobalMouseState`, `XQueryPointer`)
      releases in Dear ImGui a button that X11 says is up
  Done: `platform::release_lost_buttons` every frame (x11, windows, cocoa); manual check
  UI-2 step 11 extended; to be confirmed by the author on his desktop
- [x] Found while moving the layout (2026-12-16): the author moved the configurations of the
      G2 and G3 into their own directories (`machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`, …), so
      their relative paths to the BIOS (ROM, labels) lead one directory too high; and the old
      layouts in `~/.config` are found by the full path of the configuration, which changed.
      Fixed: one `../` more in both configurations; an old layout is also taken over when it
      is the only one of the configuration's name; the documentation names the new paths
- [x] Requirement (author, 2026-12-16): the 6530 RRIOT (plan steps 31 and 32), aiming at the
      most general solution. Decided after the proposal (the data: MCS6500 Hardware Manual,
      KIM-1 User Manual):
  - one chip is described by address items of its parts, bound by the name of the chip:
    `<range> RIOT6530 <chip> ROM <file> [OFFSET <n>]` (1 KB mask ROM), `… RAM` (64 B),
    `… IO [CS PB5|PB6 …] [IRQ|NMI]` (ports, DDRs, timer: 16 registers); a part repeats over
    a larger range; a part may be left out;
  - registers: A2 = 0: A1A0 PA, PADD, PB, PBDD (a read gives the pins); A2 = 1, write: the
    timer, A1A0 the divider 1, 8, 64, 1024, A3 the interrupt enable; A2 = 1, read: A0 = 0 the
    count (A3 enables or disables the interrupt), A0 = 1 the flag in bit 7;
  - timer: after writing N the interrupt comes after N x divider + 1 cycles, then the count
    goes on at 1 cycle (FF, FE, ...); a read or write of the count clears the flag (and
    a read restores the divider); reading the flag does not clear it (not stated in the
    data sheet: chosen); PB7 is pulled low (open collector) while the flag is set and the
    interrupt enabled; RES clears the I/O registers (ports inputs) and disables the
    interrupt, the timer runs on (not stated: chosen);
  - mask options: `CS PB5|PB6` (the pin is a chip select, not a port pin), `IRQ` or `NMI`:
    PB7 is wired to that input of the CPU (both offered by the KIM-1's application
    connector; author);
  - a general `MIRROR` item for incomplete address decoding:
    `$2000 - $FFFF MIRROR $0000 - $1FFF` (the KIM-1 does not decode A13-A15, its vectors
    come from $1FFA-$1FFF; author);
  - its window like those of the VIA and PIA: the pins of both ports, the DDRs, the timer,
    PB7 as IRQ, PB5/PB6 as CS;
  - step 32: a KIM-1 configuration in `machines/KIM-1/` (the ROM images of the author) with
    keypad and display, checked against the code of the monitor in the 6530-002; not
    emulated: TTY (PA7, PB0), cassette (PB7), the SST switch (later requirements, if wanted)
  Done: step 31 (the chip, `MIRROR`, the window, manual check UI-16) and step 32
  (`machines/KIM-1/`: configuration, labels checked against the ROMs, vectors, README;
  test `crates/sbc-core/tests/kim1.rs`; manual check UI-17)
- [x] Requirement (author, 2026-12-16): a seven-segment LED display (e.g. to build a KIM-1 with
      the emulator), plan step 30. Decided after the proposals:
  - a multiplexed display attached to the pins of other devices (VIA, PIA, CIA, `PORT_OUT`,
    later RIOT); it only watches their levels and may share pins with a keypad;
  - one configuration line:
    `DISPLAY7 <digits> SEGMENTS <address> <pins a-g [dp]> HIGH|LOW
    [DIGITS <address> <pin per digit> HIGH|LOW | DIGITS <address> <pins> DECODER <first>]
    [GROUPS <n> …] [COLOR RED|GREEN|YELLOW|BLUE]`; 1 to 16 digits, digit 0 on the left;
    7 or 8 segment pins in the order a-g, dp (any pins, listed one by one if need be);
    `GROUPS`: the sizes of the groups of digits, left to right (gaps between them);
  - polarity as the active levels of the pins, not anodes, cathodes and inverting
    transistors; with a decoder digit d is selected while the binary value on its pins
    is the first output + d; `DECODER <first>-<last>` gives the outputs as a range, also
    downwards (`DECODER 7-0`: the leftmost digit is output 7; author); the keypad
    accepts it too, as the parsing is shared; `--check` and the tooltip state the rule;
  - `DIGITS` may be left out for a display of one digit, which is then always selected;
    several static digits are several items (author);
  - the pins looked at only after an instruction that wrote to their devices (the
    program multiplexes by writing the output ports; author);
  - brightness: the share of the last 20 ms of emulated time a segment was lit, times
    the number of digits, at most 1 (the persistence of the eye; independent of the
    frame rate and *Maximum speed*; slow multiplexing flickers as on the real display;
    author); uneven scanning and the ghosts of multiplexing show; while paused the
    picture stays;
  - the look: a dark panel with a frame, digits slanted about 8 degrees, segments as
    elongated hexagons, a round decimal point, lit segments with a soft glow, unlit
    ones dark (the 8 visible), brightness blended between them, scale 1-4 remembered, a
    tooltip per digit (selection, share selected, segments), *Show codes*: the code of
    each digit under it, logical `dp g f e d c b a` with 1 = lit (bit 0 = a), whatever
    the polarity (author); one window per display in the *View* menu
  Done: specification section 7.11, manual sections 2.2 and 3.6, manual check UI-15 with
  the test machine `crates/sbc-emu/tests/data/display/`
- [x] Requirement (author, 2026-12-16): a keypad matrix (e.g. the keyboard of a KIM-1), plan
      step 29. Decided after the proposal:
  - attached to the pins of other devices; the program selects rows by output pins, straight
    (one per row, `HIGH|LOW`) or binary through a decoder (`DECODER <first output>`), and
    reads the columns on input pins (`HIGH|LOW`: the level of a column when a key of an
    active row is pressed; otherwise the opposite level, as with pull-ups); several active
    rows are allowed;
  - one configuration line: `KEYPAD <rows>x<columns> ROWS … COLUMNS … KEYS "<row 0>" …
    [LAYOUT "<line of the window>" …] [EXTRA <label>:RESET|NMI|IRQ …] [GHOSTING]
    [BOUNCE <ms>]`; a key label may name a key of the computer (`GO:Enter`), one-character
    labels are bound by themselves; `-` is no key;
  - `GHOSTING`: a matrix without diodes (phantom keys through floating rows), otherwise every
    key is on its own; `BOUNCE <ms>`: contact bounce after a press and a release;
  - the columns follow the rows after an instruction that wrote to the device of the rows
    (the output port; author, 2026-12-16: not after every instruction) and at once after a
    key changes;
    the column pins belong to the keypad (clicks in the device windows do not change them,
    the tooltip says so; the pattern generator driving one gives a warning); the analyser
    records their changes *by the keypad*;
  - the window: keycaps in the `LAYOUT` (or the matrix), `EXTRA` keys in another colour, a
    pressed key darker and shifted, the label coloured while the program scans its row;
    the left mouse button holds a key, the right one locks it; the keys of the computer
    while the window has the focus; a tooltip with row, column, pins and the bound key;
    the size follows the font.
  Done: specification section 7.10, manual sections 2.2 and 3.6, manual check UI-14; the
  pattern generator leaves a column alone (it only warns)
- [x] Requirement (author, 2026-12-16): the ACIA follows the WDC W65C51N data sheet (rev. 1.3,
      2024-03-18; the G3 will have a simplified 65C51 in its FPGA, after the same standard).
      Decided after the proposal:
  - a warning (a new event, message on, stop optional) when the program writes a command the
    W65C51N does not allow: transmitter interrupt (bits 2-3 = `01`, "Do not use", p. 13),
    receiver echo mode with bits 2-3 not `00` (p. 14), parity enabled (bit 5, "should
    always be 0", p. 14); the transmitter interrupt stays not emulated (no IRQ);
  - no parity: "The W65C51N does not offer parity for transmission or reception" (p. 8): the
    frames have no parity bit, the serial device is set without parity;
  - baud rate selection `0000` is 115,200 baud ("115.2K (1.8432MHz/16)", p. 11), not the
    external clock of the classic 6551
  - done: `command_problems` and the event *ACIA command not allowed by the W65C51N*;
    `line_settings` without parity; `BaudRate` without the external clock (`0000` = divisor
    1, 115200 baud, now a usual rate for the serial device). The BIOS (command `$09`) gives
    no warning

- [x] Requirement (author, 2026-12-16): a label whose value exceeds `$FFFF` gives only a warning
      and is not stored among the addresses: it may be a constant such as the CPU clock, e.g.
      `al 5D75C8 .CPU_FREQ` (6,125,000) in `~/src/Ex65C02SBC/bios/out/bios.lbl`, line 24.
      Was: `parse_labels` refused the whole label file ("address $5D75C8 of `CPU_FREQ`
      exceeds $FFFF"). Now `parse_labels` gives a `LabelFile` with the labels and
      `LabelWarning`s; the warnings go to standard error (`sbc-emu`, `--check`) and to the
      messages panel as the new event *Loading warning*, which never stops (at the start and
      after every power cycle). Checked with the real label file: 1297 labels, one warning

- [x] Requirement (author, 2026-12-16): a multi-channel logic analyser and a multi-channel
      pattern generator for fast and more complex waveforms of the peripherals (plan steps
      25-28). Decided after the proposal:
  - analyser first, then the generator;
  - analyser: any pins of the devices as channels, plus a lane of the devices' register
    accesses; recorded all the time into a ring buffer of changes; own trigger conditions
    with the history before the trigger and a set time after it; its own window (lanes, time
    axis, zoom, cursors, buses, tooltips with the instruction) and export to VCD (GTKWave,
    PulseView);
  - generator: drives the inputs of devices at exact cycles and can wait for the program's
    outputs (e.g. a falling edge of CA2), to imitate a handshake or a simple peripheral;
    edited as a table in its window and stored as a text file that can also be edited
    outside the program, preferably in a format used by simulators
  - [x] The trigger as proposed in plan step 25 (author, 2026-12-16)
  - [x] Plan step 25: the analyser's core (`debugger/analyzer/`): channels and devices with
        recorded registers, the ring buffer with the levels before the oldest change, the
        cause of every change (program, device, outside), the trigger (edge, pattern, both,
        register access; time after it; optional stop, `Stop::Capture`), VCD export.
        Without channels the emulation is as fast as before (measured against the
        committed version)
  - [x] Plan step 26: the analyser's window (*View → Logic analyser*): lanes of pins, buses
        (ports in hexadecimal) and register accesses; time axis in cycles or time; wheel zoom,
        dragging, *Fit*, *Follow*; cursors A and B with the time between; jumps to the
        next / previous change; tooltips with the instruction and the cause of a change; the
        trigger fields, *Arm*, *Disarm*, *Clear*; *Record in analyser* in the menu of every
        pin of the device windows (a light blue ring); *Export VCD...*; the settings saved
        per configuration (`….analyzer`). Headless Dear ImGui tests of the window, smoke
        test of the settings file; manual check UI-12
  - [x] Plan step 27: the generator's core (`sbc-core::generator`) and its file format
        (`formats::stimuli`, documented in `docs/stimuli.md`; a test reads all examples of
        the document): delays in cycles and time, assignments to pins and ports with `=`,
        `|=`, `&=`, `^=` and `*copy`, `$repeat` (also for ever), `$break`, `$quit`,
        `$stimulate`, `$device`, `$wait`; `Device::drive_pin`, `input_pins`,
        `output_pins` for all devices; exact cycles inside instructions; the events
        break, error and driving an output; `Origin::Generator` and the analyser's
        `Cause::Generator`. No window yet
  - [x] For step 28: the `PORT_IN` window set the port from its switches every frame and
        would have undone the generator's levels; now the windows leave the pins driven by
        the running generator alone and say so in the tooltip
  - [x] Plan step 28: the generator's window (*View → Pattern generator*): the file as a
        table (commands, pins, operators, conditions and units from lists, values typed;
        insert, duplicate, move, delete), New / Open / Reload / Save / Save as, Start /
        Restart / Stop, the running files and the marked line, the mistakes by file and line;
        `STIMULI <file>` in the configuration (started at power-on, the window opens); the
        pins driven by the generator take precedence in the device windows; the file shown
        last remembered per configuration. Manual check UI-13
  - [x] The file format of the generator (author, 2026-12-16): the stimuli file of Microchip
        Studio's AVR simulator (`.stim`: `#` delays, assignments `=`, `|=`, `&=`, `^=`,
        `$repeat` / `$endrep`, `$break`, `$stimulate`, `//` comments), one command per line, so
        one line is one row of the table; extended by a device selection, waiting for an edge
        of an output, time units of the delays and an endless repeat. The format, the
        extensions and the differences from the original must be documented carefully

- [x] Bug report (author, 2026-12-16): "non-exhaustive patterns: `Stop::Pin` not covered" in
      `status.rs`, `describe_stop`. Not in the code: `describe_stop` covers `Stop::Pin`, the
      build and `scripts/check.sh` pass. The editor showed a stale diagnostic of an earlier
      build (from the work on the pin points), and rust-analyzer had not loaded the workspace
      (it called the file "not included anywhere in the module tree"). Remedy: *rust-analyzer:
      Restart server* or *Developer: Reload Window* in VS Code

- [x] Requirement (author, 2026-12-16): stop the program when a chosen pin of a chosen device
      changes (pin points). Decided after the proposal: the pins of the ports, the control lines
      and the IRQ outputs (VIA, PIA, CIA, ACIA; `D0`-`D7` of `PORT_IN` and `PORT_OUT`); rising,
      falling or any edge; checked after every cycle, but only for a device with a watched pin
      (one-cycle pulses are caught, nothing slows down otherwise); a change made in a window
      while the program runs stops it before the next instruction; set from the device windows
      (right-click menu, a red ring or frame) and in the Breakpoints panel (section *Pins*). The
      IRQ outputs are active low as on the chip (a falling edge: the device starts requesting),
      the menu and the stop message say so. Tests: devices' pin levels, the machine's watching
      per cycle, the debugger's stops, the session, the menu in headless Dear ImGui frames, and
      that the windows name the pins as the devices do. Manual check UI-11

- [x] Requirement (author, 2026-12-16): the font and its size (*View → Font...*). The author's
      choices: the monospaced fonts of the system found by fontconfig plus the built-in one, one
      setting for the whole program (`~/.config/sbc-emu/settings`), a window with a preview.
      Sizes 10-24 px; the style and all fixed widths of the panels scale with it (`panel::px`);
      the built-in font is the scalable version at other sizes than 13 px; a font that cannot
      be loaded gives a warning and the built-in font. Smoke tests: another size, a missing
      font. Manual check UI-10

- [x] Requirement (author, 2026-12-16): the VGA picture is drawn (and uploaded to the texture)
      only when the video RAM changed: `Vga::changes` counts the writes that change a byte of the
      text, the colours or the font (the same value again is no change); the whole picture is
      drawn again (cheap, and only on a change); the window remembers which count it shows, and
      draws again after a power cycle (a new video RAM). Tests also for a font changed directly
      and through the bus, as the BIOS copies it

- [x] Requirement (author, 2026-12-16): the status bar flickered. While running, its values are
      refreshed four times per second (`StatusDisplay`), a new state at once; `CPU waiting (WAI)`,
      seen only in the frames that ended while the CPU waited, became the share of time waited
      (`CPU waiting 85 %`, from `Machine::waiting_cycles`); the fields stay in fixed columns. A
      second line was not needed. Manual check UI-2, step 2

- [x] Bug (author, 2026-12-16): a click on a label in the list of a field did not take it (the
      view did not move). While the field is Dear ImGui's active item, `is_window_hovered`
      ignores other windows, so the list never counted as hovered; the press of the click ended
      the editing and the list closed before the click. The list now stays while the mouse is
      over its rectangle of the last frame. Regression tests run Dear ImGui frames without a
      window (`test_support.rs`): a click on the list, and Down and Enter

- [x] Requirement (author, 2026-12-16): label search by a part of the name with a list to choose
      from, ignoring case, in the *Go to*, breakpoint and watchpoint fields (`label_field.rs`).
      One character finds only an exact name (so `a` does not list half of the labels, but a
      label `a` is found); from two characters on also prefixes and parts; at most 12 listed.
      Click, or Up / Down and Enter; an offset stays; Enter corrects the case if one label fits.
      The list is drawn under the row of the field, not as a floating window: a floating window
      outside the main window would become a desktop window and take the focus (as seen at the
      start). Manual check UI-3, steps 17-21

- [x] Requirement (author, 2026-12-16): the direction of the pins and control lines is shown as
      `In` / `Out` instead of `I` / `O`, which were mistaken for 1 and 0
      (`port_view::direction_label`; VIA, PIA and CIA windows)

- [x] Requirement (author, 2026-12-16): a script that builds the program into one executable file,
      so that `sbc-emu <config-file>` works as the manual says. `scripts/build.sh [directory]`
      (default `dist/`, not versioned); SDL3 is now linked statically (feature
      `build-from-source-static`): before, the program needed the SDL3 library, and started
      without cargo it took the system's `libsdl3-0` instead of the SDL3 it was built with.
      Setup guide section 10 (`~/.local/bin`), manual section 1, manual check BUILD-1

- [x] Bug (author, 2026-12-16): the VGA window did not remember its scale. It is now saved in the
      `.window` file of the configuration (`vga_scale`), with `VGA_SCALE` at that time
      (`vga_scale_config`): the saved scale is used unless `VGA_SCALE` was changed in the
      configuration since. Dear ImGui's `.ini` cannot hold own settings in dear-imgui-rs.
      Smoke tests in `tests/main_window.rs`; manual check UI-4, step 3a

- [x] Plan step 24, the last one: 6526 CIA (as the MOS chip behaves; no data sheet in the author's
      projects): ports with PB6/PB7 timer outputs, timers A and B, time of day with alarm, serial
      port, ICR; lines CNT, SP, PC, FLAG; its window; configuration type `CIA`. The shared port
      view (`port_view.rs`) became generic over the chip's line type

- [x] Plan step 23: 6520 PIA (programming model of the 6520 / MC6821 / W65C21): ports with DDR
      selection, control registers with the C1/C2 flags, CA2 read strobe, CB2 write strobe,
      manual outputs, IRQA and IRQB; its window; configuration type `PIA`. The control line types
      moved to `devices::lines`, the shared part of the PIA and VIA windows to `port_view.rs`

- [x] Plan step 22: `PORT_IN` (switches and push-buttons; a held push-button inverts its
      switch, so buttons active at 0 and at 1 both work) and `PORT_OUT` (LEDs; reads like an
      unmapped address through the new `Device::readable`); their windows; configuration;
      smoke test with `crates/sbc-emu/tests/data/ports/ports.cfg`

- [x] Plan step 21: 6522 VIA part 2 after the WDC W65C22 data sheet: control lines CA1, CA2,
      CB1, CB2 (edges, interrupts, independent mode, handshake and pulse outputs, manual
      outputs), flag clearing by ORA/ORB/SR accesses, input latching (transparent after reading,
      as WDC describes it), the shift register in all 8 modes; clickable control lines and their
      functions in the VIA window
  - [x] Found on the way: the G3 board has no VIA chip (CPU W65C02S, iCE40 FPGA, ESP32); its
        VIA will be part of the FPGA design. The emulator follows the W65C22 data sheet from the
        G2 documentation (`~/src/Ex65C02SBC/bios/doc/w65c22.pdf`); the simplifications where the
        data sheet is silent are listed in `docs/architecture.md`
  - [x] Question of the author on the start focus: why a time limit and not "give the focus back
        after opening the last window"? Measured: the panels' windows were shown in frame 2,
        the window manager gave one of them the focus 0.14 s (4 frames) later. Handing the focus
        over right after opening loses that race, so the main window reacts to the focus events;
        the 2 s only end that reaction, so that later clicks on panels are not overridden

- [x] Bug (author, 2026-12-16): after the start a dragged-out panel had the keyboard focus, so
      Alt+F4 closed the panel instead of the program. Reproduced on the author's desktop (Xfce,
      X11, "give focus to new windows" on) by reading `_NET_ACTIVE_WINDOW`: the panels' desktop
      windows open after the main window and take the focus, although Dear ImGui asks for them
      not to. The main window now takes the focus back for 2 s after the start or until the first
      key or mouse button (`platform::StartupFocus`); checked the same way. Manual check UI-2,
      step 16
- [x] Requirement (author, 2026-12-16): unticked check boxes were hard to see (*Follow PC*).
      Frames (check boxes, input fields, combo boxes, buttons) now have a border and a lighter
      background (`platform::apply_style`); manual check UI-2, step 17

- [x] Repository initialization: `CLAUDE.md`, `README.md`, `todo.md`, `docs/`, `.gitignore`
- [x] Language: communication in Czech; documentation, `todo.md` and code comments in English
- [x] `work/` directory is versioned
- [x] Development environment setup guide, base toolchain part (`docs/development-setup.md`)
- [x] Base toolchain installed and verified (sections 1–5): rustup 1.29.3, Rust 1.100.1, pkg-config, cmake
- [x] Introduction to how the emulator should work; `docs/specification.md` agreed with the user
- [x] Split the project into areas: `docs/areas.md`, decisions D1–D6 confirmed
- [x] Implementation plan: `docs/plan.md`, agreed
- [x] Plan step 20: the author ran the real BIOS with the ESP32 (manual check BIOS-1, 2026-12-16):
      everything passed, no problems found
- [x] Plan step 20, preparation: the real BIOS (2026-12-15) checked offscreen with the ESP32
      connected (it sends nothing to the ESP32: the requests in `CIO_Init` are commented out):
      screen, cursor, timer, ACIA, bank 7, no messages in 10 million cycles; manual brought up to
      date (current state, examples from the repository, section 4 on working on the BIOS);
      overview of the manual checks; manual check BIOS-1
- [x] Plan step 19: *File → Load program...* (Ctrl+O, only while paused): a file browser drawn
      with Dear ImGui (`file_browser`, `load_dialog`) with the bank; *File → Power cycle*
      (Ctrl+Shift+F5): reads the configuration and all files again, opens the serial devices
      again; the peripheral windows follow the new machine
  - [x] A serial device can be open only once: the new machine is first built without serial
        devices (`OfflinePorts`), so an error keeps the old machine; then the old machine closes
        its devices and the new one opens them. A device that cannot be opened leaves its ACIA
        unconnected (`OfflineLink`) until the next power cycle
  - [x] Errors of loading and power cycles are messages too (specification 12): new event
        *Loading failed*, which never stops the program
  - [x] Found while drawing: a popup wider than the main window becomes a desktop window of its
        own (the long error of a power cycle was not visible in the screenshot); the text is
        wrapped
  - [x] Found while designing the browser: if a click opened a directory, the second click of a
        double click would hit an entry of the new directory and could load a file there;
        directories open by a double click
- [x] Plan step 18: peripheral windows of the G3 machine: VGA display with its scale, ACIA
      registers and terminal, VIA pins as in the mockup (clickable inputs, `Via::port_a_input`,
      `port_b_input`), registers and IRQ, `MBANK` window; *View* menu; shortcuts also while
      typing
  - [x] Bug found by the screenshot in the smoke test: the VGA picture was blurred. Dear
        ImGui's OpenGL renderer samples through a linear sampler object of its own, which
        overrides the texture's `NEAREST` filter; `platform::sharp_image` selects the nearest
        sampler for the picture. The smoke test now checks the exact VGA colours
  - [x] Found while writing the terminal: emptying the input text every frame does not work,
        Dear ImGui keeps its own copy while the field is active and would send the text again;
        the keys are taken by a character filter instead
  - [x] Tabs of the default layout: Dear ImGui orders them by drawing order, so the windows
        are drawn in the order of their tabs; VGA in front of Memory
- [x] Plan step 17: debugger panels (registers with cycles and stopwatch, disassembly with
      breakpoint markers and run to cursor, memory of the CPU view or a bank, stack, breakpoints
      and watchpoints, trace); F9 and Ctrl+F10; `Bus::is_ram`; `--screenshot` diagnostic
  - [x] Editing memory leaves no bus events: it writes through `Bus::load`
  - [x] The emulation clock starts at the first frame (opening the window no longer shows as a
        burst of more than 100 % speed)
- [x] Plan step 16: main window and run loop (`sbc-emu`: `platform`, `main_window`, `session`,
      `controls`, `status`, `messages_panel`, `layout`); the machine runs at once (author's
      choice); layout per configuration in `~/.config/sbc-emu/layouts/` (author's choice);
      shortcuts F5/F6/F10/F11/Shift+F11/Ctrl+Q; `--frames n` for the smoke test
  - [x] Dev profile too slow for real time (4.5 MHz): `sbc-core` optimised in the dev profile,
        now 40 MHz
  - [x] Bug found by the smoke test: a dockspace in a window needs an explicit root ID; the
        smoke test now also requires an empty standard error
  - [x] Bug found by the manual check UI-2, step 12: a panel dragged out of the main window was
        docked again at the next start. Dear ImGui drops a saved dockspace without windows at
        start, so "apply the default layout if the dockspace is missing" re-applied it. The
        default layout is now applied only when no layout file existed (or on *View → Reset
        layout*); regression test in `tests/main_window.rs`
  - [x] Bug found by the author: the position and size of the main window were not saved
        (only the Dear ImGui layout inside it). Now saved per configuration in a `.window` file
        next to the layout
  - [x] Requirement of the author: after moving from two monitors to one, the window must be
        fully visible. The saved position is used only if the left 200 px of the title bar lie
        on one screen, and the window is shrunk to fit that screen; otherwise the desktop places
        it, shrunk to the primary screen
  - [x] Bug found by the author: a panel dragged out of the main window did not follow the
        mouse when resized and could become too small to enlarge (Dear ImGui resizes undecorated
        windows itself; X11 applies sizes asynchronously). Dragged-out windows now get the
        window manager's frame (author's choice), and panels keep at least 320 × 120
- [x] Plan step 15: serial port (`sbc-host::serial`: `PortLink`, `HostSerialPorts` on the
      `serialport` crate), non-blocking send and receive, clear open errors; tested over pseudo
      terminals and with the real ESP32 peripheral (manual check SER-1)
  - [x] `power_on` opens serial devices through the `SerialPorts` interface of `sbc-core`,
        implemented by `sbc-host`; `--check` opens them too
  - [x] Errors of the serial device while running are reported (event "serial device error");
        the ACIA stays disconnected until a power cycle
  - [x] Mark/space parity and 1.5 stop bits warn like an unusual rate; the event is now "ACIA
        line settings not supported by the serial device"
  - [x] Bug found on the way: writing a block to a terminal device blocked until all bytes were
        taken; bytes are now written one at a time
- [x] Plan step 14: end-to-end test of the G3 machine (`tests/g3_machine.rs`): a ca65 test ROM
      (`tests/data/g3/`) with bank switching, VGA font copy and screen, VIA 100 Hz interrupt and
      ACIA echo, run from a configuration file through the debugger; architecture overview of the
      whole core
- [x] Plan step 13: debugger core part 2: watchpoints on data accesses (the CPU tells
      instruction fetches apart, `CpuBus::fetch`; the bus logs data accesses on request), events of
      the specification 9.3 with switchable message and stop, messages list counting repeats,
      trace of the last 1000 steps, stopwatch, `Debugger::power_cycled`
- [x] Plan step 12: debugger core part 1 (`sbc-core::debugger`): disassembler checked against
      ca65 for every opcode, run / step into / step over / step out / run to cursor, breakpoints
      at addresses or labels with an optional bank; step over and step out recognise processes
      by their banked stacks; `Cpu::next_step`
- [x] Bug: `hw_cfg/Ex65C02SBC_G3.cfg` pointed to the BIOS with `../`, relative to `hw_cfg/`;
      fixed by the author (`../../Ex65C02SBC_G3/...`)
- [x] Plan step 11: VGA4 (`sbc-core::devices::Vga`: video RAM, picture, palette), VGA areas as
      write listeners on the bus (also for program loading), `VGA_TEXT`, `VGA_FG`, `VGA_BG`,
      `VGA_FONT [<font-file>]` in the configuration; `--ui-test` uses the core palette
- [x] Plan step 10: 6551 ACIA W65C51N (`sbc-core::devices::Acia`), serial link interface and
      terminal back end (`sbc-core::serial`), device warnings, `ACIA` in the configuration
- [x] Plan step 9: 6522 VIA part 1 (`sbc-core::devices::Via`: ports, timers, interrupts),
      `VIA` in the configuration, `Device::as_any`, `Bus::devices`; BIOS 100 Hz timer test
- [x] Plan step 8: configuration file and command line (`sbc-core::config`, `sbc-emu --check`);
      user manual `docs/manual.md`
- [x] Plan step 7: file formats (`sbc-core::formats`: ROM, Atari `.com`, ld65 labels, font) and
      program loading (`Bus::load`); ca65-built test data in `crates/sbc-core/tests/data/formats/`
- [x] Note in CLAUDE.md: Atari files in related projects only served development; `.com` is just
      a container format
- [x] Plan step 6: machine and timing (`sbc-core::machine`: `Machine`, `Pacer`, `SpeedMeter`)
- [x] Plan step 5: CPU WDC 65C02 (212 opcodes, WAI/STP); Klaus Dormann's 65C02 extended
      opcodes test (NOP test of reserved opcodes skipped) and SingleStepTests (2,100,000 cases) pass
- [x] Plan step 4: CPU NMOS 6502 (`sbc-core::cpu`); Klaus Dormann's functional test and
      SingleStepTests (1,510,000 cases) pass; `scripts/fetch-test-data.sh`
- [x] Plan step 3: bus, memory and bank switching (`sbc-core::address`, `sbc-core::bus`);
      specification 6.3: the bank mask must be of the form 2^n - 1
- [x] Manual check UI-1 passed (2026-12-15)
- [x] Bug: `sbc-emu --ui-test` failed with "SDL not configured with OpenGL/GLX support".
      Cause: the first build ran before the packages of section 6 were installed; SDL's CMake cache
      kept "OpenGL not found", so SDL was built with EGL only. Fixed by `cargo clean -p sdl3-sys`
      and a rebuild; the setup guide explains it; `--ui-test` now prints the OpenGL version.
- [x] Plan step 2: technology check SDL3 + Dear ImGui (`sbc-emu --ui-test`, offscreen smoke test,
      setup guide section 6 verified, `docs/manual-checks.md`)
- [x] Licence identifier in `Cargo.toml`: `GPL-3.0-only` (author's choice)
- [x] Plan step 1: workspace (`sbc-core`, `sbc-host`, `sbc-emu`), `scripts/check.sh`,
      setup guide section 8, `docs/architecture.md`
- [x] ACIA: only the usual baud rates on the serial device (specification, section 7.6)
- [x] Serial port access (`dialout` group) added to `docs/development-setup.md`, section 9
