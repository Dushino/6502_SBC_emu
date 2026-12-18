//! Manual check UI-6: the control lines of the VIA in its window.

use crate::main_window::robot::{Dot, Robot, core_data};

#[test]
fn ui6_via_control_lines() {
    // The test machine of the end-to-end test; its program enables only the
    // timer 1 interrupt and never reads the ports, so the flags of the
    // control lines stay set.
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.click("6522 VIA");

    // 1. The control lines under the ports, all inputs at 1.
    for line in ["CA1", "CA2", "CB1", "CB2"] {
        assert_eq!(robot.dot(line), Dot::HighInput, "{line}");
    }
    robot.expect(&[
        "CA1: falling edge",
        "CA2: input, falling edge",
        "CB1: falling edge",
        "CB2: input, falling edge",
    ]);

    // 2. The tooltip of a line.
    robot.hover_dot("CA2");
    robot.expect(&["CA2: input, 1; click to switch"]);

    // 3. CA1 to 0: its flag is set; the program does not enable it.
    robot.click_dot("CA1");
    assert_eq!(robot.dot("CA1"), Dot::Low);
    robot.expect(&["IFR $02", "IRQ: inactive"]);

    // 4. Back to 1: the rising edge is not the active one.
    robot.click_dot("CA1");
    assert_eq!(robot.dot("CA1"), Dot::HighInput);
    robot.expect(&["IFR $02"]);

    // 5. CB2 to 0: its flag too.
    robot.click_dot("CB2");
    robot.expect(&["IFR $0A"]);

    // 6. Reset clears the flags; the levels stay, they are outside the VIA.
    robot.click_toolbar("Reset");
    robot.expect(&["IFR $00"]);
    assert_eq!(robot.dot("CA1"), Dot::HighInput);
    assert_eq!(robot.dot("CB2"), Dot::Low);
}
