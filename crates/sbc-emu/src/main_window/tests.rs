//! Tests of the main window driven by the test robot.

use std::time::Duration;

use dear_imgui_rs::{Key, MouseButton, StyleColor};
use sbc_core::config::StartupOptions;

use super::checks::ports_copy;
use super::robot::{Robot, core_data, emu_data, rgba};
use crate::controls::Speed;
use crate::layout::LayoutFile;
use crate::test_support::TempDir;
use crate::theme::{LIGHT, Scheme};

#[test]
fn the_speed_is_chosen_in_the_toolbar_and_the_menu() {
    // 6.125 MHz.
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    assert!(robot.shows_line(&["1× (real time)", "Speed"]));
    robot.wait(Duration::from_millis(500));
    robot.expect(&["Running", "6.125 MHz (100 %)"]);

    // 1000× slower: about 6125 cycles a second, the state and the speed
    // say so.
    robot.pick("1× (real time)", "1000× slower");
    robot.expect(&["Running 1000× slower"]);
    let start = robot.session().machine().cycles();
    robot.wait(Duration::from_secs(2));
    let run = robot.session().machine().cycles() - start;
    assert!(run.abs_diff(12_250) < 100, "{run}");
    robot.expect(&["kHz (0.1 %)"]);

    // The menu: Run → Speed.
    robot.click_menu("Run");
    // The item of the menu (the combo box has a label `Speed`).
    robot.click_near("Speed", "Shift+F11");
    robot.click("Maximum speed");
    robot.expect(&["Running at maximum speed"]);
    assert!(robot.shows_line(&["Maximum speed", "Speed"]));
    assert_eq!(robot.session().speed(), Speed::Maximum);
}

#[test]
fn the_keys_of_the_speed() {
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    let ctrl = |robot: &mut Robot, key: Key| robot.key_with(&[Key::ModCtrl], key);
    ctrl(&mut robot, Key::PageDown);
    robot.expect(&["Running 10× slower"]);
    ctrl(&mut robot, Key::KeypadSubtract);
    robot.expect(&["Running 100× slower"]);
    assert!(robot.shows_line(&["100× slower", "Speed"]));
    ctrl(&mut robot, Key::PageUp);
    ctrl(&mut robot, Key::KeypadAdd);
    assert_eq!(robot.session().speed(), Speed::Slowed(1));
    ctrl(&mut robot, Key::PageUp);
    ctrl(&mut robot, Key::PageUp);
    assert_eq!(robot.session().speed(), Speed::Maximum, "and no further");

    // Also while typing into the terminal: no character is typed (the test
    // program echoes what comes).
    robot.click_tab("6551 ACIA ($8100-$81FF)");
    robot.click("Type here: keys go to the ACIA, Enter sends CR");
    robot.key_down(Key::ModCtrl);
    robot.key_down(Key::KeypadSubtract);
    // The character the system gives with the key.
    robot.type_text("-");
    robot.key_up(Key::KeypadSubtract);
    robot.key_up(Key::ModCtrl);
    robot.wait(Duration::from_millis(100));
    assert_eq!(robot.session().speed(), Speed::Slowed(1));
    // The ACIA got no byte (an echoed `-` would be $2D).
    robot.expect(&["Data $00"]);

    // The menu names the keys.
    robot.click_menu("Run");
    robot.click_near("Speed", "Shift+F11");
    assert!(robot.shows_line(&["Slower", "Ctrl+PgDn, Ctrl+Keypad -"]));
    assert!(robot.shows_line(&["Faster", "Ctrl+PgUp, Ctrl+Keypad +"]));
    robot.click("Slower");
    assert_eq!(robot.session().speed(), Speed::Slowed(10));
}

#[test]
fn run_to_cursor_while_the_program_runs() {
    // The G3 test machine: the handler of the timer's interrupt runs 100
    // times a second.
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.click_near("Go to address or label", "Follow PC");
    robot.type_text("irq");
    robot.key(Key::Enter);
    assert!(robot.session().is_running());
    // From the menu of a line of the handler.
    let line = robot
        .find_all("8534  ")
        .into_iter()
        .find(|text| text.text.starts_with("8534  "))
        .expect("the line of LDA $8004")
        .middle();
    robot.click_with(MouseButton::Right, line);
    robot.click("Run to cursor");
    robot.wait(Duration::from_millis(20));
    assert!(!robot.session().is_running(), "stopped at the cursor");
    robot.expect(&["PC $8534"]);
    // Ctrl+F10 too: the cursor is on the line now.
    robot.key(Key::F5);
    robot.frames(3);
    assert!(robot.session().is_running());
    robot.key_with(&[Key::ModCtrl], Key::F10);
    robot.wait(Duration::from_millis(20));
    assert!(!robot.session().is_running());
    robot.expect(&["PC $8534"]);
}

#[test]
fn without_a_clock_always_at_maximum_speed() {
    let temp = TempDir::new("no-clock");
    let config = ports_copy(&temp, "no-clock.cfg", "");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("CLOCK 6.125MHz", "")).unwrap();
    let robot = Robot::start(&config);
    robot.expect(&["Running at maximum speed"]);
    assert!(robot.greyed("Maximum speed"));
}

#[test]
fn an_old_layout_with_maximum_speed() {
    let startup = StartupOptions {
        config: emu_data("ports/ports.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
    };
    let saved = LayoutFile::parse("[sbc-emu][options]\nmax_speed=1\n");
    let robot = Robot::start_with(startup, &saved, None);
    assert_eq!(robot.session().speed(), Speed::Maximum);
}

/// The colour of the PC line of the disassembly in the last frame.
fn pc_line_color(robot: &Robot) -> [u8; 4] {
    robot
        .find_all("> ")
        .into_iter()
        .find(|text| text.text.starts_with("> "))
        .expect("the PC line")
        .colors[0]
}

#[test]
fn the_colours_are_chosen_in_the_view_menu_and_kept() {
    let temp = TempDir::new("colours");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(emu_data("ports/ports.cfg"), &settings);
    robot.click("PORT_IN");
    let black = [0, 0, 0, 255];
    let white = [255, 255, 255, 255];
    // The default: the scheme of the system, dark here.
    assert_eq!(robot.scheme(), Scheme::Dark);
    assert_eq!(robot.color_of("File"), white);
    assert!(!robot.switch("D0"));
    let dark_pc = pc_line_color(&robot);

    // Light: dark texts on light windows, and the program's own colours
    // (the PC line, the track of a switch that is off) in their light
    // variants.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Light");
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
    let window = robot.style_color(StyleColor::WindowBg);
    assert!(window[..3].iter().all(|&c| c > 200), "{window:?}");
    assert_eq!(pc_line_color(&robot), rgba(LIGHT.pc));
    assert_ne!(pc_line_color(&robot), dark_pc);
    assert!(
        !robot.switch("D0"),
        "the switch is read in its light colours"
    );
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.ends_with("colours=light\n"), "{text}");

    // System: follows the desktop while the program runs.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("System");
    assert_eq!(robot.scheme(), Scheme::Dark);
    assert_eq!(robot.color_of("File"), white);
    robot.set_system_scheme(Scheme::Light);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
    robot.set_system_scheme(Scheme::Dark);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Dark);
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.ends_with("colours=system\n"), "{text}");

    // Dark stays dark whatever the desktop does; started again, the choice
    // is kept.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Dark");
    robot.set_system_scheme(Scheme::Light);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Dark);
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Light");
    let robot = robot.restart();
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
}
