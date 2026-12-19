//! Tests of the main window driven by the test robot.

use std::time::Duration;

use dear_imgui_rs::{Key, MouseButton, StyleColor};
use sbc_core::config::StartupOptions;

use super::checks::ports_copy;
use super::robot::{Robot, core_data, emu_data, rgba};
use crate::controls::Speed;
use crate::layout::LayoutFile;
use crate::test_support::TempDir;
use crate::theme::{LIGHT, Scheme, palette};

#[test]
fn the_speed_is_chosen_in_the_toolbar_and_the_menu() {
    // 6.125 MHz.
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    assert!(robot.shows_line(&["1× (real time)", "Speed"]));
    robot.wait(Duration::from_millis(500));
    robot.expect(&["Running", "6.125 MHz (100 %)"]);

    // 1000× slower: about 6125 cycles a second, the state and the speed
    // say so.
    robot.pick("1× (real time)", "1000× slower");
    robot.expect(&["Running 1000× slower"]);
    let start = robot.session().machine().cycles();
    robot.wait(Duration::from_secs(2));
    let run = robot.session().machine().cycles() - start;
    assert!(run.abs_diff(12_250) < 100, "{run}");
    robot.expect(&["kHz (0.1 %)"]);

    // The menu: Run → Speed.
    robot.click_menu("Run");
    // The item of the menu (the combo box has a label `Speed`).
    robot.click_near("Speed", "Shift+F11");
    robot.click("Maximum speed");
    robot.expect(&["Running at maximum speed"]);
    assert!(robot.shows_line(&["Maximum speed", "Speed"]));
    assert_eq!(robot.session().speed(), Speed::Maximum);
}

#[test]
fn the_keys_of_the_speed() {
    let mut robot = Robot::start(emu_data("ports/ports.cfg"));
    let ctrl = |robot: &mut Robot, key: Key| robot.key_with(&[Key::ModCtrl], key);
    ctrl(&mut robot, Key::PageDown);
    robot.expect(&["Running 10× slower"]);
    ctrl(&mut robot, Key::KeypadSubtract);
    robot.expect(&["Running 100× slower"]);
    assert!(robot.shows_line(&["100× slower", "Speed"]));
    ctrl(&mut robot, Key::PageUp);
    ctrl(&mut robot, Key::KeypadAdd);
    assert_eq!(robot.session().speed(), Speed::Slowed(1));
    ctrl(&mut robot, Key::PageUp);
    ctrl(&mut robot, Key::PageUp);
    assert_eq!(robot.session().speed(), Speed::Maximum, "and no further");

    // Also while typing into the terminal: no character is typed (the test
    // program echoes what comes).
    robot.click_tab("6551 ACIA ($8100-$81FF)");
    robot.click("Type here: keys go to the ACIA, Enter sends CR");
    robot.key_down(Key::ModCtrl);
    robot.key_down(Key::KeypadSubtract);
    // The character the system gives with the key.
    robot.type_text("-");
    robot.key_up(Key::KeypadSubtract);
    robot.key_up(Key::ModCtrl);
    robot.wait(Duration::from_millis(100));
    assert_eq!(robot.session().speed(), Speed::Slowed(1));
    // The ACIA got no byte (an echoed `-` would be $2D).
    robot.expect(&["Data $00"]);

    // The menu names the keys.
    robot.click_menu("Run");
    robot.click_near("Speed", "Shift+F11");
    assert!(robot.shows_line(&["Slower", "Ctrl+PgDn, Ctrl+Keypad -"]));
    assert!(robot.shows_line(&["Faster", "Ctrl+PgUp, Ctrl+Keypad +"]));
    robot.click("Slower");
    assert_eq!(robot.session().speed(), Speed::Slowed(10));
}

#[test]
fn run_to_cursor_while_the_program_runs() {
    // The G3 test machine: the handler of the timer's interrupt runs 100
    // times a second.
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.click_near("Go to address or label", "Follow PC");
    robot.type_text("irq");
    robot.key(Key::Enter);
    assert!(robot.session().is_running());
    // From the menu of a line of the handler.
    let line = robot
        .find_all("8534  ")
        .into_iter()
        .find(|text| text.text.starts_with("8534  "))
        .expect("the line of LDA $8004")
        .middle();
    robot.click_with(MouseButton::Right, line);
    robot.click("Run to cursor");
    robot.wait(Duration::from_millis(20));
    assert!(!robot.session().is_running(), "stopped at the cursor");
    robot.expect(&["PC $8534"]);
    // Ctrl+F10 too: the cursor is on the line now.
    robot.key(Key::F5);
    robot.frames(3);
    assert!(robot.session().is_running());
    robot.key_with(&[Key::ModCtrl], Key::F10);
    robot.wait(Duration::from_millis(20));
    assert!(!robot.session().is_running());
    robot.expect(&["PC $8534"]);
}

#[test]
fn without_a_clock_always_at_maximum_speed() {
    let temp = TempDir::new("no-clock");
    let config = ports_copy(&temp, "no-clock.cfg", "");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("CLOCK 6.125MHz", "")).unwrap();
    let robot = Robot::start(&config);
    robot.expect(&["Running at maximum speed"]);
    assert!(robot.greyed("Maximum speed"));
}

#[test]
fn an_old_layout_with_maximum_speed() {
    let startup = StartupOptions {
        config: emu_data("ports/ports.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let saved = LayoutFile::parse("[sbc-emu][options]\nmax_speed=1\n");
    let robot = Robot::start_with(startup, &saved, None);
    assert_eq!(robot.session().speed(), Speed::Maximum);
}

/// The colour of the PC line of the disassembly in the last frame.
fn pc_line_color(robot: &Robot) -> [u8; 4] {
    robot
        .find_all("> ")
        .into_iter()
        .find(|text| text.text.starts_with("> "))
        .expect("the PC line")
        .colors[0]
}

#[test]
fn the_colours_are_chosen_in_the_view_menu_and_kept() {
    let temp = TempDir::new("colours");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(emu_data("ports/ports.cfg"), &settings);
    robot.click("PORT_IN");
    let black = [0, 0, 0, 255];
    let white = [255, 255, 255, 255];
    // The default: the scheme of the system, dark here.
    assert_eq!(robot.scheme(), Scheme::Dark);
    assert_eq!(robot.color_of("File"), white);
    assert!(!robot.switch("D0"));
    let dark_pc = pc_line_color(&robot);

    // Light: dark texts on light windows, and the program's own colours
    // (the PC line, the track of a switch that is off) in their light
    // variants.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Light");
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
    let window = robot.style_color(StyleColor::WindowBg);
    assert!(window[..3].iter().all(|&c| c > 200), "{window:?}");
    assert_eq!(pc_line_color(&robot), rgba(LIGHT.pc));
    assert_ne!(pc_line_color(&robot), dark_pc);
    assert!(
        !robot.switch("D0"),
        "the switch is read in its light colours"
    );
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains("colours=light\n"), "{text}");

    // System: follows the desktop while the program runs.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("System");
    assert_eq!(robot.scheme(), Scheme::Dark);
    assert_eq!(robot.color_of("File"), white);
    robot.set_system_scheme(Scheme::Light);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
    robot.set_system_scheme(Scheme::Dark);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Dark);
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains("colours=system\n"), "{text}");

    // Dark stays dark whatever the desktop does; started again, the choice
    // is kept.
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Dark");
    robot.set_system_scheme(Scheme::Light);
    robot.frame();
    assert_eq!(robot.scheme(), Scheme::Dark);
    robot.click_menu("View");
    robot.click("Colours");
    robot.click("Light");
    let robot = robot.restart();
    assert_eq!(robot.scheme(), Scheme::Light);
    assert_eq!(robot.color_of("File"), black);
}

