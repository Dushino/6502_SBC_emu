//! Smoke test of the main window: `sbc-emu <config> --frames <n>` with SDL's
//! `offscreen` video driver, so no window appears. The machine is the
//! end-to-end test machine of `sbc-core` (`tests/data/g3/`). Like the user
//! interface smoke test, it needs the packages from section 6 of
//! `docs/development-setup.md` and working OpenGL (EGL) drivers.

use std::path::PathBuf;
use std::process::Command;

use sbc_core::devices::vga::rgba;

const G3: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../sbc-core/tests/data/g3/g3.cfg"
);

/// A settings directory of its own with the layout file of the test
/// (`--layout`, so that nothing is written next to the configurations of
/// the repository), removed at the end.
struct SettingsDir(PathBuf);

impl SettingsDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sbc-emu-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The layout file of the test.
    fn layout(&self) -> PathBuf {
        self.0.join("test.layout")
    }

    /// The text of the layout file.
    fn read_layout(&self) -> String {
        std::fs::read_to_string(self.layout()).expect("the layout file")
    }
}

impl Drop for SettingsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `config` offscreen for `frames` frames with the settings directory
/// and the layout file of `settings`.
fn run_offscreen(settings: &SettingsDir, config: &str, frames: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args([config, "--frames", frames, "--layout"])
        .arg(settings.layout())
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start")
}

/// The layout file next to `config` as it is now: its content and the time
/// of its last change, or `None`s when there is none. A run by hand (e.g.
/// manual check UI-4) may have left one there; a test with `--layout` must
/// not change it.
fn layout_next_to(config: &str) -> (Option<Vec<u8>>, Option<std::time::SystemTime>) {
    let path = std::path::Path::new(config).with_extension("layout");
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    (std::fs::read(&path).ok(), modified)
}

