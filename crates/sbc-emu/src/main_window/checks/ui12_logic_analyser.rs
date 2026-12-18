//! Manual check UI-12: the logic analyser. The main window is made large
//! instead of dragging the analyser out (step 2); steps 11 and 12 (GTKWave,
//! PulseView) and 15 (the speed, on a real computer) are left to a person.

use std::time::Duration;

use dear_imgui_rs::Key;

use super::enlarge_bottom;
use crate::analyzer_window::NAME_WIDTH;
use crate::main_window::robot::{Robot, emu_data, rgba};
use crate::test_support::TempDir;
use crate::theme::palette;

/// A rectangle a little larger than `min`-`max`.
fn around(min: [f32; 2], max: [f32; 2], size: f32) -> [f32; 4] {
    [min[0] - size, min[1] - size, max[0] + size, max[1] + size]
}

/// The waveforms of the lane whose name and device are `name` (e.g.
/// `IRQ VIA $8000`): left, top, right, bottom.
fn lane(robot: &Robot, name: &str) -> [f32; 4] {
    let text = robot.find(name);
    [
        text.min[0] - 4.0 + NAME_WIDTH,
        text.min[1] - 6.0,
        f32::MAX,
        text.max[1] + 6.0,
    ]
}

/// Where the narrow pulses (bars) and the edges of the lane `rect` are.
fn bars_and_edges(robot: &Robot, rect: [f32; 4]) -> (Vec<f32>, Vec<f32>) {
    (
        robot.vertical_lines(rgba(palette().busy), rect),
        robot.vertical_lines(rgba(palette().wave), rect),
    )
}

/// Where the pulses of the lane `rect` are, from the left: a pulse is a
/// bar, or two edges in neighbouring pixels.
fn pulses(robot: &Robot, rect: [f32; 4]) -> Vec<f32> {
    let (bars, edges) = bars_and_edges(robot, rect);
    let mut pulses: Vec<f32> = bars.iter().chain(&edges).copied().collect();
    pulses.sort_by(f32::total_cmp);
    pulses.dedup_by(|a, b| (*a - *b).abs() <= 2.0);
    pulses
}

/// Zooms in with the mouse wheel on the pulse of the lane `rect` at `x`
/// until its two edges are at least `width` pixels apart; their places.
fn zoom_on_pulse(robot: &mut Robot, rect: [f32; 4], mut x: f32, width: f32) -> [f32; 2] {
    let y = (rect[1] + rect[3]) / 2.0;
    for _ in 0..12 {
        robot.scroll_at([x, y], 5.0);
        let (bars, edges) = bars_and_edges(robot, rect);
        if let Some(pair) = edges
            .windows(2)
            .find(|pair| pair[0] <= x + width && pair[1] >= x - width && pair[1] - pair[0] >= width)
        {
            return [pair[0], pair[1]];
        }
        x = bars
            .iter()
            .chain(&edges)
            .copied()
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or_else(|| panic!("no pulse near {x}; the frame:{}", robot.screen()));
    }
    panic!(
        "the pulse at {x} is not wider; the frame:{}",
        robot.screen()
    );
}

/// The number after `before` in the text that contains it, e.g. the cycle
/// of `A: cycle 1234`.
fn number_after(robot: &Robot, before: &str) -> i64 {
    let text = robot.find(before).text;
    let rest = &text[text.find(before).unwrap() + before.len()..];
    let sign = rest.starts_with(['-', '+']);
    let digits: String = rest
        .chars()
        .enumerate()
        .take_while(|&(index, char)| char.is_ascii_digit() || (index == 0 && sign))
        .map(|(_, char)| char)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("no number after `{before}` in `{text}`"))
}