/// Requirement of 2026-12-19: the line of the PC stands out more than the
/// line under the mouse, in the source and in the disassembly, also with
/// the mouse over it.
#[test]
fn the_line_of_the_pc_stands_out_also_under_the_mouse() {
    use crate::theme::PcLine;
    let temp = TempDir::new("pc-line");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.click_tab("Source");
    // While the program runs at full speed no bar flickers over the code.
    let bar = rgba(palette().pc_bar);
    let everywhere = [0.0, 0.0, 4000.0, 4000.0];
    assert!(robot.session().is_running());
    assert!(!robot.shows_color_in(bar, everywhere));

    robot.key(Key::F6);
    robot.click_toolbar("Reset");
    let line = |pc, selected| palette().line(pc, selected);
    // The PC at $F003: line 9 of the source, `LDX #$FF` of the
    // disassembly; another line of each.
    for (at_pc, other) in [("9  F003", "11  F009"), ("F003  A2 FF", "F005  9A")] {
        let at_pc = robot.find(at_pc).middle();
        let other = robot.find(other).middle();
        let seen = |robot: &Robot, at| robot.color_at(at).unwrap();
        robot.hover_at([1.0, 1.0]);
        assert_eq!(seen(&robot, at_pc), bar);
        let plain = seen(&robot, other);

        // The mouse over another line: a faint grey; the PC keeps its bar.
        robot.hover_at(other);
        let grey = line(PcLine::Other, false).hovered;
        assert_eq!(seen(&robot, other), rgba(grey));
        assert_eq!(seen(&robot, at_pc), bar);

        // The mouse over the line of the PC: still the bar, a little other.
        robot.hover_at(at_pc);
        let hovered = line(PcLine::Standing, false).hovered;
        assert_eq!(seen(&robot, at_pc), rgba(hovered));
        assert_eq!(seen(&robot, other), plain);

        // Selected by a click: grey, on the line of the PC over the bar.
        robot.click_at(other);
        robot.hover_at([1.0, 1.0]);
        let chosen = line(PcLine::Other, true).still;
        assert_eq!(seen(&robot, other), rgba(chosen));
        assert_eq!(seen(&robot, at_pc), bar);
        robot.click_at(at_pc);
        robot.hover_at([1.0, 1.0]);
        let chosen = line(PcLine::Standing, true).still;
        assert_eq!(seen(&robot, at_pc), rgba(chosen));
        assert_eq!(seen(&robot, other), plain);
    }
}

/// Plan step 53: the assembly in the colours of its syntax, also on the
/// line of the PC.
#[test]
fn the_assembly_is_shown_in_the_colours_of_its_syntax() {
    let temp = TempDir::new("syntax-assembly");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.key(Key::F6);
    robot.click_tab("Source");
    robot.pick("Zap", "Assembly");
    robot.click_toolbar("Reset");
    let usual = robot.style_color(StyleColor::Text);
    let syntax = &palette().syntax;
    // The PC at `LDX #$FF`, line 25.
    let pc = robot.find("25  F003");
    assert_eq!(robot.color_at(pc.middle()), Some(rgba(palette().pc_bar)));
    assert_eq!(pc.color_of("25  F003"), usual);
    // The robot reads what stands far apart as texts of their own.
    let code = |text: &str, line: &str| robot.find_near(text, line);
    let load = code("LDX", "25  F003");
    assert_eq!(load.color_of("LDX"), rgba(syntax.instruction));
    assert_eq!(load.color_of("#"), usual);
    assert_eq!(load.color_of("$FF"), rgba(syntax.number));
    assert_eq!(
        code("_MAIN:", "25  F003").color_of("_MAIN:"),
        rgba(syntax.label)
    );
    let call = code("JSR", "28  F006");
    assert_eq!(call.color_of("JSR"), rgba(syntax.instruction));
    assert_eq!(call.color_of("_INIT"), usual);
    let comment = robot.find("-- Procedure MAIN --");
    assert_eq!(comment.color_of("MAIN"), rgba(syntax.comment));

    // While the program runs past, the line of the PC is amber as a whole.
    robot.key(Key::F5);
    robot.frames(3);
    let passing = robot
        .find_all("> ")
        .into_iter()
        .filter(|text| text.text.starts_with("> "))
        .max_by(|a, b| a.min[0].total_cmp(&b.min[0]))
        .expect("the line of the PC in the source");
    let amber = rgba(palette().pc);
    assert!(passing.colors.iter().all(|&color| color == amber));
}

/// Plan step 54: a `.zap` source in the colours of its syntax, its block
/// `asm` in those of the assembly.
#[test]
fn a_zap_source_is_shown_in_the_colours_of_its_syntax() {
    let temp = TempDir::new("syntax-zap");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.key(Key::F6);
    robot.click_tab("Source");
    robot.click_toolbar("Reset");
    let usual = robot.style_color(StyleColor::Text);
    let syntax = &palette().syntax;
    // The line of the PC, `Init()`: the disassembly names it too.
    let pc = robot.find("9  F003");
    assert_eq!(robot.color_at(pc.middle()), Some(rgba(palette().pc_bar)));
    let call = robot.find_near("Init()", "9  F003");
    assert_eq!(call.color_of("Init"), rgba(syntax.function));
    assert_eq!(call.color_of("("), usual);

    robot.scroll_over("proc main()", -3.0);
    let header = robot.find("Store(byte val)");
    assert_eq!(header.color_of("proc"), rgba(syntax.keyword));
    assert_eq!(header.color_of("Store"), rgba(syntax.function));
    assert_eq!(header.color_of("byte"), rgba(syntax.type_name));
    assert_eq!(header.color_of("val"), usual);
    let comment = robot.find("; comments of zapc");
    assert_eq!(comment.color_of("zapc"), rgba(syntax.comment));
    // The disassembly has this line in a comment.
    let load = robot.find_near("lda #$55", "; comments of zapc");
    assert_eq!(load.color_of("lda"), rgba(syntax.instruction));
    assert_eq!(load.color_of("$55"), rgba(syntax.number));
}

