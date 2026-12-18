//! Manual check UI-7: the windows of `PORT_IN` and `PORT_OUT`.

use dear_imgui_rs::{Key, MouseButton, StyleColor};

use crate::main_window::robot::{Robot, emu_data};
use crate::port_window::bit_names;

/// The texts in the column of the bit `bit` of a port: its mode (`SW` or
/// `PUSH`, only `PORT_IN`) and its level.
fn column(robot: &Robot, bit: &str) -> Vec<String> {
    robot.below(bit).into_iter().map(|text| text.text).collect()
}

/// The memory panel shows the address `address` (e.g. `8300`) in its
/// first row.
fn show_memory(robot: &mut Robot, address: &str) {
    robot.click("Memory");
    robot.click_near("Go to address or label", "CPU view");
    robot.type_text(&format!("${address}"));
    robot.key(Key::Enter);
}

/// The row of the memory panel at `address`: its words, each with whether
/// it is grey.
fn memory_row(robot: &Robot, address: &str) -> Vec<(String, bool)> {
    let grey = robot.style_color(StyleColor::TextDisabled);
    let row = robot.find_near(&format!("{address} "), "CPU view");
    row.words()
        .into_iter()
        .map(|(word, color)| (word.to_string(), color == grey))
        .collect()
}

#[test]
fn ui7_ports() {
    // A PORT_IN at $8300 and a PORT_OUT at $8301; the program uses neither.
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    robot.click("PORT_IN");

    // 1. All switches off, each a switch at 0.
    robot.expect(&["$00  %00000000"]);
    for bit in bit_names() {
        assert!(!robot.switch(&bit), "{bit}");
        assert_eq!(column(&robot, &bit), ["SW", "0"], "{bit}");
    }

    // 2. D7 and D0 switched on.
    for bit in ["D7", "D0"] {
        let at = robot.switch_place(bit);
        robot.click_at(at);
    }
    for bit in ["D7", "D0"] {
        assert!(robot.switch(bit), "{bit}");
        assert_eq!(column(&robot, bit), ["SW", "1"], "{bit}");
    }
    assert!(!robot.switch("D1"));
    robot.expect(&["$81  %10000001"]);

    // 3. The memory panel reads the port.
    show_memory(&mut robot, "8300");
    let row = memory_row(&robot, "8300");
    assert_eq!(row[1].0, "81", "{row:?}");

    // 4. D1 a push-button: 1 while held.
    robot.click("PORT_IN");
    let mode = robot.below("D1")[0].middle();
    robot.click_at(mode);
    assert_eq!(column(&robot, "D1"), ["PUSH", "0"]);
    let switch = robot.switch_place("D1");
    robot.move_to(switch);
    robot.press(MouseButton::Left);
    robot.frames(5);
    assert!(robot.switch("D1"));
    assert_eq!(column(&robot, "D1"), ["PUSH", "1"]);
    robot.expect(&["$83  %10000011"]);
    robot.release(MouseButton::Left);
    robot.frames(5);
    assert!(!robot.switch("D1"));
    robot.expect(&["$81  %10000001"]);

    // 5. D0 a push-button too: held, it inverts the switch.
    let mode = robot.below("D0")[0].middle();
    robot.click_at(mode);
    let switch = robot.switch_place("D0");
    robot.move_to(switch);
    robot.press(MouseButton::Left);
    robot.frames(5);
    assert!(!robot.switch("D0"));
    assert_eq!(column(&robot, "D0"), ["PUSH", "0"]);
    robot.expect(&["$80  %10000000"]);
    robot.release(MouseButton::Left);
    robot.frames(5);
    robot.expect(&["$81  %10000001"]);

    // 6. The output port cannot be read: $FF, grey.
    let row = memory_row(&robot, "8300");
    assert_eq!(row[2], ("FF".to_string(), true), "{row:?}");

    // 7. PORT_OUT: 0, all LEDs dark.
    robot.click("PORT_OUT");
    robot.expect(&["$00  %00000000"]);
    for bit in bit_names() {
        assert!(!robot.led(&bit), "{bit}");
        assert_eq!(column(&robot, &bit), ["0"], "{bit}");
    }

    // 8. A power cycle keeps the switches and their modes.
    robot.click("Machine");
    robot.click("Power cycle");
    robot.click("PORT_IN");
    robot.expect(&["$81  %10000001"]);
    assert_eq!(column(&robot, "D1"), ["PUSH", "0"]);
    assert_eq!(column(&robot, "D0"), ["PUSH", "1"]);
    assert!(robot.switch("D7"));
}
