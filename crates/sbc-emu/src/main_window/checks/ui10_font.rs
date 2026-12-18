//! Manual check UI-10: the font of the program and its size.

use crate::font_window::PREVIEW;
use crate::fonts::{BUILT_IN, DEFAULT_FONT_SIZE, font_choices};
use crate::main_window::robot::{Robot, Text, core_data, emu_data};
use crate::test_support::TempDir;

/// Fails if two of `texts`, in a line from the left, overlap.
#[track_caller]
fn apart(texts: &[Text]) {
    for pair in texts.windows(2) {
        assert!(
            pair[0].max[0] <= pair[1].min[0] + 0.5,
            "`{}` and `{}` overlap",
            pair[0].text,
            pair[1].text
        );
    }
}

#[test]
fn ui10_font() {
    let temp = TempDir::new("ui10");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(core_data("g3/g3.cfg"), &settings);
    let built_in = robot.cell();
    let built_in_glyph = robot.glyph_size('@');

    // 1. The window: the built-in font chosen, the size, the preview (its
    //    first line has wide gaps: three texts).
    robot.click("View");
    robot.click("Font...");
    robot.expect(&[BUILT_IN, "Size (pixels)", PREVIEW[1], PREVIEW[2]]);
    assert!(robot.shows_line(&[&DEFAULT_FONT_SIZE.to_string(), "Size (pixels)"]));
    assert!(robot.shows_line(&["LDA #$FF", "STA $8400,X", "; 0123456789"]));
    // The fonts of the system: DejaVu Sans Mono, or else the first one.
    let choices = font_choices();
    let Some(choice) = choices
        .iter()
        .find(|choice| choice.name == "DejaVu Sans Mono")
        .or_else(|| choices.iter().find(|choice| choice.file.is_some()))
    else {
        eprintln!("ui10_font: no monospaced font of the system, steps 2-6 left out");
        return;
    };
    robot.expect(&[&choice.name]);

    // 2. Another font: the whole window changes to it at once, also the
    //    symbols of the preview.
    robot.click(&choice.name);
    robot.frame();
    // (At 13 pixels its cell may be that of the built-in font.)
    assert_ne!(robot.glyph_size('@'), built_in_glyph);
    robot.expect(&["µs × ±"]);
    assert_eq!(robot.window.font_window.settings().file, choice.file);

    // 3. Size 18: everything grows, nothing overlaps.
    let label = robot.find_exact("Size (pixels)");
    robot.scroll_at([label.min[0] - 20.0, label.middle()[1]], 5.0);
    robot.frame();
    assert_eq!(robot.window.font_window.settings().size, 18);
    let large = robot.cell();
    assert!(large[1] > built_in[1] + 3.0, "{large:?} {built_in:?}");
    robot.click("Close");
    robot.click_tab("6522 VIA ($8000-$80FF)");
    let pins: Vec<Text> = (0..8)
        .map(|bit| robot.find_exact(&format!("PA{}", 7 - bit)))
        .chain((0..8).map(|bit| robot.find_exact(&format!("PB{}", 7 - bit))))
        .collect();
    let mut pins = pins;
    pins.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    let rows: Vec<f32> = pins.iter().map(|pin| pin.min[1]).collect();
    if rows.iter().all(|row| (row - rows[0]).abs() < 1.0) {
        apart(&pins);
    } else {
        apart(&pins[..8]);
    }
    robot.click_tab("Messages");
    apart(
        &robot
            .find_line(&["Cycle", "PC", "Message", "Count"])
            .expect("the headings"),
    );
    robot.click_tab("Trace");
    let headings = robot.find_all("").into_iter().filter(|text| {
        [
            "Cycle",
            "Bank  PC",
            "Bank",
            "PC",
            "A  X  Y  S",
            "Flags",
            "Instruction",
        ]
        .contains(&text.text.as_str())
    });
    let mut headings: Vec<Text> = headings.collect();
    headings.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    assert!(headings.len() >= 4, "{headings:?}");
    apart(&headings);

    // 4. Started again: the font and the size are kept, in the settings of
    //    the program.
    let robot = robot.restart();
    assert_eq!(robot.cell(), large);
    let text = std::fs::read_to_string(&settings).unwrap();
    let file = choice.file.as_ref().unwrap();
    assert!(text.contains(&format!("font={}", file.display())), "{text}");
    assert!(text.contains("font_size=18"), "{text}");

    // 5. Another configuration: the same font (it holds for the program).
    drop(robot);
    let mut robot = Robot::start_with_settings(emu_data("ports/ports.cfg"), &settings);
    assert_eq!(robot.cell(), large);

    // 6. Default: the built-in font at its size.
    robot.click("View");
    robot.click("Font...");
    robot.click("Default");
    robot.frame();
    assert_eq!(robot.cell(), built_in);
    assert_eq!(robot.glyph_size('@'), built_in_glyph);
    assert_eq!(robot.window.font_window.settings().size, DEFAULT_FONT_SIZE);
}