/// Plan step 55: the disassembly in the colours of the assembly, in its
/// panel and in the panel *Source* for code without a source.
#[test]
fn the_disassembly_is_shown_in_the_colours_of_its_syntax() {
    let temp = TempDir::new("syntax-disassembly");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.key(Key::F6);
    robot.click_toolbar("Reset");
    let usual = robot.style_color(StyleColor::Text);
    let syntax = &palette().syntax;
    // The line of the PC: its address and bytes as before.
    let pc = robot.find("F003  A2 FF");
    assert_eq!(robot.color_at(pc.middle()), Some(rgba(palette().pc_bar)));
    assert!(pc.color_of("F003") == usual && pc.color_of("A2") == usual);
    let load = robot.find_near("LDX", "F003  A2 FF");
    assert_eq!(load.color_of("LDX"), rgba(syntax.instruction));
    assert_eq!(load.color_of("#"), usual);
    assert_eq!(load.color_of("$FF"), rgba(syntax.number));
    let call = robot.find_near("JSR", "F006  20");
    assert_eq!(call.color_of("JSR"), rgba(syntax.instruction));
    assert_eq!(call.color_of("_INIT"), usual);
    let label = robot.find_near("_MAIN:", "F003  A2 FF");
    assert_eq!(label.color_of("_MAIN:"), rgba(syntax.label));
    // The lines of the source between the instructions stay grey.
    let source = robot.find("; prog.zap:9");
    let grey = robot.style_color(StyleColor::TextDisabled);
    assert_eq!(source.color_of("prog.zap:9"), grey);

    // The routine without a source in the panel *Source*.
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = 0xE000;
    robot.window.session.set_registers(registers);
    robot.click_tab("Source");
    let note = "Code without a source line";
    let load = robot.find_near("LDX", note);
    assert_eq!(load.color_of("LDX"), rgba(syntax.instruction));
    assert_eq!(load.color_of("$01"), rgba(syntax.number));
}

/// Plan step 56: faint lines between the number of the line, the address
/// and the source, in a `.zap` file and in the assembly.
#[test]
fn faint_lines_stand_between_the_columns_of_the_source() {
    let temp = TempDir::new("columns");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.key(Key::F6);
    robot.click_toolbar("Reset");
    let everywhere = [0.0, 0.0, 4000.0, 4000.0];
    let faint = rgba(palette().columns);
    robot.click_tab("Memory");
    assert!(
        robot.vertical_lines(faint, everywhere).is_empty(),
        "only in the source"
    );
    robot.click_tab("Source");
    for (level, head, code) in [
        ("Zap", "9  F003", "Init()"),
        ("Assembly", "25  F003", "LDX"),
    ] {
        if level == "Assembly" {
            robot.pick("Zap", level);
        }
        let shown = robot.find(head);
        let lines = robot.vertical_lines(faint, everywhere);
        assert_eq!(lines.len(), 2, "{lines:?}");
        // Between the number and the address, and behind the address
        // before the source.
        let gap = shown.min[0] + (shown.max[0] - shown.min[0]) * 0.5;
        assert!(
            shown.min[0] < lines[0] && lines[0] < gap,
            "{head}: {lines:?}"
        );
        let source = robot.find_near(code, head).min[0];
        assert!(
            shown.max[0] <= lines[1] && lines[1] < source,
            "{head}: {lines:?}"
        );
        // The line of the PC is still clicked through them.
        robot.click_at([lines[1], shown.middle()[1]]);
        assert!(robot.window.panels.source.cursor().is_some());
    }
}

/// The place of the lowest item that is `text` (the form lies under the
/// table).
fn lowest(robot: &Robot, text: &str) -> [f32; 2] {
    robot
        .places_of(text)
        .pop()
        .unwrap_or_else(|| panic!("`{text}` is not shown; the frame:{}", robot.screen()))
}

/// Writes `new` into the lowest field that shows `shown`.
fn edit_field(robot: &mut Robot, shown: &str, new: &str) {
    let at = lowest(robot, shown);
    robot.click_at(at);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(new);
}

#[test]
fn the_configuration_window_changes_the_machine() {
    use sbc_core::config::{DeviceKind, MapItem};
    let temp = TempDir::new("configuration");
    let config = ports_copy(&temp, "ports.cfg", "");
    let original = std::fs::read_to_string(&config).unwrap();
    let mut robot = Robot::start(&config);

    // Ctrl+K opens it on the memory map; Close closes it.
    robot.key_with(&[Key::ModCtrl], Key::K);
    assert!(robot.window.config_window.is_open());
    robot.expect(&[
        "Configuration - ports.cfg",
        "Memory map",
        "System and files",
    ]);
    robot.expect(&["$831F", "Comment"]);
    robot.click("Close");
    assert!(!robot.window.config_window.is_open());

    // The menu Machine opens it too.
    robot.click_menu("Machine");
    robot.click("Configuration...");
    assert!(robot.window.config_window.is_open());

    // A new item, a VIA at $8320-$832F.
    robot.click("Add");
    edit_field(&mut robot, "$0000", "$8320");
    edit_field(&mut robot, "$00FF", "$832F");
    let combo = lowest(&robot, "RAM");
    robot.pick_at(combo, "VIA - 6522");
    robot.expect(&["Changed; not saved yet."]);
    assert!(!robot.greyed("Save and power cycle"));

    // Over the CIA: the error of the check, nothing can be saved.
    edit_field(&mut robot, "$8320", "$8310");
    let problem = robot
        .window
        .config_window
        .problem()
        .cloned()
        .expect("an overlap");
    assert!(problem.text.contains("overlap"), "{}", problem.text);
    robot.expect(&[&problem.text]);
    assert!(robot.greyed("Save and power cycle"));
    edit_field(&mut robot, "$8310", "$8320");
    assert_eq!(robot.window.config_window.problem(), None);

    // Saved: the item after the last address item, the rest as it was;
    // the machine was power cycled with it.
    robot.click("Save and power cycle");
    let text = std::fs::read_to_string(&config).unwrap();
    assert_eq!(
        text,
        original.replace(
            "$F000 - $F7FF VGA_FONT\n",
            "$F000 - $F7FF VGA_FONT\n$8320 - $832F VIA\n"
        )
    );
    let via = robot.session().config().items.iter().any(|item| {
        matches!(&item.value, MapItem::Device { range, kind: DeviceKind::Via }
            if range.start() == 0x8320 && range.end() == 0x832F)
    });
    assert!(via, "the machine has the new VIA");
    robot.expect(&["Saved; the machine was power cycled."]);
    assert!(robot.greyed("Save and power cycle"));

    // The clock changed and reverted.
    robot.click("System and files");
    edit_field(&mut robot, "6.125MHz", "1MHz");
    assert!(robot.window.config_window.text().contains("CLOCK 1MHz\n"));
    robot.click("Revert");
    robot.expect(&["6.125MHz", "As in the file."]);
    assert!(!robot.window.config_window.changed());

    // Closed with a change: asked first; Cancel keeps it open, Discard
    // drops the change.
    edit_field(&mut robot, "6.125MHz", "2MHz");
    robot.click("Close");
    robot.expect(&["The configuration has changes that are not saved."]);
    robot.click("Cancel");
    assert!(robot.window.config_window.is_open());
    robot.click("Close");
    robot.click("Discard");
    assert!(!robot.window.config_window.is_open());
    assert!(!robot.window.config_window.changed());
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        text,
        "not written"
    );
}

