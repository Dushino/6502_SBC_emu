//! Manual check UI-18: the options kept with the layout, debug setups, the
//! mouse wheel over sliders.

use dear_imgui_rs::{Key, StyleColor};
use sbc_core::config::MAX_VGA_SCALE;

use super::enlarge_bottom;

use crate::fonts::MIN_FONT_SIZE;
use crate::main_window::robot::{Robot, core_data};
use crate::test_support::TempDir;

/// The G3 test machine in a directory of its own (the debug setups are
/// saved next to it).
fn machine() -> TempDir {
    let temp = TempDir::new("ui18");
    for entry in std::fs::read_dir(core_data("g3")).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, temp.path().join(path.file_name().unwrap())).unwrap();
    }
    temp
}

/// The address of the first line of the disassembly.
fn disassembly_top(robot: &Robot) -> String {
    let follow = robot.find("Follow PC");
    let mut lines: Vec<_> = robot
        .find_all("")
        .into_iter()
        .filter(|text| {
            text.min[1] > follow.max[1]
                && (text.min[0] - follow.min[0]).abs() < 200.0
                && text.words().first().is_some_and(|(word, _)| {
                    word.len() == 4 && word.chars().all(|char| char.is_ascii_hexdigit())
                })
        })
        .collect();
    lines.sort_by(|a, b| a.min[1].total_cmp(&b.min[1]));
    lines[0].words()[0].0.to_string()
}

#[test]
fn ui18_options_and_debug_setups() {
    let temp = machine();
    let mut robot = Robot::start(temp.path().join("g3.cfg"));
    enlarge_bottom(&mut robot, 400.0);

    // 1. Options changed, the emulator started again: all as left.
    robot.click("Follow PC");
    assert!(!robot.ticked("Follow PC"));
    let line = robot.find("CPX RX_HEAD").middle();
    robot.scroll_at(line, -5.0);
    let top = disassembly_top(&robot);
    assert_ne!(top, "84F4");
    robot.click_tab("Memory");
    robot.click_near("Go to address or label", "CPU view");
    robot.type_text("$0200");
    robot.key(Key::Enter);
    robot.pick("1× (real time)", "Maximum speed");
    assert!(robot.shows_line(&["Maximum speed", "Speed"]));
    robot.click("View");
    robot.click_near("Stack", "Logic analyser");
    robot.expect_not(&["S = $"]);
    robot.click("Stops and warnings");
    let rom = "Write to ROM (outside the VGA areas)";
    let stop = |robot: &Robot| {
        let row = robot.find(rom).middle()[1];
        let column = robot.find_exact("Stop").min[0];
        let check_mark = robot.style_color(StyleColor::CheckMark);
        robot.shows_color_in(
            check_mark,
            [column - 4.0, row - 10.0, column + 40.0, row + 10.0],
        )
    };
    assert!(!stop(&robot));
    let row = robot.find(rom).middle()[1];
    let column = robot.find_exact("Stop").min[0];
    robot.click_at([column + 8.0, row]);
    assert!(stop(&robot));

    let mut robot = robot.restart();
    assert!(!robot.ticked("Follow PC"));
    assert_eq!(disassembly_top(&robot), top);
    assert!(robot.shows("0200 "), "{}", robot.screen());
    assert!(robot.shows_line(&["Maximum speed", "Speed"]));
    robot.expect_not(&["S = $"]);
    // (Whether the section is open is not kept.)
    robot.click("Stops and warnings");
    assert!(stop(&robot));
    robot.click("Stops and warnings");
    robot.pick("Maximum speed", "1× (real time)");

    // 2. Points: a breakpoint at a label, a disabled one at an address, a
    //    watchpoint, a pin point at IRQ of the VIA.
    robot.click_tab("Breakpoints");
    add_points(&mut robot);
    let expected = |robot: &Robot| {
        assert!(
            robot.shows_line(&["main", "any", "$84FE", "Delete"]),
            "{}",
            robot.screen()
        );
        assert!(robot.shows_line(&["$8510", "any", "$8510", "Delete"]));
        assert!(robot.shows_line(&["$5000", "write"]));
        assert!(robot.shows_line(&["6522 VIA ($8000-$80FF)", "IRQ", "rising", "Delete"]));
        let breakpoints = robot.session().debugger().breakpoints();
        let enabled: Vec<bool> = breakpoints.iter().map(|point| point.enabled).collect();
        assert_eq!(enabled, [true, false]);
    };
    expected(&robot);

    // 3. Saved as `try.debug` next to the configuration.
    let file = temp.path().join("try.debug");
    save_setup(&mut robot);
    assert!(file.exists());
    robot.expect_not(&["Save debug setup"]);

    // 4. Again: a second Save replaces it.
    std::fs::write(&file, "old").unwrap();
    save_setup(&mut robot);
    robot.expect(&["The file exists: press Save again to replace it."]);
    robot.click_near("Save", "Cancel");
    robot.expect_not(&["Save debug setup"]);
    assert_ne!(std::fs::read_to_string(&file).unwrap(), "old");

    // 5. All points deleted, the setup opened: they are back, the second
    //    breakpoint disabled.
    delete_points(&mut robot);
    open_setup(&mut robot);
    expected(&robot);

    // 6. Started again: no points (not kept with the layout); the setup
    //    brings them back.
    let mut robot = robot.restart();
    robot.click_tab("Breakpoints");
    assert_eq!(robot.session().debugger().breakpoints().iter().count(), 0);
    robot.expect_not(&["Delete"]);
    open_setup(&mut robot);
    expected(&robot);

    // 8. The mouse wheel over sliders: up adds one, down takes one away,
    //    within the limits, and the window does not scroll.
    robot.click_tab("VGA4 (320 x 240)");
    let label = robot.find_exact("Scale");
    let slider = [label.min[0] - 20.0, label.middle()[1]];
    let value = |robot: &Robot| robot.window.peripherals.vga_scale();
    assert_eq!(value(&robot), Some(3));
    robot.scroll_at(slider, 1.0);
    assert_eq!(value(&robot), Some(4));
    robot.scroll_at(slider, -1.0);
    assert_eq!(value(&robot), Some(3));
    robot.scroll_at(slider, 20.0);
    assert_eq!(value(&robot), Some(MAX_VGA_SCALE));
    assert_eq!(robot.find_exact("Scale").min, label.min);
    robot.click("View");
    robot.click("Font...");
    let label = robot.find_exact("Size (pixels)");
    let slider = [label.min[0] - 20.0, label.middle()[1]];
    let size = |robot: &Robot| robot.window.font_window.settings().size;
    let first = size(&robot);
    robot.scroll_at(slider, 1.0);
    assert_eq!(size(&robot), first + 1);
    robot.scroll_at(slider, -1.0);
    assert_eq!(size(&robot), first);
    // At the same size again: the window has not scrolled (the size of the
    // font moves its contents).
    robot.frame();
    assert_eq!(robot.find_exact("Size (pixels)").min, label.min);
    robot.scroll_at(slider, -100.0);
    assert_eq!(size(&robot), MIN_FONT_SIZE);
}

