# Test data of `sbc-emu --check`

Used by `crates/sbc-emu/tests/check.rs`.

| File | Contents |
| --- | --- |
| `machine.cfg` | A valid configuration: RAM, ROM, a program and labels from `crates/sbc-core/tests/data/formats/` |
| `rom.bin` | 1 KiB ROM for `$FC00-$FFFF`: `NOP`s, reset vector `$0300` |
| `bad.cfg` | A configuration with an error on line 4 |
