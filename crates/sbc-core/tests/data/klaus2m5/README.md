# Klaus Dormann's 6502 and 65C02 functional tests

Test programs that exercise every documented instruction of the 6502 and
report the result by where they stop. Used by
`crates/sbc-core/tests/klaus_functional.rs`.

| | |
| --- | --- |
| Source | <https://github.com/Klaus2m5/6502_65C02_functional_tests> |
| Commit | `7954e2dbb49c469ea286070bf46cdd71aeb29e4b` (2020-01-05) |
| Author | Klaus Dormann |
| Licence | GNU GPL v3, see [LICENSE](LICENSE) |

The files are unchanged copies from the `bin_files` directory.

| File | Contents |
| --- | --- |
| `6502_functional_test.bin` | 64 KiB memory image of the 6502 test, loaded at `$0000` |
| `6502_functional_test.lst` | Its assembler listing: find the test that failed by its address |
| `65C02_extended_opcodes_test.bin` | 64 KiB memory image of the test of the 65C02 additions |
| `65C02_extended_opcodes_test.lst` | Its assembler listing |

How the tests are run:

- Load the image at `$0000`, start at `$0400`.
- The program stops by jumping or branching to itself. Any stop address
  other than the success address is a failed test; the listing shows which.

| Test | CPU | Success address | Notes |
| --- | --- | --- | --- |
| 6502 functional test | NMOS 6502 and WDC 65C02 | `$3469` | Decimal mode is tested (`disable_decimal = 0`) |
| 65C02 extended opcodes test | WDC 65C02 | `$24F1` | WDC and Rockwell instructions (`wdc_op = 1`, `rkwl_wdc_op = 1`) |

The 65C02 test was assembled with `skip_nop = 0`: its test 8
(`$0C04-$1653`) executes the reserved opcodes and expects them to act as
NOPs. The emulator stops on reserved opcodes (specification, section 5), so
the test harness skips test 8 by writing `JMP $1654` (the sequence check of
the next test) at `$0C04`.
