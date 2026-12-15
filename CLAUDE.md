# 6502 SBC emulator — instructions for Claude

## About the project

A simulator of a single-board computer (SBC) with a MOS 6502 or WDC 65C02 CPU,
peripheral chips from the 6502 family, simple input and output ports and a
VGA adapter.

- Language: Rust
- GUI: Dear ImGui + SDL
- Target platform: Linux (development machine: Xubuntu 26.04 LTS);
  a Windows port may be considered later

See [README.md](README.md), documentation in [docs/](docs/), open items in
[todo.md](todo.md).

## Collaboration rules

1. **Language:** communicate with the user in **Czech**. Write documentation,
   `todo.md` and code comments in **English**.
2. **When something is unclear or vague, ask.** Continue only once everything is clear.
3. **Work in steps:**
   1. split the project into areas,
   2. write an implementation plan,
   3. implement the steps of the plan one at a time.
4. **Tests:** write tests for every change. Before finishing a step of the
   implementation plan, run the whole test suite. If anything fails, fix it and
   run the tests again — repeat until all tests pass.
5. **End of a step:** propose a short commit message and wait until the user
   says to continue.
6. **todo.md:** when you find a bug or a new requirement, write it into
   [todo.md](todo.md) first and only then deal with it. Nothing must be forgotten.
7. **Documentation:** create and maintain it. Update it after every step — it is
   part of the commit.
8. **Git:** never run commands that change the repository state (`add`, `commit`,
   `push`, `branch`, `checkout`, `stash`, `reset`, …). Only the user does that.
   Read-only commands (`git status`, `git diff`, `git log`) may be used for orientation.
9. **Files:** store all files in the project directory so they can be backed up
   in git. Other directories in `~/src` are read-only — never write anything there.
10. **Environment setup:** the user installs software on the machine. Every
    install step goes into [docs/development-setup.md](docs/development-setup.md)
    as exact, beginner-level instructions.

## Conventions

- The `work/` directory holds the author's working materials (draft
  specification in Czech, UI mockup). It is versioned.
- The whole check (formatting, Clippy, all tests) is `scripts/check.sh`;
  any cargo warning fails it. Code layout and rules: `docs/architecture.md`.
- Progress of the implementation is tracked in the overview table of
  `docs/plan.md`.

## Related projects (read-only)

- `~/src/6502_cmd_line_simulator` — the author's command-line 6502/65C02 simulator in Python.
- `~/src/Ex65C02SBC*` — hardware of the real 65C02 SBC.
- `~/src/VGA4` — hardware of the VGA adapter (CPLD).

Atari-related files there (e.g. `atari800.cfg`, `atari-xex.cfg`) exist only
because an Atari emulator served as a screen and keyboard during
development. The SBC does not imitate an Atari; the emulator uses the Atari
`.com` format only as a container of memory segments.
