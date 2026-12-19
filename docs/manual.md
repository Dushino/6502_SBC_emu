# User manual

How to use the 6502 SBC emulator. The manual grows with the implementation;
it describes what works now. What is planned is described in the
[specification](specification.md).

**Current state:** the emulator runs the reference machine Ex65C02SBC_G3
with VGA4 and its real BIOS: the CPUs 6502 and 65C02, memory with bank
switching, the 6520 PIA, the 6522 VIA, the 6526 CIA, the 6551 ACIA on the
terminal or a real serial device, VGA4, simple input and output ports; the
debugger (section 3), the peripheral windows (section 3.6), loading programs
and the power cycle (section 3.7). Section 4 shows the typical work on the
BIOS. Also the 6530 RRIOT, a keypad matrix and seven-segment displays on
the pins of the chips (e.g. for a KIM-1). Not implemented: the 6532 RIOT
(deferred, section 2.3).

## 1. Starting the emulator

```text
sbc-emu [<config-file>] [--load <file.com>:<bank>]... [--labels <file.lbl>]...
        [--dbg <file.dbg>]... [--layout <file.layout>] [--check]
```

`sbc-emu` is one executable file, built by `scripts/build.sh` in the
repository directory:

| Command | Where the program goes | How to start it |
| --- | --- | --- |
| `scripts/build.sh` | `dist/sbc-emu` in the repository | `dist/sbc-emu machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg` |
| `scripts/build.sh ~/.local/bin` | `~/.local/bin/sbc-emu` ([development-setup.md](development-setup.md), section 10) | `sbc-emu machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg` in any directory |

SDL3 is linked into the file; it needs no other library than those of every
Linux system. Run the script again after the source code changed.

During development, start it through cargo in the repository directory
instead; everything after `--` goes to the emulator:

```bash
cargo run --release -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg
cargo run -p sbc-emu -- crates/sbc-core/tests/data/g3/g3.cfg --check
```

Without `--check` the emulator opens its window and the machine runs at
once (unless *Run → Run after start* is switched off for the
configuration, section 3.1). Without a configuration file the emulator
starts the configuration of its last start; the first time (or if that file
is gone) it starts an empty machine (a 65C02 with RAM,
`~/.config/sbc-emu/empty.cfg`) and opens *Open configuration...* at once
(section 3.12). `--release` builds an optimised program: the emulation is fast enough
in the normal (debug) build too, but the window reacts more smoothly.

| Argument | Meaning |
| --- | --- |
| `<config-file>` | The machine configuration (section 2). Without it, the one of the last start (or the empty machine and a choice); `--check` needs one. |
| `--load <file.com>:<bank>` | Load an Atari `.com` program into RAM bank `<bank>`. If the configuration has no `MBANK`, give only the file: `--load prog.com`. May be repeated. |
| `--labels <file.lbl>` | Load debugger labels written by `ld65 -Ln`. May be repeated. |
| `--dbg <file.dbg>` | Load a debug file of ld65 (`ld65 --dbgfile`): the source lines of the program and its labels (section 2.6). May be repeated. |
| `--layout <file.layout>` | Keep the windows in this file instead of the one next to the configuration (section 3.5). |
| `--check` | Build the machine, print a summary and exit. Use it to check a configuration. |
| `-h`, `--help` | Print the usage. |
| `-V`, `--version` | Print the version. |
| `--frames <n>` | Close the emulator window after n frames and print the state (for automated tests). |
| `--screenshot <file.ppm>` | With `--frames`: save the picture of the last frame (for checking the drawing without a screen). |
| `--ui-test [--frames <n>]` | Open a test window to check the graphics (see the [setup guide](development-setup.md), section 6). |

Options may be given in any order. Paths on the command line are relative
to the current directory.

### Checking a configuration

```text
$ sbc-emu machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg --check
Configuration: machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg
CPU:           WDC 65C02, 6.125 MHz
Memory map:
  $0000-$3FFF  MBANK window, 8 banks
  $4000-$7FFF  RAM BANK 0
  $6800-$6FFF  VGA_TEXT
  $7000-$77FF  VGA_FG
  $7800-$7FFF  VGA_BG
  $8000-$80FF  6522 VIA
  $8100-$81FF  6551 ACIA, /dev/serial/by-id/usb-Prolific_Technology_Inc._USB-Serial_Controller_D-if00-port0
  $8200-$82FF  MBANK register
  $8400-$FFFF  ROM ../../Ex65C02SBC_G3/BIOS/out/bios.0 from offset $0400
  $F000-$F7FF  VGA_FONT
Labels:        53
Reset vector:  $8524
```

The summary shows the memory map sorted by address, the programs loaded at
power-on (e.g. `Program: programs/hello.com into bank 2: 2 segments, 4
bytes`), the number of labels and the reset vector the CPU will start from.
`--check` also opens the serial devices, so it tells whether the adapter is
there.

### Errors and exit codes

An error names the file and the line, or the command-line argument:

```text
error: machines/my.cfg:12: overlaps RAM $0000-$7FFF
error: machines/my.cfg:8: ROM file `bios.0`: No such file or directory (os error 2)
error: command line `--load prog.com:9`: bank 9 does not exist; MBANK has 8 banks (0-7)
```

| Exit code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Error in the configuration, in a file it names, or while running |
| 2 | Wrong command-line arguments |

## 2. Configuration file

The configuration file describes the machine: the CPU, its clock, memory,
peripherals, and the files loaded at power-on.

### 2.1 General rules

- Plain text, one item per line. Empty lines are ignored. A line ending
  with `\` goes on on the next line (for long items such as `KEYPAD`);
  empty and comment lines between are skipped.
- `;` starts a comment that runs to the end of the line.
- Keywords and types may be written in upper or lower case.
- Numbers: `$8000` hexadecimal, `%00000111` binary, `32768` decimal.
- Paths are relative to the directory of the configuration file. A path
  with spaces is written in double quotes: `"my files/bios.0"`.

### 2.2 System items

| Item | Meaning | Default |
| --- | --- | --- |
| `CPU 6502` or `CPU 65C02` | The CPU: MOS 6502 (NMOS) or WDC 65C02. | mandatory |
| `CLOCK <frequency>` | The CPU clock; the emulator keeps real time. Written as `6.125MHz`, `6.125 MHz`, `500kHz` or `6125000` (hertz). Without it, the timing of peripherals (e.g. ACIA bit times) assumes 1 MHz. | maximum speed |
| `VGA_SCALE <n>` | Size of the VGA window: one VGA pixel as n × n screen pixels, 1 to 8. The scale chosen in the window is remembered (section 3.6); `VGA_SCALE` applies at the first start and again when it is changed here. | 2 |
| `LABELS <file>` | Debugger labels from `ld65 -Ln`. May be repeated. | — |
| `DEBUGINFO <file>` | The debug file of ld65 (`ld65 --dbgfile`): the source lines of the program (the panel *Source*, section 3.4) and its labels. May be repeated. | — |
| `LOAD <file.com> [BANK <n>]` | Load an Atari `.com` program at power-on. `BANK` is required when the machine has `MBANK` and not allowed otherwise. May be repeated. | — |
| `STIMULI <file>` | A stimuli file the pattern generator starts at power-on (and after every power cycle); its window opens (section 3.10). A mistake in the file is an error of the configuration, with the line of the file. | — |
| `KEYPAD …` | A keypad matrix on the pins of devices; see below. May be repeated. | — |
| `DISPLAY7 …` | A seven-segment display on the pins of devices; see below. May be repeated. | — |

Each of `CPU`, `CLOCK`, `VGA_SCALE` and `STIMULI` may appear only once.

**Keypad matrix** (specification, section 7.10):

```
KEYPAD <rows>x<columns>
       ROWS    <address> <pin per row> HIGH|LOW
    or ROWS    <address> <pins, bit 0 first> DECODER <output of row 0>
    or ROWS    <address> <pins, bit 0 first> DECODER <first>-<last>
       COLUMNS <address> <pin per column> HIGH|LOW
       KEYS    "<labels of row 0>" "<row 1>" …
       [LAYOUT "<labels of a line of the window>" …]
       [EXTRA  <label>:RESET|NMI|IRQ[:<key>] …]
       [GHOSTING] [BOUNCE <milliseconds>]
```

- The address picks the device whose range contains it; the pins are
  named as in its window (`PB0`, `CA2`, `D3`); ranges such as `PB0-PB3`.
- `ROWS … LOW`: the program selects a row by pulling its pin low;
  `DECODER 0`: the pins form a binary number (bit 0 first) into a decoder
  (e.g. 74138, 74145), whose output r selects row r; `DECODER 3-0`: output
  3 selects row 0, output 0 row 3.
- `COLUMNS … LOW`: a column reads low while a pressed key connects it to a
  selected row, otherwise high (pull-ups). The keypad drives these pins;
  they must be inputs of the device.
- The levels are those at the pins; inverters, transistors or diodes in
  between are not described.
- `KEYS`: one quoted text per row with a label per column (`-`: no key);
  `label:key` binds a key of the computer (`GO:Enter`, `AD:F1`; names:
  Enter, Space, Tab, Backspace, Escape, Insert, Delete, Home, End, PageUp,
  PageDown, Up, Down, Left, Right, F1-F12, A-Z, 0-9, Keypad0-Keypad9,
  KeypadAdd, KeypadSubtract, KeypadMultiply, KeypadDivide, KeypadDecimal,
  KeypadEnter, Minus, Equal, Period, Comma, Slash, Semicolon, Apostrophe,
  LeftBracket, RightBracket, Backslash).
- `LAYOUT`: the lines of the window by label; every key once.
- `EXTRA RS:RESET ST:NMI`: keys outside the matrix wired to RES, NMI or IRQ.
- `GHOSTING`: a matrix without diodes (phantom keys); `BOUNCE 5`: contacts
  bounce for 5 ms after a press and a release.

The columns follow the rows after every instruction that writes to the
device of the rows, and at once when a key changes. Example, a hex keypad on
port B of a VIA (rows PB0-PB3 outputs, columns PB4-PB7 inputs):

```
$8000 - $80FF VIA
KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \
       KEYS "1 2 3 A" "4 5 6 B" "7 8 9 C" "E 0 F D"