#[test]
fn ui12_logic_analyser() {
    let via = "6522 VIA ($8000-$80FF)";
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    robot.click_tab(via);

    // 1. IRQ recorded from the menu of its text: a light blue frame; the
    //    analyser opens with its lane.
    robot.right_click("IRQ: inactive");
    robot.click("Record in analyser");
    robot.click_tab(via);
    let irq = robot.find("IRQ: ");
    assert!(robot.shows_color_in(rgba(palette().recorded), around(irq.min, irq.max, 6.0)));
    robot.click_tab("Logic analyser");
    robot.expect(&["IRQ VIA $8000"]);

    // 2. A large window (instead of a desktop window of its own); the
    //    whole recording: short pulses as bars, about 10 ms apart.
    robot.resize([1400.0, 1400.0]);
    enlarge_bottom(&mut robot, 400.0);
    robot.wait(Duration::from_millis(60));
    robot.key(Key::F6);
    robot.click("Fit");
    let irq_lane = lane(&robot, "IRQ VIA $8000");
    let bars = pulses(&robot, irq_lane);
    assert!(bars.len() >= 3, "{bars:?}");
    let gaps: Vec<f32> = bars.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(
        gaps.iter().all(|gap| (gap - gaps[0]).abs() <= 2.0),
        "{gaps:?}"
    );

    // 3. Zoomed in on one pulse: 19 cycles low, from the device (the CPU
    //    waits after WAI) to the handler reading the timer.
    let [fall, rise] = zoom_on_pulse(&mut robot, irq_lane, bars[bars.len() / 2], 30.0);
    let y = (irq_lane[1] + irq_lane[3]) / 2.0;
    robot.hover_at([fall, y]);
    // The CPU waits at $84FF, after WAI.
    robot.expect(&[
        "IRQ fell at cycle",
        "by the device, during LDX $5003 at $84FF",
    ]);
    let fell = number_after(&robot, "IRQ fell at cycle ");
    robot.hover_at([rise, y]);
    robot.expect(&["IRQ rose at cycle", "by the program: LDA $8004 at $8534"]);
    let rose = number_after(&robot, "IRQ rose at cycle ");
    assert_eq!(rose - fell, 19);

    // 4. Cursors A and B at two pulses next to each other: 10 ms apart, as
    //    exactly as a pixel of the whole recording shows.
    robot.click("Fit");
    let bars = pulses(&robot, irq_lane);
    robot.click_at([bars[1], y]);
    robot.click_holding(&[Key::ModShift], [bars[2], y]);
    // As exactly as a pixel of the whole recording (some thousand cycles).
    let span = number_after(&robot, "B - A: ");
    assert!((span - 61_250).abs() < 3_000, "{span}");
    let text = robot.find("B - A: ").text;
    let ms: f32 = text[text.find("cycles (+").unwrap() + "cycles (+".len()..]
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!((ms - 10.0).abs() < 0.5, "{text}");

    // 5. The lane selected, Edge > moves cursor A to its next changes: a
    //    pulse is 19 cycles, the timer ticks every 61 250 cycles.
    robot.click("IRQ VIA $8000");
    let mut cursors = Vec::new();
    for _ in 0..3 {
        robot.click("Edge >");
        cursors.push(number_after(&robot, "A: cycle "));
    }
    let mut gaps = [cursors[1] - cursors[0], cursors[2] - cursors[1]];
    gaps.sort_unstable();
    assert_eq!(gaps, [19, 61_250 - 19], "{cursors:?}");

    // 6. Port B as a bus: PB0 clicked to 0 in the VIA window (light blue
    //    rings: recorded) shows as $FF, then $FE, changed from outside.
    robot.click("Channels");
    robot.pick(
        "PA (bus of 8 pins)",
        "PB (bus of 8 pins) - 6522 VIA ($8000-$80FF)",
    );
    robot.click("Add");
    robot.click("Channels");
    robot.key(Key::F5);
    robot.click_tab(via);
    for bit in 0..8 {
        let dot = robot.dot_place(&format!("PB{bit}"));
        let ring = around(dot, dot, 14.0);
        assert!(
            robot.shows_color_in(rgba(palette().recorded), ring),
            "PB{bit}"
        );
    }
    robot.click_dot("PB0");
    robot.key(Key::F6);
    robot.click_tab("Logic analyser");
    robot.click("Fit");
    let pb = lane(&robot, "PB VIA $8000");
    let shown: Vec<String> = robot
        .find_all("$F")
        .iter()
        .filter(|text| text.min[1] > pb[1] && text.max[1] < pb[3])
        .map(|text| text.text.clone())
        .collect();
    assert_eq!(shown, ["$FF", "$FE"]);
    robot.click("PB VIA $8000");
    robot.click("Edge >");
    let cursor = robot.find_exact("A").min[0] - 2.0;
    robot.hover_at([cursor, (pb[1] + pb[3]) / 2.0]);
    robot.expect(&["PB0 fell at cycle", "from outside"]);

    // 7. The registers of the VIA: zoomed in on the end of a pulse, the
    //    handler reads IFR (register D) and the timer (register 4).
    robot.click("Channels");
    robot.expect(&["6522 VIA ($8000-$80FF)"]);
    robot.click("Add registers");
    robot.click("Channels");
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(60));
    robot.key(Key::F6);
    robot.click("Fit");
    let irq_lane = lane(&robot, "IRQ VIA $8000");
    let bars = pulses(&robot, irq_lane);
    let [_, rise] = zoom_on_pulse(&mut robot, irq_lane, bars[bars.len() - 2], 30.0);
    robot.scroll_at([rise, y], 10.0);
    let registers = lane(&robot, "Registers VIA");
    // The marks, not the tooltip over them.
    let marks: Vec<String> = robot
        .find_all("=")
        .iter()
        .filter(|text| text.min[1] > registers[1] && text.max[1] < registers[3])
        .filter(|text| !text.text.contains(' '))
        .map(|text| text.text.clone())
        .collect();
    assert!(
        marks.len() == 2 && marks[0] == "RD=C0" && marks[1].starts_with("R4="),
        "{marks:?}"
    );

    // 8. A trigger on the falling edge of IRQ: the capture ends 2 ms after
    //    it and stops the program.
    robot.click("Trigger");
    robot.click("Pins");
    robot.pick("(no edge)", "IRQ - VIA $8000");
    robot.pick("rising", "falling");
    let after = robot
        .find_line(&["Record after the trigger", "1000", "cycles"])
        .expect("the fields of the time after the trigger");
    robot.click_at(after[1].middle());
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("2");
    robot.pick_at(after[2].middle(), "ms");
    // On from the start.
    assert!(robot.ticked("Stop the program then"));
    robot.click("Arm");
    robot.expect(&["Armed: waiting for the trigger"]);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(30));
    assert!(!robot.session().is_running());
    let trigger = number_after(&robot, "Complete: trigger at cycle ");
    robot.expect(&[&format!(
        "Paused: the logic analyser's capture is complete (trigger at cycle {trigger})"
    )]);
    let start = number_after(&robot, "entries, cycles ");
    let end = number_after(&robot, &format!("entries, cycles {start}-"));
    assert_eq!(end - trigger, 12_250, "2 ms at 6.125 MHz");
    // The red line T at the falling edge.
    let t = robot.find_exact("T").min[0] - 2.0;
    let irq_lane = lane(&robot, "IRQ VIA $8000");
    robot.hover_at([t, (irq_lane[1] + irq_lane[3]) / 2.0]);
    assert_eq!(number_after(&robot, "IRQ fell at cycle "), trigger);

    // 9. A trigger on the handler reading the timer: complete again, the
    //    trigger is that read.
    robot.click("Register access");
    robot.click("$8001 or a label");
    robot.type_text("$8004");
    robot.pick("write", "read");
    robot.click("Arm");
    robot.expect(&["Armed: waiting for the trigger"]);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(30));
    assert!(!robot.session().is_running());
    let trigger = number_after(&robot, "Complete: trigger at cycle ");
    // Zoomed in at the red line: the read of the timer (the read of IFR is
    // 6 cycles before it).
    let registers = lane(&robot, "Registers VIA");
    let y = (registers[1] + registers[3]) / 2.0;
    let t = robot.find_exact("T").min[0] - 2.0;
    robot.scroll_at([t, y], 15.0);
    let t = robot.find_exact("T").min[0] - 2.0;
    robot.hover_at([t, y]);
    robot.expect(&[
        "Read $",
        &format!("from $8004 (register 4) at cycle {trigger}"),
    ]);

    // 10. Exported to VCD (into a directory of the test, not next to the
    //     configuration): the pins and the trigger.
    let temp = TempDir::new("ui12");
    let file = temp.path().join("ports-analyser.vcd");
    robot.click("Export VCD...");
    let label = robot.find_exact("File:");
    robot.click_at([label.min[0] + 100.0, label.max[1] + 10.0]);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(&file.display().to_string());
    robot.click("Save");
    robot.expect(&["Exported ", &format!("entries to {}", file.display())]);
    let vcd = std::fs::read_to_string(&file).unwrap();
    for signal in ["IRQ", "PB0", "PB7", "trigger"] {
        assert!(vcd.contains(&format!(" {signal} $end")), "{signal}: {vcd}");
    }

    // 13. Started again: the lanes and the trigger as set.
    let mut robot = robot.restart();
    robot.expect(&["IRQ VIA $8000", "PB VIA $8000", "Registers VIA"]);
    robot.click("Trigger");
    assert!(robot.shows_line(&["Address", "$8004", "read"]));
    assert!(robot.shows_line(&["Record after the trigger", "2", "ms"]));
    robot.click("Trigger");

    // 14. The lane PB removed: the VIA window no longer marks its pins.
    robot.right_click("PB VIA $8000");
    robot.click("Remove");
    robot.expect_not(&["PB VIA $8000"]);
    robot.click_tab(via);
    let recorded = |robot: &Robot, pin: &str| {
        let dot = robot.dot_place(pin);
        robot.shows_color_in(rgba(palette().recorded), around(dot, dot, 14.0))
    };
    assert!(!recorded(&robot, "PA0"));
    for bit in 0..8 {
        assert!(!recorded(&robot, &format!("PB{bit}")), "PB{bit}");
    }
    let irq = robot.find("IRQ: ");
    assert!(robot.shows_color_in(rgba(palette().recorded), around(irq.min, irq.max, 6.0)));
}
