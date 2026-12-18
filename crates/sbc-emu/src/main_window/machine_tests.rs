//! Tests of the machines of the main window driven by the test robot (plan
//! step 45): open, open recent, new, save as.

use std::path::Path;

use dear_imgui_rs::Key;
use sbc_core::config::{DeviceKind, MapItem};

use super::MainWindow;
use super::checks::ports_copy;
use super::robot::Robot;
use crate::layout::layout_path;
use crate::machine_files::Recent;
use crate::platform::App;
use crate::test_support::TempDir;

/// The configurations started last, as the settings file `settings` keeps
/// them.
fn recent(settings: &Path) -> Vec<std::path::PathBuf> {
    Recent::parse(&std::fs::read_to_string(settings).unwrap())
        .paths()
        .to_vec()
}

/// The title of the main window.
fn title(window: &MainWindow) -> String {
    window.title().expect("a title")
}

/// Whether the machine of the robot has a VIA at `start`.
fn has_via_at(robot: &Robot, start: u16) -> bool {
    robot.session().config().items.iter().any(|item| {
        matches!(&item.value, MapItem::Device { range, kind: DeviceKind::Via } if range.start() == start)
    })
}

#[test]
fn another_configuration_is_opened_and_the_last_ones_are_kept() {
    let temp = TempDir::new("open-configuration");
    let a = ports_copy(&temp, "a.cfg", "");
    let b = ports_copy(&temp, "b.cfg", "$8320 - $832F VIA");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(&a, &settings);
    assert_eq!(
        recent(&settings),
        std::slice::from_ref(&a),
        "kept at the start"
    );

    // Ctrl+Shift+O: the chooser of the configurations; b is opened.
    robot.key_with(&[Key::ModCtrl, Key::ModShift], Key::O);
    robot.expect(&["Open configuration", "a.cfg", "b.cfg"]);
    robot.double_click("b.cfg");
    assert_eq!(
        robot.window.switch().map(|switch| switch.config.clone()),
        Some(b.clone())
    );
    let mut robot = robot.switched();
    assert_eq!(robot.window.startup.config, b);
    assert!(has_via_at(&robot, 0x8320));
    assert!(layout_path(&a).is_file(), "the layout of a is saved");
    assert_eq!(recent(&settings), [b.clone(), a.clone()]);
    assert_eq!(title(&robot.window), "sbc-emu - b.cfg");

    // A draft with changes: opening a recent machine asks first; Cancel
    // stays with b, Discard opens a.
    robot.key_with(&[Key::ModCtrl], Key::K);
    robot.click("System and files");
    let clock = robot.places_of("6.125MHz").pop().unwrap();
    robot.click_at(clock);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("1MHz");
    assert!(robot.window.config_window.changed());
    robot.click_menu("Machine");
    robot.click("Open recent");
    robot.click(&a.display().to_string());
    robot.expect(&["The configuration has changes that are not saved."]);
    robot.click("Cancel");
    robot.frames(2);
    assert!(robot.window.switch().is_none(), "cancelled");
    robot.click_menu("Machine");
    robot.click("Open recent");
    robot.click(&a.display().to_string());
    robot.click("Discard");
    robot.frames(2);
    assert_eq!(
        robot.window.switch().map(|switch| switch.config.clone()),
        Some(a.clone())
    );
    let robot = robot.switched();
    assert_eq!(robot.window.startup.config, a);
    assert_eq!(recent(&settings), [a.clone(), b.clone()]);
    assert!(
        std::fs::read_to_string(&b)
            .unwrap()
            .contains("CLOCK 6.125MHz"),
        "the draft was dropped"
    );
}

#[test]
fn a_configuration_that_cannot_be_built_is_not_opened() {
    let temp = TempDir::new("open-broken");
    let a = ports_copy(&temp, "a.cfg", "");
    let broken = temp.path().join("broken.cfg");
    std::fs::write(&broken, "CPU 65C02\n$0000 - $FFFF ROM missing.bin\n").unwrap();
    let mut robot = Robot::start(&a);
    robot.key_with(&[Key::ModCtrl, Key::ModShift], Key::O);
    robot.double_click("broken.cfg");
    robot.expect(&[
        "Configuration not opened",
        "missing.bin",
        "The machine runs on as before.",
    ]);
    assert!(robot.window.switch().is_none());
    robot.click("Close");
    assert!(robot.session().is_running());
}

