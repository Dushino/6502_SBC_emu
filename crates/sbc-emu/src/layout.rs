//! Where the windows of a configuration are kept (specification, section
//! 11): in one file next to the configuration file, with its name and the
//! extension `layout` (`machines/KIM-1/kim1.cfg` → `kim1.layout`). It holds
//! the position and size of the main window, the scale of the VGA window
//! and the look of the seven-segment displays (which Dear ImGui does not
//! keep), the settings of the logic analyser, the stimuli file of the
//! pattern generator and, at the end, the settings of Dear ImGui (the
//! panels and their docking). Earlier versions kept these as four files in
//! the user's settings directory; they are taken over once.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The user's settings directory: `$XDG_CONFIG_HOME` or `~/.config` on
/// Linux, `%APPDATA%` on Windows. `variable` reads an environment variable.
pub fn settings_home(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let present = |name: &str| variable(name).filter(|value| !value.is_empty());
    if cfg!(windows) {
        return present("APPDATA").map(PathBuf::from);
    }
    present("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| present("HOME").map(|home| PathBuf::from(home).join(".config")))
}

/// The extension of the layout file.
pub const LAYOUT_EXTENSION: &str = "layout";

/// The layout file of the configuration file `config`: next to it, with
/// its name and the extension `layout`.
pub fn layout_path(config: &Path) -> PathBuf {
    config.with_extension(LAYOUT_EXTENSION)
}

/// Where earlier versions kept the layout of the configuration file
/// `config` (an absolute path) in the settings directory `home`: the
/// configuration's file name and a hash of its full path, the extension
/// `ini` (Dear ImGui), with `window`, `analyzer` and `generator` beside it.
fn old_layout_file(home: &Path, config: &Path) -> PathBuf {
    let stem = config
        .file_stem()
        .map_or_else(|| "config".into(), |stem| stem.to_string_lossy());
    let hash = fnv1a(config.to_string_lossy().as_bytes());
    home.join("sbc-emu")
        .join("layouts")
        .join(format!("{stem}-{hash:016x}.ini"))
}

/// The only old layout file of the name of `exact` (`<name>-<hash>.ini`)
/// in its directory, whatever the hash; `None` if there are none or more.
fn only_old_layout_of_name(exact: &Path) -> Option<PathBuf> {
    let name = exact.file_name()?.to_string_lossy().into_owned();
    let stem = &name[..name.len().checked_sub("-0123456789abcdef.ini".len())?];
    let mut found = std::fs::read_dir(exact.parent()?)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name().is_some_and(|file| {
                let file = file.to_string_lossy();
                file.len() == name.len()
                    && file.starts_with(&format!("{stem}-"))
                    && file.ends_with(".ini")
            })
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The start of the sections of the emulator in a layout file; the other
/// sections (`[Window][…]`, `[Docking][…]`) are those of Dear ImGui.
const SECTION: &str = "[sbc-emu][";

/// The options of the windows and panels (section `options`): lines
/// `<key>=<value>`, a key may repeat; e.g. `disassembly.follow_pc=1`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    lines: Vec<(String, String)>,
}

impl Options {
    /// Reads the lines `<key>=<value>`; other lines are left out.
    pub fn parse(text: &str) -> Self {
        Self {
            lines: text
                .lines()
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    /// The lines.
    pub fn to_text(&self) -> String {
        self.lines
            .iter()
            .map(|(key, value)| format!("{key}={value}\n"))
            .collect()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Adds `key` with `value`.
    pub fn set(&mut self, key: &str, value: impl std::fmt::Display) {
        self.lines.push((key.to_string(), value.to_string()));
    }

    /// Adds `key` as `1` or `0`.
    pub fn set_flag(&mut self, key: &str, on: bool) {
        self.set(key, u8::from(on));
    }

    /// The value of `key` (the last one if repeated).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The value of `key` as `1` or `0`.
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        }
    }

    /// The value of `key` as a number.
    pub fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.get(key).and_then(|value| value.parse().ok())
    }

    /// The value of `key` as an address `$hhhh`.
    pub fn address(&self, key: &str) -> Option<u16> {
        self.get(key)
            .and_then(|value| value.strip_prefix('$'))
            .and_then(|digits| u16::from_str_radix(digits, 16).ok())
    }

    /// Adds `key` as an address `$hhhh`.
    pub fn set_address(&mut self, key: &str, address: u16) {
        self.set(key, format!("${address:04X}"));
    }
}

/// What a layout file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayoutFile {
    /// The main window, the VGA scale, the displays.
    pub window: WindowFile,
    /// The options of the windows and panels.
    pub options: Options,
    /// The settings of the logic analyser's window (its own text), if
    /// saved.
    pub analyzer: Option<String>,
    /// The stimuli file shown last in the pattern generator's window.
    pub generator: Option<PathBuf>,
    /// The settings of Dear ImGui (its INI text).
    pub imgui: String,
}

