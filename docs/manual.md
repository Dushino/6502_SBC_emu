# User manual

How to use the 6502 SBC emulator. The manual grows with the implementation;
it describes what works now. What is planned is described in the
[specification](specification.md).

**Current state:** the emulator checks a machine configuration and prints a
summary of the machine (`--check`). The window with the debugger and the
peripherals comes later (implementation plan, step 16).

## 1. Starting the emulator

```text
sbc-emu <config-file> [--load <file.com>:<bank>]... [--labels <file.lbl>]... [--check]
```

During development, start it through cargo in the repository directory;
everything after `--` goes to the emulator:

```bash
cargo run -p sbc-emu -- machines/g3.cfg --check
```

| Argument | Meaning |
| --- | --- |
| `<config-file>` | The machine configuration (section 2). Mandatory. |
| `--load <file.com>:<bank>` | Load an Atari `.com` program into RAM bank `<bank>`. If the configuration has no `MBANK`, give only the file: `--load prog.com`. May be repeated. |
| `--labels <file.lbl>` | Load debugger labels written by `ld65 -Ln`. May be repeated. |
| `--check` | Build the machine, print a summary and exit. Use it to check a configuration. |
| `-h`, `--help` | Print the usage. |
| `-V`, `--version` | Print the version. |
| `--ui-test [--frames <n>]` | Open a test window to check the graphics (see the [setup guide](development-setup.md), section 6). |

Options may be given in any order. Paths on the command line are relative
to the current directory.

### Checking a configuration

```text
$ sbc-emu machines/g3.cfg --check
Configuration: machines/g3.cfg
CPU:           WDC 65C02, 6.125 MHz
Memory map:
  $0000-$3FFF  MBANK window, 8 banks
  $4000-$7FFF  RAM BANK 0
  $8200-$82FF  MBANK register
  $8400-$FFFF  ROM ../bios/out/bios.0 from offset $0400
Program:       programs/hello.com into bank 2: 2 segments, 4 bytes
Labels:        53
Reset vector:  $8524
```

The summary shows the memory map sorted by address, the programs loaded at
power-on and the reset vector the CPU will start from.

### Errors and exit codes

An error names the file and the line, or the command-line argument:

```text
error: machines/g3.cfg:12: overlaps RAM $0000-$7FFF
error: machines/g3.cfg:8: ROM file `bios.0`: No such file or directory (os error 2)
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

- Plain text, one item per line. Empty lines are ignored.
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
| `VGA_SCALE <n>` | Size of the VGA window: one VGA pixel as n × n screen pixels, 1 to 8. | 2 |
| `LABELS <file>` | Debugger labels from `ld65 -Ln`. May be repeated. | — |
| `LOAD <file.com> [BANK <n>]` | Load an Atari `.com` program at power-on. `BANK` is required when the machine has `MBANK` and not allowed otherwise. May be repeated. | — |

Each of `CPU`, `CLOCK` and `VGA_SCALE` may appear only once.

### 2.3 Address items

```text
<from> - <to> <TYPE> [<parameters>]
```

- `<from>` and `<to>` are inclusive; the spaces around `-` are optional.
- **Mirroring:** a peripheral with fewer registers than the range repeats
  over the whole range, as with incomplete address decoding on the real
  board. The range must start on a multiple of the peripheral's size and its
  size must be a multiple of it.
- **Overlaps** are errors. Exceptions: the `MBANK` window may lie over
  `RAM`; the VGA areas lie over RAM or ROM.

| Type | Parameters | Meaning |
| --- | --- | --- |
| `RAM` | — | RAM; all `$00` at power-on. |
| `RAM BANK <n>` | bank number | The range always shows bank n of the `MBANK` window (same size as the window). |
| `ROM` | `<file> [OFFSET <n>]` | ROM with the content of a binary file, used from byte `OFFSET` (default 0). The rest of the file must fill the range exactly. Writes are ignored. |
| `MBANK` | `<mask> <from> - <to>` | Bank switch: a write-only register at the item's range; the low bits selected by `<mask>` choose the bank shown in the window `<from> - <to>`. There are mask + 1 banks; the mask must be `$00`, `$01`, `$03`, `$07`, … `$FF`. Bank 0 after power-on and reset. |
| `VIA` | — | 6522 VIA, 16 registers. Ports A and B, timers 1 and 2, interrupts. Input pins read as 1 until something drives them. The control lines CA1–CB2 and the shift register keep their register values but have no function yet (plan step 21). |
| `ACIA` | `[<serial-device>] [BAUD <n>]` | 6551 ACIA as made by WDC (W65C51N), 4 registers. Without a serial device it is connected to the terminal (its window comes in plan step 18). Serial devices come in plan step 15. `BAUD <n>` fixes the speed of the serial device: 50, 75, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400, 57600 or 115200. |

The ACIA behaves like the W65C51N: the "transmitter empty" status bit is
always 1, so the program must wait itself before writing the next byte. The
emulator warns when a byte is written before the previous one was sent
(the real chip would corrupt it). Received bytes arrive at the pace of the
baud rate; a byte that arrives before the previous one was read is lost and
the overrun bit is set, as on the real chip.

Not implemented yet (the configuration reports them): `VGA_TEXT`, `VGA_FG`, `VGA_BG`, `VGA_FONT` (step 11),
`PORT_IN`, `PORT_OUT` (step 22), `PIA` (step 23), `CIA` (step 24), `RIOT`
(deferred).

### 2.4 Example: Ex65C02SBC_G3

```text
; Ex65C02SBC_G3 + VGA4
CPU   65C02
CLOCK 6.125MHz

$8200 - $82FF MBANK $07 $0000 - $3FFF       ; 8 banks of 16 KiB at $0000-$3FFF
$4000 - $7FFF RAM BANK 0                    ; system process data: always bank 0

$8000 - $80FF VIA                           ; system timer
$8100 - $81FF ACIA                          ; terminal; later the ESP32 via a serial device
$8400 - $FFFF ROM ../BIOS/out/bios.0 OFFSET $0400

LABELS ../BIOS/out/bios.lbl
```

- `bios.0` is a 32 KiB image of `$8000-$FFFF`; the first `$400` bytes lie
  under the I/O area, so the ROM item starts at `$8400` with offset `$0400`.
- To try the machine without the bank 0 mirror, replace
  `$4000 - $7FFF RAM BANK 0` by `$4000 - $7FFF RAM`.
- The VGA areas will be added in plan step 11; the ACIA will be connected
  to the ESP32 through the USB serial adapter in step 15.

### 2.5 Loading programs

- Format: Atari `.com` / `.xex` binary files, used only as a container of
  memory segments. Programs are never started; a segment at `$02E0` (the
  Atari run address) is loaded like any other data.
- The program goes into the given RAM bank, as if that bank were selected;
  the bank register is not changed. A `RAM BANK` area keeps its own bank.
- If any segment touches ROM, a peripheral or an unmapped address, the
  program is not loaded at all and the error names the segment and the
  address.
- Order: the `LOAD` items of the configuration first, then the `--load`
  arguments.

### 2.6 Labels

Label files are written by the ld65 linker with the option `-Ln`
(`al 008400 .START`). Labels whose name starts with `__` are generated by
the linker and ignored. The labels of all files are combined; the debugger
will show them in the disassembly and accept them wherever an address is
entered.
