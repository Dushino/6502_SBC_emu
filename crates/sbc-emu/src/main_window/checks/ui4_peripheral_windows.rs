//! Manual check UI-4: the windows of the peripherals of the G3 test
//! machine (VGA, ACIA, VIA, MBANK). Steps 2 and 4 (how the picture looks,
//! the window dragged out onto the desktop) are left to a person.

use std::time::Duration;

use dear_imgui_rs::{Key, StyleColor};

use crate::main_window::robot::{Dot, Robot, core_data};

/// The tabs of the dock nodes, as a person sees them after the start.
const RIGHT_TABS: [&str; 2] = ["VGA4 (320 x 240)", "Memory"];
const BOTTOM_TABS: [&str; 6] = [
    "Messages",
    "6551 ACIA ($8100-$81FF)",
    "6522 VIA ($8000-$80FF)",
    "MBANK ($8200-$82FF)",
    "Trace",
    "Breakpoints",
];

/// Fails unless `tabs` are shown in one row, in this order.
#[track_caller]
fn expect_tabs(robot: &Robot, tabs: &[&str]) {
    let places: Vec<[f32; 2]> = tabs.iter().map(|tab| robot.find_exact(tab).min).collect();
    for pair in places.windows(2) {
        assert!(
            (pair[0][1] - pair[1][1]).abs() < 1.0 && pair[0][0] < pair[1][0],
            "the tabs {tabs:?} are at {places:?}"
        );
    }
}

/// The picture of the VGA, as the window would show it.
fn picture(robot: &Robot) -> Vec<u8> {
    let vga = robot.session().machine().bus().vga().expect("VGA4");
    let mut rgba = vec![0; 320 * 240 * 4];
    vga.render(&mut rgba);
    rgba
}

/// The character cells (8 × 8 pixels) of the row `row` of the picture
/// that differ between `before` and `after`.
fn changed_cells(before: &[u8], after: &[u8], row: usize) -> Vec<usize> {
    (0..40)
        .filter(|&column| {
            (0..8).any(|line| {
                let start = ((row * 8 + line) * 320 + column * 8) * 4;
                before[start..start + 32] != after[start..start + 32]
            })
        })
        .collect()
}

/// Whether the VGA window has a scroll bar: one is drawn right of its
/// *Scale* and above the tabs at the bottom.
fn vga_scrolls(robot: &Robot) -> bool {
    let scale = robot.find("Scale");
    let bottom = robot.find_exact("Messages").min[1];
    let grab = robot.style_color(StyleColor::ScrollbarGrab);
    robot.shows_color_in(grab, [scale.min[0], scale.min[1], f32::MAX, bottom])
}

/// Turns the mouse wheel over the slider *Scale* (left of its label).
fn scroll_scale(robot: &mut Robot, notches: f32) {
    let label = robot.find("Scale");
    let at = [label.min[0] - 20.0, label.middle()[1]];
    robot.scroll_at(at, notches);
}

