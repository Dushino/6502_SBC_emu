//! Manual check UI-16: the 6530 RRIOT and `MIRROR`.

use std::time::Duration;

use dear_imgui_rs::Key;
use sbc_core::config::{DiskFiles, StartupOptions};
use sbc_core::serial::NoSerialPorts;

use crate::analyzer_window::NAME_WIDTH;
use crate::main_window::robot::{Dot, Robot, emu_data, rgba};
use crate::theme::palette;

#[test]
fn ui16_rriot() {
    let config = emu_data("riot/riot.cfg");

    // 1. `--check`: the parts of the chip and the mirror.
    let options = StartupOptions {
        config: config.clone(),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let summary = crate::cli::check(&options, &DiskFiles, &NoSerialPorts).stdout;
    for line in [
        "$1740-$177F  6530 RRIOT A: ports and timer, PB6 chip select, PB7 to IRQ",
        "$17C0-$17FF  6530 RRIOT A: RAM, 64 bytes",
        "$1C00-$1FFF  6530 RRIOT A: ROM riot.bin",
        "$2000-$FFFF  MIRROR of $0000-$1FFF",
        "Reset vector:  $1C00",
    ] {
        assert!(summary.contains(line), "{line}: {summary}");
    }

    // 2. Port A counts up 4 times a second, port B inputs at 1, the timer
    //    counts down.
    let mut robot = Robot::start(&config);
    let riot = "6530 RRIOT A ($1740-$177F)";
    robot.click_tab(riot);
    robot.wait(Duration::from_millis(300));
    let port_a = |robot: &Robot| number_after(robot, "Port A (PA7 - PA0) $", 16);
    let count = port_a(&robot);
    for bit in 0..8 {
        assert_eq!(robot.above(&format!("PA{bit}")).text, "Out");
        assert_eq!(robot.above(&format!("PB{bit}")).text, "In");
        assert_eq!(robot.dot(&format!("PB{bit}")), Dot::HighInput, "PB{bit}");
    }
    robot.expect(&[
        "Port B (PB7 - PB0) $FF",
        "Interrupt flag clear, enabled; PB7 wired to IRQ",
        "divide by 1024",
    ]);
    let timer = |robot: &Robot| number_after(robot, "Timer: count $", 16);
    let before = timer(&robot);
    robot.wait(Duration::from_millis(20));
    let after = timer(&robot);
    assert!(after < before, "{before} {after}");
    robot.wait(Duration::from_millis(250));
    assert_eq!(port_a(&robot), (count + 1) % 256);

    // 3. PB6 is a chip select: driven by the address decoder.
    robot.hover_dot("PB6");
    robot.expect(&["PB6: input, 1; driven by the address decoder (a chip select of the 6530)"]);
    robot.click_dot("PB6");
    assert_eq!(robot.dot("PB6"), Dot::HighInput);

    // 4. PB0 to 0 and back.
    robot.click_dot("PB0");
    robot.expect(&["Port B (PB7 - PB0) $FE"]);
    robot.click_dot("PB0");
    robot.expect(&["Port B (PB7 - PB0) $FF"]);

    // 5. PB7 recorded: short low pulses four times a second. (*Arm* needs a
    //    trigger; without one the analyser records all the time.)
    robot.right_click_dot("PB7");
    robot.click("Record in analyser");
    robot.click_tab("Logic analyser");
    assert!(robot.greyed("Arm"));
    robot.wait(Duration::from_millis(1100));
    robot.click("Fit");
    let name = robot.find("PB7 A $1740");
    let lane = [
        name.min[0] - 4.0 + NAME_WIDTH,
        name.min[1] - 6.0,
        f32::MAX,
        name.max[1] + 6.0,
    ];
    let pulses = robot.vertical_lines(rgba(palette().busy), lane);
    assert!((4..=5).contains(&pulses.len()), "{pulses:?}");
    let gaps: Vec<f32> = pulses.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(
        gaps.iter().all(|gap| (gap - gaps[0]).abs() <= 2.0),
        "{gaps:?}"
    );

    // 6. The count is in the RAM of the chip.
    robot.key(Key::F6);
    robot.click_tab(riot);
    let count = port_a(&robot);
    robot.click("Memory");
    show_memory(&mut robot, "Go to address or label", "17C0");
    assert_eq!(memory_row(&robot, "17C0")[0], format!("{count:02X}"));

    // 7. The vectors through the mirror.
    show_memory(&mut robot, "$17C0", "1FF0");
    let vectors = memory_row(&robot, "1FF0")[10..].to_vec();
    assert_eq!(vectors.len(), 6);
    show_memory(&mut robot, "$1FF0", "FFF0");
    assert_eq!(memory_row(&robot, "FFF0")[10..], vectors);

    // 8. Written through the mirror: in the RAM of the chip.
    show_memory(&mut robot, "$FFF0", "37C0");
    let row = robot.find_near("37C0 ", "Memory");
    robot.click_at(row.word_middle(1));
    robot.type_text("55");
    robot.key(Key::Enter);
    robot.key(Key::Escape);
    show_memory(&mut robot, "$37C0", "17C0");
    assert_eq!(memory_row(&robot, "17C0")[0], "55");

    // 9. Reset: port A inputs, then outputs counting from 0.
    robot.click_toolbar("Reset");
    robot.click_tab(riot);
    for bit in 0..8 {
        assert_eq!(robot.above(&format!("PA{bit}")).text, "In");
    }
    robot.key(Key::F5);
    robot.frames(3);
    assert_eq!(robot.above("PA0").text, "Out");
    assert_eq!(port_a(&robot), 0);
    robot.wait(Duration::from_millis(260));
    assert_eq!(port_a(&robot), 1);
}

/// The number in base `radix` after `before` in the text that contains it.
fn number_after(robot: &Robot, before: &str, radix: u32) -> u32 {
    let text = robot.find(before).text;
    let rest = &text[text.find(before).unwrap() + before.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
    u32::from_str_radix(&digits, radix).unwrap_or_else(|_| panic!("no number in `{text}`"))
}

/// Makes the memory panel show `address` (e.g. `17C0`); its *Go to* field
/// shows `field` now. (Without `MBANK` the panel has no view to choose: its
/// tab is the text nearest to its field and rows.)
fn show_memory(robot: &mut Robot, field: &str, address: &str) {
    robot.click_near(field, "Memory");
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(&format!("${address}"));
    robot.key(Key::Enter);
}

/// The bytes of the row of the memory panel at `address`.
fn memory_row(robot: &Robot, address: &str) -> Vec<String> {
    robot
        .find_near(&format!("{address} "), "Memory")
        .words()
        .into_iter()
        .skip(1)
        .take(16)
        .map(|(word, _)| word.to_string())
        .collect()
}
