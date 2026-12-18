//! Manual check UI-13: the pattern generator, its table and its files.

use std::time::Duration;

use dear_imgui_rs::{Key, MouseButton};

use super::{enlarge_bottom, ports_copy};
use crate::main_window::robot::{Dot, Robot, Text, emu_data, rgba};
use crate::test_support::TempDir;

/// The colour of a mistake in the window.
const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];

/// The number of line `line` in the first column of the table (left, under
/// *+ Line*), if shown; `>` marks a line the generator is at.
fn number(robot: &Robot, line: usize) -> Option<Text> {
    let column = robot.find_exact("+ Line").min[0];
    robot.find_all(&line.to_string()).into_iter().find(|text| {
        (text.text == line.to_string() || text.text == format!(">{line}"))
            && (text.min[0] - column).abs() < 30.0
    })
}

/// The texts of row `line` of the table, from its number on.
fn row(robot: &Robot, line: usize) -> Vec<Text> {
    let number = number(robot, line)
        .unwrap_or_else(|| panic!("no line {line}; the frame:{}", robot.screen()));
    let mut texts: Vec<Text> = robot
        .find_all("")
        .into_iter()
        .filter(|text| (text.min[1] - number.min[1]).abs() <= 4.0 && text.min[0] >= number.min[0])
        .collect();
    texts.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    texts
}

/// Where the cell `cell` (counted from the number, 0) of row `line` is.
fn cell(robot: &Robot, line: usize, cell: usize) -> [f32; 2] {
    row(robot, line)[cell].middle()
}

/// Edits the text cell `index` of row `line`: types `text` and Enter.
fn edit(robot: &mut Robot, line: usize, index: usize, text: &str) {
    let at = cell(robot, line, index);
    robot.click_at(at);
    if text.is_empty() {
        robot.key(Key::Backspace);
    } else {
        robot.type_text(text);
    }
    robot.key(Key::Enter);
}

/// Adds a line at the end and makes it a `kind` command.
fn add_line(robot: &mut Robot, kind: &str) {
    robot.click("+ Line");
    let line = last_line(robot);
    let at = cell(robot, line, 1);
    robot.pick_at(at, kind);
}

/// The number of the last line of the table.
fn last_line(robot: &Robot) -> usize {
    (1..100)
        .take_while(|&line| number(robot, line).is_some())
        .last()
        .unwrap_or(0)
}

/// The texts of row `line` as strings.
fn row_texts(robot: &Robot, line: usize) -> Vec<String> {
    row(robot, line).into_iter().map(|text| text.text).collect()
}

