# Manual checks

Checks that automated tests cannot do, because they need a person to look at
the screen or to handle real hardware. Each check names the plan step that
introduced it. Run the relevant checks after changes to the user interface,
and all of them before a release.

## UI-1: User interface libraries (plan step 2)

Start the user interface test in the repository directory:

```bash
cargo run -p sbc-emu -- --ui-test
```

| # | Action | Expected result |
| --- | --- | --- |
| 1 | Look at the terminal | `SDL video driver: x11`, an `OpenGL:` line with version 3.2 or higher, and `Separate desktop windows (multi-viewport): available` |
| 2 | Look at the window | Windows *Check list*, *VGA test pattern* and *Dear ImGui Demo* inside the main window |
| 3 | Drag a window by its title bar onto the edge or centre of another window | Docking targets appear; on release the window docks (as a tab or a split) |
| 4 | Drag a window outside the main window | It becomes a separate desktop window |
| 5 | Drag that window back into the main window | It returns inside the main window |
| 6 | Look at *VGA test pattern* | 16 × 16 colour cells, black at top left, white at bottom right; a white bar moves to the right |
| 7 | Move the *Scale* slider | The pattern size changes; pixels stay sharp |
| 8 | Drag *VGA test pattern* outside the main window | The pattern and the moving bar still show in the separate window |
| 9 | Close the main window | The program ends; the terminal shows `Frames drawn: …` |

Results of the last run:

| Date | System | Result |
| --- | --- | --- |
| 2026-12-15 | Xubuntu 26.04.1 LTS, X11, AMD Radeon (Mesa) | passed |
