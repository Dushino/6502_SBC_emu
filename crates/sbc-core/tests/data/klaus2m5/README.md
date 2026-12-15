# Klaus Dormann's 6502 functional tests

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
| `6502_functional_test.bin` | 64 KiB memory image, loaded at `$0000` |
| `6502_functional_test.lst` | Assembler listing: find the test that failed by its address |

How the test is run:

- Load the image at `$0000`, start at `$0400`.
- The program stops by jumping or branching to itself.
- It passed when it stops at `$3469` (label `success` in the listing).
  Any other stop address is a failed test; the listing shows which one.
- Decimal mode is tested (`disable_decimal = 0`).
