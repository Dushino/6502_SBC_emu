//! Manual check UI-5: *Load program* and the power cycle, on a copy of the
//! G3 test machine whose files the test changes.

use std::path::Path;
use std::time::Duration;

use dear_imgui_rs::Key;

use crate::main_window::robot::{Robot, core_data, rgba};
use crate::test_support::TempDir;
use crate::theme::palette;

/// The G3 test machine with the program of the file formats next to it and
/// an empty directory `sub`, in a directory of its own.
fn machine() -> TempDir {
    let temp = TempDir::new("ui5");
    let g3 = core_data("g3");
    for entry in std::fs::read_dir(&g3).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, temp.path().join(path.file_name().unwrap())).unwrap();
    }
    std::fs::copy(
        core_data("formats/program.com"),
        temp.path().join("program.com"),
    )
    .unwrap();
    std::fs::create_dir(temp.path().join("sub")).unwrap();
    temp
}

/// Makes the memory panel show the view `view` (`CPU view`, `Bank 3`)
/// instead of `shown`.
fn choose_view(robot: &mut Robot, shown: &str, view: &str) {
    robot.click(shown);
    robot.click(view);
}

/// Makes the memory panel show the address `address` (e.g. `0300`) of its
/// view `view`; its *Go to* field shows `field` now.
fn show_memory(robot: &mut Robot, field: &str, view: &str, address: &str) {
    robot.click_near(field, view);
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text(&format!("${address}"));
    robot.key(Key::Enter);
}

/// The bytes of the row of the memory panel at `address`.
fn memory_row(robot: &Robot, address: &str, view: &str) -> Vec<String> {
    robot
        .find_near(&format!("{address} "), view)
        .words()
        .into_iter()
        .skip(1)
        .take(16)
        .map(|(word, _)| word.to_string())
        .collect()
}

