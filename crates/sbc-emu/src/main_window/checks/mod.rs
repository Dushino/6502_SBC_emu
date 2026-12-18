//! The manual checks of `docs/manual-checks.md` done by the test robot
//! (plan phase 9): one module per check, one test per check, its steps
//! numbered as in the check.

mod ui10_font;
mod ui11_pin_points;
mod ui12_logic_analyser;
mod ui13_pattern_generator;
mod ui14_keypad;
mod ui15_seven_segment_display;
mod ui16_rriot;
mod ui18_options_and_debug_setups;
mod ui3_debugger_panels;
mod ui4_peripheral_windows;
mod ui5_load_and_power_cycle;
mod ui6_via_control_lines;
mod ui7_ports;
mod ui8_pia_window;
mod ui9_cia_window;

use std::path::PathBuf;

use crate::main_window::robot::{Robot, core_data, emu_data};
use crate::test_support::TempDir;

/// A copy of the test machine of UI-7 (`tests/data/ports/ports.cfg`) named
/// `name` in `temp`, with `more` at its end; its ROM is named by its full
/// path, so the copy works in any directory.
pub fn ports_copy(temp: &TempDir, name: &str, more: &str) -> PathBuf {
    let text = std::fs::read_to_string(emu_data("ports/ports.cfg")).unwrap();
    let rom = core_data("g3/g3test.bin");
    let text = text.replace(
        "../../../../sbc-core/tests/data/g3/g3test.bin",
        &rom.display().to_string(),
    );
    let path = temp.path().join(name);
    std::fs::write(&path, format!("{text}\n{more}\n")).unwrap();
    path
}

/// Makes the panels at the bottom large: drags the splitter above their
/// tabs up to `top`.
fn enlarge_bottom(robot: &mut Robot, top: f32) {
    let tabs = robot.find_exact("Messages").min[1];
    robot.drag([700.0, tabs - 7.0], [700.0, top]);
}
