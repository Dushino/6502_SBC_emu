//! Manual check UI-3: the panels of the debugger on the G3 test machine.

use std::time::Duration;

use dear_imgui_rs::{Key, MouseButton, StyleColor};

use crate::disassembly_panel::BREAKPOINT_COLOR;
use crate::main_window::robot::{Robot, Text, core_data, rgba};
use crate::theme::palette;

/// The line of the disassembly at `address` (e.g. `8534`).
fn disassembly_line(robot: &Robot, address: &str) -> Text {
    robot
        .find_all(address)
        .into_iter()
        .find(|text| {
            text.text.starts_with(&format!("{address}  "))
                || text.text.starts_with(&format!("> {address}  "))
        })
        .unwrap_or_else(|| panic!("no line {address}; the frame:{}", robot.screen()))
}

/// The line of register `name` in the registers panel (`A  EF`).
fn register(robot: &Robot, name: &str) -> Text {
    let start = format!("{name}  ");
    robot
        .find_all(&start)
        .into_iter()
        .find(|text| text.text.starts_with(&start) && text.words().len() == 2)
        .unwrap_or_else(|| panic!("no register {name}; the frame:{}", robot.screen()))
}

/// The address after the PC mark `>` of the disassembly.
fn pc_line(robot: &Robot) -> String {
    let line = robot
        .find_all("> ")
        .into_iter()
        .find(|text| text.text.starts_with("> "))
        .unwrap_or_else(|| panic!("no PC line; the frame:{}", robot.screen()));
    line.words()[1].0.to_string()
}

