//! Tests of the main window driven by the test robot.

use std::time::Duration;

use sbc_core::config::StartupOptions;

use super::checks::ports_copy;
use super::robot::{Robot, emu_data};
use crate::controls::Speed;
use crate::layout::LayoutFile;
use crate::test_support::TempDir;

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
