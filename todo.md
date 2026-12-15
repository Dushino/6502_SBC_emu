# TODO

Open tasks, bugs, new requirements and questions.
Every new bug or requirement is written here first and only then worked on.

## Next steps

- [ ] Introduction to how the simulator should work (explained by the user) → write `docs/specification.md`
  - go through the draft in `work/ToDo.md` (HW configuration, peripherals, VGA) and the
    mockup `work/image_68132ea7.jpg` (Peripheral Inspector)
- [ ] Split the project into areas → `docs/areas.md`
- [ ] Implementation plan → `docs/plan.md`
- [ ] Create the Cargo project (crate/workspace layout according to the plan)

## Environment

- [ ] User installs the base toolchain following `docs/development-setup.md`, sections 1–5
- [ ] Complete section 6 of `docs/development-setup.md` (SDL and Dear ImGui dependencies)
      once the libraries are chosen
- [ ] Complete section 8 of `docs/development-setup.md` (build and test) once the Cargo project exists

## Open questions

- [ ] Library choice: SDL2 vs. SDL3, Rust binding for Dear ImGui and renderer (OpenGL/glow, wgpu, …)

## Bugs

_None yet._

## Done

- [x] Repository initialization: `CLAUDE.md`, `README.md`, `todo.md`, `docs/`, `.gitignore`
- [x] Language: communication in Czech; documentation, `todo.md` and code comments in English
- [x] `work/` directory is versioned
- [x] Development environment setup guide, base toolchain part (`docs/development-setup.md`)