#[test]
fn ui4_peripheral_windows() {
    let mut robot = Robot::start(core_data("g3/g3.cfg"));

    // 1. The VGA window in front of the memory on the right; the messages
    //    in front of the other peripherals at the bottom.
    expect_tabs(&robot, &RIGHT_TABS);
    expect_tabs(&robot, &BOTTOM_TABS);
    robot.expect(&["Scale", "0 messages"]);
    robot.expect_not(&["CPU view", "Device terminal"]);

    // 3. Scale 1: the picture fits; scale 4: scroll bars.
    assert!(vga_scrolls(&robot), "scale 3 of the configuration");
    scroll_scale(&mut robot, -5.0);
    assert_eq!(robot.window.peripherals.vga_scale(), Some(1));
    assert!(!vga_scrolls(&robot));
    scroll_scale(&mut robot, 3.0);
    assert_eq!(robot.window.peripherals.vga_scale(), Some(4));
    assert!(vga_scrolls(&robot));

    // 3a. Started again, the emulator keeps the scale.
    let mut robot = robot.restart();
    assert_eq!(robot.window.peripherals.vga_scale(), Some(4));
    robot.expect(&["Scale"]);

    // 5. The ACIA: registers, line, device, an empty terminal.
    robot.click("6551 ACIA ($8100-$81FF)");
    robot.expect(&["Status $", "19200 baud, 8N1", "Device terminal"]);
    let hint = "Type here: keys go to the ACIA, Enter sends CR";
    robot.expect(&[hint]);

    // 6. Typed keys come back as the echo of the program, which puts them
    //    in row 2 of the picture; the input line stays empty.
    let before = picture(&robot);
    robot.click(hint);
    robot.type_text("Hello");
    robot.wait(Duration::from_millis(100));
    robot.expect(&["Hello", hint]);
    assert_eq!(changed_cells(&before, &picture(&robot), 1), [0, 1, 2, 3, 4]);

    // 7. Enter sends CR: the cursor returns to the start of the line.
    robot.key(Key::Enter);
    robot.type_text("ab");
    robot.wait(Duration::from_millis(100));
    robot.expect(&["abllo"]);

    // 8. F6 pauses: a key typed waits; F5 runs, and it comes.
    robot.key(Key::F6);
    robot.type_text("x");
    robot.wait(Duration::from_millis(100));
    robot.expect(&["abllo"]);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(100));
    robot.expect(&["abxlo"]);

    // 9. A character outside ASCII is sent as `?`.
    robot.type_text("č");
    robot.wait(Duration::from_millis(100));
    robot.expect(&["abx?o"]);

    // 10. Clear empties the terminal.
    robot.click("Clear");
    robot.expect_not(&["abx?o"]);

    // 11. The VIA: no interrupt shown, all pins inputs at 1.
    robot.click("6522 VIA ($8000-$80FF)");
    robot.expect(&[
        "IRQ: inactive",
        "Port A (PA7 - PA0) $FF",
        "Port B (PB7 - PB0) $FF",
        "ACR $40",
        "IER $C0",
    ]);
    for pin in (0..8).flat_map(|bit| [format!("PA{bit}"), format!("PB{bit}")]) {
        assert_eq!(robot.dot(&pin), Dot::HighInput, "{pin}");
    }

    // 12. PA0 clicked: 0; its tooltip.
    robot.click_dot("PA0");
    robot.hover_dot("PA0");
    assert_eq!(robot.dot("PA0"), Dot::Low);
    robot.expect(&["Port A (PA7 - PA0) $FE", "PA0: input, 0; click to switch"]);

    // 13. Clicked again: 1.
    robot.click_dot("PA0");
    assert_eq!(robot.dot("PA0"), Dot::HighInput);
    robot.expect(&["Port A (PA7 - PA0) $FF"]);

    // 14. In a narrow window port B moves under port A.
    let top = |robot: &Robot, port: &str| robot.find(&format!("Port {port} (")).min[1];
    assert_eq!(top(&robot, "A"), top(&robot, "B"));
    robot.resize([520.0, 800.0]);
    assert!(top(&robot, "B") > top(&robot, "A"));
    robot.resize([1280.0, 800.0]);

    // 15. A breakpoint at `irq` (Disassembly: Go to, F9): the program stops
    //    in the interrupt of timer 1, which reading T1CL acknowledges.
    robot.click_near("Go to address or label", "Follow PC");
    robot.type_text("irq");
    robot.key(Key::Enter);
    robot.key(Key::F9);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(50));
    robot.expect(&["Paused", "PC $852D irq", "IRQ: active", "IFR $C0"]);
    for _ in 0..4 {
        robot.key(Key::F11);
    }
    robot.expect(&["IRQ: active", "LDA $8004"]);
    robot.key(Key::F11);
    robot.expect(&["IRQ: inactive"]);
    robot.key(Key::F9);
    assert_eq!(robot.session().debugger().breakpoints().iter().count(), 0);

    // 16. The bank switch.
    robot.click("MBANK ($8200-$82FF)");
    robot.expect(&[
        "Selected bank 0 of 8",
        "Register $8200-$82FF, window $0000-$3FFF",
        "Banks [0] 1  2  3  4  5  6  7",
    ]);

    // 17. After a reset, step by step, the program writes its markers into
    //    banks 7, 6, 5, … 0.
    robot.click_toolbar("Reset");
    let mut banks = vec![robot.find("Selected bank").text];
    for _ in 0..50 {
        robot.key(Key::F11);
        let bank = robot.find("Selected bank").text;
        if banks.last() != Some(&bank) {
            banks.push(bank);
        }
    }
    let selected: Vec<&str> = banks.iter().map(|text| &text[14..15]).collect();
    assert_eq!(selected, ["0", "7", "6", "5", "4", "3", "2", "1", "0"]);

    // 18. View: the VIA window hidden and shown again, at its place.
    let via = "6522 VIA ($8000-$80FF)";
    robot.click("View");
    robot.click_near(via, "Reset layout");
    robot.expect_not(&[via]);
    robot.click("View");
    robot.click_near(via, "Reset layout");
    robot.frames(2);
    let messages = robot.find_exact("Messages").min[1];
    assert_eq!(robot.find_exact(via).min[1], messages);
}
