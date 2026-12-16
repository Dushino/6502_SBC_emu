# Stimuli files of the pattern generator

The pattern generator (specification, section 9.7) drives the inputs of the
emulated devices (the ports and control lines of the VIA, PIA and CIA, the
bits of `PORT_IN`) at exact cycles, and can wait for the outputs of the
program. What it does is written in a **stimuli file**, a text file that can
be written and changed in any editor, kept next to the BIOS and versioned in
git; the generator's window (*View → Pattern generator*, manual section
3.10) edits the same file as a table, one row per line, and the
configuration item `STIMULI <file>` starts a file at power-on.

The format is that of the stimuli files of the AVR simulator of **Microchip
Studio** (formerly Atmel Studio; [Microchip's description of the
format](https://onlinedocs.microchip.com/oxy/GUID-19BA5E18-FC0D-4489-9A99-3E3FFC279F4D-en-US-1/GUID-C1E8F053-6D10-4716-B12D-FD2764754150.html)),
with a few extensions for this emulator. What is the same, what is
extended and what is left out is listed in [Differences from Microchip
Studio](#differences-from-microchip-studio).

## A first example

```stim
// kbd.stim: answers the handshake of the VIA like a keyboard
$device $8000          // the VIA at $8000-$80FF
PA = 0xFF              // no key: all data lines high
CA1 = 1
$repeat                // for ever
  $wait CA2 fall       // the program asks for a key
  #20us                // the keyboard takes its time
  PA = 0x41            // 'A' on the data lines
  CA1 = 0              // strobe: a falling edge on CA1 ...
  #2us
  CA1 = 1              // ... 2 µs long
$endrep
```

The generator carries out the lines from the top. `PA = 0xFF` and `CA1 = 1`
happen at once, in the cycle the file starts. `$wait` lets time pass until
the program pulls CA2 low; 20 µs later the generator puts `$41` on port A
and pulses CA1. Then it waits for the next request.

## The file

- A text file, by convention with the extension `.stim`.
- **One command per line.** A line may also be empty or hold only a
  comment. Spaces at the beginning of a line (indentation) do not matter.
- **Comments** start with `//` and go to the end of the line, also after a
  command. There are no block comments (`/* */`).
- **Upper and lower case** do not matter in names and directives: `PA0`,
  `pa0`, `$REPEAT`, `$repeat`.

There are three kinds of commands, as in Microchip Studio: **delays**
(`#…`), **assignments** (`PA0 = 1`) and **directives** (`$…`).

## Time

The time of the generator is the cycle count of the emulated machine, not
the time of the computer the emulator runs on: a file does the same at any
speed of the emulation, and again every time.

- Commands that are not separated by a delay (or a `$wait`) are carried out
  **in the same cycle**, one after the other.
- A delay lets that many cycles pass. A change made at a cycle is seen by
  the devices from that cycle on: a timer counting pulses, an edge on a
  control line, the shift register clocked from outside react at the exact
  cycle, also in the middle of an instruction.
- The CPU executes an instruction as a whole: when it reads a port during an
  instruction, it sees the levels from the start of that instruction (as
  everywhere in the emulator). The difference is at most the length of the
  instruction, 2 to 7 cycles.
- Times in microseconds and other units (an extension) are converted to
  cycles at the machine's clock: `CLOCK` of the configuration, or 1 MHz
  without it.

## Delays

| Command | Meaning |
| --- | --- |
| `#20` | Let 20 cycles pass. `#0` lets no time pass. |
| `#20us`, `#20 us`, `#1.5ms`, `#500ns`, `#2s` | Extension: let the time pass. Units: `ns`, `us` (or `µs`), `ms`, `s`; a decimal point is allowed. The time is rounded to whole cycles; a time above zero is at least one cycle. |

At 6.125 MHz (the reference machine), `#20us` is 122.5 cycles, rounded to
123; `#100ns` is 0.6 cycles, so 1.

## Assignments

```text
<target> = <value>
<target> |= <value>
<target> &= <value>
<target> ^= <value>
```

An assignment drives the **pins** of the current device (see `$device`)
from outside, as a switch, a keyboard or another chip would.

**Targets.** A target is a pin or a port of the device, named as the
device's window and the debugger name them:

| Device | Can be driven | Cannot be driven (outputs of the device) |
| --- | --- | --- |
| 6522 VIA | `PA0`-`PA7` (port `PA`), `PB0`-`PB7` (port `PB`), `CA1`, `CA2`, `CB1`, `CB2` | `IRQ` |
| 6520 PIA | `PA`, `PB` and their pins, `CA1`, `CA2`, `CB1`, `CB2` | `IRQA`, `IRQB` |
| 6526 CIA | `PA`, `PB` and their pins, `CNT`, `SP`, `FLAG` | `PC`, `IRQ` |
| `PORT_IN` | `D0`-`D7` (port `D`) | |
| `PORT_OUT` | | `D0`-`D7` |
| 6551 ACIA | | `IRQ` |

A port is the eight pins `<name>0` to `<name>7`, bit 0 first: `PA = 0x41`
drives PA0 and PA6 high and the others low.

**Operators.**

| Operator | The pins become |
| --- | --- |
| `=` | the value |
| `\|=` | 1 where the value has a 1, the others stay |
| `&=` | 0 where the value has a 0, the others stay |
| `^=` | inverted where the value has a 1, the others stay |

`|=`, `&=` and `^=` work on the levels of the pins as they are at that
moment: `PB0 ^= 1` inverts PB0, `PA &= 0xFE` pulls PA0 low and keeps
PA1-PA7.

**Values.** A pin takes `0` or `1`, a port `0` to `255` (`$FF`). Numbers
are written as in [Numbers](#numbers). A value can also be `*<name>`: the
present levels of a pin or a port of the same device (a pin for a pin, a
port for a port), outputs included. `PA = *PB` copies the levels of port B
to the inputs of port A, as wires between the ports would.

**What driving means.** The generator sets the level the pin gets from
outside; for an input that is its level at once. While the program uses a
pin as an output (e.g. its bit of `DDRA` is 1), the device keeps driving it:
the level from outside waits until the pin is an input again, as on the real
chip. On real hardware two outputs would then work against each other, so
when the generator drives such a pin to the other level than the device,
the debugger writes a warning (*Pattern generator drives an output of a
device to the other level*); driving it to the same level is harmless and
silent. The levels stay after the file ends.

A column pin of a keypad (`KEYPAD`, specification section 7.10) belongs to
the keypad: the generator leaves it as the keypad drives it and writes the
same warning (*… a column of a keypad (the keypad drives it)*). The pins of
its rows can be driven when they are inputs.

## Directives

| Directive | Meaning |
| --- | --- |
| `$repeat 10` … `$endrep` | Carry out the lines between them 10 times. `$repeat 0` skips them. Repeats can be nested. |
| `$repeat` … `$endrep` | Extension: repeat for ever (until the generator is stopped or `$quit`). |
| `$break` | Stop the program, after the instruction during which the generator gets here. The file does not wait: the lines after `$break` go on as time passes. |
| `$quit` | End this file here. |
| `$stimulate clock.stim` | Start another file, at the same cycle, running at the same time as this one. The name is relative to the directory of the first file (the one started from the window). A name with spaces is written in quotes: `$stimulate "my clock.stim"`. At most 16 files run at once. |
| `$device $8000` | Extension: the device of the lines below, up to the next `$device` line: the device whose address range contains the address. |
| `$wait CA2 fall` | Extension: wait for a pin of the device (any pin, also an output such as `IRQ`): `rise`, `fall` or `change` waits for the next such edge; `high` or `low` waits for the level, and goes on at once if the pin is there already. The lines after it are carried out in the cycle the pin changed. |

**`$device` and the lines below.** The device belongs to the place in the
file, not to the order of carrying out: a `$device` line chooses the device
for all lines below it, also in the next round of a repeat around it. If no
`$device` line is above a line and the machine has only one device with
pins, that one is meant; otherwise the line is an error.

## Numbers

| Written | Value | Origin |
| --- | --- | --- |
| `65` | 65 | decimal, as in C and Microchip Studio |
| `0x41` | 65 | hexadecimal, as in C and Microchip Studio |
| `0101` | 65 | octal: a leading zero, as in C and Microchip Studio (beware: `010` is 8) |
| `$41` | 65 | extension: hexadecimal as in 6502 assemblers and the configuration file |
| `%01000001`, `0b01000001` | 65 | extension: binary |

## Errors

When a file is loaded, the generator reads it and the files it starts with
`$stimulate`, and checks every line against the machine: the devices, the
names of pins and ports, the values, and that `$repeat` and `$endrep`
pair up. All mistakes are listed with the file and the line, e.g.
`kbd.stim, line 7: 6522 VIA ($8000-$80FF) has no pin or port `PZ``, and
nothing runs until they are corrected.

While running, a file ends with an error (*Pattern generator: error in a
file* in the messages panel; it stops the program by default) when it
carries out more than 100,000 commands without time passing, e.g. a
`$repeat` without a delay, or when `$stimulate` would start a 17th file.

The debugger's messages and stops (specification, section 9.3, the
settings in the messages panel):

| Event | Default |
| --- | --- |
| Pattern generator: `$break` | message, stops |
| Pattern generator: error in a file | message, stops |
| Pattern generator drives an output of a device to the other level, or a column of a keypad | message (warning), does not stop |

## Differences from Microchip Studio

| | Microchip Studio | sbc-emu |
| --- | --- | --- |
| Targets of assignments | I/O registers of the AVR, by name (`PINB`) or address | pins and ports of the emulated devices (`PA`, `CA1`, `D3`) |
| `*source` | another I/O register | a pin or port of the same device (outputs included) |
| Device | (one microcontroller) | `$device <address>` (extension) |
| Delays | cycles only (`#20`) | cycles, or a time with a unit (`#20us`; extension) |
| When changes happen | between instructions; a delay may come out longer | at the exact cycle, also inside an instruction (the CPU reads the levels at the start of its instruction) |
| Waiting for the program | not possible | `$wait <pin> rise/fall/change/high/low` (extension) |
| `$repeat` | with a count | with a count; without a count for ever (extension); nested |
| Numbers | C: decimal, `0x`, octal | also `$41`, `%0101`, `0b0101` (extension) |
| `$break`, `$quit`, `$stimulate` | as described | the same |
| `$log`, `$unlog`, `$startlog`, `$stoplog` | log I/O registers into a stimuli file | not supported (an error): the logic analyser records the pins, and exports them to VCD |
| `$fuse`, `$reset`, `$memload`, `$memdump` | AVR fuses, reset, memory | not supported (an error) |

A file written for an AVR does not run in the emulator as it is (its
registers do not exist here), and a file using the extensions does not run
in Microchip Studio; the common part (delays in cycles, `=`, `|=`, `&=`,
`^=`, `$repeat n`, `$break`, `$quit`, `$stimulate`, `//` comments) means the
same in both.

## Examples

**A falling edge on CA1 after 1 ms**, e.g. to test the interrupt handler:

```stim
$device $8000
CA1 = 1
#1ms
CA1 = 0
```

**Stop the program after 10 ms** (to look at the state then):

```stim
#10ms
$break
```

**100 pulses on PB6**, counted by timer 2 of the VIA in pulse counting mode:

```stim
$device $8000
$repeat 100
  PB6 = 0
  #5
  PB6 = 1
  #5
$endrep
```

**A byte into the shift register of the VIA**, clocked from outside on CB1
(the VIA's mode "shift in under control of an external clock"): `$41`,
`0100 0001`, the most significant bit first, on CB2; a clock pulse of 4 + 4
cycles per bit:

```stim
$device $8000
CB1 = 1
CB2 = 0            // bit 7: 0
CB1 = 0
#4
CB1 = 1
#4
CB2 = 1            // bit 6: 1
CB1 = 0
#4
CB1 = 1
#4
CB2 = 0            // bits 5-1: 0
$repeat 5
  CB1 = 0
  #4
  CB1 = 1
  #4
$endrep
CB2 = 1            // bit 0: 1
CB1 = 0
#4
CB1 = 1
```

**A wire from PB0 to PA0** (the program's output read back on an input):

```stim
$device $8000
$repeat
  $wait PB0 change
  PA0 = *PB0
$endrep
```

**Two files at the same time:** `main.stim` starts a 1 kHz clock on CB1 in
`clock.stim` and then sends a strobe on CA1:

```stim
// main.stim
$device $8000
$stimulate clock.stim
#5ms
CA1 = 0
#1us
CA1 = 1
```

```stim
// clock.stim
$device $8000
$repeat
  CB1 = 0
  #500us
  CB1 = 1
  #500us
$endrep
```

**A push-button on `PORT_IN`** (bit 0 at `$8300`, active low), pressed for
50 ms:

```stim
$device $8300
D = %11111111
#100ms
D0 = 0
#50ms
D0 = 1
```