```

**Seven-segment display** (specification, section 7.11):

```
DISPLAY7 <digits>
         SEGMENTS <address> <pins a b c d e f g [dp]> HIGH|LOW
         DIGITS   <address> <pin per digit> HIGH|LOW
      or DIGITS   <address> <pins, bit 0 first> DECODER <output of digit 0>
      or DIGITS   <address> <pins, bit 0 first> DECODER <first>-<last>
         [GROUPS <digits of a group> …] [COLOR RED|GREEN|YELLOW|BLUE]
```

- 1 to 16 digits, digit 0 on the left; 7 or 8 segment pins in the order
  a-g, dp.
- `SEGMENTS … HIGH`: a segment of the selected digit is lit while its pin
  is high. `DIGITS … LOW`: a digit is selected while its pin is low;
  `DECODER 4`: the pins form a binary number into a decoder, whose output
  4 + d selects digit d; `DECODER 7-0`: output 7 is the leftmost digit,
  output 0 the rightmost.
- The levels are those at the pins; the transistors that drive the anodes
  or cathodes (and may invert) are not described.
- One digit may go without `DIGITS` (always selected), e.g. on a
  `PORT_OUT`.
- `GROUPS 4 2`: a gap after the fourth digit (as the address and data of
  the KIM-1).
- The display only watches the pins: they may also be the rows and
  columns of a keypad.

The display looks at its pins after every instruction that writes to the
device of the segments or the digits. Example, eight digits on a VIA
(segments on port A, low = lit; digits through a 74138 on PB0-PB2):

```
$8000 - $80FF VIA
DISPLAY7 8 SEGMENTS $8000 PA0-PA7 LOW DIGITS $8000 PB0-PB2 DECODER 0 \
         GROUPS 4 4
```

### 2.3 Address items

```text
<from> - <to> <TYPE> [<parameters>]
```

- `<from>` and `<to>` are inclusive; the spaces around `-` are optional.
- **Mirroring:** a peripheral with fewer registers than the range repeats
  over the whole range, as with incomplete address decoding on the real
  board. The range must start on a multiple of the peripheral's size and its
  size must be a multiple of it. The same holds for the VGA areas (size
  `$800`).
- **Overlaps** are errors. Exceptions: the `MBANK` window may lie over
  `RAM`; a VGA area may lie over `RAM`, `RAM BANK`, the `MBANK` window,
  `ROM` or unused addresses, but not over a peripheral, the `MBANK`
  register or another VGA area.

| Type | Parameters | Meaning |
| --- | --- | --- |
| `RAM` | — | RAM; all `$00` at power-on. |
| `RAM BANK <n>` | bank number | The range always shows bank n of the `MBANK` window (same size as the window). |
| `ROM` | `<file> [OFFSET <n>]` | ROM with the content of a binary file, used from byte `OFFSET` (default 0). The rest of the file must fill the range exactly. Writes are ignored. |
| `MBANK` | `<mask> <from> - <to>` | Bank switch: a write-only register at the item's range; the low bits selected by `<mask>` choose the bank shown in the window `<from> - <to>`. There are mask + 1 banks; the mask must be `$00`, `$01`, `$03`, `$07`, … `$FF`. Bank 0 after power-on and reset. |
| `PIA` | — | 6520 PIA (the same as the MC6821 and the W65C21), 4 registers: port A or DDRA (chosen by bit 2 of CRA), CRA, port B or DDRB, CRB. The control lines CA1, CA2, CB1, CB2 with their flags (bits 7 and 6 of the control registers, cleared by reading the port), CA2 read strobe, CB2 write strobe, manual outputs. IRQA and IRQB both go to the IRQ of the CPU. Input pins and control lines read as 1 until they are switched in the PIA window (section 3.6). |
| `VIA` | — | 6522 VIA as described by the WDC W65C22 data sheet, 16 registers. Ports A and B with input latching, the control lines CA1, CA2, CB1, CB2 with interrupts, handshake and pulse outputs, timers 1 and 2, the shift register, interrupts. Input pins and control lines read as 1 until they are switched in the VIA window (section 3.6). |
| `CIA` | — | 6526 CIA as the MOS chip behaves, 16 registers: ports A and B with data direction registers, timers A and B (one-shot or continuous, period latch + 1, force load, output on PB6 / PB7 as a pulse or toggle; timer B can count timer A underflows), the time-of-day clock (BCD, AM/PM, alarm; reading the hours latches the time until the tenths are read, writing the hours stops it until the tenths are written), the serial port and the interrupt control register. The lines CNT, SP and FLAG are switched in the CIA window (section 3.6); PC is low for one cycle after port B is accessed. The time of day runs from power-on at 1:00:00.0 and counts tenths of the emulated CPU clock (`CLOCK`), whatever CRA bit 7 (50 / 60 Hz) says. |
| `ACIA` | `[<serial-device>] [BAUD <n>]` | 6551 ACIA as made by WDC (W65C51N), 4 registers. With a serial device (e.g. `/dev/serial/by-id/usb-…-port0`) it is connected to it, see below; without one it is connected to the terminal (its window, section 3.6). `BAUD <n>` fixes the speed of the serial device: 50, 75, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400, 57600 or 115200. |
| `PORT_IN` | — | Input port: 8 bits set by the switches and push-buttons of its window (section 3.6); a read returns them, a write is ignored. One register, repeated over the range (e.g. `$8300 - $8300 PORT_IN`). `$00` at power-on; RES does not change it. |
| `PORT_OUT` | — | Output port: a write latches 8 bits, shown as LEDs in its window. It cannot be read: a read gives `$FF` and the warning of an unmapped address. One register, repeated over the range. `$00` at power-on; RES does not change it. |
| `VGA_TEXT` | — | VGA4 character codes, 40 × 30, row by row (`$000-$4AF` of the area). `$00` at power-on. |
| `VGA_FG` | — | VGA4 foreground colour of every character, `BBGGGRRR`. `$FF` (white) at power-on. |
| `VGA_BG` | — | VGA4 background colour of every character, `BBGGGRRR`. `$00` (black) at power-on. |
| `RIOT6530` | `<chip> ROM <file> [OFFSET <n>]`, `<chip> RAM`, `<chip> IO [CS PB5\|PB6 …] [IRQ\|NMI]` | A part of a 6530 RRIOT, see below. |
| `MIRROR` | `<from> - <to>` | The range repeats the addresses `<from> - <to>`, see below. |
| `VGA_FONT` | `[<font-file>]` | VGA4 font: 256 characters × 8 bytes, a byte is one pixel row, bit 7 the leftmost pixel. Loaded from the font file (exactly 2048 bytes) at power-on, otherwise all `$00`. |

The ACIA behaves like the W65C51N: the "transmitter empty" status bit is
always 1, so the program must wait itself before writing the next byte. The
emulator warns when a byte is written before the previous one was sent
(the real chip would corrupt it). Received bytes arrive at the pace of the
baud rate; a byte that arrives before the previous one was read is lost and
the overrun bit is set, as on the real chip.

**Serial device.** Use the stable name under `/dev/serial/by-id/` (it stays
the same when the adapter is plugged into another USB socket); `ls -l
/dev/serial/by-id/` lists the adapters connected now. The user must be in the
`dialout` group ([development-setup.md](development-setup.md), section 9).

- The device is opened at power-on (also by `--check`) and can be open in
  one program only. If it cannot be opened, the emulator says why: it does
  not exist (with the list of the devices connected now), permission
  denied, or in use by another program.
- Until the program sets the ACIA, the device runs at 19200 baud, 8N1 (or at
  `BAUD <n>`). Then it follows the ACIA's control register: rate, data
  bits and stop bits, always without parity (the W65C51N has none). What
  the device cannot do gives a warning and leaves that setting as it was:
  rates other than the usual ones (109.92, 134.58, 3600 and 7200 baud),
  1.5 stop bits. With `BAUD <n>` the rate stays fixed. The selection `0000`
  is 115200 baud, as on the W65C51N.
- The ACIA follows the WDC W65C51N data sheet: a command the chip does not
  allow gives the warning *ACIA command not allowed by the W65C51N* in the
  messages panel: the transmitter interrupt (command bits 2-3 = `01`, "Do
  not use"; no interrupt is requested), echo mode with bits 2-3 not `00`,
  parity (bit 5).
- The DTR and RTS lines of the ACIA are not passed to the device.
- If the device fails while running (e.g. the adapter is unplugged), the
  emulator warns once and the ACIA is disconnected; a power cycle opens the
  device again.
- The emulation never waits for the device: bytes to send wait in a queue.
  At maximum speed a program can send faster than the line; when 64 KiB
  wait, further bytes are dropped with a warning.
- Slowed down (*Speed*), the ACIA takes the bytes of the device as slowly
  as its program runs; they wait in a queue and none is lost, but the
  device itself may give up waiting for an answer (its own time-outs).

The VGA areas behave like VGA4: they only listen to writes. A write into a
VGA area goes to the video RAM of VGA4 and to the memory under the area;
reads come from the memory under it (an area over unused addresses reads
`$FF`). So the BIOS can copy the font from ROM to VGA4 by reading
`$F000-$F7FF` and writing the same bytes back, and such writes to ROM are
not reported. Each VGA area may appear once; an area that is left out keeps
its power-on content. Reset does not change the video RAM. The picture is
320 × 240 pixels (40 × 30 characters of 8 × 8 pixels); its window is
described in section 3.6. VGA4's internal registers (`$8304-$8306`) are not
emulated.

**6530 RRIOT** (`RIOT6530`, specification, section 7.5). A chip is given
by its parts, each on its own line and bound by the name of the chip:

```
$1C00 - $1FFF RIOT6530 K002 ROM "6530-002.bin"   ; 1 KB mask ROM
$17C0 - $17FF RIOT6530 K002 RAM                  ; 64 bytes
$1740 - $177F RIOT6530 K002 IO CS PB6 IRQ        ; ports and timer
```

- A part repeats over a larger range (the 16 registers over `$1740-$177F`
  above); the start must be aligned to the size of the part. A part the
  board does not use may be left out.
- `IO`: ports A and B with their data direction registers and the interval
  timer: write the count to A2 = 1 (A1A0: divide by 1, 8, 64, 1024; A3:
  interrupt enabled), read it at A2 = 1, A0 = 0, the flag (bit 7) at A0 = 1.
  `CS PB5` / `CS PB6`: the pin is a chip select (a mask option), not a pin
  of the port. `IRQ` or `NMI`: PB7, the interrupt output, is wired to that
  input of the CPU; without it, PB7 only goes low.

**Mirror** (`MIRROR`): addresses that repeat other ones because address
lines are not decoded, e.g. the KIM-1, whose 8 KB repeat up to `$FFFF` so
that the CPU finds its vectors in the ROM at `$1FFA-$1FFF`:

```
$2000 - $FFFF MIRROR $0000 - $1FFF
```

Not implemented yet (the configuration reports it): `RIOT6532` (deferred).

### 2.4 Examples: Ex65C02SBC_G3 and KIM-1

The configuration of the reference machine, `machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`
(the BIOS repository lies next to this one, in `~/src/Ex65C02SBC_G3`):

```text
; Ex65C02SBC_G3 + VGA4
CPU   65C02
CLOCK 6.125MHz
VGA_SCALE 3