#[test]
fn the_configuration_window_adds_files_and_displays() {
    let temp = TempDir::new("configuration-files");
    let config = ports_copy(&temp, "ports.cfg", "");
    std::fs::write(temp.path().join("a.lbl"), "al 008000 .VIA\n").unwrap();
    let mut robot = Robot::start(&config);
    robot.key_with(&[Key::ModCtrl], Key::K);

    // The bar of the memory map: a click at $8000 selects the VIA.
    let label = robot.places_of("$8000")[0];
    robot.click_at([label[0] + 1.5, label[1] - 12.0]);
    robot.expect(&["VIA - 6522"]);

    // A file of labels, chosen in the file chooser.
    robot.click("System and files");
    robot.click("Add labels...");
    robot.expect(&["Add labels", "a.lbl"]);
    robot.double_click("a.lbl");
    robot.expect(&["Labels", "a.lbl"]);
    assert!(
        robot
            .window
            .config_window
            .text()
            .ends_with("\n\nLABELS a.lbl\n")
    );

    // A display as text: a mistake is shown, then corrected.
    robot.click("Keypads and displays");
    robot.click("Add display");
    assert_eq!(robot.window.config_window.problem(), None);
    robot.expect(&["Segments", "Decimal point"]);
    robot.click("Edit as text");
    let text = lowest(
        &robot,
        "DISPLAY7 4 SEGMENTS $8000 PA0-PA7 LOW DIGITS $8000 PB0-PB3 LOW",
    );
    robot.click_at(text);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("DISPLAY7 20 SEGMENTS $8000 PA0-PA6 HIGH");
    robot.expect(&["`20` is not a number of digits: 1 to 16"]);
    assert!(robot.greyed("Save and power cycle"));
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("DISPLAY7 2 SEGMENTS $8000 PA0-PA6 HIGH DIGITS $8000 PB0-PB1 LOW");
    assert_eq!(robot.window.config_window.problem(), None);

    robot.click("Save and power cycle");
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(
        text.ends_with(
            "$F000 - $F7FF VGA_FONT\n\n\nLABELS a.lbl\n\
             DISPLAY7 2 SEGMENTS $8000 PA0-PA6 HIGH DIGITS $8000 PB0-PB1 LOW\n"
        ),
        "{text}"
    );
    assert_eq!(robot.session().config().displays.len(), 1);
    assert_eq!(robot.session().config().labels.len(), 1);
}

/// Manual check UI-20, step 2, with the KIM-1 started by a relative path.
#[test]
fn the_same_rom_chosen_again_changes_nothing() {
    // The tests run in the directory of the crate. Nothing is saved.
    let mut robot = Robot::start("../../machines/KIM-1/kim1.cfg");
    robot.key_with(&[Key::ModCtrl], Key::K);
    robot.click_near("$1C00", "002 ROM \"6530-002 fillerbyte00.bin\"");
    robot.click("Browse...");
    robot.expect(&["Choose the file", "6530-003 fillerbyte00.bin"]);
    robot.click("Choose");
    robot.expect(&["As in the file."]);
    assert!(robot.greyed("Revert"));
    assert!(!robot.window.config_window.changed());

    // The other ROM: written without its directory; *Revert* takes it back.
    robot.click("Browse...");
    robot.double_click("6530-003 fillerbyte00.bin");
    robot.expect(&["Changed; not saved yet."]);
    assert!(
        robot
            .window
            .config_window
            .text()
            .contains("$1C00 - $1FFF RIOT6530 002 ROM \"6530-003 fillerbyte00.bin\"\n")
    );
    robot.click("Revert");
    robot.expect(&["As in the file."]);
    assert!(!robot.window.config_window.changed());
}

/// A copy of the KIM-1 (`machines/KIM-1`) in `temp`; its configuration.
fn kim1_copy(temp: &TempDir) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../machines/KIM-1");
    for name in [
        "kim1.cfg",
        "kim1.lbl",
        "vectors.com",
        "6530-002 fillerbyte00.bin",
        "6530-003 fillerbyte00.bin",
    ] {
        std::fs::copy(dir.join(name), temp.path().join(name)).unwrap();
    }
    temp.path().join("kim1.cfg")
}

#[test]
fn the_configuration_window_changes_a_keypad_and_a_display_in_their_forms() {
    let temp = TempDir::new("configuration-keypad");
    let config = kim1_copy(&temp);
    let original = std::fs::read_to_string(&config).unwrap();
    let mut robot = Robot::start(&config);
    robot.key_with(&[Key::ModCtrl], Key::K);
    robot.click("Keypads and displays");

    // The keypad of the KIM-1 in its form: GO gets Space instead of Enter;
    // only that changes in the file.
    robot.click("KEYPAD 3x7");
    robot.expect(&["Matrix and pins", "Rows x columns", "Columns"]);
    robot.click("Keys of the matrix");
    let enter = robot.places_of("Enter");
    assert_eq!(enter.len(), 1, "the key of GO");
    robot.pick_at(enter[0], "Space");
    robot.click("Save and power cycle");
    let saved = original.replace("GO:Enter", "GO:Space");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), saved);
    let keypad = &robot.session().config().keypads[0].value;
    assert_eq!(
        keypad.keys[2][5].as_ref().unwrap().key.as_deref(),
        Some("Space")
    );

    // The columns filled up from PA0.
    robot.click("Matrix and pins");
    let first = robot.places_of("PA6")[0];
    robot.pick_at(first, "PA0");
    let fill = robot.places_of("Fill up");
    assert_eq!(fill.len(), 2, "of the decoder and of the columns");
    robot.click_at(fill[1]);
    let draft = robot.window.config_window.text();
    assert!(draft.contains("COLUMNS $1740 PA0-PA6 LOW"), "{draft}");

    // A new extra key is not in the layout: an error, until the layout is
    // made from the matrix.
    robot.click("Extra keys and layout");
    let st = robot.places_of("ST")[0];
    let rs = robot.places_of("RS")[0];
    robot.click("Add extra key");
    robot.click_at([rs[0], 2.0 * rs[1] - st[1]]);
    robot.type_text("X");
    robot.expect(&["`LAYOUT` leaves out the key `X`"]);
    assert!(robot.greyed("Save and power cycle"));
    robot.click("From the matrix");
    assert_eq!(robot.window.config_window.problem(), None);
    assert!(robot.window.config_window.text().contains("\"ST RS X\""));
    robot.click("Revert");
    assert!(!robot.window.config_window.changed());

    // The display in green, as text and back in the form.
    robot.click("DISPLAY7 6");
    robot.expect(&["Segments", "Groups"]);
    robot.pick("Red", "Green");
    robot.click("Edit as text");
    robot.expect(&["Edit in the form"]);
    robot.click("Edit in the form");
    robot.expect(&["Segments", "Green"]);
    robot.click("Save and power cycle");
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        saved.replace("GROUPS 4 2\n", "GROUPS 4 2 COLOR GREEN\n")
    );
}

