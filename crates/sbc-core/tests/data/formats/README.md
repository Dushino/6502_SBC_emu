# Test data of the file formats

Used by `crates/sbc-core/tests/formats.rs`.

| File | Contents |
| --- | --- |
| `program.s` | Source of a small test program for ca65 |
| `program.cfg` | ld65 configuration: Atari binary file with segments at `$0300`, `$4800` and `$02E0` |
| `program.com` | The built program: header, two segments (the second with a repeated header) and a run address segment |
| `program.lbl` | Labels written by `ld65 -Ln` |
| `build.sh` | Rebuilds `program.com` and `program.lbl` (needs cc65) |

The built files are versioned, so the tests do not need cc65.