#[test]
fn ui3_debugger_panels() {
    let mut robot = Robot::start(core_data("g3/g3.cfg"));

    // 1. The panels: registers and stack on the left, the disassembly in the
    //    middle, the memory on the right, breakpoints, trace and messages at
    //    the bottom.
    let x = |robot: &Robot, tab: &str| robot.find_exact(tab).min[0];
    let y = |robot: &Robot, tab: &str| robot.find_exact(tab).min[1];
    assert!(x(&robot, "Registers") < x(&robot, "Disassembly"));
    assert!(x(&robot, "Disassembly") < x(&robot, "Memory"));
    assert!(y(&robot, "Stack") > y(&robot, "Registers"));
    assert_eq!(x(&robot, "Stack"), x(&robot, "Registers"));
    for tab in ["Breakpoints", "Trace"] {
        assert_eq!(y(&robot, tab), y(&robot, "Messages"), "{tab}");
    }
    assert!(y(&robot, "Messages") > y(&robot, "Stack"));

    // 2. While running: the code around the PC with labels, the PC line
    //    marked and in its colour.
    robot.expect(&["main:", "check:"]);
    let pc = robot
        .find_all("> ")
        .into_iter()
        .find(|text| text.text.starts_with("> "))
        .expect("the PC line");
    assert_eq!(pc.colors[0], rgba(palette().pc));

    // 3. Steps: the PC line, the registers and the trace follow.
    robot.key(Key::F6);
    robot.click_tab("Trace");
    let steps = |robot: &Robot| {
        let text = robot.find("last ").text;
        let after = &text[text.find("last ").unwrap() + "last ".len()..];
        after.split(' ').next().unwrap().parse::<usize>().unwrap()
    };
    for _ in 0..3 {
        let before = (pc_line(&robot), steps(&robot));
        robot.key(Key::F11);
        let after = (pc_line(&robot), steps(&robot));
        assert_ne!(after.0, before.0);
        assert_eq!(after.1, (before.1 + 1).min(1000));
        robot.expect(&[&format!("PC {} $", after.0)]);
    }

    // 4. A register changed.
    let value = register(&robot, "A").word_middle(1);
    robot.click_at(value);
    robot.type_text("55");
    robot.key(Key::Enter);
    robot.expect(&["A  55"]);

    // 5. The flag C toggles.
    let flags = robot.find("N V - B D I Z C");
    let p = |robot: &Robot| register(robot, "P").words()[1].0.to_string();
    let before = u8::from_str_radix(&p(&robot), 16).unwrap();
    robot.click_at(flags.word_middle(7));
    let after = u8::from_str_radix(&p(&robot), 16).unwrap();
    assert_eq!(after, before ^ 1);

    // 6. A click on the margin of a line: a red dot; again: none.
    let line = disassembly_line(&robot, "8534");
    let char_width = (line.max[0] - line.min[0]) / line.text.chars().count() as f32;
    let margin = [line.min[0] - 3.5 * char_width, line.middle()[1]];
    let dot = [
        margin[0] - 10.0,
        margin[1] - 10.0,
        margin[0] + 10.0,
        margin[1] + 10.0,
    ];
    let red = BREAKPOINT_COLOR.to_bits().to_le_bytes();
    assert!(!robot.shows_color_in(red, dot));
    robot.click_at(margin);
    assert!(robot.shows_color_in(red, dot));
    robot.click_at(margin);
    assert!(!robot.shows_color_in(red, dot));

    // 7. A breakpoint at `irq` (Go to, F9): the timer's interrupt stops
    //    there; F9 removes it.
    robot.click_near("Go to address or label", "Follow PC");
    robot.type_text("irq");
    robot.key(Key::Enter);
    robot.key(Key::F9);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(20));
    robot.expect(&["Paused: breakpoint at $852D irq"]);
    robot.key(Key::F9);
    assert_eq!(robot.session().debugger().breakpoints().iter().count(), 0);

    // 8. Run to cursor, from the menu of a line.
    let line = disassembly_line(&robot, "853F").middle();
    robot.click_with(MouseButton::Right, line);
    robot.click("Run to cursor");
    robot.frames(3);
    robot.expect(&["PC $853F"]);

    // 9. The memory panel goes to a label.
    robot.click_tab("Memory");
    robot.click_near("Go to address or label", "CPU view");
    robot.type_text("RX_BUF");
    robot.key(Key::Enter);
    assert_eq!(first_row(&robot), "5000");

    // 10. Bytes of RAM changed while paused, no messages.
    show_memory(&mut robot, "RX_BUF", "0300");
    let row = memory_row(&robot, "0300");
    robot.click_at(row.word_middle(1));
    robot.type_text("AB");
    robot.key(Key::Enter);
    robot.type_text("CD");
    robot.key(Key::Enter);
    robot.key(Key::Escape);
    assert_eq!(bytes(&robot, "0300")[..2], ["AB", "CD"]);
    robot.click_tab("Messages");
    robot.expect(&["0 messages"]);

    // 11. ROM is grey and cannot be changed.
    show_memory(&mut robot, "$0300", "8400");
    let row = memory_row(&robot, "8400");
    let grey = robot.style_color(StyleColor::TextDisabled);
    assert_eq!(row.words()[1], ("78", grey));
    robot.click_at(row.word_middle(1));
    robot.type_text("11");
    robot.key(Key::Enter);
    assert_eq!(bytes(&robot, "8400")[0], "78");

    // 12. Bank 1 has the marker the program wrote; the CPU view shows bank
    //     0 (changed in step 10).
    robot.click("CPU view");
    robot.click("Bank 1");
    show_memory(&mut robot, "$8400", "0300");
    assert_eq!(bytes(&robot, "0300")[0], "B1");
    robot.click("Bank 1");
    robot.click("CPU view");
    assert_eq!(bytes(&robot, "0300")[0], "AB");

    // 13. A watchpoint on writes to TICKS stops after the write.
    robot.click_tab("Breakpoints");
    robot.click("From");
    robot.type_text("TICKS");
    robot.key(Key::Enter);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(20));
    robot.expect(&["Paused: watchpoint: write $", "to $5000"]);

    // 14. From one write to the next: one tick of the 100 Hz timer.
    robot.click_near("Reset", "Stopwatch");
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(20));
    robot.expect(&["Paused: watchpoint: write $"]);
    let stopwatch = robot.find("Stopwatch").text;
    let cycles: u64 = stopwatch
        .trim_start_matches("Stopwatch")
        .trim_end_matches("Reset")
        .replace(' ', "")
        .parse()
        .unwrap();
    assert_eq!(cycles, 61_250);
    robot.expect(&["10 000.000 µs"]);

    // 15. The stack: `S>` at S, the bytes pushed (above it) white, the
    //     others grey.
    let s = robot.find("S = $").text;
    let s = u8::from_str_radix(&s["S = $".len()..], 16).unwrap();
    robot.expect(&[&format!("S> $01{s:02X}")]);
    let white = robot.style_color(StyleColor::Text);
    for address in s.saturating_sub(3)..=0xFF {
        let row = robot
            .find_all(&format!("$01{address:02X}  "))
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no row $01{address:02X}"));
        let color = row.colors[row.text.find('$').unwrap()];
        let expected = if address > s { white } else { grey };
        assert_eq!(color, expected, "$01{address:02X}");
    }

    // 16. The wheel scrolls the disassembly away from the PC and it stays
    //     there, Follow PC still on (plan step 50); a step brings it back.
    let line = disassembly_line(&robot, &pc_line(&robot)).middle();
    robot.scroll_at(line, -20.0);
    let pc_shown = |robot: &Robot| {
        robot
            .find_all("> ")
            .iter()
            .any(|text| text.text.starts_with("> "))
    };
    assert!(!pc_shown(&robot));
    robot.frames(2);
    assert!(!pc_shown(&robot), "paused: the view stays");
    assert!(robot.ticked("Follow PC"));
    robot.key(Key::F11);
    robot.move_to([20.0, 400.0]);
    robot.frames(2);
    pc_line(&robot);

    // 17. Labels by a part of their name.
    let field = robot
        .find_line(&["irq", "Follow PC"])
        .expect("the Go to field")[0]
        .middle();
    robot.click_at(field);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("ac");
    let list = |robot: &Robot| {
        robot
            .find_all("$85")
            .into_iter()
            .filter(|text| text.text == "acia_write  $851F" || text.text == "@acia  $853F")
            .count()
    };
    assert_eq!(list(&robot), 2, "{}", robot.screen());

    // 18. A click on one goes there and closes the list.
    let entry = robot.find_exact("acia_write  $851F").middle();
    robot.click_at(entry);
    disassembly_line(&robot, "851F");
    assert_eq!(list(&robot), 0);

    // 19. One character finds only a label of that name: no list.
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("c");
    assert_eq!(list(&robot), 0);
    robot.key(Key::Escape);

    // 20. A breakpoint by a part of a label, Down and Enter.
    robot.click_tab("Breakpoints");
    let field = |robot: &Robot| {
        robot
            .find_line(&["Address or label", "any bank", "Add"])
            .expect("the field of a breakpoint")[0]
            .middle()
    };
    let at = field(&robot);
    robot.click_at(at);
    robot.type_text("IR");
    robot.key(Key::DownArrow);
    robot.key(Key::Enter);
    assert!(
        robot.shows_line(&["irq", "any", "$852D", "Delete"]),
        "{}",
        robot.screen()
    );

    // 20a. A click on a label of the list, Enter.
    let at = field(&robot);
    robot.click_at(at);
    robot.type_text("ma");
    let entry = robot.find_exact("main  $84FE").middle();
    robot.click_at(entry);
    robot.key(Key::Enter);
    assert!(robot.shows_line(&["main", "any", "$84FE", "Delete"]));

    // 21. The case of a label does not matter.
    show_memory(&mut robot, "$0300", "");
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("rx_buf");
    robot.key(Key::Enter);
    assert_eq!(first_row(&robot), "5000");
}