/// The points of step 2, added in the breakpoints panel.
fn add_points(robot: &mut Robot) {
    for at in ["main", "$8510"] {
        // The field, not the heading of the column of the same name.
        let field = robot
            .find_line(&["Address or label", "any bank", "Add"])
            .expect("the field of a breakpoint")[0]
            .middle();
        robot.click_at(field);
        robot.type_text(at);
        robot.key(Key::Enter);
    }
    let row = robot
        .find_line(&["$8510", "any", "$8510"])
        .expect("the breakpoint")[0]
        .middle()[1];
    let on = robot
        .find_line(&["On", "Address or label", "Bank", "Address"])
        .expect("the headings of the breakpoints")[0]
        .min[0];
    robot.click_at([on + 6.0, row]);
    robot.click("From");
    robot.type_text("$5000");
    robot.key(Key::Enter);
    let pin = robot
        .find_line(&["6522 VIA ($8000-$80FF)", "PA0"])
        .expect("the pin fields")[1]
        .middle();
    robot.pick_at(pin, "IRQ");
    robot.click_near("Add", "rising");
}

/// Deletes all points in the breakpoints panel.
fn delete_points(robot: &mut Robot) {
    while let Some(delete) = robot.find_all("Delete").first() {
        let at = delete.middle();
        robot.click_at(at);
    }
}

/// *File → Save debug setup...*, the name `try`, *Save*.
fn save_setup(robot: &mut Robot) {
    robot.click("File");
    robot.click("Save debug setup...");
    // The field after `File`, with the name shown last (not the menu).
    let field = robot
        .find_all("File  ")
        .into_iter()
        .find(|text| text.text.starts_with("File  ") && !text.text.ends_with("Help"))
        .expect("the field of the name")
        .word_middle(1);
    robot.click_at(field);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("try");
    robot.click_near("Save", "Cancel");
}

/// *File → Open debug setup...*, a double click on `try.debug`.
fn open_setup(robot: &mut Robot) {
    robot.click("File");
    robot.click("Open debug setup...");
    // In the list (above the field of the name).
    let entry = robot
        .find_all("try.debug")
        .into_iter()
        .min_by(|a, b| a.min[1].total_cmp(&b.min[1]))
        .expect("try.debug in the list");
    robot.double_click_at(entry.middle());
}
