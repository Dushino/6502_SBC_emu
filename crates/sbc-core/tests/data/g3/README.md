# Test data of the end-to-end test of the G3 machine

Used by `crates/sbc-core/tests/g3_machine.rs`.

| File | Contents |
| --- | --- |
| `g3.cfg` | The reference machine Ex65C02SBC_G3 + VGA4, with the test ROM and the ACIA on the terminal |
| `g3test.s` | Source of the test ROM for ca65: bank switching, the VGA font copy and screen, the VIA 100 Hz interrupt, ACIA echo |
| `g3test.cfg` | ld65 configuration: a 32 KiB image for `$8000-$FFFF`, variables in RAM BANK 0 from `$5000` |
| `g3test.bin`, `g3test.lbl` | The built image and its labels (`ca65 -g`, so local labels are included) |
| `g3test.dbg` | The debug file of ld65 (`--dbgfile`): the source lines of each address, for the panel *Source* |
| `build.sh` | Rebuilds the image and the labels (needs cc65) |

The built files are versioned, so the tests do not need cc65.
