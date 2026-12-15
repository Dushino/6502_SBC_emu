# Architecture

Developer documentation: how the code is organised and how the parts work
together. The document grows with every step of the
[implementation plan](plan.md); the areas and decisions it follows are in
[areas.md](areas.md).

## Repository layout

| Path | Contents |
| --- | --- |
| `Cargo.toml` | Workspace: member crates, shared package data, dependencies and lints |
| `Cargo.lock` | Exact versions of all dependencies (versioned, as for every program) |
| `rust-toolchain.toml` | Toolchain: stable Rust with `rustfmt` and `clippy` |
| `crates/sbc-core/` | Emulation core (library) |
| `crates/sbc-host/` | Host connections (library) |
| `crates/sbc-emu/` | The program `sbc-emu` |
| `scripts/check.sh` | All checks: formatting, Clippy, tests |
| `docs/` | Documentation |
| `work/` | Author's working materials |

## Crates

```text
sbc-emu  (program: user interface, command line)
   |
   +--> sbc-core  (library: emulation)
   |
   '--> sbc-host  (library: operating system)   [from plan step 15]
           |
           '--> sbc-core
```

| Crate | Responsibility | Rules |
| --- | --- | --- |
| `sbc-core` | CPU, bus, memory, peripherals, configuration, file formats, debugger core | No dependency on the user interface or the operating system; `unsafe` code is forbidden |
| `sbc-host` | Serial ports and other operating-system specific parts | Implements interfaces defined in `sbc-core` |
| `sbc-emu` | User interface, command line, wiring of the parts | Contains no emulation logic |

A crate is added to the dependencies of another one only when it is really
used: cargo reports unused dependencies, and the check treats that as an
error.

### sbc-core

| Item | Purpose |
| --- | --- |
| `VERSION` | Version of the emulator from the workspace `Cargo.toml` |

### sbc-host

| Item | Purpose |
| --- | --- |
| `core_version()` | Placeholder proving the link to `sbc-core`; replaced by the serial port in step 15 |

### sbc-emu

| Module | Purpose |
| --- | --- |
| `main.rs` | Entry point: passes the arguments to `cli::run`, prints the result, sets the exit code |
| `cli.rs` | Command-line handling as a pure function `run(args) -> Outcome`, so it can be tested without a process |

Exit codes: `0` success, `1` error while running, `2` wrong command-line
arguments.

## Code rules

- Code comments and documentation comments are in English.
- Every public item has a documentation comment (`missing_docs` lint).
- Formatting by `rustfmt` with default settings.
- Clippy's default lint set; warnings are errors in the check.

## Tests

| Kind | Where | Example |
| --- | --- | --- |
| Unit tests | `#[cfg(test)] mod tests` at the end of each source file | `crates/sbc-emu/src/cli.rs` |
| Integration tests | `tests/` directory of a crate | `crates/sbc-emu/tests/cli.rs` starts the real program |

All tests run with `cargo test --workspace`, as part of `scripts/check.sh`.
