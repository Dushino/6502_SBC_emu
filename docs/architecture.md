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

| Module | Purpose |
| --- | --- |
| `lib.rs` | `VERSION` of the emulator |
| `address.rs` | `AddressRange`: an inclusive, never empty range such as `$8000-$80FF` |
| `bus/` | The address space: `Bus`, `BusBuilder`, the `Device` trait, bus events and layout errors |

### sbc-host

| Item | Purpose |
| --- | --- |
| `core_version()` | Placeholder proving the link to `sbc-core`; replaced by the serial port in step 15 |

### sbc-emu

| Module | Purpose |
| --- | --- |
| `main.rs` | Entry point: gets an `Action` from `cli::parse` and carries it out, sets the exit code |
| `cli.rs` | Command-line handling as a pure function `parse(args) -> Action`, so it can be tested without a process |
| `ui_test.rs` | `--ui-test`: window that checks the user interface libraries (docking, multi-viewport, a texture updated every frame) |

Exit codes: `0` success, `1` error while running, `2` wrong command-line
arguments.

## The bus (`sbc-core::bus`)

The bus is the 16-bit address space of the machine (specification,
sections 4.3, 6 and 7.1).

### Building

`BusBuilder` collects the items of the address space in the order they come
from the configuration: RAM, ROM, the bank switch `MBANK`, `RAM BANK <n>`
areas and devices. Adding never fails and returns an `ItemId` (the position
in the order of adding). `build()` checks the whole layout and returns the
first error in that order as a `MapError` with the `ItemId`, so the
configuration can report the line. Checks:

- ROM content fills its range exactly.
- A device has a power-of-two register count, its range starts on a multiple
  of that count and its size is a multiple of it.
- Items do not share addresses. The only exception: the `MBANK` window may
  lie over RAM, in either order of adding; the window wins.
- At most one `MBANK`; its mask is of the form 2^n − 1.
- A `RAM BANK <n>` needs an `MBANK`, an existing bank n and the size of the
  window.

### Decoding

```text
address --> map[address] --> region index --> regions[index]: start + kind
```

`map` has 65536 entries, so every access is one table look-up whatever the
layout. Region 0 is "unmapped". The offset into a region is
`address - start`. The kinds of region:

| Kind | Read | Write |
| --- | --- | --- |
| RAM | its memory | its memory |
| ROM | its content | ignored, `RomWrite` event |
| `MBANK` register | `$FF`, `UnmappedRead` event (write-only) | selects bank `value & mask` |
| `MBANK` window | selected bank | selected bank |
| `RAM BANK <n>` | bank n | bank n |
| Device | `Device::read(address & (registers − 1))` | `Device::write(...)` |
| Unmapped | `$FF`, `UnmappedRead` event | ignored, `UnmappedWrite` event |

All banks are one block of memory, bank after bank, so the window and a
`RAM BANK` mirror of the same bank are really the same bytes.

### Other operations

| Operation | Purpose |
| --- | --- |
| `peek`, `peek_in_bank` | Read without side effects and without events, for the debugger; `peek_in_bank` shows a chosen bank in the window |
| `tick(cycles)` | Advances all devices |
| `irq()` | True while any device requests an interrupt (wired AND of active-low outputs) |
| `reset()` | RES line: resets devices, selects bank 0; memory keeps its content |
| `take_events()` | Returns and clears the recorded events; the machine adds PC and cycle count |

### Devices

A peripheral chip implements the `Device` trait: `name`, `register_count`,
`read` (may have side effects), `peek` (none), `write`, and optionally
`tick`, `irq` and `reset`. The bus passes the register number, already
reduced by the low address bits.

Planned: the VGA areas (step 11) are added as write overlays: a write goes to
the region under the area and to the VGA video RAM.

## User interface libraries

Decision D1 in [areas.md](areas.md). Versions are pinned exactly in the
workspace `Cargo.toml`, because this family of crates changes quickly;
upgrades are done deliberately, with the manual checks.

| Crate | Version | Purpose |
| --- | --- | --- |
| `dear-imgui-rs` | 0.24.0 | Dear ImGui 1.93.1 (docking branch); feature `multi-viewport` |
| `dear-imgui-sdl3` | 0.24.0 | Official SDL3 platform backend and OpenGL3 renderer; features `opengl3-renderer`, `multi-viewport` |
| `sdl3` | 0.22.1 | SDL 3.4.22, compiled from source by CMake on Linux and Windows. CMake caches what it finds; after installing system packages, rebuild SDL with `cargo clean -p sdl3-sys` |
| `glow` | 0.18 | OpenGL calls of our own, e.g. creating and updating textures |

How a frame is drawn (see `ui_test.rs`):

1. SDL events are passed to the backend (`process_event`).
2. `new_frame`, then `begin_frame` gives the `Ui` for building the windows.
   The dockspace over the main window is submitted before the other windows.
3. `prepare` renders the windows outside the main window (multi-viewport),
   `render_main` renders the main window, then the buffers are swapped.

A texture (for example the VGA picture) is a `glow::Texture` updated with
`tex_sub_image_2d` and shown with `ui.image`. Textures are shared between the
OpenGL contexts of all desktop windows, so a window with a texture can be
dragged out of the main window.

`unsafe` code in `sbc-emu` is limited to OpenGL calls and the backend
initialisation; every `unsafe` block has a `SAFETY` comment explaining why it
is sound.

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
| User interface smoke test | `crates/sbc-emu/tests/ui_smoke.rs` | Runs `--ui-test` with SDL's `offscreen` video driver: no window appears, but SDL, OpenGL and Dear ImGui really run |
| Manual checks | [manual-checks.md](manual-checks.md) | What a person must look at on the screen |

All automated tests run with `cargo test --workspace`, as part of
`scripts/check.sh`. The user interface smoke test needs the packages from
section 6 of [development-setup.md](development-setup.md) and working OpenGL
drivers.