#[test]
fn without_running_after_the_start_the_machine_waits_at_the_reset_vector() {
    let temp = TempDir::new("run-after-start");
    let config = ports_copy(&temp, "ports.cfg", "");
    let mut robot = Robot::start(&config);
    assert!(robot.session().is_running(), "runs by default");
    assert!(robot.session().run_after_start());

    // Switched off in the menu Run: a power cycle leaves the machine
    // waiting.
    robot.click_menu("Run");
    robot.click("Run after start");
    assert!(!robot.session().run_after_start());
    robot.click_menu("Machine");
    robot.click("Power cycle");
    assert!(!robot.session().is_running());
    robot.expect(&["Paused"]);
    let cycles = robot.session().machine().cycles();
    robot.frames(10);
    assert_eq!(robot.session().machine().cycles(), cycles, "it waits");

    // Kept in the layout: started again, it waits too; F5 runs it.
    let mut robot = robot.restart();
    assert!(!robot.session().run_after_start());
    assert!(!robot.session().is_running());
    let cycles = robot.session().machine().cycles();
    robot.frames(10);
    assert_eq!(robot.session().machine().cycles(), cycles);
    robot.key(Key::F5);
    assert!(robot.session().is_running());

    // Switched on again: a power cycle runs it.
    robot.click_menu("Run");
    robot.click("Run after start");
    robot.click_menu("Machine");
    robot.click("Power cycle");
    assert!(robot.session().is_running());
}

#[test]
fn the_configuration_window_previews_a_keypad_and_a_display() {
    use crate::display7_window::segment_color;
    use sbc_core::config::DisplayColor;
    let temp = TempDir::new("configuration-preview");
    let config = kim1_copy(&temp);
    let mut robot = Robot::start(&config);
    robot.key_with(&[Key::ModCtrl], Key::K);
    robot.click("Keypads and displays");

    // The keypad: its keycaps in the layout of its window, the tooltip of
    // a key follows the form.
    robot.click("KEYPAD 3x7");
    robot.click("Preview");
    robot.expect(&[
        "As the window of the device will show it after Save and power cycle.",
        "GO",
        "ST",
        "RS",
        "AD",
        "DA",
    ]);
    let go = robot.place_of("GO");
    robot.hover_at(go);
    robot.expect(&["GO: row 2", "Keys of the computer: Enter"]);
    robot.expect_not(&["Left button: hold"]);
    robot.click("Keys of the matrix");
    let enter = robot.places_of("Enter")[0];
    robot.pick_at(enter, "Space");
    robot.click("Preview");
    let go = robot.place_of("GO");
    robot.hover_at(go);
    robot.expect(&["Keys of the computer: Space"]);

    // An error in the draft: the last preview stays, with a note.
    robot.click("Matrix and pins");
    let column = robot.places_of("PA6")[0];
    robot.pick_at(column, "-");
    assert!(robot.window.config_window.problem().is_some());
    robot.click("Preview");
    robot.expect(&[
        "The draft has an error: the preview shows the last state that could be built.",
        "GO",
    ]);
    robot.click("Revert");

    // The display, under its form: all segments lit in its colour; green
    // shows only once it is chosen.
    robot.click("DISPLAY7 6");
    let green = rgba(segment_color(DisplayColor::Green, 1.0));
    let everywhere = [0.0, 0.0, 2000.0, 2000.0];
    assert!(!robot.colors_in(everywhere).contains(&green));
    robot.pick("Red", "Green");
    let form = robot.place_of("Segments");
    robot.scroll_at(form, -20.0);
    robot.expect(&["As the window of the device will show it after Save and power cycle."]);
    assert!(
        robot.colors_in(everywhere).contains(&green),
        "the preview in green"
    );
    let note = robot.find("As the window of the device will show it after Save and power cycle.");
    robot.hover_at([note.min[0] + 30.0, note.max[1] + 40.0]);
    robot.expect(&[
        "Digit 0: selected by decoder output 4",
        "Segments: a PA0, b PA1",
    ]);
}

/// A copy of the debug file of the test ROM of the G3 and of its source in
/// `temp`, the source with the time it had when it was built (as after a
/// build; a checkout gives it the time of the checkout).
fn g3test_debug_copy(temp: &TempDir) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sbc-core/tests/data/g3");
    let debug = std::fs::read_to_string(dir.join("g3test.dbg")).unwrap();
    std::fs::write(temp.path().join("g3test.dbg"), &debug).unwrap();
    let source = temp.path().join("g3test.s");
    std::fs::copy(dir.join("g3test.s"), &source).unwrap();
    let info = sbc_core::formats::parse_debug_info(&debug).unwrap();
    let built = std::time::UNIX_EPOCH + Duration::from_secs(info.files[0].mtime);
    std::fs::File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_modified(built)
        .unwrap();
}

#[test]
fn the_source_panel_follows_the_pc_and_the_disassembly_shows_source_lines() {
    let temp = TempDir::new("source-panel");
    g3test_debug_copy(&temp);
    let config = ports_copy(&temp, "ports.cfg", "DEBUGINFO g3test.dbg");
    let mut robot = Robot::start(&config);
    assert_eq!(robot.session().sources().files.len(), 1);
    assert!(robot.session().labels().address_of("reset").is_some());

    // The panel, opened for a machine with a debug file: the source of the
    // PC, its line marked.
    robot.click_tab("Source");
    robot.expect(&["g3test.s", "Follow PC"]);
    robot.expect_not(&["changed since"]);
    robot.key(Key::F6);
    robot.frames(2);
    let pc_line_shown = |robot: &Robot| {
        let pc = robot.session().machine().cpu().registers().pc;
        let line = robot
            .session()
            .source_line_at(pc)
            .expect("a source line of the PC");
        let address = robot.session().source_address(line).unwrap();
        let text = robot.find(&format!("{}  {address:04X}", line.line));
        assert_eq!(
            text.colors[0],
            robot.style_color(StyleColor::Text),
            "the line of the PC is marked"
        );
        assert_eq!(robot.color_at(text.middle()), Some(rgba(palette().pc_bar)));
    };
    pc_line_shown(&robot);
    let pc = robot.session().machine().cpu().registers().pc;

    // The disassembly shows the source lines above their instructions, until
    // they are switched off.
    let starting = robot
        .session()
        .source_line_starting_at(pc)
        .expect("the PC starts a line");
    let comment = format!("; g3test.s:{}", starting.line);
    robot.expect(&[&comment]);
    robot.click("Source lines");
    robot.expect_not(&[&comment]);
    robot.click("Source lines");
    robot.expect(&[&comment]);

    // Steps: the mark follows the PC.
    let before = robot.session().source_line_at(pc);
    for _ in 0..5 {
        robot.key(Key::F11);
    }
    assert_ne!(
        robot
            .session()
            .source_line_at(robot.session().machine().cpu().registers().pc),
        before
    );
    pc_line_shown(&robot);

    // The source changed after the build: the panel says so after a power
    // cycle.
    let source = temp.path().join("g3test.s");
    let text = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("{text}; one more line\n")).unwrap();
    robot.click("Machine");
    robot.click("Power cycle");
    robot.click_tab("Source");
    robot.expect(&["`g3test.s` changed since the program was built"]);
}

