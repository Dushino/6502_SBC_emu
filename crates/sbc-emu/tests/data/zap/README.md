# Test data of the `.zap` level of the panel *Source*

Used by the tests of plan step 49 (`crates/sbc-emu/src/main_window/tests.rs`,
`source_files.rs`).

| File | Contents |
| --- | --- |
| `prog.zap` | A small program in Zap, the language of the author's compiler `zapc` |
| `prog.s` | Its assembly, written by hand as `zapc` writes it: a comment `; <path>.zap <line>: <text>` before the code of each line, `; -- Procedure X --` before each procedure; the path does not exist, so the emulator finds `prog.zap` by its name next to `prog.s` |
| `prog.ld.cfg` | ld65 configuration: zero page, a 4 KiB ROM at `$F000` |
| `prog.bin`, `prog.lbl`, `prog.dbg` | The built ROM, its labels and the debug file of ld65 |
| `zap.cfg` | The machine: RAM, the ROM, `DEBUGINFO prog.dbg` |
| `build.sh` | Rebuilds the ROM, the labels and the debug file (needs cc65) |

The built files are versioned, so the tests do not need cc65.