#[test]
fn ui5_load_and_power_cycle() {
    let temp = machine();
    let dir = temp.path();
    let mut robot = Robot::start(dir.join("g3.cfg"));
    let shown_dir = |dir: &Path| dir.display().to_string();

    // 1. While running, a program cannot be loaded.
    robot.click("File");
    assert!(robot.greyed("Load program..."));
    robot.click("Machine");
    assert!(!robot.greyed("Power cycle"));
    robot.key(Key::Escape);

    // 2. Paused, Ctrl+O: the dialog in the middle, in the directory of the
    //    configuration, with the programs and directories; bank 0 offered.
    robot.key(Key::F6);
    robot.key_with(&[Key::ModCtrl], Key::O);
    let title = robot.find_exact("Load program");
    assert!((title.min[0] - 340.0).abs() < 20.0, "{title:?}");
    robot.expect(&[&shown_dir(dir), "sub/", "program.com", "bank 0"]);
    robot.expect_not(&["g3.cfg"]);

    // 3. All files.
    robot.click("All files");
    robot.expect(&["g3.cfg", "g3test.bin", "g3test.s"]);
    robot.click("All files");
    robot.expect_not(&["g3.cfg"]);

    // 4. Into `sub` and up again.
    robot.double_click("sub/");
    robot.expect(&[&shown_dir(&dir.join("sub")), "(no programs: .com, .xex)"]);
    robot.click("Up");
    robot.expect(&[&shown_dir(dir), "program.com"]);

    // 5. Loaded into bank 3: the bank has it, the CPU view shows bank 0 in
    //    the window of the bank switch and RAM BANK 0 at $4800.
    robot.click("bank 0");
    robot.click("bank 3");
    robot.double_click("program.com");
    robot.expect_not(&["sub/"]);
    robot.click("Memory");
    choose_view(&mut robot, "CPU view", "Bank 3");
    show_memory(&mut robot, "Go to address or label", "Bank 3", "0300");
    assert_eq!(
        memory_row(&robot, "0300", "Bank 3")[..12],
        [
            "A9", "42", "8D", "0B", "03", "4C", "05", "03", "53", "42", "43", "00"
        ]
    );
    show_memory(&mut robot, "$0300", "Bank 3", "02E0");
    assert_eq!(memory_row(&robot, "02E0", "Bank 3")[..2], ["00", "03"]);
    choose_view(&mut robot, "Bank 3", "CPU view");
    show_memory(&mut robot, "$02E0", "CPU view", "0300");
    assert_eq!(memory_row(&robot, "0300", "CPU view")[0], "B0");
    show_memory(&mut robot, "$0300", "CPU view", "4800");
    assert_eq!(
        memory_row(&robot, "4800", "CPU view")[..4],
        ["01", "02", "03", "04"]
    );

    // 6. Not a program: the error under the list and in the messages; the
    //    dialog stays open.
    robot.key_with(&[Key::ModCtrl], Key::O);
    robot.click("All files");
    robot.click("g3test.s");
    robot.click("Load");
    let error = "g3test.s`: not an Atari binary file";
    robot.expect(&["Load  Cancel"]);
    let colors: Vec<[u8; 4]> = robot
        .find_all(error)
        .iter()
        .map(|shown| shown.color_of(error))
        .collect();
    assert_eq!(colors.len(), 2, "in the dialog and in the messages");
    assert!(colors.contains(&rgba(palette().error)), "{colors:?}");

    // 7. A file that is not there.
    robot.click(&shown_dir(dir));
    robot.key_with(&[Key::ModCtrl], Key::A);
    robot.type_text("nothing.com");
    robot.key(Key::Enter);
    robot.expect(&["`nothing.com` does not exist"]);

    // 8. Running, nothing can be loaded.
    robot.key(Key::F5);
    assert!(robot.greyed("Load"));
    robot.expect(&[
        "`nothing.com` does not exist",
        "Pause the program (F6) to load.",
    ]);
    robot.click("Cancel");
    robot.expect_not(&["Load  Cancel"]);

    // 9. Typed into the terminal, then Ctrl+Shift+F5: the machine starts
    //    again from its files; the loaded program is gone, what the
    //    terminal shows and the messages stay.
    let hint = "Type here: keys go to the ACIA, Enter sends CR";
    robot.click("6551 ACIA");
    robot.click(hint);
    robot.type_text("abc");
    robot.wait(Duration::from_millis(100));
    robot.expect(&["abc"]);
    robot.key_with(&[Key::ModCtrl, Key::ModShift], Key::F5);
    assert!(robot.session().is_running());
    let cycles = robot.session().machine().cycles();
    assert!(cycles < 612_500, "{cycles} cycles: more than 100 ms");
    // The trace has only steps of the new run.
    robot.click("Trace");
    let now = robot.session().machine().cycles();
    let trace = robot.session().debugger().trace();
    assert!(trace.iter().all(|entry| entry.cycle <= now));
    choose_view(&mut robot, "CPU view", "Bank 3");
    assert_eq!(memory_row(&robot, "4800", "Bank 3")[0], "00");
    show_memory(&mut robot, "$4800", "Bank 3", "0300");
    assert_eq!(memory_row(&robot, "0300", "Bank 3")[0], "B3");
    robot.click("6551 ACIA");
    robot.expect(&["abc"]);
    robot.click("Messages");
    robot.expect(&[error]);

    // 10. A file of the configuration is missing: the power cycle fails and
    //     changes nothing.
    std::fs::rename(dir.join("g3test.bin"), dir.join("x.bin")).unwrap();
    let cycles = robot.session().machine().cycles();
    robot.click("Machine");
    robot.click("Power cycle");
    // The window wraps the message: its first line.
    let message = "g3.cfg:12: ROM file `g3test.bin`: No such file";
    robot.expect(&[
        "Power cycle failed",
        "Nothing was changed: the machine runs on as before.",
    ]);
    assert_eq!(robot.find_all(message).len(), 2, "in the messages too");
    assert!(robot.session().machine().cycles() > cycles, "it runs on");
    robot.click("Close");
    robot.expect_not(&["Power cycle failed"]);

    // 11. Another clock, no VIA: the program writes to nothing.
    let via = "6522 VIA ($8000-$80FF)";
    std::fs::rename(dir.join("x.bin"), dir.join("g3test.bin")).unwrap();
    let config = std::fs::read_to_string(dir.join("g3.cfg")).unwrap();
    let changed: String = config
        .replace("CLOCK 6.125MHz", "CLOCK 1MHz")
        .lines()
        .filter(|line| !line.contains(" VIA"))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(dir.join("g3.cfg"), changed).unwrap();
    robot.click("Machine");
    robot.click("Power cycle");
    robot.wait(Duration::from_secs(1));
    robot.expect_not(&["Power cycle failed", via]);
    robot.expect(&[
        "1.000 MHz (100 %)",
        "write to $8004, where nothing is connected",
    ]);

    // 12. The configuration as it was: 6.125 MHz, the VIA window back at
    //     its place.
    std::fs::write(dir.join("g3.cfg"), config).unwrap();
    robot.click("Machine");
    robot.click("Power cycle");
    robot.wait(Duration::from_secs(1));
    robot.expect(&["6.125 MHz (100 %)"]);
    let messages = robot.find_exact("Messages").min[1];
    assert_eq!(robot.find(via).min[1], messages);
}
