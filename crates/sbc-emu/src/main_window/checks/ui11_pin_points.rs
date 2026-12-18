//! Manual check UI-11: pin points, set from the device windows and from the
//! breakpoints panel. Its step 13 (the speed with a point set, on a real
//! computer) is left to a person.

use dear_imgui_rs::Key;
use sbc_core::debugger::Edge;

use crate::main_window::robot::{Robot, Text, emu_data, rgba};
use crate::pin_watch::{Watch, marker_color};

/// The colour of the mark of a point that stops the program, and of one
/// that is disabled.
fn mark(enabled: bool) -> [u8; 4] {
    rgba(marker_color(Watch {
        edge: Edge::Any,
        enabled,
    }))
}

/// A rectangle around `at`, `size` pixels each way.
fn around(at: [f32; 2], size: f32) -> [f32; 4] {
    [at[0] - size, at[1] - size, at[0] + size, at[1] + size]
}

/// A rectangle a little larger than the text `text`.
fn around_text(text: &Text) -> [f32; 4] {
    [
        text.min[0] - 6.0,
        text.min[1] - 6.0,
        text.max[0] + 6.0,
        text.max[1] + 6.0,
    ]
}

/// Whether the dot of `pin` has a ring of the colour `color`.
fn ringed(robot: &Robot, pin: &str, color: [u8; 4]) -> bool {
    robot.shows_color_in(color, around(robot.dot_place(pin), 14.0))
}

/// The cycles the stopwatch shows.
fn stopwatch(robot: &Robot) -> u64 {
    let text = robot.find("Stopwatch").text;
    text.trim_start_matches("Stopwatch")
        .trim_end_matches("Reset")
        .replace(' ', "")
        .parse()
        .unwrap_or_else(|_| panic!("`{text}`"))
}

/// Scrolls the breakpoints panel (at the bottom) down to its pins.
fn show_pins(robot: &mut Robot) {
    let tabs = robot.find_exact("Messages").max[1];
    robot.scroll_at([640.0, tabs + 100.0], -20.0);
}

#[test]
fn ui11_pin_points() {
    let via = "6522 VIA ($8000-$80FF)";
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    robot.click_tab(via);

    // 1. The menu of a pin.
    assert!(!ringed(&robot, "PA0", mark(true)));
    robot.right_click_dot("PA0");
    robot.expect(&[
        "Pin PA0",
        "Stop on rising edge",
        "Stop on falling edge",
        "Stop on any change",
    ]);
    assert!(robot.greyed("Do not stop"));

    // 2. A point on falling edges: a red ring, the tooltip says so.
    robot.click("Stop on falling edge");
    robot.hover_dot("PA0");
    assert!(ringed(&robot, "PA0", mark(true)));
    robot.expect(&[
        "PA0: input, 1; click to switch",
        "Stops the program on a falling edge",
    ]);

    // 3. PA0 to 0 while running: the program stops.
    robot.click_dot("PA0");
    assert!(!robot.session().is_running());
    robot.expect(&["Paused: pin PA0 of 6522 VIA ($8000-$80FF) went low (changed from outside)"]);

    // 4. A rising edge does not stop.
    robot.key(Key::F5);
    robot.click_dot("PA0");
    assert!(robot.session().is_running());

    // 5. Changes made while paused do not stop.
    robot.key(Key::F6);
    robot.click_dot("PA0");
    robot.key(Key::F5);
    robot.frames(5);
    assert!(robot.session().is_running());

    // 6. A point on the IRQ output, from the menu of its text: a red frame;
    //    the timer's interrupt stops the program.
    robot.right_click("IRQ: inactive");
    robot.click("Stop on falling edge (becomes active)");
    robot.frames(5);
    assert!(!robot.session().is_running());
    robot.expect(&["Paused: pin IRQ of 6522 VIA ($8000-$80FF) went low (active)"]);
    let irq = robot.find("IRQ: active");
    assert!(robot.shows_color_in(mark(true), around_text(&irq)));

    // 7. The next interrupt comes one tick of the 100 Hz timer later.
    robot.click_near("Reset", "Stopwatch");
    assert_eq!(stopwatch(&robot), 0);
    robot.key(Key::F5);
    robot.frames(5);
    assert!(!robot.session().is_running());
    let cycles = stopwatch(&robot);
    assert!((61_200..=61_300).contains(&cycles), "{cycles}");

    // 8. Both points in the breakpoints panel (scrolled to its pins).
    robot.click_tab("Breakpoints");
    show_pins(&mut robot);
    assert!(robot.shows_line(&[via, "PA0", "falling", "Delete"]));
    assert!(robot.shows_line(&[via, "IRQ", "falling", "Delete"]));

    // 9. The IRQ point off: a grey frame; the program runs.
    let on = robot.find_near("On", "Device").min[0];
    let row = robot.find_line(&[via, "IRQ"]).unwrap()[0].middle()[1];
    robot.click_at([on + 6.0, row]);
    robot.key(Key::F5);
    robot.frames(10);
    assert!(robot.session().is_running());
    robot.click_tab(via);
    let irq = robot.find("IRQ: ");
    assert!(robot.shows_color_in(mark(false), around_text(&irq)));
    assert!(!robot.shows_color_in(mark(true), around_text(&irq)));

    // 10. A point on D0 of PORT_IN from the panel: a red frame around its
    //     switch; switched, it stops the program.
    robot.click_tab("Breakpoints");
    show_pins(&mut robot);
    let device =
        robot
            .find_all(via)
            .iter()
            .map(|text| text.middle())
            .fold(
                [0.0, f32::MAX],
                |top, at| if at[1] < top[1] { at } else { top },
            );
    let port = "PORT_IN ($8300-$8300)";
    robot.pick_at(device, port);
    assert!(robot.shows_line(&[port, "D0"]));
    robot.pick("rising", "any change");
    robot.click_near("Add", "any change");
    show_pins(&mut robot);
    assert!(robot.shows_line(&[port, "D0", "any change", "Delete"]));
    robot.click_tab(port);
    let switch = robot.switch_place("D0");
    assert!(robot.shows_color_in(mark(true), around(switch, 24.0)));
    robot.click_at(switch);
    assert!(!robot.session().is_running());
    robot.expect(&["Paused: pin D0 of PORT_IN ($8300-$8300) went high (changed from outside)"]);

    // 11. A power cycle keeps the points.
    robot.click("Machine");
    robot.click("Power cycle");
    let switch = robot.switch_place("D0");
    assert!(robot.shows_color_in(mark(true), around(switch, 24.0)));
    robot.click_tab(via);
    assert!(ringed(&robot, "PA0", mark(true)));
    let irq = robot.find("IRQ: ");
    assert!(robot.shows_color_in(mark(false), around_text(&irq)));
    robot.click_tab("Breakpoints");
    show_pins(&mut robot);
    assert!(robot.shows_line(&[via, "PA0", "falling", "Delete"]));
    assert!(robot.shows_line(&[via, "IRQ", "falling", "Delete"]));
    assert!(robot.shows_line(&[port, "D0", "any change", "Delete"]));

    // 12. All points away: from the menu of the pin, and in the panel.
    robot.click_tab(via);
    robot.right_click_dot("PA0");
    robot.click("Do not stop");
    assert!(!ringed(&robot, "PA0", mark(true)));
    robot.click_tab("Breakpoints");
    show_pins(&mut robot);
    while let Some(delete) = robot.find_all("Delete").first() {
        let at = delete.middle();
        robot.click_at(at);
    }
    assert_eq!(robot.session().debugger().pin_points().iter().count(), 0);
}
