# Test data of the `.zap` level of the panel *Source*

Used by the tests of plan steps 49 and 50 (`crates/sbc-emu/src/main_window/tests.rs`,
`crates/sbc-emu/src/session/tests.rs`, `source_files.rs`).

| File | Contents |
| --- | --- |
| `prog.zap` | A small program in Zap, the language of the author's compiler `zapc` |
| `prog.s` | Its assembly, written by hand as `zapc` writes it: a comment `; <path>.zap <line>: <text>` before the code of each line, `; -- Procedure X --` before each procedure, the parameter of `Store` stored before its first line, its block `asm` between `; ASM_BLOCK_BEGIN` and `; ASM_BLOCK_END` without comments; the path does not exist, so the emulator finds `prog.zap` by its name next to `prog.s` |
| `prog.ld.cfg` | ld65 configuration: zero page, a 4 KiB ROM at `$F000` |
| `prog.bin`, `prog.lbl`, `prog.dbg` | The built ROM, its labels and the debug file of ld65 |
| `nosrc.bin` | A ROM at `$E000` without a source: `LDX #$01`, `INX`, `RTS` (called from the block `asm`) |
| `zap.cfg` | The machine: RAM, the ROM, `nosrc.bin`, `DEBUGINFO prog.dbg` |
| `build.sh` | Rebuilds the ROM, the labels, the debug file (needs cc65) and `nosrc.bin` |

The built files are versioned, so the tests do not need cc65.