impl LayoutFile {
    /// Reads the text of a layout file; what is not understood is left
    /// out.
    pub fn parse(text: &str) -> Self {
        #[derive(PartialEq)]
        enum Part {
            Other,
            Window,
            Options,
            Analyzer,
            Generator,
            Imgui,
        }
        let mut part = Part::Other;
        let mut window = String::new();
        let mut options = String::new();
        let mut analyzer: Option<String> = None;
        let mut generator = None;
        let mut imgui = String::new();
        for line in text.lines() {
            if let Some(name) = line
                .strip_prefix(SECTION)
                .and_then(|rest| rest.strip_suffix(']'))
            {
                part = match name {
                    "window" => Part::Window,
                    "options" => Part::Options,
                    "analyzer" => {
                        analyzer.get_or_insert_default();
                        Part::Analyzer
                    }
                    "generator" => Part::Generator,
                    _ => Part::Other,
                };
                continue;
            }
            if line.starts_with('[') {
                part = Part::Imgui;
            }
            let text = match part {
                Part::Window => &mut window,
                Part::Options => &mut options,
                Part::Analyzer => analyzer.get_or_insert_default(),
                Part::Imgui => &mut imgui,
                Part::Generator => {
                    if let Some(file) = line.strip_prefix("file=") {
                        generator = Some(PathBuf::from(file));
                    }
                    continue;
                }
                Part::Other => continue,
            };
            text.push_str(line);
            text.push('\n');
        }
        Self {
            window: WindowFile::parse(&window),
            options: Options::parse(&options),
            analyzer,
            generator,
            imgui,
        }
    }

    /// The text of the layout file of the configuration `name`.
    pub fn to_text(&self, name: &str) -> String {
        let mut text = format!("; The windows of sbc-emu for {name}; written by the emulator.\n");
        if let Some(window) = self.window.to_text() {
            text.push_str(&format!("{SECTION}window]\n{window}"));
        }
        if !self.options.is_empty() {
            text.push_str(&format!("{SECTION}options]\n{}", self.options.to_text()));
        }
        if let Some(analyzer) = &self.analyzer {
            text.push_str(&format!("{SECTION}analyzer]\n{analyzer}"));
            if !analyzer.is_empty() && !analyzer.ends_with('\n') {
                text.push('\n');
            }
        }
        if let Some(file) = &self.generator {
            text.push_str(&format!("{SECTION}generator]\nfile={}\n", file.display()));
        }
        if !self.imgui.is_empty() {
            text.push('\n');
            text.push_str(&self.imgui);
            if !self.imgui.ends_with('\n') {
                text.push('\n');
            }
        }
        text
    }

    /// The layout an earlier version kept for the configuration `config`
    /// (an absolute path) in the settings directory `home`: that of its
    /// path or, if there is none (the configuration was moved), the only
    /// one of its name; `None` if there is none.
    pub fn from_old_files(home: &Path, config: &Path) -> Option<Self> {
        let exact = old_layout_file(home, config);
        let base = if exact.exists() || exact.with_extension("window").exists() {
            exact
        } else {
            only_old_layout_of_name(&exact)?
        };
        let read = |extension: &str| std::fs::read_to_string(base.with_extension(extension)).ok();
        let imgui = read("ini");
        let window = read("window");
        if imgui.is_none() && window.is_none() {
            return None;
        }
        Some(Self {
            window: window.map_or_else(WindowFile::default, |text| WindowFile::parse(&text)),
            options: Options::default(),
            analyzer: read("analyzer"),
            generator: read("generator").and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("file=").map(PathBuf::from))
            }),
            imgui: imgui.unwrap_or_default(),
        })
    }
}