#[test]
fn stepping_over_follows_the_pc_with_the_mouse_over_the_disassembly() {
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.key(Key::F6);
    // The PC at the loop that clears the screen: 32 instructions in a row.
    let clear = robot.session().labels().address_of("@clear").unwrap();
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = clear;
    robot.window.session.set_registers(registers);
    robot.frames(2);
    let shown = robot.window.panels.disassembly.shown().to_vec();
    assert!(shown.iter().any(|(address, _)| *address == clear));

    // The mouse rests over the disassembly while F10 steps on.
    let [x, y] = shown[shown.len() / 2].1;
    robot.move_to([x + 40.0, y + 4.0]);
    for step in 0..40 {
        robot.key(Key::F10);
        let pc = robot.session().machine().cpu().registers().pc;
        let shown = robot.window.panels.disassembly.shown();
        assert!(
            shown.iter().any(|(address, _)| *address == pc),
            "step {step}: the PC ${pc:04X} is not shown"
        );
        assert!(robot.window.panels.disassembly.follows(), "step {step}");
    }
}

#[test]
fn go_to_keeps_follow_pc_on_and_a_step_goes_back_to_the_pc() {
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.key(Key::F6);
    let reset = robot.session().labels().address_of("reset").unwrap();
    let irq = robot.session().labels().address_of("irq").unwrap();
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = reset;
    robot.window.session.set_registers(registers);
    robot.frames(2);
    let shows = |robot: &Robot, address: u16| {
        robot
            .window
            .panels
            .disassembly
            .shown()
            .iter()
            .any(|(shown, _)| *shown == address)
    };
    assert!(shows(&robot, reset));

    // *Go to* while paused: the view stays there, *Follow PC* on.
    robot.click_near("Go to address or label", "Follow PC");
    robot.type_text("irq");
    robot.key(Key::Enter);
    robot.move_to([5.0, 400.0]);
    robot.frames(3);
    assert!(shows(&robot, irq) && !shows(&robot, reset));
    assert!(robot.window.panels.disassembly.follows());

    // A step goes back to the PC.
    robot.key(Key::F11);
    let pc = robot.session().machine().cpu().registers().pc;
    assert!(shows(&robot, pc), "${pc:04X}");
}

#[test]
fn the_wheel_scrolls_whole_lines_and_keeps_follow_pc_on() {
    let mut robot = Robot::start(core_data("g3/g3.cfg"));
    robot.key(Key::F6);
    let shown = robot.window.panels.disassembly.shown().to_vec();
    let [x, y] = shown[shown.len() / 2].1;
    let over = [x + 40.0, y + 4.0];
    let top = shown[0].0;

    // A touchpad or a smooth wheel gives parts of a notch: they add up.
    robot.scroll_at(over, -0.1);
    assert_eq!(robot.window.panels.disassembly.shown()[0].0, top);
    for _ in 0..4 {
        robot.scroll_at(over, -0.1);
    }
    // Half a notch: 1.5 lines, one of them scrolled; *Follow PC* stays on
    // (plan step 50) and the view where it was put while paused.
    let scrolled = robot.window.panels.disassembly.shown()[0].0;
    assert_ne!(scrolled, top);
    assert!(robot.window.panels.disassembly.follows());
    robot.frames(3);
    assert_eq!(robot.window.panels.disassembly.shown()[0].0, scrolled);
}

#[test]
fn a_step_shows_the_pc_also_after_a_file_was_chosen() {
    // Manual check UI-22 (2026-12-18): a file chosen in the list switched
    // *Follow PC* off, and F11 into another file then showed nothing.
    let temp = TempDir::new("zap-follow");
    let config = zap_copy(&temp);
    let mut robot = Robot::start(&config);
    robot.key(Key::F6);
    robot.click_tab("Source");
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = 0xF00B;
    robot.window.session.set_registers(registers);
    robot.frames(2);
    robot.expect(&["12  F00B"]);

    // Another file: the assembly of the block `asm` (plan step 50).
    robot.pick("prog.zap", "prog.s");
    robot.expect(&["The assembly of code without `.zap` lines"]);
    robot.expect_not(&["12  F00B"]);
    assert!(robot.window.panels.source.follows(), "Follow PC stays on");
    robot.frames(3);
    robot.expect_not(&["12  F00B"]);

    // F11 into `Twice`: the panel goes back to the PC in prog.zap.
    robot.key(Key::F11);
    assert_eq!(robot.session().machine().cpu().registers().pc, 0xF010);
    robot.expect(&["16  F010"]);
    robot.expect_not(&["The assembly of code without"]);

    // Without Follow PC too.
    robot.pick("prog.zap", "prog.s");
    // The checkbox of this panel: the right one (the disassembly is left).
    let follow = robot
        .places_of("Follow PC")
        .into_iter()
        .max_by(|a, b| a[0].total_cmp(&b[0]))
        .unwrap();
    robot.click_at(follow);
    assert!(!robot.window.panels.source.follows());
    robot.key(Key::F10);
    robot.expect(&["17  F014"]);
    robot.expect_not(&["The assembly of code without"]);
}