#[test]
fn ui13_pattern_generator() {
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    enlarge_bottom(&mut robot, 150.0);

    // 1. A new file: a comment and the first device.
    robot.click("View");
    robot.click("Pattern generator");
    robot.click("New");
    let via = "6522 VIA ($8000-$80FF)";
    robot.expect(&["/tests/data/ports/new.stim"]);
    assert_eq!(row_texts(&robot, 2)[..3], ["2", "$device", via]);

    // 2. PA = $41.
    add_line(&mut robot, "set");
    edit(&mut robot, 3, 4, "$41");
    assert_eq!(
        row_texts(&robot, 3),
        ["3", "set", "PA", "=", "$41", "VIA $8000"]
    );

    // 3. A delay and PA = $00 (200 ms instead of 20 ms: the robot looks at
    //    the machine once a frame, and a click takes five frames).
    add_line(&mut robot, "# delay");
    edit(&mut robot, 4, 2, "200");
    let unit = cell(&robot, 4, 3);
    robot.pick_at(unit, "ms");
    assert_eq!(row_texts(&robot, 4), ["4", "# delay", "200", "ms"]);
    add_line(&mut robot, "set");
    assert_eq!(
        row_texts(&robot, 5),
        ["5", "set", "PA", "=", "$00", "VIA $8000"]
    );

    // 4. Started: port A of the VIA is $41, after the delay $00; then the
    //    file has ended.
    robot.click("Start");
    // The delay waits before the line after it.
    robot.expect(&["Running", "new.stim, line 5: waiting until cycle"]);
    robot.click_tab(via);
    robot.expect(&["Port A (PA7 - PA0) $41"]);
    robot.wait(Duration::from_millis(250));
    robot.expect(&["Port A (PA7 - PA0) $00"]);
    robot.click_tab("Pattern generator");
    robot.expect(&["Stopped (or the file ended)"]);

    // 5. A wrong value: the message, the field stays; Escape keeps the old
    //    value.
    edit(&mut robot, 3, 4, "x");
    robot.expect(&["line 3: ", "is not a number"]);
    let message = robot.find("is not a number");
    assert_eq!(message.colors[0], rgba(ERROR_COLOR));
    robot.key(Key::Escape);
    assert_eq!(row_texts(&robot, 3)[4], "$41");

    // 6. A loop for ever: on every falling edge of IRQ, CA1 changes.
    add_line(&mut robot, "$repeat");
    edit(&mut robot, 6, 2, "");
    assert_eq!(row_texts(&robot, 6), ["6", "$repeat", "for ever"]);
    add_line(&mut robot, "$wait");
    let pin = cell(&robot, 7, 2);
    robot.pick_at(pin, "IRQ");
    assert_eq!(
        row_texts(&robot, 7),
        ["7", "$wait", "IRQ", "fall", "VIA $8000"]
    );
    add_line(&mut robot, "set");
    let target = cell(&robot, 8, 2);
    robot.pick_at(target, "CA1");
    let operator = cell(&robot, 8, 3);
    robot.pick_at(operator, "^=");
    edit(&mut robot, 8, 4, "1");
    assert_eq!(
        row_texts(&robot, 8),
        ["8", "set", "CA1", "^=", "1", "VIA $8000"]
    );
    add_line(&mut robot, "$endrep");
    robot.click("Start");
    // After the delay of line 5.
    robot.wait(Duration::from_millis(250));
    robot.expect(&["new.stim, line 7: waiting for IRQ fall"]);
    assert_eq!(row_texts(&robot, 7)[0], ">7");
    robot.click_tab(via);
    let mut levels = Vec::new();
    for _ in 0..6 {
        robot.frame();
        levels.push(robot.dot("CA1"));
    }
    assert!(
        levels.contains(&Dot::Low) && levels.contains(&Dot::HighInput),
        "{levels:?}"
    );
    robot.hover_dot("CA1");
    robot.expect(&["driven by the pattern generator (new.stim)"]);

    // 7. The generator drives CA1: a click changes nothing (paused, so that
    //    CA1 stays).
    robot.key(Key::F6);
    let level = robot.dot("CA1");
    robot.click_dot("CA1");
    assert_eq!(robot.dot("CA1"), level);
    robot.key(Key::F5);

    // 8. Bit D0 of PORT_IN set before the loop: its switch waits. (The
    //    loop needs `$device $8000` again: `$device` holds for all the
    //    lines after it; without it the start names `IRQ` and `CA1` as no
    //    pins of PORT_IN.)
    robot.click_tab("Pattern generator");
    for action in [
        "Insert a line above",
        "Insert a line below",
        "Insert a line below",
    ] {
        let number = cell(&robot, 6, 0);
        robot.click_with(MouseButton::Right, number);
        robot.click(action);
    }
    let kind = cell(&robot, 6, 1);
    robot.pick_at(kind, "$device");
    let device = cell(&robot, 6, 2);
    robot.pick_at(device, "PORT_IN ($8300-$8300)");
    let kind = cell(&robot, 7, 1);
    robot.pick_at(kind, "set");
    let target = cell(&robot, 7, 2);
    robot.pick_at(target, "D0");
    edit(&mut robot, 7, 4, "1");
    let kind = cell(&robot, 8, 1);
    robot.pick_at(kind, "$device");
    let device = cell(&robot, 8, 2);
    robot.pick_at(device, via);
    assert_eq!(
        row_texts(&robot, 6)[..3],
        ["6", "$device", "PORT_IN ($8300-$8300)"]
    );
    assert_eq!(
        row_texts(&robot, 7),
        ["7", "set", "D0", "=", "1", "PORT_IN $8300"]
    );
    assert_eq!(row_texts(&robot, 8)[..3], ["8", "$device", via]);
    robot.click("Restart");
    robot.wait(Duration::from_millis(250));
    robot.expect(&["new.stim, line 10: waiting for IRQ fall"]);
    let port = "PORT_IN ($8300-$8300)";
    robot.click_tab(port);
    // The level under the switch (the switch shows where it is put).
    let level = |robot: &Robot| robot.below("D0")[1].text.clone();
    assert_eq!(level(&robot), "1");
    let switch = robot.switch_place("D0");
    robot.click_at(switch);
    assert!(robot.switch("D0"));
    assert_eq!(level(&robot), "1");
    robot.hover_at(switch);
    robot.expect(&["Driven by the pattern generator (new.stim): the switch waits"]);
    robot.click_at(switch);
    assert_eq!(level(&robot), "1");

    // 9. Stopped: the switch and CA1 work again.
    robot.click_tab("Pattern generator");
    robot.click("Stop");
    robot.click_tab(port);
    assert_eq!(level(&robot), "0");
    robot.click_at(switch);
    assert_eq!(level(&robot), "1");
    robot.click_tab(via);
    robot.key(Key::F6);
    let level = robot.dot("CA1");
    robot.click_dot("CA1");
    assert_ne!(robot.dot("CA1"), level);
    robot.key(Key::F5);

    // 10. Saved as a file of its own (in a directory of the test): the text
    //     of the table.
    let temp = TempDir::new("ui13");
    let file = temp.path().join("try.stim");
    robot.click_tab("Pattern generator");
    robot.click("Save as...");
    let label = robot.find("Save the table as:");
    robot.click_at([label.min[0] + 100.0, label.max[1] + 10.0]);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(&file.display().to_string());
    robot.key(Key::Enter);
    robot.expect(&[&format!("Saved {}", file.display())]);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "// Stimuli for sbc-emu, see docs/stimuli.md\n\
         $device $8000          // 6522 VIA ($8000-$80FF)\n\
         PA = $41\n\
         #200ms\n\
         PA = 0\n\
         $device $8300\n\
         D0 = 1\n\
         $device $8000\n\
         $repeat\n  $wait IRQ fall\n  CA1 ^= 1\n$endrep\n"
    );

    // 11. A line the format cannot read, added in an editor: red as
    //     written, its tooltip says why; corrected in the table.
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("PA0 = x\n");
    std::fs::write(&file, text).unwrap();
    robot.click("Reload");
    let rows = robot.find_exact("+ Line").min[1] - 60.0;
    robot.scroll_at([600.0, rows], -10.0);
    let wrong = row(&robot, 13);
    assert_eq!(wrong[1].text, "PA0 = x");
    assert_eq!(wrong[0].colors[0], rgba(ERROR_COLOR));
    assert_eq!(wrong[1].colors[0], rgba(ERROR_COLOR));
    robot.hover_at(wrong[1].middle());
    robot.expect(&["`x` is not a number"]);
    edit(&mut robot, 13, 1, "PA0 = 2");
    let corrected = row(&robot, 13);
    let texts: Vec<&str> = corrected.iter().map(|text| text.text.as_str()).collect();
    assert_eq!(texts, ["13", "set", "PA0", "=", "2", "VIA $8000"]);
    assert_ne!(corrected[0].colors[0], rgba(ERROR_COLOR));

    // 12. The machine's check at the start: a pin takes 0 or 1.
    robot.click("Start");
    robot.expect(&[
        "Not started: correct the mistakes",
        "try.stim, line 13: `PA0` is a pin: 0 or 1",
    ]);

    // 13. The line deleted, saved; a configuration with `STIMULI` starts
    //     the file with the machine.
    robot.scroll_at([600.0, rows], -10.0);
    let number = cell(&robot, 13, 0);
    robot.click_with(MouseButton::Right, number);
    robot.click("Delete");
    robot.click("Save");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("PA0"));
    drop(robot);
    let config = ports_copy(&temp, "stimuli.cfg", "STIMULI try.stim");
    let mut robot = Robot::start(&config);
    robot.click_tab("Pattern generator");
    robot.expect(&["Running", &format!("File {}", file.display())]);
    robot.wait(Duration::from_millis(300));
    robot.expect(&["try.stim, line 10: waiting for IRQ fall"]);

    // 14. A power cycle starts the file again from its first line.
    robot.click("File");
    robot.click("Power cycle");
    robot.expect(&["try.stim, line 5: waiting until cycle"]);
}