$8200 - $82FF MBANK $07 $0000 - $3FFF       ; 8 banks of 16 KiB at $0000-$3FFF
$4000 - $7FFF RAM BANK 0                    ; system process data: always bank 0

$8000 - $80FF VIA
$8100 - $81FF ACIA /dev/serial/by-id/usb-Prolific_Technology_Inc._USB-Serial_Controller_D-if00-port0   ; real ESP32 peripheral
$8400 - $FFFF ROM ../../Ex65C02SBC_G3/BIOS/out/bios.0 OFFSET $0400

$6800 - $6FFF VGA_TEXT
$7000 - $77FF VGA_FG
$7800 - $7FFF VGA_BG
$F000 - $F7FF VGA_FONT                      ; font is copied by the BIOS

LABELS ../../Ex65C02SBC_G3/BIOS/out/bios.lbl
DEBUGINFO ../../Ex65C02SBC_G3/BIOS/out/bios.dbg   ; source lines (ld65 --dbgfile)
```

- `bios.0` is a 32 KiB image of `$8000-$FFFF`; the first `$400` bytes lie
  under the I/O area, so the ROM item starts at `$8400` with offset `$0400`.
- To try the machine without the bank 0 mirror, replace
  `$4000 - $7FFF RAM BANK 0` by `$4000 - $7FFF RAM`.
- The VGA text and colour areas lie over `RAM BANK 0`, the font over the
  ROM; the BIOS fills the font itself, so `VGA_FONT` needs no font file.
- The ACIA is connected to the ESP32 peripheral through a USB serial adapter.
  Without the peripheral, write `$8100 - $81FF ACIA` to use the terminal
  instead.

**KIM-1.** `machines/KIM-1/kim1.cfg` is the KIM-1 of MOS Technology with
its original ROMs: two 6530s with their ports, RAM and ROM, the mirror of
the 8 KB up to `$FFFF`, the keypad and the display on the ports of the
6530-002, the labels of the monitor and a file that sets the NMI and IRQ
vectors. `machines/KIM-1/README.md` describes it, with the keys of the
computer for the keypad (GO Enter, AD F1, DA F2, PC F3, ST F7, RS F8).

### 2.5 Loading programs

- Format: Atari `.com` / `.xex` binary files, used only as a container of
  memory segments. Programs are never started; a segment at `$02E0` (the
  Atari run address) is loaded like any other data.
- The program goes into the given RAM bank, as if that bank were selected;
  the bank register is not changed. A `RAM BANK` area keeps its own bank.
- A segment in a VGA area over RAM reaches the VGA video RAM too, as a
  CPU write would.
- If any segment touches ROM, a peripheral or an unmapped address, the
  program is not loaded at all and the error names the segment and the
  address. A VGA area does not change that: a segment in `VGA_FONT` over
  ROM is rejected.
- Order: the `LOAD` items of the configuration first, then the `--load`
  arguments.
- While the emulator runs, *File → Load program...* loads one more program
  (section 3.7). A power cycle loads the programs of the configuration and
  the command line again, not those loaded through the dialog.

### 2.6 Labels

Label files are written by the ld65 linker with the option `-Ln`
(`al 008400 .START`). Labels whose name starts with `__` are generated by
the linker and ignored. A label whose value exceeds `$FFFF` is a constant
of the program, not an address (e.g. `CPU_FREQ`, the CPU clock in hertz):
it is left out with a warning, on the terminal (also with `--check`) and in
the messages panel, e.g. `warning: label file
`../../Ex65C02SBC/bios/out/bios.lbl`, line 24: `CPU_FREQ` = $5D75C8 exceeds
$FFFF: a constant, not an address; left out`. The labels of all files are
combined; the debugger
shows them (disassembly, registers, trace, messages, status bar) and accepts
them wherever an address is entered, also with an offset (`_CH_PTR+1`).

**Debug files** (`DEBUGINFO`, `--dbg`) are written by ld65 with the option
`--dbgfile` (for ca65 sources also assembled with `-g`, so that local
labels are in). They tell the source line of every byte of the program, for
the panel *Source* and the source lines of the disassembly (section 3.4),
and the labels of the program, which join those of the label files (again
without the names of `__`). ld65 names the source files relative to the
directory it ran in: the emulator looks for them next to the debug file
and in the directories above it (`out/bios.dbg` finds `./src/bios.s` in
the directory of `out/`). Debug files and their sources are read again at
every power cycle, so a rebuilt program brings its new lines.

## 3. The main window

![The main window with the Ex65C02SBC running its BIOS](images/ex65c02sbc.png)

The window shows the menu, the toolbar, the panels and the status bar. The
machine runs as soon as the window opens: in real time with `CLOCK` (or at
the speed chosen last, see *Speed* below), at maximum speed without it.
With *Run → Run after start* switched off (for each configuration, kept in
its layout) it waits at the reset vector instead, also after a power cycle,
e.g. to debug a BIOS from its first instruction; F5 runs it.
Sliders (the scales of the VGA window and of the displays, the font size)
also follow the mouse wheel while the mouse is over them: up adds one, down
takes one away.

### 3.1 Running the program

| Control | Shortcut | What it does |
| --- | --- | --- |
| Run | F5 | Runs until a breakpoint, a watchpoint, a pin point, an event set to stop, or a pause. |
| Pause | F6 | Pauses after the current instruction. |
| Step into | F11 | Executes one instruction; an interrupt that comes first is entered. With the panel *Source* in use: one source line (section 3.4). |
| Step over | F10 | Like step into, but `JSR` and `BRK` are executed as a whole, and so are interrupts. With the panel *Source* in use: one source line, calls and interrupts as a whole. |
| Step out | Shift+F11 | Runs until the current subroutine or interrupt handler returns. |
| Run to cursor | Ctrl+F10 | Runs until the instruction selected in the disassembly; chosen while the program runs, it stops there next time. In the `MBANK` window it stops in the bank shown now. |
| Toggle breakpoint | F9 | Sets or removes a breakpoint at the instruction selected in the disassembly. |
| Reset | | The RES line: the program starts again at the reset vector; memory stays. A running program keeps running, a step still in progress is abandoned. |
| NMI | | One NMI. |
| IRQ | | The IRQ line is active while the button is held. |
| Speed (toolbar), Run → Speed | | *1× (real time)*: as fast as the real computer of `CLOCK`; *10× slower* … *1 000 000× slower*: that many times slower (with a 1 MHz clock 1000× slower runs 1000 cycles a second), to watch a program, its pins and displays at work; *Maximum speed*: as fast as the computer can. Everything that counts the cycles of the machine slows down with it: timers, the bit times of the ACIA, the brightness of the displays, the pattern generator, the logic analyser, the stopwatch. Only with `CLOCK`; without it the emulator always runs at maximum speed. |
| Run → Speed → Slower | Ctrl+PgDn, Ctrl+Keypad - | One speed slower, down to 1 000 000× slower. The keys are the same on every keyboard layout; Page Down for keyboards without a numeric keypad. |
| Run → Speed → Faster | Ctrl+PgUp, Ctrl+Keypad + | One speed faster, up to maximum speed. |
| File → Load program... | Ctrl+O | Opens the dialog for loading a program (section 3.7); only while paused. |
| File → Save debug setup... | — | Saves the breakpoints, watchpoints, pin points, switches and locked keys into a file (section 3.11). |
| File → Open debug setup... | — | Loads them back from such a file (section 3.11). |
| File → Quit | Ctrl+Q | Ends the emulator, like closing the window. |
| Run → Run after start | — | Whether the machine runs as soon as it is powered on (at the start and after a power cycle); otherwise it waits at the reset vector. For each configuration; on by default. |
| Machine → New configuration... | — | A new configuration: empty or a copy of another one; the emulator switches to it (section 3.12). |
| Machine → Open configuration... | Ctrl+Shift+O | Switches to another machine (section 3.12). |
| Machine → Open recent | — | Switches to one of the last 10 configurations. |
| Machine → Save configuration as... | — | Saves the configuration under another name and goes on with it (section 3.12). |
| Machine → Configuration... | Ctrl+K | Opens the window that changes the configuration of the machine (section 3.12). |
| Machine → Power cycle | Ctrl+Shift+F5 | Switches the machine off and on, reading all files again (section 3.7). |

The buttons that make no sense at the moment are greyed out: while the
program runs only Pause, Reset, NMI, IRQ and the speed work.

The shortcuts work also while typing into a field, e.g. into the terminal
(section 3.6): none of them types a character.

### 3.2 Status bar

From left to right: the state (`Running`, `Stepping over`, `Paused`, or
`Paused:` with the reason, e.g. `Paused: breakpoint at $8524
_RESET_HANDLER`; while running also the speed if it is not real time, e.g.
`Running 1000× slower`, `Running at maximum speed`), the program counter
with its label, the cycles since power-on, the effective speed with the
percentage of `CLOCK` while running (e.g. `6.125 MHz (100 %)`, `6.125 kHz
(0.1 %)`, `6.125 Hz (0.0001 %)`; when few cycles run, it is measured over a
longer time, up to half a minute), and what the CPU's own halt instructions
do:

- While the program runs, `CPU waiting 85 %`: the share of the time the CPU
  waited for an interrupt (`WAI`) since the last refresh; nothing when it
  did not wait. The BIOS and many programs wait with `WAI` between
  interrupts, so this tells how busy the program is.
- While paused, `CPU waiting (WAI)` if the CPU is waiting now.
- `CPU stopped (STP)` when `STP` stopped it (until reset).

While the program runs, the values are refreshed four times per second, so
that they can be read; a new state (e.g. a pause or a breakpoint) is shown
at once, and while paused the values are exact. The fields stay in their
columns, so a growing number does not shift the rest.

### 3.3 Messages panel

The warnings and errors of the emulation (specification, section 9.3):
cycle, PC with its label, the message, and how many times it happened. A
loop repeating a warning counts it instead of filling the list, also when it
goes on to the next address: a loop that writes a page of the ROM gives one
row, `write to ROM at $F800-$F8FF` with `×256` and the cycle of the first
write. *Clear*
empties the list; it keeps the last 1000 messages.

Under *Stops and warnings* every event can be set to write a message and to
stop the program after the instruction that caused it. An undocumented or
reserved opcode always stops. *Loading failed* (a program or a power cycle,
section 3.7) and *Loading warning* (e.g. a label that is not an address,
section 2.6) are not caused by the program and never stop it. The defaults:
messages for everything except `BRK`; stops only for the invalid opcode and
the pattern generator's `$break` and errors (the pattern generator's files:
[stimuli.md](stimuli.md)).

### 3.4 Debugger panels

**Entering an address or a label** (the *Go to* fields, breakpoints,
watchpoints): type a number (`$8400`) or a label, optionally with an offset
(`_CH_PTR+1`). While a label is typed, a list under the field shows the
matching labels with their addresses; upper and lower case do not matter.
One character finds only a label of exactly that name (`a`); from two
characters on also labels that start with the text or contain it. At most 12
are listed (`... 30 more: type more letters`). Click a label, or choose it
with Up / Down and press Enter: in *Go to* the view goes there at once. In
the breakpoint and watchpoint fields a click puts the label into the field
(then press Enter or *Add*), Enter takes it and adds the point. Enter with a name in the wrong case takes the label if
exactly one fits (`_init` → `_INIT`).

**Registers.** A, X, Y, S, PC and P in hexadecimal, the PC with its label,
and the flags as letters (`N V - B D I Z C`; a set flag is highlighted).
While paused, click a value, type the new one in hexadecimal and press
Enter (Esc or a click elsewhere cancels); click a flag to toggle it (B and
the unused bit cannot be set). Below: the cycles since power-on and the
**stopwatch**, which counts cycles from its *Reset* and shows them also in
microseconds (at `CLOCK`, or at 1 MHz without it).

**Disassembly.** The code around the PC: address, bytes, instruction, labels
as lines above their instructions; the PC is marked `>` and highlighted (see
*The colours of the lines* below).
After a step (F11, F10, Shift+F11) or a stop (a breakpoint, F6), the view
goes to the PC if it does not show it, with *Follow PC* off too and with
the mouse over the panel. While the program runs, *Follow PC* keeps the PC
visible. The mouse wheel scrolls and *Go to* jumps to an address or label;
neither switches *Follow PC* off (a touch of a touchpad or a smooth wheel
that scrolls no whole line changes nothing). While the program is paused,
the view stays where it was put until the next step or stop. While it runs
and the mouse is over the panel, or while the menu of a line is open, the
view stands still, so that a line can be clicked; with *Follow PC* it goes
back to the PC when the mouse leaves the panel. Click a line
to select it (the cursor for Ctrl+F10 and F9); click the left margin or
double-click a line to set or remove a breakpoint (a red dot; grey if
disabled). The right mouse button offers *Run to cursor*, *Toggle
breakpoint*, *Breakpoint only in bank n* (in the `MBANK` window) and *Set PC
here* (while paused). With a debug file (section 2.6) the line of the
source that starts at an instruction is shown above it as a grey comment
(`; bios.s:42  JSR _VGA_INIT`), at the level the panel *Source* shows
(`; bios.zap:33  init()` for a program of `zapc`); *Source lines* switches
them off.

**Source** (*View → Source*; opened for a machine with a debug file). The
source file of the program around the PC: the number of each line and the
address of each line that made code; the line of the PC is marked `>` and
highlighted. The list above chooses the file. As in the disassembly,
after a step or a stop the view goes to the line of the PC (also in another
file), and while the program runs *Follow PC* keeps it visible; choosing a
file or the mouse wheel does not switch *Follow PC* off, and while the
program is paused the view stays where it was put until the next step or
stop. A source file changed since the program was built (another size or
a later time than the debug file says), or one that is not found, gets a
note above the lines.

**Code without a source line** (a routine of another ROM, a program without
a debug file loaded beside): at a stop there, the panel shows the
disassembly around the PC instead of a file, with the note *Code without a
source line: its disassembly*; it is also the last entry of the list of
files, *(disassembly)*. Its lines work as those of the panel *Disassembly*
(the margin, F9, *Run to cursor*, *Set PC here*). When the PC is back in a
source, the panel shows the file again.

**Programs of `zapc`.** When the assembly of the program has the comments
that the compiler `zapc` writes before the code of each line of its `.zap`
source (`; /path/bios.zap 33: init()`), the panel has a second list, the
level: *Zap* (the default) shows the `.zap` files, *Assembly* the assembly
files of the debug file. The code after such a comment belongs to its `.zap`
line, up to the next comment, the header of the next procedure or function
(`; -- Procedure X --`), the call of `main` after the initial values of the
variables (`; Call MAIN`) or a block of assembly. The start of a procedure
before its first comment (storing its parameters) belongs to that first
line, so F11 into a call stops on it. A block `asm ... end`, which `zapc`
copies between `; ASM_BLOCK_BEGIN` and `; ASM_BLOCK_END` without comments,
and the code after it up to the next comment have no `.zap` line, nor has
the call of `main`: at the level *Zap* they are shown and stepped in the
assembly. For that, the list of files has the assembly files after the
`.zap` files, and such a file has the note *The assembly of code without
`.zap` lines*. A `.zap` file is read from the path of the comments, or else
found by its name next to the assembly file or in a
folder above it; one changed after the debug file was written gets a note.
The `.zap` files are named by their names alone (`bios.zap:33`), by the
whole path only when two of them have the same name. The level is kept in
the layout of the machine.

Click a line to select it. A click on the left margin, a double click, or
F9 on the selected line sets or removes a **breakpoint on the line** (a red
dot; grey if disabled). The dot shows on every line whose code holds the
address of a breakpoint, whatever level or panel it was set in; F9 there
removes it. On a line without code (a comment, an empty line)
the breakpoint goes to the next line with code; a line whose code lies in
several places (a macro used more than once) stops at each of them. The
right mouse button offers *Run to cursor* (Ctrl+F10), *Toggle breakpoint*
and *Set PC here* (while paused). A breakpoint on a line keeps its file and
line: after the program is built again and power cycled, it finds the new
address of the line; if the line has no code any more, it stays in the
list but does not stop, and the *Messages* panel says so.

While the panel is in use, **F11 and F10 step by source lines** of the
level shown: the program runs until the PC reaches the start of another
source line. F11 goes into calls and interrupts; F10
executes calls and interrupts as a whole. Code without a source line (a
routine of another ROM) is stepped by instructions: F11 stops at its first
instruction. A breakpoint stops the step; F6 pauses it.
Shift+F11 steps out of the subroutine as before.

At the level *Zap*, F11 and F10 differ:

- On a line with a call, F11 enters the procedure called (the instructions
  before the call, which prepare the parameters, are executed without being
  shown). On a line without a call it goes **through the instructions of the
  line**: the first press only shows the first instruction in the assembly,
  with the note *The instructions of vga.zap:202: bg_ptr^ = VGA_BG*, and
  executes nothing; every next press executes the instruction shown. At the
  end of the line the panel is back in the `.zap` file.
- F11 at the end of a procedure called in the middle of a line (`if
  ACIA_IsByte()`) stops behind the call, shown in the assembly, before the
  rest of the line; when nothing is left of the line, at the next line.
- F10 executes the whole line with its calls, or the rest of it from the
  middle of the line. A call at the end of a procedure, which `zapc` makes
  as a jump (`BRA _CPY_2K_MEM` instead of `JSR` and `RTS`), counts as a
  call too: F10 stops after the procedure called returned, which is in the
  caller of the procedure the line is in.

**The colours of the lines** (in *Source* and *Disassembly*). The line of the
PC has a grey bar with a thin blue frame over the whole width. The line under
the mouse has a fainter grey background, the selected line (the cursor for F9 and Ctrl+F10) a
somewhat stronger one. On the line of the PC both only change the shade of
the bar a little, so it is always the most striking line. While the program
runs at its real speed or at maximum speed, the PC is elsewhere in every
frame: its line then has only `>` and an amber text, without the bar; a
slowed-down run has the bar.

In *Source*, very faint vertical lines divide the number of the line, the
address and the source itself.

**The colours of the syntax** (in *Source* and *Disassembly*). An assembly file (`.s`, `.asm`,
`.inc`, `.a65`, `.mac`; the syntax of ca65) is shown in colours close to
those of the themes Light+ and Dark+ of Visual Studio Code: comments green,
instructions teal, directives (`.segment`) violet, macros brown (pale yellow
in the dark colours), labels and constants where they are defined red (light
blue), numbers green, strings red-brown. What a word is depends on its
place: `inc` is an instruction at the start of a statement and a name in an
operand. A `.zap` file has its keywords and the functions built into the
compiler (`low`, `high`, `peek`, …) in violet, the types (`byte`, `const`)
blue, the names of procedures and functions before `(` brown (pale yellow),
the attributes (`#keep`) blue-green; a block `asm ... end` in it has the
colours of the assembly. Other files have no colours. The disassembly has
the colours of the assembly too, with the address and the bytes in the usual
colour and the lines of the source between the instructions grey.

**The panel in use.** F11, F10, F9 and Ctrl+F10 (and their buttons and menu
items) act on one of the panels *Source* and *Disassembly*: on the one that
is shown, or when both are shown, on the one clicked last. A click elsewhere
(*Reset* in the toolbar, the registers, the memory) does not change it. In
*Disassembly*, F11 and F10 step by instructions.

**Memory.** A hexadecimal and ASCII dump of the whole address space, 16 bytes
per row. *Go to* jumps to an address or label. With `MBANK` the view is the
*CPU view* (the window shows the selected bank) or a chosen bank. While
paused, click a byte, type the new value in hexadecimal and press Enter; the
next byte is then ready for typing. Only RAM can be changed (also banked RAM
and RAM under the VGA areas, where the VGA gets the byte too); ROM, device
registers and unused addresses are shown grey and cannot be changed — the
memory view never touches the devices, so reading their registers here has
no side effects.

**Stack.** Page 1 from a few free bytes below S up to `$01FF`; `S>` marks
where S points, the bytes above it are on the stack.

**Breakpoints.** The breakpoints and watchpoints, each with a switch to
enable it and *Delete*. New ones are entered by address or label (`$8400`,
`_VGA_INIT`, `_CH_PTR+1`) or, for breakpoints, by a source line of a
debug file (`bios.s:42`), with *any bank* or one bank of `MBANK`;
watchpoints also with an optional end of the range and the kind (write, read
or access). A breakpoint or watchpoint at a label finds its address again
after a power cycle; one whose label is gone shows *label unknown* and does
not stop (a breakpoint on a source line without code shows *no code*), and
the *Messages* panel says so. A breakpoint on a source line shows all its
addresses.

The section *Pins* lists the **pin points**: the program stops when a pin of
a device changes (section 3.6 says how to set one in the device's window).
A new one is chosen here by the device, the pin (e.g. `PA3`, `CB2`, `IRQ`,
`D0`) and the edge: *rising*, *falling* or *any change*; *Add* on a pin with
a point already changes its edge. A change the program makes (or the device
itself, e.g. a timer on PB7 or a handshake pulse on CA2) stops after the
instruction during which it happened, even a pulse of one cycle; a change
from outside (a switch clicked in the window while the program runs) stops
before the next instruction; switching while paused does not stop. The status bar says which pin changed and how, e.g. `Paused:
pin PA0 of 6522 VIA ($8000-$80FF) went low (changed from outside)`. The IRQ
outputs are active low as on the chip: *falling* means the device starts
requesting an interrupt (`went low (active)`). Only the devices with an
enabled pin point are watched after every cycle; this costs some time, but
the reference machine still runs in real time. After a power cycle a pin point whose device
is no longer at the same place shows *not found* and does not stop.

**Trace.** The last 1000 executed instructions and interrupts, newest at the
bottom: cycle, bank, PC with label, A X Y S and the flags before the step,
and the instruction as it was executed. *Clear* empties it.

### 3.5 Window layout

Panels can be docked inside the main window or dragged out as separate
desktop windows (Dear ImGui docking and multi-viewport). A dragged-out panel
gets the normal frame of the desktop: resize it by its edges like any other
window (it has the desktop's title bar and its own). A panel that is not
docked cannot be made smaller than 320 × 120 pixels. Collapsed by the
triangle of its own title bar and expanded again, it gets back the size it
had.

When the emulator ends, the windows are saved next to the configuration
file, in a file of its name with the extension `.layout`
(`machines/KIM-1/kim1.cfg` → `machines/KIM-1/kim1.layout`), and restored at
the next start: the panels and their docking, which windows are open, the
position, size and maximised state of the main window, the *Speed*,
*Follow PC* and the address of the disassembly, the view and position of
the memory panel, the *Go to* fields, the settings of stops and warnings,
the VGA scale, the look of the seven-segment displays, the settings and
*Follow* of the logic analyser, the file of the pattern generator, which
bits of the `PORT_IN` windows are push-buttons, and the directory and *All
files* of *Load program*. Breakpoints and the like are kept separately, in a
debug setup (section 3.11). Each emulated system thus has its own layout beside
its configuration, and it can be versioned with it. `--layout <file>` keeps
them in another file. A layout of an earlier version (in
`~/.config/sbc-emu/layouts/`) is taken over once, when there is no `.layout`
file yet. If the directory cannot be written, the emulator warns and does
not save. The main window opens so that it is always fully visible:

- The saved position is used only if the top left part of the window's
  title bar lies on one of the monitors connected now. If the window does
  not fit on that monitor, it is made smaller.
- Otherwise, e.g. when the window was on an external monitor that is not
  connected now, the desktop places the window, made smaller if it is larger
  than the main monitor.

At the start the main window gets the keyboard focus, also when panels
were dragged out: Alt+F4 then ends the emulator. Alt+F4 on a dragged-out
panel closes only that panel (*View* shows it again).

*View → Reset layout* puts the panels back to the default places; *View →
Messages* (and the other items, also the peripheral windows) shows or hides
a panel.

By default the registers and the stack are on the left, the disassembly in
the middle, the VGA display (in front) and the memory as tabs on the right,
and at the bottom as tabs the messages (in front), the windows of the other
peripherals, the trace, the breakpoints and the logic analyser (closed until
it records something, section 3.9). The default places are used only
when a configuration has no saved layout yet: a panel added by a newer
version of the emulator, or the window of a peripheral added to the
configuration, first appears as a separate window; *View → Reset layout*
docks it.

### 3.6 Peripheral windows

Every peripheral of the configuration has its own window (*View* menu),
titled with its type and address range, e.g. `6522 VIA ($8000-$80FF)`.

**Pin points from the windows.** A right click on a pin (the level dot of a
VIA, PIA or CIA pin or control line, a switch of `PORT_IN`, an LED of
`PORT_OUT`) or on an IRQ output (the text `IRQ: active` / `inactive`) opens
its menu: *Stop on rising edge*, *Stop on falling edge*, *Stop on any
change* and *Do not stop* (section 3.4, *Breakpoints*), and *Record in
analyser* (section 3.9). A pin with a pin point has a red ring (the IRQ text
a red frame); grey while the point is disabled in the *Breakpoints* panel. A
pin the logic analyser records has a light blue ring (or frame) around it.
Hovering over the pin tells what stops the program and whether the pin is
recorded. While the pattern generator runs, a pin it drives does not change
when clicked (a switch of `PORT_IN` waits); the tooltip names its file.

**VGA4 (320 x 240).** The picture of the VGA adapter, drawn from its video
RAM, at most once per frame and only when the program changed the video RAM
(text, colours or font). *Scale* enlarges it by a whole factor (1 to 8);
the pixels stay sharp. The scale is remembered with the window layout of the
configuration: the next start uses it again, unless `VGA_SCALE` in the
configuration was changed meanwhile (then the new `VGA_SCALE` applies). A picture larger than
the window can be scrolled, or drag the window out of the main window and
enlarge it.

**6551 ACIA.** The registers (status, command, control, the receiver data
register), the line settings the program chose (e.g. `19200 baud, 8N1`), the
IRQ output and the device:

- With a serial device: its name and whether it is connected (after an error
  it stays disconnected until a power cycle).
- Without one, the window is the **terminal**. Above: the bytes the ACIA sent,
  as text: printable ASCII as it is, CR returns to the start of the line, LF
  starts a new line, backspace moves one character back, any other byte is
  shown as `<XX>` in hexadecimal; the last 1000 lines are kept. Below: the
  input line. Click it (or the text) and type: every key goes to the ACIA's
  receiver at once (the input line stays empty; the program's echo shows in
  the text above). Enter sends CR (`$0D`), Backspace `$08`, Esc `$1B`;
  characters outside ASCII are sent as `?`. Pasted text is sent too. *Clear*
  empties the text. The bytes are received at the pace of the baud rate and
  only while the program runs.

**6522 VIA.** The IRQ state, then the pins of ports A and B (side by side
when the window is wide enough), bit 7 first, as in the mockup: the
direction (`In` input, `Out` output, set by the data direction registers), the
name, and the level as a dot: a high input green, a high output amber, a low
pin grey. Next to the port name is the value of its pins in hexadecimal.
Click the dot of an input to switch its level (inputs are high until
switched); outputs follow the program. Hovering over a dot shows the pin and
its level. Under each port its control lines (CA1, CA2 or CB1, CB2), shown
and clicked the same way; an input switched to its active edge sets its
interrupt flag (as an outside device would). Next to them what the program
set them to do, e.g. `CA1: falling edge`, `CA2: handshake output`, `PA
latched on CA1`; while the shift register works, CB1 and CB2 belong to it
(`CB1: shift clock out`, `CB2: shift data out`) and the third line shows its
mode and the bits shifted so far (`SR out, timer 2: 3 of 8`). Below: the
registers (ORB, ORA, DDRB, DDRA, timer 1 counter and latch, timer 2 counter,
SR, ACR, PCR, IFR, IER).

**6526 CIA.** Like the VIA window: the pins of both ports, under port A the
lines CNT and SP, under port B PC (an output) and FLAG, clicked the same way;
a falling edge on FLAG sets its flag, a rising edge on CNT is counted by a
timer set to count it and shifts the level of SP into the serial port while
it shifts in. The texts say what the serial port and the timers do (e.g.
`SP: serial out, 3 bits left`, `TA: running, continuous, clock, PB6
toggle`). Below: the ports, both timers with their latches and control
registers, the time of day and the alarm (`1:00:00.0 AM`), SDR, ICR and the
interrupt mask.

**6520 PIA.** The same as the VIA window: the pins of both ports and their
control lines, clicked the same way. At the top the state of IRQA and IRQB.
The texts next to the control lines say e.g. `CA1: falling edge, IRQ on`,
`CA2: read strobe until CA1`, `CB2: write strobe, pulse`, and whether the
program reaches the port register or the data direction register (`DDRA
selected`). Below: ORA, DDRA, CRA, ORB, DDRB, CRB (the control registers with
their flags).

**PORT_IN.** The value in hexadecimal and binary, and for every bit (D7
first) a switch, its mode and its level. In mode *SW* (switch) a click
switches the bit. In mode *PUSH* (push-button) the bit is inverted while the
mouse button is held on the switch and goes back when released; so a button
active at 1 is set up with the switch at 0, a button active at 0 (as with a
pull-up resistor) with the switch at 1 (set it in mode *SW*, then change the
mode). The click on *SW* / *PUSH* changes the mode. The switches stay through
a power cycle, as they are outside the computer.

**PORT_OUT.** The value in hexadecimal and binary, and for every bit an LED
(green when 1) and its level.

**MBANK.** The selected bank and the number of banks, the address of the
register and of the window, and the banks in a row with the selected one in
brackets.

**6530 RRIOT** (`RIOT6530 … IO`, section 2.3). Ports A and B as in the
PIA window (inputs switched by a click, pin points and analyser channels by
a right click), the registers PA, PADD, PB, PBDD; a pin that is a chip
select (`CS`) cannot be clicked (its tooltip says so). Under the ports the
timer: the count and the divider, or *timed out: one per cycle* after it
passed zero; and the interrupt: the flag, whether it is enabled, and where
PB7 is wired. The RAM and ROM of the chip are seen in the memory panel.

![The display and the keypad of the KIM-1](images/keypad-display.png)

**Keypad** (`KEYPAD`, section 2.2). The keys of the keypad as keycaps,
arranged as in `LAYOUT` (or as the matrix), the extra keys (`EXTRA`, on
RES, NMI or IRQ) in red:

- the left mouse button holds a key while it is down; the right button
  locks it (a yellow frame, amber in the light colours) until the next right click, so that several
  keys can be held (e.g. to see phantom keys with `GHOSTING`);
- while the window has the focus, the keys of the computer bound to the
  keys press them (`GO:Enter`; one-character labels by themselves, digits
  and `+ - * / .` also on the numeric keypad, which works with every
  keyboard layout); avoid F5, F6 and F9-F11, the shortcuts of the
  emulator;
- a pressed key is darker and lower; its label is blue while the program
  selects its row, so the scanning can be watched;
- the tooltip gives the row and the column with their pins and the keys of
  the computer; under the keys the rule of the wiring is written (also by
  `--check`).

An extra key on RES resets the machine (as *Reset*), on NMI gives an NMI
(as the *NMI* button), on IRQ holds the IRQ input while held (with the
*IRQ* button). The column pins belong to the keypad: in the device's window
they cannot be clicked (the tooltip names the keypad).

**Seven-segment display** (`DISPLAY7`, section 2.2). The digits as on a
real display: lit segments glow, unlit ones are dark but visible. A segment
is as bright as it was lit during the last 20 ms of emulated time (times the
number of digits), so the multiplexing of the program shows: a digit
scanned less often is dimmer, a faint ghost of the next digit means that
the program changes the segments before the digit; a program that scans
too slowly flickers. While the machine is paused, the picture stays.

- *Scale* (1-4) sets the size, *Show codes* writes under each digit the
  code it showed (`$4F`: bit 0 = segment a … bit 7 = dp, 1 = lit, whatever
  the polarity of the pins; `--`: the digit was not selected); both are
  saved with the layout.
- The tooltip of a digit tells what selects it, how much of the time it
  was selected and its code with the lit segments; under the panel the
  rule of the wiring is written (also by `--check`).

### 3.7 Loading a program and power cycle

**File → Load program...** (Ctrl+O, only while paused) opens a window with
a file browser:

- Above: *Up* and the directory shown. Type a directory or a file (absolute,
  or relative to the directory shown) and press Enter: a directory is
  opened, a file is loaded.
- The list: the directories (ending with `/`) and the programs (`.com`,
  `.xex`, in any case) of the directory; hidden files (starting with `.`)
  are left out. *All files* shows the other files too. Double-click a
  directory to open it; click a file to select it, double-click it to load
  it.
- *File*: the name of the file to load; Enter or *Load* loads it.
- *Bank* (only with `MBANK`): the RAM bank the program goes to; the bank
  selected now is offered.

The program is loaded as described in section 2.5 and is not started: set
the PC in the *Registers* panel and run it. If it cannot be loaded (e.g. a
segment touches ROM), nothing is loaded, the dialog shows why and the
*Messages* panel gets the message too; the dialog stays open. The window can
stay open while the program runs (to pause it with F6), but loading waits
for the pause: *Load* is greyed out and the line under the list (below an
error, if one is shown) says so. The dialog first shows the directory of the
configuration file, later the directory where it was last.

**Machine → Power cycle** (Ctrl+Shift+F5) switches the machine off and on, as
after rebuilding the BIOS:

- The configuration file is read again, with every file it and the command
  line name (ROM, fonts, labels, programs); the serial devices are opened
  again. RAM and video RAM are as at power-on, the CPU is reset, and the
  machine runs.
- Breakpoints, watchpoints, pin points, the settings of the stops and
  warnings and the messages stay; breakpoints and watchpoints set at labels
  take the new addresses of the labels. The trace is emptied, the stopwatch starts at 0.
  Programs loaded through the dialog are gone.
- The peripheral windows follow the new machine; whether they are shown, the
  VGA scale and the terminal text stay.
- If a file is missing or the configuration has an error, nothing changes:
  the machine runs on as before. A window tells why, and so does the
  *Messages* panel.
- If only a serial device cannot be opened (e.g. the USB adapter is not
  plugged in), the machine is powered on without it: its ACIA window says
  *not connected*, until a power cycle finds the device again.

### 3.8 Fonts and colours

The user interface uses two fonts: the font of the texts for the menus,
the titles and tabs of the windows, buttons, check boxes, labels, tooltips,
dialogs and the headings of tables, and a monospaced font for values and
code: the disassembly, the memory panel, the registers, the stack, the rows
of the trace and of the messages, the terminal, the register lines and pin
names of the device windows, the logic analyser, the table of the pattern
generator, the status bar and the fields of addresses and values.

*View → Font...* chooses them and their size, e.g. when the built-in font
is hard to read on a monitor:

- *Texts*: the font of the system (the proportional font fontconfig gives,
  e.g. Noto Sans; the default), the font of the values, or one of the
  fonts of the system with Czech letters.
- *Values and code*: the built-in font (ProggyClean, the default) or one of
  the monospaced fonts of the system.
- The fonts are the regular cut of each family, found by fontconfig
  (`fc-list`, `fc-match`, part of every Linux desktop).
- *Size (pixels)*: 10 to 24, for both fonts. The windows, panels, fields and
  table columns grow and shrink with the fonts.
- The change takes effect at once; the lines under the size show how each
  font looks. *Default* goes back to the font of the system for the texts
  and the built-in font at 13 pixels for the values.

The choice holds for the whole program (all configurations) and is saved in
`~/.config/sbc-emu/settings`. If a chosen font file cannot be loaded at a
start (e.g. the font was uninstalled), the emulator says so on the terminal
and in the window and uses the built-in font for the values, the font of
the values for the texts. Without a proportional font of the system the
texts are in the font of the values.

*View → Colours* chooses the colour scheme:

- *System* (the default): the scheme of the desktop, followed while the
  emulator runs. It is the light or dark preference of the desktop (the
  XDG portal, e.g. *Appearance → Style* in GNOME); if the desktop has none,
  the name of the GTK theme decides (Xfce: *Settings → Appearance*): a
  theme with *dark* in its name, such as *Adwaita-dark*, is dark, any
  other light. Without either the colours are dark.
- *Light*: dark texts on light windows.
- *Dark*: light texts on dark windows.

The colours the emulator draws itself (errors, the PC line and the labels
of the disassembly, the levels and directions of pins, the waveforms of the
logic analyser, …) have the same meaning in both schemes. The
seven-segment displays, the LEDs, the keycaps and the VGA picture look like
the hardware in both. The choice is saved in `~/.config/sbc-emu/settings`
together with the fonts.

### 3.9 Logic analyser

*View → Logic analyser* records the levels of chosen pins cycle by cycle
while the program runs, and shows them as waveforms: e.g. how the VIA
answers a handshake, the clock and data of its shift register, the output of
a timer. Each change shows the instruction that ran then. The time is the
cycles of the emulated machine (microseconds at `CLOCK`), so a waveform is
the same every time, whatever the speed of the computer.

![The logic analyser recording how the KIM-1 drives its display](images/logic-analyser.png)

*The KIM-1 shows `0200 18`: PB1-PB4 select the digits one after another, PA holds the
segments of each (`$BF` = 0, `$DB` = 2, `$86` = 1, `$FF` = 8; PA7 is an input, high), and
the lane* Registers *shows the writes of the program that did it.*

**Channels.** Right-click a pin in a device's window and choose *Record in
analyser* (the window opens), or use the section *Channels* of the
analyser's window:

- The first list offers the ports as a bus of 8 pins (`PA (bus of 8 pins) -
  6522 VIA ($8000-$80FF)`), shown as one lane with its value in hexadecimal,
  and every single pin (`CA2 - 6522 VIA ...`). *Add* adds it.
- The second list offers the devices; *Add registers* adds a lane with the
  CPU's reads (blue) and writes (orange) of the device's registers, e.g.
  `W1=41`: register 1 written with `$41`.
- *Buffer*: how many changes are kept (64 K to 16 M; 1 M = 16 MB by
  default). When it is full, the oldest are dropped.

Right-click the name of a lane to move it up or down, to show a bus as its
single pins, or to remove it (the pins are then no longer recorded). Adding
or removing a channel, or changing the buffer, starts a new recording.

**Lanes and time axis.** The axis at the top shows the time from the
trigger (or from the start of the recording) in cycles or in time (the list
next to *Follow*). The mouse:

- wheel: zoom in or out around the mouse; *-*, *+* and *Fit* (the whole
  recording) do the same;
- drag: move along the time;
- click: cursor A (yellow), Shift+click: cursor B (violet); the line under
  the lanes shows their cycles and the time between them (`B - A: +61250
  cycles (+10.00 ms)`); right click: the same as a menu;
- hover: the cycle and the time, the value of the lane there, and the
  change nearest to the mouse with what caused it: *by the program* (the
  instruction that wrote the register), *by the device* (a timer or a pulse,
  during the instruction shown), *from outside* (a click in a window or
  Reset, before the instruction shown).

A pulse narrower than a pixel is drawn as a light bar: zoom in to see it.
*Follow* keeps the newest changes in view while the program runs; zooming or
moving switches it off. Click the name of a lane to select it: *< Edge* and
*Edge >* move cursor A to the previous or next change of that lane.

**Trigger.** Without a trigger the analyser records all the time. To catch
one moment, choose in the section *Trigger*:

- *Pins*: an edge of a pin (rising, falling, any), and / or a pattern of
  pins with their levels (*Add to pattern*). An edge fires while the
  pattern holds; a pattern alone fires when it becomes true. The pins need
  not be channels.
- *Register access*: an address (or a label), read, write or both, and a
  value (empty: any value).
- *Record after the trigger*: how long to record after it (cycles, `us` or
  `ms`), and whether to *Stop the program then*.

*Arm* takes the trigger as set and waits for it (*Armed: waiting for the
trigger*); after the trigger the window says *Triggered at cycle ...*, and
when the time after it has passed, *Complete*: the recording stops, the
whole capture is shown, the trigger is a red line (`T` on the axis), and
the program pauses if chosen (the status bar says so). What was recorded
before the trigger is kept as far as the buffer holds it. *Disarm* goes back
to recording without a trigger; *Clear* drops the recording and starts a new
one. An armed trigger stays armed after a power cycle, so the start of the
BIOS can be captured: arm, then *Machine → Power cycle*.

**Export.** *Export VCD...* saves the recording as a Value Change Dump
(`.vcd`, next to the configuration by default), the format of the waveform
viewers GTKWave and PulseView (installation: development setup, section
11). Each device is a scope (`6522_VIA_8000`) with a wire per channel, plus
a wire `trigger` that goes high at the trigger; the time unit is 1 ns, time
0 is the start of the recording. Register accesses are not exported.
PulseView can decode protocols (UART, SPI, I²C) from the exported pins.

The lanes, the buffer size, the units and the trigger are saved per
configuration (in its `.layout` file, section 3.5) and are back at the next
start.

### 3.10 Pattern generator

*View → Pattern generator* drives the inputs of the devices at exact
cycles and can wait for the program's outputs, as a stimuli file says:
e.g. a keyboard answering the handshake of the VIA, a clock for its shift
register, pulses for a counter. The file format is described in
[stimuli.md](stimuli.md); the window edits the same text file as a table,
and the file can as well be written in any editor.

**The table.** One row per line of the file:

- *#*: the line number; right-click it to insert a line above or below,
  duplicate, move or delete the line. *+ Line* adds one at the end.
- *Command*: what the line does: `comment` (only a comment), `# delay`,
  `set` (an assignment), `$wait`, `$device`, `$repeat`, `$endrep`,
  `$break`, `$quit`, `$stimulate`. Choosing another one puts a new command
  of that kind into the line.
- *Arguments*: chosen from lists (the pin or port of the device, the
  operator `=`, `|=`, `&=`, `^=`, what `$wait` waits for, the device of
  `$device`, the unit of a delay) or typed: click a value, a delay, a
  count (empty: for ever) or a file name, type, and press Enter (Escape
  drops it). A wrong value is said above the table and stays to be
  corrected.
- *Device*: the device of a `set` or `$wait` line (that of the nearest
  `$device` line above); `none` in red when there is none.
- *Comment*: click to change it.

A line that cannot be read (e.g. written in another editor) is shown in
red as its text; its tooltip says why; click it to correct it. Lines that
were not changed keep their text as it was; a changed line is written as
the format writes it, indented by the repeats around it.

**File.** *New* starts a table with the first device; *Open...* and *Save
as...* ask for the file name; *Reload* reads the file again; *Save* writes
it. New, open and reload ask before dropping changes that are not saved.
The file shown last is remembered for the configuration.

**Running.** *Start* checks the table (and the files it starts with
`$stimulate`, read from disk, relative to the file's directory) against
the machine and starts it from its first line; *Restart* does the same
while it runs, *Stop* stops it. Mistakes are listed with the file and the
line, and nothing starts until they are corrected. While it runs, the
window lists the running files, each with its line and what it waits for
(`waiting until cycle …`, `waiting for CA2 fall`), and marks the line of
the first file in the table (`>7`). After a change of the table,
*Restart* uses it. The generator runs only while the program runs (its time
is the machine's cycles); a power cycle stops it, unless the configuration
starts a file with `STIMULI` (manual section 2.2).

While the generator runs, the pins it has driven belong to it: clicks in
the device windows do not change them, and the switches of `PORT_IN` wait
until it stops. Driving a pin that the program uses as an output to the
other level gives a warning in the messages panel; `$break` and the
mistakes found while running stop the program (section 3.3). The logic
analyser records its changes *by the pattern generator*.

### 3.11 Debug setup

Breakpoints, watchpoints, pin points, the positions of the switches of the
`PORT_IN` windows and the locked keys of the keypads are not kept with the
layout: they belong to the part of the program being debugged. *File → Save
debug setup...* saves them into a file of their own (`.debug`, offered
next to the configuration under its name), *File → Open debug setup...*
loads one back, so that each part of the BIOS can have its setup:

- The dialog lists the directories and the `.debug` files; type a name (the
  extension is added) or pick a file. Saving over an existing file needs a
  second press of *Save*.
- Opening replaces all breakpoints, watchpoints and pin points, and sets
  the switches and the locked keys. What does not fit the machine (an
  unknown label or device, a key that is not there) is listed in the dialog;
  the rest is set.
- Addresses are kept as they were entered: a breakpoint at a label stays at
  the label, so the setup fits a BIOS built again.

The file is text, one line each, e.g.:

```text
; sbc-emu debug setup, made with Ex65C02SBC_G3.cfg
breakpoint=_RESET
breakpoint=$8524 bank 2 off
breakpoint=./src/bios.s:42
watchpoint=_CH_PTR to _CH_PTR+1 write
pin=IRQ falling @ 6522 VIA ($8000-$80FF)
switches=$5A @ PORT_IN ($8300-$8300)
locked=keypad 1: GO ST
```

### 3.12 Configuration window

*Machine → Configuration...* (Ctrl+K) changes the configuration file of
the machine (section 2) without a text editor. The window works on a draft:
the file and the machine change only on *Save and power cycle*.

- **Memory map** (the first tab): a bar of the addresses `$0000-$FFFF`, the
  items in colours by what they are (RAM green, ROM blue, peripherals
  orange, VGA areas purple, the window of `MBANK` and `RAM BANK` yellow in
  the lower half, `MIRROR` grey); the mouse over the bar shows the address
  and the items there, a click selects the item. Under it the table of the
  address items sorted by address (from, to, type, parameters, comment);
  *Add* adds a RAM item in the first 256 free bytes, *Remove* removes the
  item selected. The form under the table changes the item selected: the
  range, the type and the fields of the type:
  - `RAM BANK`: the bank; `ROM`: the file (*Browse...*) and the offset;
  - `MBANK`: the number of banks and the window; `MIRROR`: the addresses
    it repeats;
  - `ACIA`: the serial device (*Devices...* lists those of
    `/dev/serial/by-id/` connected when the window opened; empty: the
    terminal window) and a fixed speed;
  - `RIOT6530`: the chip, the part, and its file and offset (ROM) or its
    chip selects and where PB7 goes (IO);
  - `VGA_FONT`: the font file;
  - and the comment of the item.
- **System and files**: the CPU, the clock (empty: maximum speed), the VGA
  scale, and the table of the files: labels, debug files, programs (with
  the bank) and the stimuli, added with a file browser (*Add labels...*,
  *Add debug info...*, *Add program...*, *Add stimuli...*), changed in the
  form under the table, removed with *Remove*.
- **Keypads and displays**: the list of the `KEYPAD` and `DISPLAY7` items;
  *Add keypad* and *Add display* add an example to change, *Remove* removes
  the one selected. The selected item is changed in a form (section 2.2
  describes the items):
  - the pins: the device is chosen among the devices with pins of the
    configuration (by name and range), and each line (row, column, segment
    a-g and dp, digit, bit of a decoder) gets one of its pins from a list;
    *Fill up* and *Fill down* give the next lines the pins after (or
    before) the pin of the first line, e.g. `PA6`, `PA5`, …;
  - rows and digits are selected by one pin per line (active low or high)
    or by a decoder (its input pins, bit 0 first, the output of line 0 and
    whether the next lines take the outputs above or below); a display may
    have nothing (one digit, always lit);
  - a keypad in four tabs: *Matrix and pins* (the size, the rows, the
    columns and the level a pressed key pulls them to), *Keys of the matrix*
    (a label and a key of the computer for each key; an empty label is no
    key), *Extra keys and layout* (the keys wired to RES, NMI or IRQ, the
    lines of the window, which *From the matrix* fills after the rows and
    the extra keys, ghosting and bounce) and *Preview*: the keycaps as the
    window of the keypad will show them, the mouse over a key shows its row,
    column, pins and keys of the computer;
  - a display: the digits, the segment pins (with *Decimal point*) and the
    level that lights them, the digits, the groups and the colour; under
    them the preview: all segments lit (`8.` in every digit) in its colour
    and groups, the mouse over a digit shows the pins that select it and the
    pins of its segments.

  The preview comes from the machine the check of the draft builds; while
  the draft has an error it shows the last state that could be built, and
  says so.

  *Edit as text* shows the item as in the file, with its continuation lines,
  and *Edit in the form* goes back; an item the form cannot read is shown as
  text. A keypad is written on several lines (the size with `ROWS` and
  `COLUMNS`; `KEYS`; `LAYOUT`; `EXTRA` and the options), a display on one;
  pins that follow one another as a range (`PB0-PB3`, `PA6-PA0`).

The draft is checked after every change as a power cycle would build the
machine (without opening the serial devices): the line under the tabs shows
the first error with its line, the item is red in its table and the error
is also under its form. *Save and power cycle* (only without an error)
writes the file and switches the machine off and on; *Revert* drops the
changes; closing the window with changes asks whether to save them. If
another program changed the file since the window read it, *Save* says so
and writes over it only when pressed again.

The file keeps its comments, empty lines and order: an item that was not
changed keeps its lines; a changed item is written on one line in the
normal form (`$8000 - $80FF VIA`, paths in quotes only with a space), with
its comment at its end where it was; a removed item takes the comment lines
above it if nothing else stands in their paragraph; a new item goes after
the last item of its kind (or of its group: system items, address items,
files, keypads and displays), otherwise at the end of the file. Paths
chosen with *Browse...* are written relative to the configuration file.

**Other machines** (the menu *Machine*):

- *Open configuration...* (Ctrl+Shift+O) chooses a configuration file
  (`.cfg`); *Open recent* lists the last 10 (kept in
  `~/.config/sbc-emu/settings`). A configuration that cannot be built is
  not opened: a window tells why, and the machine runs on.
- *New configuration...* asks for the name and directory of the new file
  and what it starts from: *Empty* (a 65C02 at 1 MHz with RAM at all
  addresses) or *Copy of* another configuration (*Browse...* starts in the
  `machines/` directory of the emulator, with the Ex65C02SBC_G3 and the
  KIM-1). The paths of a copy are written relative to the new file, so it
  finds the same ROMs, labels and programs. The emulator switches to the new
  machine and opens the window *Configuration*.
- *Save configuration as...* writes the configuration (the draft of the
  window *Configuration*, if it has changes) under a new name, its paths
  written for the new place. The machine goes on with the new file: the
  layout is saved next to it from now on, the title of the window shows it;
  a draft with changes is power cycled.
- Opening another machine is like a new start with its configuration: the
  layout of the machine before is saved, the main window closes and opens
  again where it was, with the layout of the new machine. Breakpoints and
  the other debug settings of the machine before are not taken over (save
  them as a debug setup, section 3.11); `--load`, `--labels` and `--layout`
  of the command line held only for the first machine. If the window
  *Configuration* has changes, it asks first whether to save them.

## 4. Working on the BIOS

A typical session with the reference machine (`machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`,
section 2.4), the BIOS built in `~/src/Ex65C02SBC_G3/BIOS` with `make` and
the ESP32 peripheral on the USB serial adapter:

1. Start the emulator:
   `cargo run --release -p sbc-emu -- machines/Ex65C02SBC_G3/Ex65C02SBC_G3.cfg`.
   The BIOS runs at once; the VGA window shows its screen. The first time,
   or when windows are missing from their places, choose *View → Reset
   layout*.
2. Look for problems: the *Messages* panel lists what the program did that
   the hardware would not like (accesses to unmapped addresses, writes to
   ROM, an ACIA byte written too early, …). Each event can also stop the
   program (*Stops and warnings*).
3. Stop where something happens: in *Breakpoints* enter a label of the BIOS
   (`_IRQ_HANDLER`, `_CIO_ONRECEIVE`, `_VGA_INIT`) and press *Add*, or select
   a line in the disassembly and press F9. F5 runs to it.
4. Step: F11 into, F10 over a `JSR` (interrupts that come meanwhile are run
   whole), Shift+F11 out of the subroutine or interrupt handler. *Registers*,
   *Stack*, *Memory* (with labels in *Go to*) and *Trace* show the state;
   registers and RAM can be changed while paused.
5. Watch data: a watchpoint at a variable (`_SYS_TMR`, `_ACIA_WPOS`) stops
   after the instruction that wrote (or read) it. Watch hardware: a pin point
   (right click on a pin in the VIA window) stops when the pin changes, e.g.
   at the falling edge of the VIA's IRQ or when a switched input reaches
   the program.
6. Measure: press *Reset* of the stopwatch at one stop; at the next one it
   shows the cycles and microseconds between them (e.g. 61 250 cycles =
   10 000 µs between two system timer interrupts).
7. Debug the start of the BIOS: set a breakpoint at `_RESET_HANDLER` (or at
   `_INIT`) and press *Reset*: the BIOS starts again and stops there.
8. Change the BIOS, rebuild it with `make`, and press Ctrl+Shift+F5 (*Machine →
   Power cycle*): the new ROM and labels are loaded and the machine starts
   from the beginning; breakpoints at labels move with their labels.
9. Test a program for the machine: pause, *File → Load program...* (Ctrl+O),
   choose the `.com` file and the bank; then set the PC and run it.

The BIOS does not talk to the ESP32 peripheral yet: the communication
protocol (`~/src/Ex65C02SBC_G3/ESP32/comm_protocol.md`) is the next work on
the BIOS, after this emulator. When the BIOS sends its requests through the
ACIA, the ESP32 answers them as on the real machine; the *6551 ACIA* window
shows the line settings and whether the device is connected.