/// Section `name` of a layout file (`window`, `analyzer`, `generator`).
fn section(layout: &str, name: &str) -> String {
    let start = format!("[sbc-emu][{name}]\n");
    let Some((_, rest)) = layout.split_once(&start) else {
        return String::new();
    };
    rest.lines()
        .take_while(|line| !line.starts_with('[') && !line.is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The part of Dear ImGui of a layout file.
fn imgui_part(layout: &str) -> String {
    layout
        .find("\n[Window]")
        .map_or_else(String::new, |start| layout[start + 1..].to_string())
}

#[test]
fn the_machine_runs_in_the_window_and_the_layout_is_saved() {
    let settings = SettingsDir::new("window");
    let next_to_config = layout_next_to(G3);
    let output = run_offscreen(&settings, G3, "60");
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

    let text = settings.read_layout();
    assert!(
        text.starts_with("; The windows of sbc-emu for g3.cfg"),
        "{text}"
    );
    assert!(
        section(&text, "window").contains("width=1280\nheight=800\n"),
        "the window position:\n{text}"
    );
    assert!(
        layout_next_to(G3) == next_to_config,
        "nothing written next to the configuration with --layout"
    );
    let layout = imgui_part(&text);
    assert!(
        layout.contains("[Window][messages]"),
        "the panel is in the layout:\n{layout}"
    );
    assert!(
        layout.contains("[Docking][Data]") && layout.contains("DockSpace"),
        "the panels are docked:\n{layout}"
    );
    for window in ["vga", "acia 8100", "via 8000", "mbank"] {
        assert!(
            layout.contains(&format!("[Window][{window}]")),
            "the peripheral window {window} is in the layout:\n{layout}"
        );
    }
    let dock = |window: &str| {
        layout
            .split("\n\n")
            .find(|section| section.starts_with(&format!("[Window][{window}]\n")))
            .and_then(|section| {
                section
                    .lines()
                    .find_map(|line| line.strip_prefix("DockId="))
            })
            .map(str::to_string)
            .unwrap_or_else(|| panic!("{window} is docked:\n{layout}"))
    };
    let (vga, memory) = (dock("vga"), dock("memory"));
    assert_eq!(
        vga.split(',').next(),
        memory.split(',').next(),
        "VGA and memory share a node"
    );
    assert!(
        vga.ends_with(",0") && memory.ends_with(",1"),
        "VGA is the first tab"
    );
    assert!(
        dock("messages").ends_with(",0"),
        "messages first at the bottom"
    );
}

#[test]
fn the_windows_of_the_ports_the_pia_and_the_cia_are_shown() {
    let settings = SettingsDir::new("ports");
    let output = run_offscreen(
        &settings,
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ports/ports.cfg"),
        "10",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    let layout = settings.read_layout();
    for window in ["port_in 8300", "port_out 8301", "pia 8304", "cia 8310"] {
        assert!(
            layout.contains(&format!("[Window][{window}]")),
            "{window} is in the layout:\n{layout}"
        );
    }
}

#[test]
fn the_window_of_a_6530_is_shown() {
    let settings = SettingsDir::new("riot");
    let output = run_offscreen(
        &settings,
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/riot/riot.cfg"),
        "10",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    let layout = settings.read_layout();
    assert!(layout.contains("[Window][riot 1740]"), "{layout}");
}

#[test]
fn the_windows_of_the_displays_are_shown_and_their_look_is_saved() {
    let settings = SettingsDir::new("display");
    let output = run_offscreen(
        &settings,
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/display/display.cfg"
        ),
        "10",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    let layout = settings.read_layout();
    for window in ["display7 0", "display7 1"] {
        assert!(
            layout.contains(&format!("[Window][{window}]")),
            "{window} is in the layout:\n{layout}"
        );
    }
    let window = section(&layout, "window");
    assert!(
        window.contains("display0_scale=2\ndisplay0_codes=0\ndisplay1_scale=2\n"),
        "{window}"
    );
}

/// The settings file `text` without the configurations started last
/// (`recent=`), and whether the test machine is the last one.
fn without_recent(text: &str) -> (String, bool) {
    let last = text
        .lines()
        .find(|line| line.starts_with("recent="))
        .is_some_and(|line| line.ends_with("/sbc-core/tests/data/g3/g3.cfg"));
    let rest = text
        .lines()
        .filter(|line| !line.starts_with("recent="))
        .map(|line| format!("{line}\n"))
        .collect();
    (rest, last)
}

/// Runs the test machine for a few frames with the settings file `text`;
/// returns the standard error and the settings file afterwards.
fn run_with_settings(name: &str, text: &str) -> (String, String) {
    let settings = SettingsDir::new(name);
    let file = settings.0.join("sbc-emu/settings");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    let output = run_offscreen(&settings, G3, "10");
    assert!(output.status.success());
    (
        String::from_utf8_lossy(&output.stderr).into_owned(),
        std::fs::read_to_string(&file).unwrap(),
    )
}

#[test]
fn the_built_in_font_at_another_size() {
    let (stderr, settings) = run_with_settings("font-size", "font=\nfont_size=18\n");
    assert_eq!(stderr, "");
    assert_eq!(
        without_recent(&settings),
        (
            "font=\nfont_size=18\ntext_font=system\ncolours=system\n".to_string(),
            true
        ),
        "written again with the configuration started"
    );
}

#[test]
fn a_missing_font_gives_a_warning_and_the_built_in_font() {
    let (stderr, settings) =
        run_with_settings("font-missing", "font=/nowhere/Mono.ttf\nfont_size=15\n");
    assert!(
        stderr.starts_with("warning: the font `/nowhere/Mono.ttf` cannot be loaded")
            && stderr.trim_end().ends_with("the built-in font is used"),
        "{stderr}"
    );
    assert_eq!(
        without_recent(&settings),
        (
            "font=\nfont_size=15\ntext_font=system\ncolours=system\n".to_string(),
            true
        ),
        "the font in use is saved"
    );
}

#[test]
fn a_missing_font_of_the_texts_gives_the_font_of_the_values() {
    let (stderr, settings) = run_with_settings(
        "text-font-missing",
        "font=\nfont_size=13\ntext_font=/nowhere/Sans.ttf\n",
    );
    assert!(
        stderr.starts_with("warning: the font `/nowhere/Sans.ttf` cannot be loaded")
            && stderr
                .trim_end()
                .ends_with("the font of the values is used"),
        "{stderr}"
    );
    assert_eq!(
        without_recent(&settings),
        (
            "font=\nfont_size=13\ntext_font=values\ncolours=system\n".to_string(),
            true
        )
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

/// Runs the test machine offscreen for a few frames with the settings
/// directory and layout of `settings`; returns the layout file.
fn run_and_read_layout(settings: &SettingsDir) -> String {
    let output = run_offscreen(settings, G3, "10");
    assert!(output.status.success());
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    settings.read_layout()
}

#[test]
fn an_undocked_panel_stays_undocked_at_the_next_start() {
    let settings = SettingsDir::new("undocked");
    let first = run_and_read_layout(&settings);
    assert!(first.contains("DockId="), "docked by default:\n{first}");

    // What Dear ImGui saves after the panel was dragged out of the main
    // window: the panel floats, the dockspace is empty.
    std::fs::write(
        settings.layout(),
        "[Window][messages]\nPos=300,200\nSize=500,150\nCollapsed=0\n\n\
         [Docking][Data]\n\
         DockSpace   ID=0x52BE8703 Window=0xD9ADAC80 Pos=8,55 Size=1264,710 CentralNode=1\n",
    )
    .unwrap();

    let second = run_and_read_layout(&settings);
    let messages = second
        .split("\n\n")
        .find(|section| section.starts_with("[Window][messages]"))
        .expect("the panel in the layout");
    assert!(!messages.contains("DockId="), "still floating:\n{second}");
    assert!(
        messages.contains("Pos=300,200"),
        "where it was left:\n{second}"
    );
}

#[test]
fn the_main_window_opens_where_it_was_closed() {
    let settings = SettingsDir::new("geometry");
    run_and_read_layout(&settings);
    // It fits on the screen of SDL's offscreen driver (1024 × 768); the
    // VGA window was set to 5 while the configuration said 3.
    let saved = "x=50\ny=40\nwidth=800\nheight=600\nmaximized=0\n\
                 vga_scale=5\nvga_scale_config=3\n";
    std::fs::write(settings.layout(), format!("[sbc-emu][window]\n{saved}")).unwrap();
    let layout = run_and_read_layout(&settings);
    assert_eq!(
        section(&layout, "window"),
        saved,
        "opened at the saved place, size and scale, saved again unchanged"
    );
}

#[test]
fn a_changed_vga_scale_of_the_configuration_wins() {
    let settings = SettingsDir::new("scale");
    let first = run_and_read_layout(&settings);
    assert!(
        section(&first, "window").ends_with("vga_scale=3\nvga_scale_config=3\n"),
        "the scale of the configuration at the first start"
    );
    // Saved when the configuration said 2; it says 3 now.
    std::fs::write(
        settings.layout(),
        "[sbc-emu][window]\nvga_scale=6\nvga_scale_config=2\n",
    )
    .unwrap();
    let text = section(&run_and_read_layout(&settings), "window");
    assert!(
        text.ends_with("vga_scale=3\nvga_scale_config=3\n"),
        "{text}"
    );
}

#[test]
fn a_tiny_saved_panel_gets_its_minimum_size_back() {
    let settings = SettingsDir::new("tiny");
    run_and_read_layout(&settings);
    // A floating panel made too small to grab (as seen in the manual check).
    std::fs::write(
        settings.layout(),
        "[Window][messages]\nPos=300,200\nSize=170,30\nCollapsed=0\n\n\
         [Docking][Data]\n\
         DockSpace   ID=0x52BE8703 Window=0xD9ADAC80 Pos=8,55 Size=1264,710 CentralNode=1\n",
    )
    .unwrap();
    let layout = run_and_read_layout(&settings);
    assert!(layout.contains("Size=320,120"), "{layout}");
}

#[test]
fn a_screenshot_of_the_last_frame_is_saved() {
    let settings = SettingsDir::new("screenshot");
    let file = settings.0.join("shot.ppm");
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args([G3, "--frames", "30", "--screenshot"])
        .arg(&file)
        .arg("--layout")
        .arg(settings.layout())
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let picture = std::fs::read(&file).unwrap();
    let header = b"P6\n1280 800\n255\n";
    assert_eq!(&picture[..header.len()], header, "the default window size");
    assert_eq!(picture.len(), header.len() + 1280 * 800 * 3);
    let (pixels, _) = picture[header.len()..].as_chunks::<3>();
    assert!(
        pixels
            .iter()
            .any(|pixel| pixel.iter().any(|&byte| byte > 100)),
        "something was drawn"
    );
    // The VGA window is shown: the test ROM clears the screen to
    // background $51 and writes a title on background $C0 (pure blue,
    // which the user interface itself does not use).
    let count = |color: u8| {
        let [red, green, blue, _] = rgba(color);
        pixels
            .iter()
            .filter(|&&pixel| pixel == [red, green, blue])
            .count()
    };
    assert!(count(0xC0) > 1000, "the title: {} pixels", count(0xC0));
    assert!(count(0x51) > 20_000, "the screen: {} pixels", count(0x51));
}

#[test]
fn the_logic_analysers_settings_are_read_and_saved_again() {
    let settings = SettingsDir::new("analyser");
    let first = run_and_read_layout(&settings);
    assert!(
        !first.contains("[sbc-emu][analyzer]"),
        "nothing to save:\n{first}"
    );

    // The settings in the layout, as the window saves them.
    let text = "capacity=65536\nunits=time\n\
        lane=pin IRQ @ 6522 VIA ($8000-$80FF)\n\
        lane=bus PB PB0,PB1,PB2,PB3,PB4,PB5,PB6,PB7 @ 6522 VIA ($8000-$80FF)\n\
        lane=registers @ 6551 ACIA ($8100-$81FF)\n\
        trigger=access\ntrigger_edge=falling IRQ @ 6522 VIA ($8000-$80FF)\n\
        trigger_address=$8100\ntrigger_access=read\ntrigger_value=\n\
        trigger_after=2.5\ntrigger_unit=ms\ntrigger_stop=0\n";
    std::fs::write(
        settings.layout(),
        format!("{first}[sbc-emu][analyzer]\n{text}"),
    )
    .unwrap();
    // No warnings: the devices and pins are found.
    let layout = run_and_read_layout(&settings);
    assert_eq!(section(&layout, "analyzer"), text, "saved as read");
}

#[test]
fn a_stimuli_file_of_the_configuration_runs_and_is_remembered() {
    let settings = SettingsDir::new("stimuli");
    let dir = settings.0.join("machine");
    std::fs::create_dir_all(&dir).unwrap();
    let rom = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../sbc-core/tests/data/g3/g3test.bin"
    );
    let config = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/ports/ports.cfg"
    ))
    .unwrap()
    .replace("../../../../sbc-core/tests/data/g3/g3test.bin", rom);
    std::fs::write(dir.join("ports.cfg"), format!("{config}STIMULI kbd.stim\n")).unwrap();
    std::fs::write(
        dir.join("kbd.stim"),
        "$device $8000\n$repeat\n  $wait IRQ fall\n  CA1 ^= 1\n$endrep\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .arg(dir.join("ports.cfg"))
        .args(["--frames", "20"])
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    // Without --layout the layout is next to the configuration; the file
    // in its directory is remembered relative to it.
    let layout = std::fs::read_to_string(dir.join("ports.layout")).unwrap();
    assert_eq!(section(&layout, "generator"), "file=kbd.stim\n");
}

#[test]
fn the_layout_of_an_earlier_version_is_taken_over_once() {
    let settings = SettingsDir::new("old-layout");
    let dir = settings.0.join("machine");
    std::fs::create_dir_all(&dir).unwrap();
    let rom = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../sbc-core/tests/data/g3/g3test.bin"
    );
    let config = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/ports/ports.cfg"
    ))
    .unwrap()
    .replace("../../../../sbc-core/tests/data/g3/g3test.bin", rom);
    let config_file = dir.join("ports.cfg");
    std::fs::write(&config_file, config).unwrap();
    // What earlier versions kept in the settings directory: the name and a
    // hash (FNV-1a) of the full path.
    let full = std::fs::canonicalize(&config_file).unwrap();
    let hash = full
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    let old = settings
        .0
        .join(format!("sbc-emu/layouts/ports-{hash:016x}.ini"));
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(
        &old,
        "[Window][messages]\nPos=300,200\nSize=500,150\nCollapsed=0\n\n\
         [Docking][Data]\n\
         DockSpace   ID=0x52BE8703 Window=0xD9ADAC80 Pos=8,55 Size=1264,710 CentralNode=1\n",
    )
    .unwrap();
    std::fs::write(
        old.with_extension("window"),
        "x=50\ny=40\nwidth=800\nheight=600\nmaximized=0\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .arg(&config_file)
        .args(["--frames", "5"])
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    let layout = std::fs::read_to_string(dir.join("ports.layout")).unwrap();
    assert!(
        section(&layout, "window").starts_with("x=50\ny=40\nwidth=800\nheight=600\n"),
        "{layout}"
    );
    let messages = imgui_part(&layout);
    let messages = messages
        .split("\n\n")
        .find(|part| part.starts_with("[Window][messages]"))
        .expect("the panel");
    assert!(
        messages.contains("Pos=300,200") && !messages.contains("DockId="),
        "still floating where it was:\n{layout}"
    );
    assert!(old.exists(), "the old files stay");
}

#[test]
fn the_options_of_the_panels_are_read_and_saved_again() {
    let settings = SettingsDir::new("options");
    let first = run_and_read_layout(&settings);
    let defaults = section(&first, "options");
    for line in [
        "open.registers=1\n",
        "open.vga=1\n",
        "speed=1\n",
        "disassembly.follow_pc=1\n",
        "memory.view=0\n",
        "event.RomWrite=message=1 stop=0\n",
        "event.InvalidOpcode=message=1 stop=1\n",
    ] {
        assert!(defaults.contains(line), "{line}in:\n{defaults}");
    }
    // Changed as the user would.
    let changed = defaults
        .replace("open.registers=1\n", "open.registers=0\n")
        .replace("open.vga=1\n", "open.vga=0\n")
        .replace("speed=1\n", "speed=1000\n")
        .replace("disassembly.follow_pc=1\n", "disassembly.follow_pc=0\n")
        .replace("memory.view=0\n", "memory.view=2\n")
        .replace(
            "event.RomWrite=message=1 stop=0\n",
            "event.RomWrite=message=0 stop=1\n",
        )
        .replace(
            "event.InvalidOpcode=message=1 stop=1\n",
            "event.InvalidOpcode=message=0 stop=0\n",
        );
    let disassembly_top = changed
        .lines()
        .find(|line| line.starts_with("disassembly.top="))
        .unwrap()
        .to_string();
    let changed = changed
        .replace(&disassembly_top, "disassembly.top=$8524")
        .replace("disassembly.goto=\n", "disassembly.goto=_RESET\n");
    std::fs::write(settings.layout(), format!("[sbc-emu][options]\n{changed}")).unwrap();
    let saved = section(&run_and_read_layout(&settings), "options");
    for line in [
        "open.registers=0\n",
        "open.vga=0\n",
        "speed=1000\n",
        "disassembly.follow_pc=0\n",
        "disassembly.top=$8524\n",
        "disassembly.goto=_RESET\n",
        "memory.view=2\n",
        "event.RomWrite=message=0 stop=1\n",
        // The invalid opcode always gives a message and stops.
        "event.InvalidOpcode=message=1 stop=1\n",
    ] {
        assert!(saved.contains(line), "{line}in:\n{saved}");
    }
}

/// Runs `sbc-emu` without a configuration offscreen for a few frames with
/// the settings directory of `settings`.
fn run_without_configuration(settings: &SettingsDir) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args(["--frames", "5"])
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .env("XDG_CONFIG_HOME", &settings.0)
        .output()
        .expect("sbc-emu must start")
}

#[test]
fn without_a_configuration_the_empty_machine_is_started() {
    let settings = SettingsDir::new("no-configuration");
    let output = run_without_configuration(&settings);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("Frames drawn: 5\n"), "{stdout}");
    let empty = settings.0.join("sbc-emu/empty.cfg");
    assert!(
        std::fs::read_to_string(&empty)
            .unwrap()
            .contains("$0000 - $FFFF RAM"),
        "the empty machine is made"
    );
    assert!(
        settings.0.join("sbc-emu/empty.layout").is_file(),
        "its layout is saved"
    );
}

#[test]
fn without_a_configuration_the_last_one_is_started() {
    let settings = SettingsDir::new("last-configuration");
    let config = settings.0.join("ports.cfg");
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/ports/ports.cfg"
    ))
    .unwrap()
    .replace(
        "../../../../sbc-core/tests/data/g3/g3test.bin",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../sbc-core/tests/data/g3/g3test.bin"
        ),
    );
    std::fs::write(&config, text).unwrap();
    let file = settings.0.join("sbc-emu/settings");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("recent={}\n", config.display())).unwrap();
    let output = run_without_configuration(&settings);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        settings.0.join("ports.layout").is_file(),
        "the last configuration ran: its layout is saved"
    );
    assert!(!settings.0.join("sbc-emu/empty.cfg").exists());
}
