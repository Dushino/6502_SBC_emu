# Test data of the serial link tests

Used by `crates/sbc-host/tests/esp32.rs`.

| File | Contents |
| --- | --- |
| `esp32test.s` | Source of the test ROM for ca65: sends the ESP32 queries `1??S` and `1??XRv` through the ACIA and stores the answers |
| `esp32test.cfg` | ld65 configuration: a 4 KiB image for `$F000-$FFFF`, variables in RAM from `$0200` |
| `esp32test.bin`, `esp32test.lbl` | The built image and its labels |
| `build.sh` | Rebuilds the image and the labels (needs cc65) |

The queries belong to the system plane of the ESP32 protocol
(`~/src/Ex65C02SBC_G3/ESP32/comm_protocol.md`): read-only, they change
nothing on the peripheral. The built files are versioned, so the tests do
not need cc65.