/// Position and size of the main window on the desktop, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Whether the window is maximised.
    pub maximized: bool,
}

/// A rectangle of the desktop, e.g. the usable area of a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenArea {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

impl ScreenArea {
    fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }

    fn contains(&self, x: i64, y: i64) -> bool {
        x >= i64::from(self.x) && y >= i64::from(self.y) && x < self.right() && y < self.bottom()
    }
}

/// Smallest main window kept, in screen pixels.
const MIN_WIDTH: u32 = 200;
/// Smallest main window kept, in screen pixels.
const MIN_HEIGHT: u32 = 150;

/// Width of the left part of the title bar that must lie on one screen for
/// the saved position to be used.
const VISIBLE_TITLE: u32 = 200;

/// Where and how big the main window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The position; `None` leaves it to the desktop.
    pub position: Option<(i32, i32)>,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Whether the window opens maximised.
    pub maximized: bool,
}

/// The scale of the VGA window as saved: the one chosen in the window, and
/// `VGA_SCALE` of the configuration when it was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedScale {
    /// The scale chosen in the window.
    pub scale: u32,
    /// `VGA_SCALE` of the configuration at that time.
    pub configured: u32,
}

impl SavedScale {
    /// The scale to start with when the configuration says `configured`:
    /// the saved one, unless `VGA_SCALE` was changed in the configuration
    /// since (then the configuration wins).
    pub fn choose(saved: Option<SavedScale>, configured: u32) -> u32 {
        match saved {
            Some(saved) if saved.configured == configured => saved.scale,
            _ => configured,
        }
    }
}

/// The look of the window of a seven-segment display as saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayLook {
    /// The scale, 1 to 4.
    pub scale: u32,
    /// Whether the codes of the digits are shown.
    pub codes: bool,
}

/// The section `window` of a layout file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowFile {
    /// The main window.
    pub geometry: Option<WindowGeometry>,
    /// The VGA window.
    pub vga_scale: Option<SavedScale>,
    /// The windows of the seven-segment displays, in the order of the
    /// configuration.
    pub displays: Vec<DisplayLook>,
}

impl WindowFile {
    /// Reads the text of a window file; what is missing or not valid is
    /// `None`.
    pub fn parse(text: &str) -> Self {
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| name.trim() == key)
                .and_then(|(_, value)| value.trim().parse::<u32>().ok())
        };
        let vga_scale = value("vga_scale")
            .zip(value("vga_scale_config"))
            .map(|(scale, configured)| SavedScale { scale, configured });
        let displays = (0..)
            .map_while(|index| {
                let scale = value(&format!("display{index}_scale"))?;
                let codes = value(&format!("display{index}_codes"))?;
                Some(DisplayLook {
                    scale,
                    codes: codes == 1,
                })
            })
            .collect();
        Self {
            geometry: WindowGeometry::parse(text),
            vga_scale,
            displays,
        }
    }

    /// The text of a window file; `None` if there is nothing to save.
    pub fn to_text(&self) -> Option<String> {
        if self.geometry.is_none() && self.vga_scale.is_none() && self.displays.is_empty() {
            return None;
        }
        let mut text = self
            .geometry
            .map(WindowGeometry::to_text)
            .unwrap_or_default();
        if let Some(saved) = self.vga_scale {
            text.push_str(&format!(
                "vga_scale={}\nvga_scale_config={}\n",
                saved.scale, saved.configured
            ));
        }
        for (index, look) in self.displays.iter().enumerate() {
            text.push_str(&format!(
                "display{index}_scale={}\ndisplay{index}_codes={}\n",
                look.scale,
                u8::from(look.codes)
            ));
        }
        Some(text)
    }
}