#[test]
fn a_new_configuration_is_a_copy_that_finds_the_same_files() {
    let temp = TempDir::new("new-configuration");
    let a = ports_copy(&temp, "a.cfg", "");
    let settings = temp.path().join("settings");
    let mut robot = Robot::start_with_settings(&a, &settings);
    robot.click_menu("Machine");
    robot.click("New configuration...");
    robot.expect(&[
        "New configuration",
        "Empty: a 65C02 at 1 MHz with RAM at all addresses",
    ]);

    // A copy of the KIM-1 of the emulator, chosen in `machines/`.
    robot.click("Browse...");
    robot.expect(&["Copy of the configuration", "KIM-1/"]);
    robot.double_click("KIM-1/");
    robot.double_click("kim1.cfg");
    robot.click("Create");
    let new = temp.path().join("new.cfg");
    assert_eq!(
        robot.window.switch().map(|switch| switch.config.clone()),
        Some(new.clone())
    );
    let text = std::fs::read_to_string(&new).unwrap();
    assert!(text.contains("RIOT6530 002 ROM \""), "{text}");
    assert!(
        !text.contains("ROM \"6530-002"),
        "the ROM path is moved: {text}"
    );

    // The new machine runs, with the window Configuration open.
    let robot = robot.switched();
    assert_eq!(robot.window.startup.config, new);
    assert_eq!(
        robot.session().config().keypads.len(),
        1,
        "the keypad of the KIM-1"
    );
    assert!(robot.window.config_window.is_open());
    assert_eq!(recent(&settings)[0], new);

    // An empty one.
    let mut robot = robot;
    robot.click_menu("Machine");
    robot.click("New configuration...");
    let name = robot.places_of("new.cfg").pop().unwrap();
    robot.click_at(name);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("empty");
    robot.click("Create");
    let empty = temp.path().join("empty.cfg");
    assert_eq!(
        std::fs::read_to_string(&empty).unwrap(),
        crate::machine_files::EMPTY_CONFIG
    );
    let robot = robot.switched();
    assert_eq!(robot.session().config().items.len(), 1, "RAM only");
}

#[test]
fn saved_as_another_configuration_the_machine_goes_on_with_it() {
    let temp = TempDir::new("save-as");
    let a = ports_copy(&temp, "a.cfg", "");
    let mut robot = Robot::start(&a);
    robot.wait(std::time::Duration::from_millis(100));

    // Without a draft: the file is written, the machine runs on.
    robot.click_menu("Machine");
    robot.click("Save configuration as...");
    robot.expect(&["Save configuration as", "a-copy.cfg"]);
    let cycles = robot.session().machine().cycles();
    robot.click("Save");
    let copy = temp.path().join("a-copy.cfg");
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        std::fs::read_to_string(&a).unwrap(),
        "the same directory: the same text"
    );
    assert_eq!(robot.window.startup.config, copy);
    assert_eq!(robot.window.layout_path, layout_path(&copy));
    assert_eq!(title(&robot.window), "sbc-emu - a-copy.cfg");
    assert!(robot.window.switch().is_none(), "no new start");
    assert!(
        robot.session().machine().cycles() >= cycles,
        "no power cycle"
    );

    // With a draft: it is saved under the new name, the original stays,
    // and the machine is power cycled with it.
    robot.key_with(&[Key::ModCtrl], Key::K);
    robot.click("Add");
    let from = robot.places_of("$0000").pop().unwrap();
    robot.click_at(from);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("$8320");
    let to = robot.places_of("$00FF").pop().unwrap();
    robot.click_at(to);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("$832F");
    let combo = robot.places_of("RAM").pop().unwrap();
    robot.pick_at(combo, "VIA - 6522");
    assert_eq!(robot.window.config_window.problem(), None);
    robot.click_menu("Machine");
    robot.click("Save configuration as...");
    robot.click("Save");
    let second = temp.path().join("a-copy-copy.cfg");
    assert!(
        std::fs::read_to_string(&second)
            .unwrap()
            .contains("$8320 - $832F VIA")
    );
    assert!(!std::fs::read_to_string(&copy).unwrap().contains("$8320"));
    assert!(has_via_at(&robot, 0x8320), "power cycled with the draft");
    assert!(!robot.window.config_window.changed());
}