#[test]
fn code_without_a_zap_line_or_a_source_is_shown_in_the_assembly_or_disassembly() {
    use sbc_core::debugger::Location;
    let temp = TempDir::new("zap-fallback");
    let config = zap_copy(&temp);
    let mut robot = Robot::start(&config);
    robot.click_tab("Source");
    let pc = |robot: &Robot| robot.session().machine().cpu().registers().pc;
    // Stopped on `Store(counter)`.
    robot
        .window
        .session
        .add_breakpoint(
            Location::Source {
                file: "prog.zap".to_string(),
                line: 17,
            },
            None,
        )
        .unwrap();
    robot.wait(Duration::from_millis(30));
    assert_eq!(pc(&robot), 0xF014);
    robot.window.session.clear_points();
    // The focus in the panel: F11 by its lines.
    robot.click_at(robot.find("17  F014").middle());

    // The start of `Store` belongs to its first line.
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF019);
    robot.expect(&["23  F019"]);
    // `copy = val` has no call: its instructions, shown in the assembly
    // (plan step 51); the first press executes nothing (plan step 52).
    let cycles = robot.session().machine().cycles();
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF019);
    assert_eq!(robot.session().machine().cycles(), cycles);
    robot.expect(&["The instructions of prog.zap:23:  copy = val", "52  F019"]);
    robot.expect_not(&["23  F019"]);
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF01B);
    robot.expect(&[
        "The instructions of prog.zap:23:  copy = val",
        "> ",
        "54  F01B",
        "55  F01D",
    ]);
    robot.expect_not(&["The assembly of code without", "23  F019"]);
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF01D);
    robot.expect(&["The instructions of prog.zap:23:  copy = val"]);
    // The block `asm`: its assembly lines.
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF01F);
    robot.expect_not(&["The instructions of"]);
    robot.expect(&["The assembly of code without `.zap` lines", "57  F01F"]);
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF021);
    assert!(!robot.window.panels.source.shows_disassembly());

    // Into the routine without a source: the disassembly, by instructions.
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xE000);
    assert!(robot.window.panels.source.shows_disassembly());
    robot.expect(&[
        "(disassembly)",
        "Code without a source line: its disassembly",
    ]);
    // F9 on an instruction there.
    let line = robot.find_near("E002  E8", "Code without a source line");
    robot.click_at(line.middle());
    robot.key(Key::F9);
    assert_eq!(
        robot.session().debugger().breakpoints().at(0xE002).count(),
        1
    );
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xE002);
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xE003, "RTS");

    // Back in the assembly, then in prog.zap.
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF024);
    assert!(!robot.window.panels.source.shows_disassembly());
    robot.expect(&["61  F024"]);
    // Returned into the middle of `Twice()`: the `BRA` after the call.
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF00E);
    robot.expect(&["The instructions of prog.zap:12:  Twice()", "35  F00E"]);
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF009);
    robot.expect(&["11  F009"]);
    robot.expect_not(&["The assembly of code without"]);
}

/// The number of the line of the test ROM's source that is `text` (without
/// its spaces).
fn g3test_line(temp: &TempDir, text: &str) -> u32 {
    let source = std::fs::read_to_string(temp.path().join("g3test.s")).unwrap();
    let squeeze = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    source
        .lines()
        .position(|line| squeeze(line) == text)
        .unwrap_or_else(|| panic!("`{text}` is not a line")) as u32
        + 1
}

#[test]
fn source_lines_take_breakpoints_and_f11_f10_step_by_lines() {
    use crate::source_files::SourceRef;
    use sbc_core::debugger::Location;
    let temp = TempDir::new("source-steps");
    g3test_debug_copy(&temp);
    let config = ports_copy(&temp, "ports.cfg", "DEBUGINFO g3test.dbg");
    let mut robot = Robot::start(&config);
    robot.key(Key::F6);
    robot.click_tab("Source");
    let at = |line: u32| SourceRef { file: 0, line };
    let address = |robot: &Robot, line: u32| robot.session().source_address(at(line)).unwrap();
    let pc = |robot: &Robot| robot.session().machine().cpu().registers().pc;

    // The PC at `jsr put_char`, interrupts masked (one is pending); a
    // click on its line gives the panel the focus.
    let call = g3test_line(&temp, "jsr put_char");
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = address(&robot, call);
    registers.p |= 0x04;
    robot.window.session.set_registers(registers);
    robot.frames(2);
    let text = robot.find(&format!("{call}  {:04X}", address(&robot, call)));
    robot.click_at(text.middle());
    assert!(robot.window.panels.source.has_focus());

    // F11 into the subroutine, F10 to its next line.
    robot.key(Key::F11);
    let first = g3test_line(&temp, "ldx CURSOR");
    assert_eq!(pc(&robot), address(&robot, first), "into put_char");
    robot.key(Key::F10);
    assert_eq!(pc(&robot), address(&robot, first + 1));

    // F10 over the call: the next line of the caller.
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = address(&robot, call);
    robot.window.session.set_registers(registers);
    robot.frames(2);
    robot.key(Key::F10);
    assert_eq!(pc(&robot), address(&robot, call + 1), "jsr acia_write");

    // F9 on a comment: the breakpoint goes to the next line with code.
    let comment = g3test_line(&temp, "; Puts A on screen row 1 at the cursor.");
    robot.window.panels.source.select(at(comment));
    robot.key(Key::F9);
    let breakpoints: Vec<Location> = robot
        .session()
        .debugger()
        .breakpoints()
        .iter()
        .map(|breakpoint| breakpoint.location.clone())
        .collect();
    assert_eq!(
        breakpoints,
        [Location::Source {
            file: "g3test.s".to_string(),
            line: first
        }]
    );
    robot.key(Key::F9);
    assert!(
        robot.session().debugger().breakpoints().is_empty(),
        "F9 again removes it"
    );

    // A breakpoint in the interrupt handler stops the program there; the
    // panel Breakpoints shows the line.
    let handler = g3test_line(&temp, "irq: pha");
    robot.window.panels.source.select(at(handler));
    robot.key(Key::F9);
    let mut registers = robot.session().machine().cpu().registers();
    registers.p &= !0x04;
    robot.window.session.set_registers(registers);
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(30));
    assert!(!robot.session().is_running());
    assert_eq!(pc(&robot), address(&robot, handler));
    robot.click_tab("Breakpoints");
    robot.expect(&[&format!("g3test.s:{handler}")]);

    // Rebuilt without code on that line: the breakpoint stays but does not
    // stop, and the messages say so.
    let debug = std::fs::read_to_string(temp.path().join("g3test.dbg")).unwrap();
    let without: String = debug
        .lines()
        .filter(|record| {
            !(record.starts_with("line\t") && record.contains(&format!(",line={handler},")))
        })
        .map(|record| format!("{record}\n"))
        .collect();
    std::fs::write(temp.path().join("g3test.dbg"), without).unwrap();
    robot.click("Machine");
    robot.click("Power cycle");
    let breakpoint = robot
        .session()
        .debugger()
        .breakpoints()
        .iter()
        .next()
        .unwrap()
        .clone();
    assert!(breakpoint.addresses.is_empty());
    robot.click_tab("Breakpoints");
    robot.expect(&["no code"]);
    robot.click_tab("Messages");
    robot.expect(&[&format!(
        "breakpoint at `g3test.s:{handler}` does not stop: the line has no code now"
    )]);

    // Ctrl+F10 in the panel runs to the selected line.
    let ifr = g3test_line(&temp, "lda VIA_IFR");
    robot.click_tab("Source");
    robot.window.panels.source.select(at(ifr));
    robot.key_with(&[Key::ModCtrl], Key::F10);
    robot.wait(Duration::from_millis(30));
    assert!(!robot.session().is_running());
    assert_eq!(pc(&robot), address(&robot, ifr), "run to the line");
}