impl WindowGeometry {
    /// Reads the text of a window file; `None` if it is not valid.
    pub fn parse(text: &str) -> Option<Self> {
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| value.trim())
        };
        let geometry = Self {
            x: value("x")?.parse().ok()?,
            y: value("y")?.parse().ok()?,
            width: value("width")?.parse().ok()?,
            height: value("height")?.parse().ok()?,
            maximized: value("maximized")? == "1",
        };
        (geometry.width >= MIN_WIDTH && geometry.height >= MIN_HEIGHT).then_some(geometry)
    }

    /// The text of a window file.
    pub fn to_text(self) -> String {
        format!(
            "x={}\ny={}\nwidth={}\nheight={}\nmaximized={}\n",
            self.x,
            self.y,
            self.width,
            self.height,
            u8::from(self.maximized)
        )
    }

    /// Where and how big the window opens on the `screens` connected now
    /// (`primary` is the main one), so that it is fully visible:
    ///
    /// - The saved position is used only if the top left corner and the
    ///   left 200 pixels of the top edge lie on one screen; the window is
    ///   then made smaller if it does not fit on that screen.
    /// - Otherwise (e.g. it was on a monitor that is unplugged now) the
    ///   desktop places it, and it is made smaller if it is larger than the
    ///   primary screen.
    pub fn placement(&self, screens: &[ScreenArea], primary: Option<ScreenArea>) -> Placement {
        let (x, y) = (i64::from(self.x), i64::from(self.y));
        let title_end = x + i64::from(VISIBLE_TITLE.min(self.width)) - 1;
        let here = screens
            .iter()
            .find(|screen| screen.contains(x, y) && screen.contains(title_end, y));
        if let Some(screen) = here {
            let width = (screen.right() - x).min(i64::from(self.width));
            let height = (screen.bottom() - y).min(i64::from(self.height));
            if width >= i64::from(MIN_WIDTH) && height >= i64::from(MIN_HEIGHT) {
                return Placement {
                    position: Some((self.x, self.y)),
                    width: width as u32,
                    height: height as u32,
                    maximized: self.maximized,
                };
            }
        }
        let (width, height) = match primary.or_else(|| screens.first().copied()) {
            Some(screen) => (self.width.min(screen.width), self.height.min(screen.height)),
            None => (self.width, self.height),
        };
        Placement {
            position: None,
            width,
            height,
            maximized: self.maximized,
        }
    }
}

