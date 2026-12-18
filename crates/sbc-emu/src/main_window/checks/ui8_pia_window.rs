//! Manual check UI-8: the window of the 6520 PIA.

use crate::main_window::robot::{Dot, Robot, emu_data};

#[test]
fn ui8_pia_window() {
    // The machine of UI-7 has a PIA at $8304-$8307; its program does not
    // use it.
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    robot.click("6520 PIA");

    // 1. Both IRQ outputs inactive; all pins and lines inputs at 1; what
    //    the lines do; the registers.
    robot.expect(&["IRQA: inactive", "IRQB: inactive"]);
    for pin in (0..8).flat_map(|bit| [format!("PA{bit}"), format!("PB{bit}")]) {
        assert_eq!(robot.dot(&pin), Dot::HighInput, "{pin}");
    }
    for line in ["CA1", "CA2", "CB1", "CB2"] {
        assert_eq!(robot.dot(line), Dot::HighInput, "{line}");
    }
    robot.expect(&[
        "CA1: falling edge, IRQ off",
        "CA2: input, falling edge, IRQ off",
        "CB1: falling edge, IRQ off",
        "CB2: input, falling edge, IRQ off",
        "DDRA selected",
        "DDRB selected",
        "ORA $00",
        "DDRA $00",
        "CRA $00",
    ]);

    // 2. CA1 to 0: its flag; IRQA stays inactive (not enabled).
    robot.click_dot("CA1");
    assert_eq!(robot.dot("CA1"), Dot::Low);
    robot.expect(&["CRA $80", "IRQA: inactive"]);

    // 3. CB2 to 0: its flag.
    robot.click_dot("CB2");
    assert_eq!(robot.dot("CB2"), Dot::Low);
    robot.expect(&["CRB $40"]);

    // 4. PA3 to 0.
    robot.click_dot("PA3");
    assert_eq!(robot.dot("PA3"), Dot::Low);
    robot.expect(&["Port A (PA7 - PA0) $F7"]);

    // 5. Reset clears the flags; the levels stay.
    robot.click_toolbar("Reset");
    robot.expect(&["CRA $00", "CRB $00"]);
    assert_eq!(robot.dot("CA1"), Dot::Low);
    assert_eq!(robot.dot("CB2"), Dot::Low);
    assert_eq!(robot.dot("PA3"), Dot::Low);
}
