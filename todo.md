# TODO

Open tasks, bugs, new requirements and questions.
Every new bug or requirement is written here first and only then worked on.

## Next steps

- [ ] Implementation plan → `docs/plan.md`
- [ ] Create the Cargo project (crate/workspace layout according to the plan)

## Environment

- [ ] Technology check for D1 (SDL3 + dear-imgui-rs + OpenGL3): minimal window with docking and
      one window dragged out as a separate desktop window; find the exact packages
- [ ] Complete section 6 of `docs/development-setup.md` (SDL and Dear ImGui dependencies)
      with the packages found by the technology check
- [ ] Complete section 8 of `docs/development-setup.md` (build and test) once the Cargo project exists

## Open questions

_None._

## Deferred

- [ ] RIOT: decide between 6530 (RRIOT with mask ROM) and 6532 (RAM-I/O-Timer), then specify and
      implement it (listed for completeness; much later)

## Bugs

_None yet._

## Done

- [x] Repository initialization: `CLAUDE.md`, `README.md`, `todo.md`, `docs/`, `.gitignore`
- [x] Language: communication in Czech; documentation, `todo.md` and code comments in English
- [x] `work/` directory is versioned
- [x] Development environment setup guide, base toolchain part (`docs/development-setup.md`)
- [x] Base toolchain installed and verified (sections 1–5): rustup 1.29.3, Rust 1.100.1, pkg-config, cmake
- [x] Introduction to how the emulator should work; `docs/specification.md` agreed with the user
- [x] Split the project into areas: `docs/areas.md`, decisions D1–D6 confirmed
- [x] ACIA: only the usual baud rates on the serial device (specification, section 7.6)
- [x] Serial port access (`dialout` group) added to `docs/development-setup.md`, section 9