/// The 64-bit FNV-1a hash: simple and the same in every build, unlike the
/// hasher of the standard library.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(
        list: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            list.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn settings_home_follows_xdg() {
        assert_eq!(
            settings_home(variables(&[
                ("XDG_CONFIG_HOME", "/xdg"),
                ("HOME", "/home/user")
            ])),
            Some(PathBuf::from("/xdg"))
        );
        assert_eq!(
            settings_home(variables(&[
                ("XDG_CONFIG_HOME", ""),
                ("HOME", "/home/user")
            ])),
            Some(PathBuf::from("/home/user/.config"))
        );
        assert_eq!(settings_home(variables(&[])), None);
    }

    #[test]
    fn the_layout_is_next_to_the_configuration() {
        assert_eq!(
            layout_path(Path::new("machines/KIM-1/kim1.cfg")),
            Path::new("machines/KIM-1/kim1.layout")
        );
        assert_eq!(
            layout_path(Path::new("/m/board")),
            Path::new("/m/board.layout")
        );
    }

    #[test]
    fn old_layout_files_were_per_configuration() {
        let home = Path::new("/home/user/.config");
        let g3 = old_layout_file(home, Path::new("/src/emu/machines/Ex65C02SBC_G3.cfg"));
        assert!(g3.starts_with("/home/user/.config/sbc-emu/layouts"));
        let name = g3.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("Ex65C02SBC_G3-"), "{name}");
        assert!(name.ends_with(".ini"), "{name}");
        assert_eq!(name.len(), "Ex65C02SBC_G3-".len() + 16 + ".ini".len());
        let other = old_layout_file(home, Path::new("/other/Ex65C02SBC_G3.cfg"));
        assert_ne!(g3, other, "same name, another directory");
    }

    #[test]
    fn a_layout_file_round_trip() {
        let layout = LayoutFile {
            window: WindowFile {
                geometry: Some(WindowGeometry {
                    x: 10,
                    y: 20,
                    width: 800,
                    height: 600,
                    maximized: false,
                }),
                vga_scale: None,
                displays: vec![DisplayLook {
                    scale: 3,
                    codes: true,
                }],
            },
            options: Options::parse("disassembly.follow_pc=0\nopen.via 8000=1\n"),
            analyzer: Some("capacity=4096\nunits=time\n".to_string()),
            generator: Some(PathBuf::from("/m/kbd [1].stim")),
            imgui: "[Window][messages]\nPos=8,546\n\n[Docking][Data]\nDockSpace ID=0x1\n"
                .to_string(),
        };
        let text = layout.to_text("kim1.cfg");
        assert_eq!(
            text,
            "; The windows of sbc-emu for kim1.cfg; written by the emulator.\n\
             [sbc-emu][window]\nx=10\ny=20\nwidth=800\nheight=600\nmaximized=0\n\
             display0_scale=3\ndisplay0_codes=1\n\
             [sbc-emu][options]\ndisassembly.follow_pc=0\nopen.via 8000=1\n\
             [sbc-emu][analyzer]\ncapacity=4096\nunits=time\n\
             [sbc-emu][generator]\nfile=/m/kbd [1].stim\n\
             \n[Window][messages]\nPos=8,546\n\n[Docking][Data]\nDockSpace ID=0x1\n"
        );
        assert_eq!(LayoutFile::parse(&text), layout);
        // Nothing to keep: only the first line.
        assert_eq!(LayoutFile::default().to_text("g3.cfg").lines().count(), 1);
        assert_eq!(LayoutFile::parse(""), LayoutFile::default());
    }

    #[test]
    fn options_by_key() {
        let mut options = Options::default();
        options.set_flag("memory.follow", true);
        options.set_address("disassembly.top", 0x8524);
        options.set("memory.view", 2);
        options.set("load.dir", "/m/a b=c");
        options.set("memory.view", 3);
        let options = Options::parse(&options.to_text());
        assert_eq!(options.flag("memory.follow"), Some(true));
        assert_eq!(options.address("disassembly.top"), Some(0x8524));
        assert_eq!(
            options.number::<usize>("memory.view"),
            Some(3),
            "the last one"
        );
        assert_eq!(options.get("load.dir"), Some("/m/a b=c"));
        assert_eq!(options.flag("load.dir"), None);
        assert_eq!(options.get("nothing"), None);
    }

    #[test]
    fn the_layout_of_an_earlier_version_is_taken_over() {
        let home = std::env::temp_dir().join(format!("sbc-emu-old-layout-{}", std::process::id()));
        let config = Path::new("/src/machines/kim1.cfg");
        assert_eq!(LayoutFile::from_old_files(&home, config), None);
        let base = old_layout_file(&home, config);
        std::fs::create_dir_all(base.parent().unwrap()).unwrap();
        std::fs::write(&base, "[Window][messages]\nPos=1,2\n").unwrap();
        std::fs::write(
            base.with_extension("window"),
            "vga_scale=2\nvga_scale_config=3\n",
        )
        .unwrap();
        std::fs::write(base.with_extension("generator"), "file=/m/a.stim\n").unwrap();
        let old = LayoutFile::from_old_files(&home, config);
        let _ = std::fs::remove_dir_all(&home);
        let old = old.expect("taken over");
        assert_eq!(old.imgui, "[Window][messages]\nPos=1,2\n");
        assert_eq!(old.analyzer, None);
        assert_eq!(old.generator, Some(PathBuf::from("/m/a.stim")));
        assert_eq!(
            old.window.vga_scale,
            Some(SavedScale {
                scale: 2,
                configured: 3
            })
        );
    }

    #[test]
    fn the_only_old_layout_of_the_name_is_taken_over_after_a_move() {
        let home =
            std::env::temp_dir().join(format!("sbc-emu-moved-layout-{}", std::process::id()));
        let before = old_layout_file(&home, Path::new("/src/machines/g3.cfg"));
        std::fs::create_dir_all(before.parent().unwrap()).unwrap();
        std::fs::write(&before, "[Window][vga]\nPos=1,2\n").unwrap();
        // Moved: another path, the same name.
        let moved = Path::new("/src/machines/g3/g3.cfg");
        let taken = LayoutFile::from_old_files(&home, moved).map(|layout| layout.imgui);
        // Another configuration of the same name: two candidates, none taken.
        let other = old_layout_file(&home, Path::new("/elsewhere/g3.cfg"));
        std::fs::write(&other, "[Window][vga]\nPos=3,4\n").unwrap();
        let ambiguous = LayoutFile::from_old_files(&home, moved);
        let unrelated = LayoutFile::from_old_files(&home, Path::new("/src/kim1.cfg"));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(taken.as_deref(), Some("[Window][vga]\nPos=1,2\n"));
        assert_eq!(ambiguous, None);
        assert_eq!(unrelated, None);
    }

    #[test]
    fn an_old_layout_with_only_the_window_file() {
        let home = std::env::temp_dir().join(format!("sbc-emu-old-window-{}", std::process::id()));
        let config = Path::new("/src/machines/kim1.cfg");
        let base = old_layout_file(&home, config);
        std::fs::create_dir_all(base.parent().unwrap()).unwrap();
        std::fs::write(
            base.with_extension("window"),
            "vga_scale=2\nvga_scale_config=3\n",
        )
        .unwrap();
        let old = LayoutFile::from_old_files(&home, config);
        let _ = std::fs::remove_dir_all(&home);
        let old = old.expect("taken over");
        assert_eq!(old.imgui, "");
        assert_eq!(old.window.vga_scale.map(|saved| saved.scale), Some(2));
        assert_eq!(old.generator, None);
    }

    #[test]
    fn window_geometry_round_trip() {
        let geometry = WindowGeometry {
            x: -1200,
            y: 35,
            width: 1280,
            height: 800,
            maximized: true,
        };
        let text = geometry.to_text();
        assert_eq!(text, "x=-1200\ny=35\nwidth=1280\nheight=800\nmaximized=1\n");
        assert_eq!(WindowGeometry::parse(&text), Some(geometry));
        assert_eq!(
            WindowGeometry::parse(" y = 5\nx=7\nheight=600\nwidth=900\nmaximized=0\n"),
            Some(WindowGeometry {
                x: 7,
                y: 5,
                width: 900,
                height: 600,
                maximized: false
            }),
            "any order, spaces"
        );
    }

    #[test]
    fn invalid_window_files_are_ignored() {
        for text in [
            "",
            "x=1\ny=2\nwidth=800\n",
            "x=a\ny=2\nwidth=800\nheight=600\nmaximized=0\n",
            "x=1\ny=2\nwidth=10\nheight=600\nmaximized=0\n",
        ] {
            assert_eq!(WindowGeometry::parse(text), None, "{text:?}");
        }
    }

    /// A laptop (1920 × 1050 usable) with an external monitor (2560 ×
    /// 1410 usable) to its right.
    const LAPTOP: ScreenArea = ScreenArea {
        x: 0,
        y: 0,
        width: 1920,
        height: 1050,
    };
    const EXTERNAL: ScreenArea = ScreenArea {
        x: 1920,
        y: 0,
        width: 2560,
        height: 1410,
    };

    fn window(x: i32, y: i32, width: u32, height: u32) -> WindowGeometry {
        WindowGeometry {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn window_on_the_external_monitor_stays_there_while_it_is_connected() {
        let placement = window(2200, 100, 1600, 1000).placement(&[LAPTOP, EXTERNAL], Some(LAPTOP));
        assert_eq!(
            placement,
            Placement {
                position: Some((2200, 100)),
                width: 1600,
                height: 1000,
                maximized: false
            }
        );
    }

    #[test]
    fn window_of_the_unplugged_monitor_opens_on_the_laptop_and_fits() {
        // Large on the external monitor, which is unplugged now.
        let placement = window(2200, 100, 2400, 1300).placement(&[LAPTOP], Some(LAPTOP));
        assert_eq!(
            placement,
            Placement {
                position: None,
                width: 1920,
                height: 1050,
                maximized: false
            },
            "placed by the desktop, as large as the laptop screen"
        );
    }

    #[test]
    fn window_is_made_smaller_to_fit_its_screen() {
        let placement = window(1000, 300, 1600, 1000).placement(&[LAPTOP], Some(LAPTOP));
        assert_eq!(placement.position, Some((1000, 300)));
        assert_eq!((placement.width, placement.height), (920, 750));
    }

    #[test]
    fn saved_position_needs_the_title_bar_on_one_screen() {
        let screens = [LAPTOP];
        let at = |x, y| {
            window(x, y, 800, 600)
                .placement(&screens, Some(LAPTOP))
                .position
        };
        assert_eq!(at(100, 100), Some((100, 100)));
        assert_eq!(
            at(1800, 100),
            None,
            "only 120 pixels of the title bar on the screen"
        );
        assert_eq!(at(-10, 100), None, "the left edge off the screen");
        assert_eq!(at(100, -40), None, "the top edge off the screen");
        assert_eq!(at(100, 1000), None, "too little of it on the screen");
        assert_eq!(at(i32::MAX, 0), None);
        assert_eq!(at(i32::MIN, 0), None);
        // Across the boundary of two screens side by side: the title bar
        // starts on the laptop and continues on the external monitor.
        assert_eq!(
            window(1800, 100, 800, 600)
                .placement(&[LAPTOP, EXTERNAL], Some(LAPTOP))
                .position,
            None
        );
    }

    #[test]
    fn without_screen_information_the_size_is_kept() {
        let placement = window(100, 100, 1280, 800).placement(&[], None);
        assert_eq!(
            placement,
            Placement {
                position: None,
                width: 1280,
                height: 800,
                maximized: false
            }
        );
        let maximized = WindowGeometry {
            maximized: true,
            ..window(100, 100, 1280, 800)
        };
        assert!(maximized.placement(&[LAPTOP], Some(LAPTOP)).maximized);
    }

    #[test]
    fn fnv1a_reference_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn the_vga_scale_is_kept_with_the_window() {
        let file = WindowFile {
            geometry: Some(WindowGeometry {
                x: 10,
                y: 20,
                width: 800,
                height: 600,
                maximized: false,
            }),
            vga_scale: Some(SavedScale {
                scale: 4,
                configured: 3,
            }),
            displays: Vec::new(),
        };
        let text = file.clone().to_text().unwrap();
        assert!(
            text.ends_with("vga_scale=4\nvga_scale_config=3\n"),
            "{text}"
        );
        assert_eq!(WindowFile::parse(&text), file);
    }

    #[test]
    fn the_looks_of_the_displays_are_kept_with_the_window() {
        let file = WindowFile {
            displays: vec![
                DisplayLook {
                    scale: 3,
                    codes: true,
                },
                DisplayLook {
                    scale: 1,
                    codes: false,
                },
            ],
            ..WindowFile::default()
        };
        let text = file.clone().to_text().unwrap();
        assert_eq!(
            text,
            "display0_scale=3\ndisplay0_codes=1\ndisplay1_scale=1\ndisplay1_codes=0\n"
        );
        assert_eq!(WindowFile::parse(&text), file);
    }

    #[test]
    fn a_window_file_of_an_older_version_has_no_scale() {
        let file = WindowFile::parse("x=1\ny=2\nwidth=800\nheight=600\nmaximized=0\n");
        assert!(file.geometry.is_some());
        assert_eq!(file.vga_scale, None);
        let only_scale = WindowFile::parse("vga_scale=2\nvga_scale_config=3\n");
        assert_eq!(only_scale.geometry, None);
        assert_eq!(
            only_scale.to_text().unwrap(),
            "vga_scale=2\nvga_scale_config=3\n"
        );
        assert_eq!(WindowFile::default().to_text(), None, "nothing to save");
    }

    #[test]
    fn the_saved_scale_unless_vga_scale_was_changed() {
        let saved = Some(SavedScale {
            scale: 5,
            configured: 3,
        });
        assert_eq!(SavedScale::choose(saved, 3), 5, "chosen in the window");
        assert_eq!(SavedScale::choose(saved, 2), 2, "VGA_SCALE changed since");
        assert_eq!(SavedScale::choose(None, 3), 3, "first start");
    }
}
