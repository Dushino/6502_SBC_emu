//! Manual check UI-14: a keypad matrix on port B of the VIA.

use sbc_core::config::{DiskFiles, StartupOptions};
use sbc_core::serial::NoSerialPorts;

use dear_imgui_rs::{Key, MouseButton};

use super::ports_copy;
use crate::keypad_window::{CAP_COLOR, EXTRA_COLOR, SCANNED_COLOR};
use crate::main_window::robot::{Dot, Robot, Text, rgba};
use crate::test_support::TempDir;
use crate::theme::palette;

/// The keypad of the check.
const KEYPAD: &str = "KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \\
       KEYS \"1 2 3 A\" \"4 5 6 B\" \"7 8 9 C\" \"E 0 F D:Enter\" EXTRA NM:NMI RS:RESET";

#[test]
fn ui14_keypad() {
    let temp = TempDir::new("ui14");
    let config = ports_copy(&temp, "try-keypad.cfg", KEYPAD);

    // 1. `--check` describes the keypad.
    let options = StartupOptions {
        config: config.clone(),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let summary = crate::cli::check(&options, &DiskFiles, &NoSerialPorts).stdout;
    let keypad = summary
        .lines()
        .find(|line| line.starts_with("Keypad:"))
        .unwrap_or_else(|| panic!("{summary}"));
    assert_eq!(
        keypad["Keypad:".len()..].trim(),
        "4x4, 16 keys, 2 extra: a row is active while its pin (PB0, PB1, PB2, PB3) of \
         6522 VIA ($8000-$80FF) is low; a column (PB4, PB5, PB6, PB7 of 6522 VIA ($8000-$80FF)) \
         is low while a pressed key connects it to an active row, otherwise high"
    );

    // 2. The window of the keypad, dragged into the dock on the right so
    //    that the VIA window shows beside it.
    let mut robot = Robot::start(&config);
    let tab = "Keypad 1 (6522 VIA ($8000-$80FF))";
    robot.click_tab(tab);
    let at = robot.find("Keypad 1 (").middle();
    robot.drag(at, [960.0, 300.0]);
    robot.click_tab("6522 VIA ($8000-$80FF)");
    for label in "123A456B789CE0FD".chars() {
        let place = key(&robot, &label.to_string()).middle();
        assert_eq!(robot.color_at(place), Some(rgba(CAP_COLOR)), "{label}");
    }
    for label in ["NM", "RS"] {
        let place = key(&robot, label).middle();
        assert_eq!(robot.color_at(place), Some(rgba(EXTRA_COLOR)), "{label}");
    }
    let rows: Vec<f32> = ["1", "4", "7", "E", "NM"]
        .map(|label| key(&robot, label).min[1])
        .to_vec();
    assert!(rows.windows(2).all(|pair| pair[0] < pair[1]), "{rows:?}");
    robot.expect(&["a row is active while its pin"]);

    // 3. The tooltip of a key.
    let d = key(&robot, "D").middle();
    robot.hover_at(d);
    robot.expect(&[
        "D: row 3 (pin PB3), column 3 (pin PB7)",
        "Keys of the computer: Enter",
    ]);

    // 4. The keypad drives the columns: a click on one changes nothing.
    robot.hover_dot("PB4");
    robot.expect(&["PB4: input, 1; driven by keypad 1"]);
    robot.click_dot("PB4");
    assert_eq!(robot.dot("PB4"), Dot::HighInput);

    // 5. Row 0 selected by hand: its labels blue.
    robot.click_dot("PB0");
    for label in ["1", "2", "3", "A", "4"] {
        let selected = key(&robot, label).colors[0] == rgba(SCANNED_COLOR);
        assert_eq!(selected, label != "4", "{label}");
    }

    // 6. Key 2 held: column 1 low.
    let two = key(&robot, "2").middle();
    robot.move_to(two);
    robot.press(MouseButton::Left);
    robot.frames(3);
    assert_eq!(robot.dot("PB5"), Dot::Low);
    robot.release(MouseButton::Left);
    robot.frames(3);
    assert_eq!(robot.dot("PB5"), Dot::HighInput);

    // 7. Key A locked by a right click: a yellow frame, column 3 low until
    //    the next right click.
    let a = key(&robot, "A");
    robot.click_with(MouseButton::Right, a.middle());
    robot.move_to([700.0, 700.0]);
    let frame = [
        a.min[0] - 14.0,
        a.min[1] - 14.0,
        a.max[0] + 14.0,
        a.max[1] + 14.0,
    ];
    assert!(robot.shows_color_in(rgba(palette().key_locked), frame));
    assert_eq!(robot.dot("PB7"), Dot::Low);
    robot.click_with(MouseButton::Right, a.middle());
    assert!(!robot.shows_color_in(rgba(palette().key_locked), frame));
    assert_eq!(robot.dot("PB7"), Dot::HighInput);

    // 8. Enter is key D (row 3): not selected, nothing; row 3 selected too,
    //    column 3 low while Enter is held.
    let focus = robot.find("a row is active while its pin").middle();
    robot.click_at(focus);
    robot.key_down(Key::Enter);
    robot.frames(3);
    assert_eq!(robot.dot("PB7"), Dot::HighInput);
    robot.key_up(Key::Enter);
    robot.click_dot("PB3");
    robot.click_at(focus);
    robot.key_down(Key::Enter);
    robot.frames(3);
    assert_eq!(robot.dot("PB7"), Dot::Low);
    robot.key_up(Key::Enter);
    robot.frames(3);
    assert_eq!(robot.dot("PB7"), Dot::HighInput);

    // 9. NM, then a step: the NMI handler.
    robot.key(Key::F6);
    robot.click_at(key(&robot, "NM").middle());
    robot.key(Key::F11);
    robot.expect(&["PC $8555"]);

    // 10. RS resets the machine.
    robot.click_at(key(&robot, "RS").middle());
    robot.expect(&["PC $8400"]);

    // 11. Keys 1, 4 and 5 locked, row 0 selected: without GHOSTING only
    //    column 0 is low; with it also column 1 (a phantom key 2 through 5,
    //    row 1 and 4).
    lock_keys(&mut robot);
    assert_eq!(robot.dot("PB4"), Dot::Low);
    assert_eq!(robot.dot("PB5"), Dot::HighInput);
    drop(robot);
    let config = ports_copy(&temp, "ghosting.cfg", &format!("{KEYPAD} GHOSTING"));
    let mut robot = Robot::start(&config);
    robot.click_tab("Keypad 1 (6522 VIA ($8000-$80FF))");
    let at = robot.find("Keypad 1 (").middle();
    robot.drag(at, [960.0, 300.0]);
    robot.click_tab("6522 VIA ($8000-$80FF)");
    robot.click_dot("PB0");
    lock_keys(&mut robot);
    assert_eq!(robot.dot("PB4"), Dot::Low);
    assert_eq!(robot.dot("PB5"), Dot::Low);
}

/// Locks the keys 1, 4 and 5 with right clicks.
fn lock_keys(robot: &mut Robot) {
    for label in ["1", "4", "5"] {
        let at = key(robot, label).middle();
        robot.click_with(MouseButton::Right, at);
    }
}

/// The key `label` of the keypad window (its exact label nearest to `NM`).
fn key(robot: &Robot, label: &str) -> Text {
    let anchor = robot.find_exact("NM").middle();
    let distance = |text: &Text| {
        let at = text.middle();
        (at[0] - anchor[0]).hypot(at[1] - anchor[1])
    };
    robot
        .find_all(label)
        .into_iter()
        .filter(|text| text.text == label)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or_else(|| panic!("no key `{label}`; the frame:{}", robot.screen()))
}
