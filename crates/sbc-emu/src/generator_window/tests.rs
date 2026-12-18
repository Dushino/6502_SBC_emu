//! Tests of the pattern generator's window: files in memory, a machine with
//! a VIA at `$8000`, and Dear ImGui frames without a window.

use std::time::Duration;

use dear_imgui_rs::Context;
use sbc_core::config::{StartupOptions, power_on};
use sbc_core::serial::NoSerialPorts;

use super::*;
use crate::test_support::{headless_context, imgui_lock};

/// Files in memory.
struct Files(Vec<(PathBuf, String)>);

impl FileSource for Files {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.clone().into_bytes())
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    }
}

/// A machine at 1 MHz with a VIA at `$8000` running `BRA *`, with the
/// lines `more` in its configuration; the files `stim` besides.
fn session(more: &str, stim: &[(&str, &str)]) -> (Session, Files) {
    let mut rom = vec![0xEA; 0x1000];
    rom[..2].copy_from_slice(&[0x80, 0xFE]);
    rom[0xFFA..].copy_from_slice(&[0x00, 0xF0, 0x00, 0xF0, 0x00, 0xF0]);
    let config = format!(
        "CPU 65C02\nCLOCK 1MHz\n$0000-$7FFF RAM\n$8000-$800F VIA\n$F000-$FFFF ROM rom.bin\n{more}"
    );
    let mut files = vec![
        (PathBuf::from("/m/machine.cfg"), config),
        (PathBuf::from("/m/rom.bin"), String::new()),
    ];
    files.extend(
        stim.iter()
            .map(|(name, text)| (Path::new("/m").join(name), text.to_string())),
    );
    let files = Files(files);
    let options = StartupOptions {
        config: PathBuf::from("/m/machine.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    // The ROM as bytes.
    struct WithRom<'a>(&'a Files, Vec<u8>);
    impl FileSource for WithRom<'_> {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            if path == Path::new("/m/rom.bin") {
                Ok(self.1.clone())
            } else {
                self.0.read(path)
            }
        }
    }
    let setup = power_on(&options, &WithRom(&files, rom), &NoSerialPorts).unwrap();
    (Session::new(setup, Duration::ZERO), files)
}

const KBD: &str = "$device $8000\nCA1 = 0\n$wait CA2 fall\nPA = 0x41\n";

#[test]
fn a_new_file_names_the_first_device() {
    let (session, _) = session("", &[]);
    assert_eq!(
        template(&session.pin_devices()),
        "// Stimuli for sbc-emu, see docs/stimuli.md\n$device $8000          // 6522 VIA ($8000-$800F)\n"
    );
}

#[test]
fn the_table_is_started_and_shows_where_the_generator_is() {
    let (mut session, files) = session("", &[("kbd.stim", KBD)]);
    let mut window = GeneratorWindow::new(Path::new("/m"));
    window
        .open_file(Path::new("/m/kbd.stim"), &files, false)
        .unwrap();
    assert_eq!(window.table.rows().len(), 4);
    window.start(&mut session, &files);
    assert!(window.errors.is_empty(), "{:?}", window.errors);
    session.frame(&mut || Duration::from_millis(1));
    assert_eq!(window.current_lines(&session), [3], "waiting at $wait");

    // A changed table no longer shows the lines.
    window.table.set_comment(0, "the VIA");
    assert!(window.current_lines(&session).is_empty());
}

#[test]
fn mistakes_are_listed_and_nothing_starts() {
    let (mut session, files) = session("", &[]);
    let mut window = GeneratorWindow::new(Path::new("/m"));
    window.table = Table::from_text("PZ = 1\n$stimulate gone.stim\n");
    window.start(&mut session, &files);
    assert_eq!(
        window.errors,
        [
            "new.stim, line 1: 6522 VIA ($8000-$800F) has no pin or port `PZ`",
            "/m/gone.stim: entity not found"
        ]
    );
    assert!(session.generator().is_none());
}

#[test]
fn the_file_of_stimuli_is_shown_after_power_on() {
    let (session, files) = session("STIMULI kbd.stim\n", &[("kbd.stim", KBD)]);
    assert!(session.generator().unwrap().is_running());
    let mut window = GeneratorWindow::new(Path::new("/m"));
    // `follow` reads from disk; here the same through `open_file`.
    window
        .open_file(session.generator().unwrap().path(), &files, true)
        .unwrap();
    assert_eq!(window.path(), Path::new("/m/kbd.stim"));
    assert_eq!(window.started.as_deref(), Some(KBD));
}

/// One frame of the window at 800 × 600 pixels.
fn frame(context: &mut Context, window: &mut GeneratorWindow, session: &mut Session) {
    let ui = context.frame();
    window.draw(ui, session);
    let _ = context.render_legacy();
}

#[test]
fn the_window_draws_every_kind_of_row() {
    let _lock = imgui_lock();
    let mut context = headless_context();
    let (mut session, files) = session("", &[("all.stim", "")]);
    let mut window = GeneratorWindow::new(Path::new("/m"));
    window.open = true;
    window.placement = Some([[0.0, 0.0], [800.0, 600.0]]);
    window.table = Table::from_text(
        "// all kinds\n$device $8000\n#20\n#1.5us\nPA = $41\nCA1 ^= 1\nPB = *PA\n$wait CA2 rise\n\
         $repeat\n$endrep\n$repeat 3\n$endrep\n$break\n$quit\n$stimulate all.stim\nwrong line\n",
    );
    for _ in 0..3 {
        frame(&mut context, &mut window, &mut session);
    }
    window.start(&mut session, &files);
    assert_eq!(
        window.errors,
        [
            "new.stim, line 16: `wrong line` is not a command: a delay (`#20`), an assignment (`PA0 = 1`) or a directive (`$repeat 5`)"
        ]
    );
    // The wrong line corrected, all of it runs.
    window.table.set_text(15, "// fixed");
    window.start(&mut session, &files);
    assert!(window.errors.is_empty(), "{:?}", window.errors);
    for _ in 0..3 {
        frame(&mut context, &mut window, &mut session);
    }
}
