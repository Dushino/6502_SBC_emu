//! Smoke test of the main window: `sbc-emu <config> --frames <n>` with SDL's
//! `offscreen` video driver, so no window appears. The machine is the
//! end-to-end test machine of `sbc-core` (`tests/data/g3/`). Like the user
//! interface smoke test, it needs the packages from section 6 of
//! `docs/development-setup.md` and working OpenGL (EGL) drivers.

use std::path::PathBuf;
use std::process::Command;

const G3: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../sbc-core/tests/data/g3/g3.cfg"
);

/// A settings directory of its own, removed at the end.
struct SettingsDir(PathBuf);

impl Drop for SettingsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_machine_runs_in_the_window_and_the_layout_is_saved() {
    let settings =
        SettingsDir(std::env::temp_dir().join(format!("sbc-emu-window-{}", std::process::id())));
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args([G3, "--frames", "60"])
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "sbc-emu failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stderr.is_empty(), "no errors or warnings:\n{stderr}");
    assert!(stdout.contains("Frames drawn: 60\n"), "{stdout}");
    assert!(
        stdout.contains("State: Running\n"),
        "starts running: {stdout}"
    );
    let cycles: u64 = stdout
        .lines()
        .find_map(|line| line.strip_prefix("Cycles: "))
        .expect("the cycle count")
        .replace(' ', "")
        .parse()
        .unwrap();
    assert!(cycles > 1000, "the machine ran: {cycles} cycles");

    let layouts: Vec<PathBuf> = std::fs::read_dir(settings.0.join("sbc-emu/layouts"))
        .expect("the layout directory")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(layouts.len(), 1, "{layouts:?}");
    let name = layouts[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("g3-") && name.ends_with(".ini"), "{name}");
    let layout = std::fs::read_to_string(&layouts[0]).unwrap();
    assert!(
        layout.contains("[Window][messages]"),
        "the panel is in the layout:\n{layout}"
    );
    assert!(
        layout.contains("[Docking][Data]") && layout.contains("DockSpace"),
        "the panels are docked:\n{layout}"
    );
}

#[test]
fn configuration_errors_are_reported_before_a_window_opens() {
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/check/bad.cfg"
        ))
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .output()
        .expect("sbc-emu must start");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("error: ") && stderr.contains("overlaps RAM $0000-$7FFF"),
        "{stderr}"
    );
}