/// A copy of the test program of the `.zap` level in `temp` (its
/// configuration returned), the sources with the time recorded when it was
/// built.
fn zap_copy(temp: &TempDir) -> std::path::PathBuf {
    let dir = emu_data("zap");
    for name in [
        "zap.cfg",
        "prog.bin",
        "prog.dbg",
        "prog.s",
        "prog.zap",
        "nosrc.bin",
    ] {
        std::fs::copy(dir.join(name), temp.path().join(name)).unwrap();
    }
    let debug = std::fs::read_to_string(temp.path().join("prog.dbg")).unwrap();
    let info = sbc_core::formats::parse_debug_info(&debug).unwrap();
    let built = std::time::UNIX_EPOCH + Duration::from_secs(info.files[0].mtime);
    for name in ["prog.s", "prog.zap"] {
        std::fs::File::options()
            .write(true)
            .open(temp.path().join(name))
            .unwrap()
            .set_modified(built)
            .unwrap();
    }
    temp.path().join("zap.cfg")
}

/// Manual check UI-22, step 7 (author, 2026-12-19): after *Reset* in the
/// toolbar, which takes the keyboard focus, F10 stepped by instructions
/// while the panel *Source* showed lines: several presses for one line.
#[test]
fn f10_steps_by_source_lines_after_a_click_in_the_toolbar() {
    use crate::source_files::SourceRef;
    use sbc_core::debugger::Location;
    let temp = TempDir::new("zap-toolbar");
    let mut robot = Robot::start(zap_copy(&temp));
    robot.key(Key::F6);
    let pc = |robot: &Robot| robot.session().machine().cpu().registers().pc;
    let locations = |robot: &Robot| -> Vec<Location> {
        let breakpoints = robot.session().debugger().breakpoints();
        breakpoints.iter().map(|b| b.location.clone()).collect()
    };
    // `Init()` with the start of `main` is three instructions at $F003.
    robot.click_tab("Source");
    robot.click_toolbar("Reset");
    assert!(!robot.window.panels.source.has_focus(), "in the toolbar");
    assert_eq!(pc(&robot), 0xF003);
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF009, "one press, one line");
    robot.click_toolbar("Reset");
    robot.click_toolbar("Step over");
    assert_eq!(pc(&robot), 0xF009, "the button as the key");

    // F9 on the line selected in the source, too.
    let line = SourceRef { file: 0, line: 11 };
    robot.window.panels.source.select(line);
    robot.click_toolbar("Reset");
    robot.key(Key::F9);
    let file = "prog.zap".to_string();
    assert_eq!(locations(&robot), [Location::Source { file, line: 11 }]);
    robot.key(Key::F9);
    assert_eq!(locations(&robot), []);

    // The menu of a line of the disassembly acts on that line.
    robot.right_click("LDX #$FF");
    robot.click("Toggle breakpoint");
    assert_eq!(locations(&robot), [Location::Address(0xF003)]);
    robot.window.session.toggle_breakpoint(0xF003);

    // After a click in the disassembly by instructions, also after one in
    // the toolbar.
    robot.click("LDX #$FF");
    robot.click_toolbar("Reset");
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF005, "one instruction");

    // Used again, the source steps by lines; behind another tab it does
    // not.
    robot.click_tab("Source");
    robot.click_toolbar("Reset");
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF009);
    robot.click_tab("Memory");
    robot.click_toolbar("Reset");
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF005, "only the disassembly is shown");
}

#[test]
fn a_program_of_zapc_is_shown_and_stepped_by_its_zap_lines() {
    use crate::source_files::{SourceLevel, SourceRef};
    use sbc_core::debugger::Location;
    let temp = TempDir::new("zap-level");
    let config = zap_copy(&temp);
    let mut robot = Robot::start(&config);
    robot.key(Key::F6);
    assert!(robot.session().has_zap());
    assert_eq!(robot.session().source_level(), SourceLevel::Zap);
    robot.click_tab("Source");
    robot.expect(&["prog.zap", "Zap", "Init()"]);
    robot.expect_not(&["changed since", "not found"]);
    let pc = |robot: &Robot| robot.session().machine().cpu().registers().pc;
    let at = |line: u32| SourceRef { file: 0, line };

    // The PC at `main`: its prologue belongs to `Init()` (plan step 50); a
    // click on a line gives the panel the focus.
    let main = robot.session().labels().address_of("_MAIN").unwrap();
    let mut registers = robot.session().machine().cpu().registers();
    registers.pc = main;
    robot.window.session.set_registers(registers);
    robot.frames(2);
    robot.click_at(robot.find("9  F003").middle());
    assert!(robot.window.panels.source.has_focus());

    // F10 over `Init()` to `counter += 1` (`while 1` has no code), F11 to
    // `Twice()` and into it, F10 to its next line.
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF009, "counter += 1");
    assert_eq!(robot.session().source_line_at(pc(&robot)), Some(at(11)));
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF009, "`INC _COUNTER` only shown");
    robot.expect(&["The instructions of prog.zap:11:  counter += 1"]);
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF00B, "Twice()");
    robot.key(Key::F11);
    assert_eq!(pc(&robot), 0xF010, "counter += 2");
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF014, "Store(counter)");

    // The disassembly names the `.zap` lines (the assembly lines only for
    // the block `asm`).
    robot.expect(&["; prog.zap:11", "; prog.zap:12"]);
    robot.expect_not(&["; prog.s:32", "; prog.s:35"]);

    // F9 on `while 1`: the breakpoint goes to the next line with code.
    robot.window.panels.source.select(at(10));
    robot.key(Key::F9);
    let breakpoints: Vec<Location> = robot
        .session()
        .debugger()
        .breakpoints()
        .iter()
        .map(|breakpoint| breakpoint.location.clone())
        .collect();
    assert_eq!(
        breakpoints,
        [Location::Source {
            file: "prog.zap".to_string(),
            line: 11
        }]
    );
    assert_eq!(robot.session().source_marker(at(11)), Some(true));
    robot.key(Key::F5);
    robot.wait(Duration::from_millis(30));
    assert!(!robot.session().is_running());
    assert_eq!(pc(&robot), 0xF009, "stopped on `counter += 1`");

    // The assembly level: its file, its lines in the disassembly; the
    // breakpoint on the `.zap` line stays.
    robot.pick("Zap", "Assembly");
    assert_eq!(robot.session().source_level(), SourceLevel::Assembly);
    robot.expect(&["prog.s", "; prog.s:32"]);
    robot.expect_not(&["; prog.zap:"]);
    assert_eq!(robot.session().debugger().breakpoints().len(), 1);
    // F10 by assembly lines: from `INC _COUNTER` to `JSR _TWICE`.
    robot.click_at(robot.find("32  F009").middle());
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF00B);
    robot.key(Key::F10);
    assert_eq!(pc(&robot), 0xF00E, "BRA");

    // The level is kept in the layout.
    let robot = robot.restart();
    assert_eq!(robot.session().source_level(), SourceLevel::Assembly);
}
