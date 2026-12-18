//! Manual check UI-9: the window of the 6526 CIA.

use std::time::Duration;

use crate::main_window::robot::{Dot, Robot, emu_data};

#[test]
fn ui9_cia_window() {
    // The machine of UI-7 has a CIA at $8310-$831F; its program does not
    // use it.
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    robot.click("6526 CIA");

    // 1. The IRQ output, the pins and lines, what they do, timer A.
    robot.expect(&["IRQ: inactive"]);
    for pin in (0..8).flat_map(|bit| [format!("PA{bit}"), format!("PB{bit}")]) {
        assert_eq!(robot.dot(&pin), Dot::HighInput, "{pin}");
    }
    for line in ["CNT", "SP", "FLAG"] {
        assert_eq!(robot.dot(line), Dot::HighInput, "{line}");
    }
    assert_eq!(robot.dot("PC"), Dot::HighOutput);
    robot.expect(&[
        "CNT: input",
        "SP: serial in, 0 of 8",
        "TA: stopped, continuous, clock",
        "PC: low after port B access",
        "FLAG: falling edge",
        "TB: stopped, continuous, clock",
        "TA $0000 (latch $FFFF)",
    ]);

    // 2. The time of day counts tenths of seconds from 1:00:00.0 AM (below
    //    the timers: scrolled to).
    robot.scroll_over("TA $0000", -5.0);
    let time_of_day = |robot: &Robot| robot.find(" AM").text;
    let first = time_of_day(&robot);
    assert!(first.contains("1:00:00."), "{first}");
    robot.wait(Duration::from_millis(500));
    let later = time_of_day(&robot);
    assert_ne!(later, first);
    assert!(later.contains("1:00:00."), "{later}");

    // 3. FLAG to 0: its flag.
    robot.click_dot("FLAG");
    assert_eq!(robot.dot("FLAG"), Dot::Low);
    robot.expect(&["ICR $10"]);

    // 4. SP low, then a pulse on CNT shifts one bit in.
    robot.click_dot("SP");
    robot.click_dot("CNT");
    robot.click_dot("CNT");
    robot.expect(&["SP: serial in, 1 of 8"]);

    // 5. Reset: the flags are clear, the time of day starts again; the
    //    levels stay.
    robot.click_toolbar("Reset");
    robot.expect(&["ICR $00", "1:00:00.0 AM"]);
    assert_eq!(robot.dot("FLAG"), Dot::Low);
    assert_eq!(robot.dot("SP"), Dot::Low);
}