/// Makes the memory panel show `address` (e.g. `0300`; empty: only clicks
/// the field); its *Go to* field shows `field` now. (The texts of the panel
/// are those nearest to its tab.)
fn show_memory(robot: &mut Robot, field: &str, address: &str) {
    robot.click_near(field, "Memory");
    if address.is_empty() {
        return;
    }
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(&format!("${address}"));
    robot.key(Key::Enter);
}

/// The row of the memory panel at `address`.
fn memory_row(robot: &Robot, address: &str) -> Text {
    robot.find_near(&format!("{address} "), "Memory")
}

/// The bytes of the row of the memory panel at `address`.
fn bytes(robot: &Robot, address: &str) -> Vec<String> {
    memory_row(robot, address)
        .words()
        .into_iter()
        .skip(1)
        .take(16)
        .map(|(word, _)| word.to_string())
        .collect()
}

/// The address of the first row of the memory panel.
fn first_row(robot: &Robot) -> String {
    let view = robot.find_exact("Memory");
    let mut rows: Vec<Text> = robot
        .find_all("")
        .into_iter()
        .filter(|text| {
            text.min[1] > view.max[1]
                && (text.min[0] - view.min[0]).abs() < 400.0
                && text.min[0] > view.min[0] - 300.0
                && text.words().len() > 16
        })
        .collect();
    rows.sort_by(|a, b| a.min[1].total_cmp(&b.min[1]));
    rows.first()
        .map(|row| row.words()[0].0.to_string())
        .unwrap_or_else(|| panic!("no rows of memory; the frame:{}", robot.screen()))
}
