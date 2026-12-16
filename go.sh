#!/bin/bash
#sbc-emu machines/Ex65C02SBC_G3.cfg --check

#Configuration: machines/g3.cfg
#CPU:           WDC 65C02, 6.125 MHz
#Memory map:
#  $0000-$3FFF  MBANK window, 8 banks
#  $4000-$7FFF  RAM BANK 0
#  $6800-$6FFF  VGA_TEXT
#  $7000-$77FF  VGA_FG
#  $7800-$7FFF  VGA_BG
#  $8000-$80FF  6522 VIA
#  $8100-$81FF  6551 ACIA, terminal
#  $8200-$82FF  MBANK register
#  $8400-$FFFF  ROM ../bios/out/bios.0 from offset $0400
#  $F000-$F7FF  VGA_FONT
#Program:       programs/hello.com into bank 2: 2 segments, 4 bytes
#Labels:        53
#Reset vector:  $8524

#cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg

# cargo run -p sbc-emu machines/Ex65C02SBC_G3.cfg --check
# cargo run -p sbc-emu -- machines/Ex65C02SBC_G3.cfg
cargo run -p sbc-emu -- machines/Ex65C02SBC.cfg