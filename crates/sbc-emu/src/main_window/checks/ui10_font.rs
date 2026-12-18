//! Manual check UI-10: the fonts of the program (of the texts and of the
//! values) and their size.

use crate::font_window::{PREVIEW, SYSTEM_TEXT, TEXT_PREVIEW, VALUES_TEXT};
use crate::fonts::{BUILT_IN, DEFAULT_FONT_SIZE, font_choices, system_text_font};
use crate::main_window::robot::{Robot, Text, core_data, emu_data};
use crate::test_support::TempDir;

/// The heading of the list of the fonts of the values.
const VALUES_LIST: &str = "Values and code (monospaced)";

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

/// Fails unless the menu, a tab and the heading of a table are in the font
/// of the texts (`texts`: true) or of the values, and the disassembly, the
/// registers and the status bar in the font of the values.
#[track_caller]
fn fonts_in_place(robot: &Robot, texts: bool) {
    for text in ["File", "Disassembly", "Message"] {
        assert_eq!(robot.find_exact(text).text_font, texts, "{text}");
    }
    let pc_line = robot
        .find_all("> ")
        .into_iter()
        .find(|line| line.text.starts_with("> "))
        .expect("the line of the PC");
    assert!(!pc_line.text_font, "the disassembly");
    assert!(!robot.find("Cycles ").text_font, "the status bar");
    assert!(!robot.find("Stopwatch").text_font, "the registers");
}

#[test]
fn ui10_font() {
    let temp = TempDir::new("ui10");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(core_data("g3/g3.cfg"), &settings);
    let built_in = robot.cell();
    let built_in_glyph = robot.glyph_size('@');
    // The proportional font of the system, if there is one.
    let system = system_text_font().is_some();
    fonts_in_place(&robot, system);

    // 1. The window: the font of the system for the texts, the built-in
    //    one for the values, the size, the previews (the first line of the
    //    values has wide gaps: three texts).
    robot.click("View");
    robot.click("Font...");
    robot.expect(&[
        SYSTEM_TEXT,
        VALUES_TEXT,
        BUILT_IN,
        "Size (pixels)",
        TEXT_PREVIEW,
    ]);
    robot.expect(&[PREVIEW[1]]);
    assert!(robot.shows_line(&[&DEFAULT_FONT_SIZE.to_string(), "Size (pixels)"]));
    assert!(robot.shows_line(&["LDA #$FF", "STA $8400,X", "; 0123456789"]));
    assert_eq!(robot.find(TEXT_PREVIEW).text_font, system);
    assert!(!robot.find("LDA #$FF").text_font);
    // The monospaced fonts of the system: DejaVu Sans Mono, or else the
    // first one.
    let choices = font_choices();
    let Some(choice) = choices
        .iter()
        .find(|choice| choice.name == "DejaVu Sans Mono")
        .or_else(|| choices.iter().find(|choice| choice.file.is_some()))
    else {
        eprintln!("ui10_font: no monospaced font of the system, steps 2-6 left out");
        return;
    };

    // 2. Another font of the values: the values change to it at once, also
    //    the symbols of the preview.
    robot.click_near(&choice.name, VALUES_LIST);
    robot.frame();
    // (At 13 pixels its cell may be that of the built-in font.)
    assert_ne!(robot.glyph_size('@'), built_in_glyph);
    robot.expect(&["µs × ±"]);
    assert_eq!(robot.window.font_window.settings().file, choice.file);

    // The font of the values for the texts too, and back.
    robot.click(VALUES_TEXT);
    robot.frame();
    assert!(!robot.find(TEXT_PREVIEW).text_font);
    robot.click_near(SYSTEM_TEXT, "Texts: menus, labels, buttons");
    robot.frame();

    // 3. Size 18: everything grows, nothing overlaps.
    let label = robot.find_exact("Size (pixels)");
    robot.scroll_at([label.min[0] - 20.0, label.middle()[1]], 5.0);
    robot.frame();
    assert_eq!(robot.window.font_window.settings().size, 18);
    let large = robot.cell();
    assert!(large[1] > built_in[1] + 3.0, "{large:?} {built_in:?}");
    robot.click("Close");
    robot.click_tab("6522 VIA ($8000-$80FF)");
    let mut pins: Vec<Text> = (0..8)
        .map(|bit| robot.find_exact(&format!("PA{}", 7 - bit)))
        .chain((0..8).map(|bit| robot.find_exact(&format!("PB{}", 7 - bit))))
        .collect();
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
    robot.click_tab("Messages");
    fonts_in_place(&robot, system);

    // 4. Started again: the fonts and the size are kept, in the settings of
    //    the program.
    let robot = robot.restart();
    assert_eq!(robot.cell(), large);
    let text = std::fs::read_to_string(&settings).unwrap();
    let file = choice.file.as_ref().unwrap();
    assert!(text.contains(&format!("font={}", file.display())), "{text}");
    assert!(text.contains("font_size=18"), "{text}");
    assert!(text.contains("text_font=system"), "{text}");

    // 5. Another configuration: the same fonts (they hold for the program).
    drop(robot);
    let mut robot = Robot::start_with_settings(emu_data("ports/ports.cfg"), &settings);
    assert_eq!(robot.cell(), large);
    fonts_in_place(&robot, system);

    // 6. Default: the built-in font for the values, the font of the system
    //    for the texts, at the size of the built-in font.
    robot.click("View");
    robot.click("Font...");
    robot.click("Default");
    robot.frame();
    assert_eq!(robot.cell(), built_in);
    assert_eq!(robot.glyph_size('@'), built_in_glyph);
    assert_eq!(robot.window.font_window.settings().size, DEFAULT_FONT_SIZE);
}
