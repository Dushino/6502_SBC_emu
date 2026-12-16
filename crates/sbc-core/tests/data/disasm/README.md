# Test data of the disassembler

Used by `crates/sbc-core/tests/disassembler.rs`.

| File | Contents |
| --- | --- |
| `nmos6502.s` | All 151 documented opcodes of the NMOS 6502, one line each, in opcode order |
| `wdc65c02.s` | All 212 opcodes of the WDC 65C02, the same way |
| `disasm.cfg` | ld65 configuration: plain binary for `$1000` |
| `nmos6502.bin`, `wdc65c02.bin` | The sources built by ca65 |
| `build.sh` | Rebuilds the binaries (needs cc65) |

Every line of the sources is written exactly as the emulator's disassembler
shows the instruction. The sources were produced once by the disassembler
from known bytes (operands `$44`, `$4455`, branch offsets `$10` and `$F0`).
The test checks that the binaries built by ca65 contain exactly those bytes
and that disassembling them gives the source lines again: so ca65, an
independent assembler, confirms that each text means that opcode and
operand.

ca65 2.19 does not know `WAI` and `STP`; those two lines are written as
`.byte` with the expected text in the comment.

The built files are versioned, so the tests do not need cc65.
