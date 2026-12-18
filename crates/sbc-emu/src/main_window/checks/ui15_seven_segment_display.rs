//! Manual check UI-15: seven-segment displays. Steps 2 and 9 (how the
//! digits and the ghosts look) are left to a person.

use std::time::Duration;

use dear_imgui_rs::Key;
use sbc_core::config::{DiskFiles, StartupOptions};
use sbc_core::serial::NoSerialPorts;

use super::enlarge_bottom;
use crate::main_window::robot::{Robot, Text, emu_data};

/// The codes under the digits of the display shown (*Show codes*), left
/// to right.
fn codes(robot: &Robot) -> Vec<Text> {
    let mut codes: Vec<Text> = robot
        .find_all("")
        .into_iter()
        .filter(|text| (text.text.len() == 3 && text.text.starts_with('$')) || text.text == "--")
        .collect();
    codes.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    codes
}

#[test]
fn ui15_seven_segment_display() {
    let config = emu_data("display/display.cfg");

    // 1. `--check` describes both displays.
    let options = StartupOptions {
        config: config.clone(),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let summary = crate::cli::check(&options, &DiskFiles, &NoSerialPorts).stdout;
    let displays: Vec<&str> = summary
        .lines()
        .filter_map(|line| line.strip_prefix("Display:"))
        .map(str::trim)
        .collect();
    assert_eq!(displays.len(), 2, "{summary}");
    assert!(
        displays[0].starts_with(
            "8 digits, 8 segments: digit d is selected while PB0, PB1, PB2 of \
             6522 VIA ($8000-$80FF) (bit 0 first) hold 0 + d;"
        ),
        "{summary}"
    );
    assert!(
        displays[1].starts_with("1 digit, 8 segments: the one digit is always selected;"),
        "{summary}"
    );

    // 3. The codes of `6502 -SbC.`.
    let mut robot = Robot::start(&config);
    enlarge_bottom(&mut robot, 150.0);
    let first = "Display 1 (6522 VIA ($8000-$80FF))";
    robot.click_tab(first);
    robot.click("Show codes");
    robot.wait(Duration::from_millis(50));
    let shown: Vec<String> = codes(&robot).into_iter().map(|code| code.text).collect();
    assert_eq!(
        shown,
        ["$7D", "$6D", "$3F", "$5B", "$40", "$6D", "$7C", "$B9"]
    );

    // 4. The tooltip of the `2`: selected an eighth of the time.
    hover_digit(&mut robot, 3);
    robot.expect(&[
        "Digit 3: selected by decoder output 3 of PB0, PB1, PB2",
        "Code $5B: a b d e g",
    ]);
    let share = selected(&robot);
    assert!((11.0..14.0).contains(&share), "{share}");

    // 5. Scale 4: the digits twice as far apart as at 2.
    let pitch = |robot: &Robot| {
        let codes = codes(robot);
        codes[1].min[0] - codes[0].min[0]
    };
    let at_2 = pitch(&robot);
    let slider = robot.find_exact("Scale").min[0] - 20.0;
    let y = robot.find_exact("Scale").middle()[1];
    robot.scroll_at([slider, y], 2.0);
    let at_4 = pitch(&robot);
    assert!((at_4 - 2.0 * at_2).abs() <= 2.0, "{at_2} {at_4}");

    // 6. Display 2: a green 0, always selected.
    let second = "Display 2 (PORT_OUT ($8301-$8301))";
    robot.click_tab(second);
    robot.click("Show codes");
    assert_eq!(codes(&robot)[0].text, "$3F");
    let green = panel_colors(&robot, 0)
        .into_iter()
        .any(|[r, g, _, a]| a == 255 && g > 200 && r < 120);
    assert!(green);
    hover_digit(&mut robot, 0);
    robot.expect(&["the one digit is always selected", "Selected 100.0 %"]);

    // 7. Switches D0 and D2 on: the second display shows 5.
    let port = "PORT_IN ($8300-$8300)";
    robot.click_tab(port);
    for bit in ["D0", "D2"] {
        let at = robot.switch_place(bit);
        robot.click_at(at);
    }
    robot.click_tab(second);
    assert_eq!(codes(&robot)[0].text, "$6D");

    // 8. D0 off, D2 on: digit 0 is kept four times as long as the others.
    robot.click_tab(port);
    let at = robot.switch_place("D0");
    robot.click_at(at);
    robot.click_tab(first);
    robot.wait(Duration::from_millis(50));
    hover_digit(&mut robot, 0);
    let share = selected(&robot);
    assert!((32.0..40.0).contains(&share), "{share}");
    hover_digit(&mut robot, 3);
    let share = selected(&robot);
    assert!((7.0..11.0).contains(&share), "{share}");

    // 10. D2 off, D0 on: slow scanning, one or two digits lit at a time,
    //     from left to right.
    robot.click_tab(port);
    for bit in ["D2", "D0"] {
        let at = robot.switch_place(bit);
        robot.click_at(at);
    }
    robot.click_tab(first);
    robot.move_to([10.0, 10.0]);
    let mut seen = Vec::new();
    for _ in 0..20 {
        robot.frame();
        let lit = lit_digits(&robot);
        assert!((1..=2).contains(&lit.len()), "{lit:?}");
        if seen.last() != Some(&lit[0]) {
            seen.push(lit[0]);
        }
    }
    // (The first lit digit: 7 hides behind 0 when both are lit.)
    assert!(seen.len() >= 4, "{seen:?}");
    assert!(
        seen.windows(2)
            .all(|pair| matches!((pair[1] + 8 - pair[0]) % 8, 1 | 2)),
        "left to right: {seen:?}"
    );

    // 11. Paused, the picture stays.
    robot.key(Key::F6);
    let picture = |robot: &Robot| {
        (0..8)
            .map(|digit| panel_colors(robot, digit))
            .collect::<Vec<_>>()
    };
    let paused = picture(&robot);
    robot.frames(5);
    assert_eq!(picture(&robot), paused);

    // 12. At maximum speed it still changes from frame to frame: the
    //     brightness counts the time of the machine, not frames.
    robot.key(Key::F5);
    robot.pick("1× (real time)", "Maximum speed");
    let mut pictures = Vec::new();
    for _ in 0..5 {
        robot.frame();
        let lit = lit_digits(&robot);
        assert!((1..=2).contains(&lit.len()), "{lit:?}");
        pictures.push(lit);
    }
    assert!(
        pictures.windows(2).any(|pair| pair[0] != pair[1]),
        "{pictures:?}"
    );
    robot.pick("Maximum speed", "1× (real time)");

    // 13. Started again: scale 4 and the codes.
    let mut robot = robot.restart();
    robot.click_tab(first);
    assert!(robot.shows_line(&["4", "Scale", "Show codes"]));
    assert_eq!(codes(&robot).len(), 8);
}

/// Moves the mouse over digit `digit` of the display shown (with its codes)
/// and waits for the tooltip.
fn hover_digit(robot: &mut Robot, digit: usize) {
    let code = &codes(robot)[digit];
    let at = [code.middle()[0], code.min[1] - 10.0];
    robot.hover_at(at);
}

/// The share of time the tooltip shows (`Selected 12.5 % of …`).
fn selected(robot: &Robot) -> f32 {
    let text = robot.find("Selected ").text;
    let share = text["Selected ".len()..].split(' ').next().unwrap_or("");
    share
        .parse()
        .unwrap_or_else(|_| panic!("no share in `{text}`"))
}

/// The colours drawn for digit `digit` (above its code).
fn panel_colors(robot: &Robot, digit: usize) -> Vec<[u8; 4]> {
    let code = &codes(robot)[digit];
    let top = robot.find_exact("Show codes").max[1];
    let half = (code.max[0] - code.min[0]).max(16.0);
    robot.colors_in([
        code.min[0] - half,
        top + 2.0,
        code.max[0] + half,
        code.min[1] - 2.0,
    ])
}

/// The digits of the first (red) display that are lit at all: a segment
/// brighter than an unlit one.
fn lit_digits(robot: &Robot) -> Vec<usize> {
    (0..8)
        .filter(|&digit| {
            panel_colors(robot, digit)
                .into_iter()
                .any(|[r, g, _, a]| a == 255 && r > 80 && g < 60)
        })
        .collect()
}
