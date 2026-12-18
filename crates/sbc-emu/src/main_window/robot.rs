//! A test robot for the main window (plan step 33): it draws the whole
//! window with Dear ImGui, without a screen and without OpenGL, while the
//! machine runs on a clock the test moves; it reads the texts and colours
//! of the drawn frame and works the mouse and the keyboard, as a person
//! doing a manual check would.
//!
//! The texts are read from the vertices of the frame: every frame also
//! draws all characters of both fonts (of the texts and of the values), each
//! in a cell of its own, hidden under the window, so the robot knows which
//! part of the font texture is which character in which font (the texture
//! changes when Dear ImGui adds glyphs), and how wide each is: the spaces
//! between the characters are counted too.
//!
//! The events go straight into Dear ImGui: SDL, X11 and the window manager
//! are not tested.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::MutexGuard;
use std::time::Duration;

use dear_imgui_rs::{ConfigFlags, Context, DrawCmd, Key, MouseButton, Style, StyleColor};
use sbc_core::config::{DiskFiles, StartupOptions, power_on};
use sbc_core::serial::NoSerialPorts;

use super::{Clock, MainWindow};
use crate::font_window::FontWindow;
use crate::fonts::{FontSettings, TextFont};
use crate::layout::{LayoutFile, layout_path};
use crate::machine_files::Recent;
use crate::panel;
use crate::platform::{self, App, Fonts};
use crate::port_window::{KNOB_COLOR, LED_OFF_COLOR, LED_ON_COLOR, ON_COLOR};
use crate::session::Session;
use crate::test_support::imgui_lock;
use crate::theme::{self, Scheme, SchemeChoice};

/// The size of the main window, as at the first start of the emulator.
const DISPLAY_SIZE: [f32; 2] = [1280.0, 800.0];
/// Frames drawn at the start.
const STARTING_FRAMES: usize = 3;
/// The time of one frame: 60 frames per second.
const FRAME_TIME: Duration = Duration::from_nanos(16_666_667);
/// Where the characters of the font are drawn, hidden under the window:
/// each in a cell of this size, so many in a row (they must fit also into a
/// narrow window: Dear ImGui leaves out what is outside).
const SAMPLE_POS: [f32; 2] = [8.0, 240.0];
const SAMPLE_CELL: [f32; 2] = [16.0, 20.0];
const SAMPLE_COLUMNS: usize = 16;

/// The place of the character number `index` of the sample.
fn sample_place(index: usize) -> [f32; 2] {
    [
        SAMPLE_POS[0] + (index % SAMPLE_COLUMNS) as f32 * SAMPLE_CELL[0],
        SAMPLE_POS[1] + (index / SAMPLE_COLUMNS) as f32 * SAMPLE_CELL[1],
    ]
}

/// The number of the cell of the sample at `at`, if it is in one.
fn sample_index(at: [f32; 2]) -> Option<usize> {
    // A character may start a little left of its place.
    let column = ((at[0] - SAMPLE_POS[0] + 4.0) / SAMPLE_CELL[0]).floor();
    let row = ((at[1] - SAMPLE_POS[1]) / SAMPLE_CELL[1]).floor();
    (column >= 0.0 && row >= 0.0 && column < SAMPLE_COLUMNS as f32)
        .then(|| row as usize * SAMPLE_COLUMNS + column as usize)
}

/// The characters the robot can read: printable ASCII, Latin-1 and the
/// symbols the windows use. One the font does not have is drawn as `?`.
fn sample_chars() -> Vec<char> {
    (33u8..127)
        .chain(161..=255)
        .map(char::from)
        .chain("×µ±→←↑↓…–—≤≥²³½".chars())
        .collect()
}

/// A text of the frame: characters in one line, close together.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// The characters, with the spaces between them.
    pub text: String,
    /// The top left corner of its first character cell (the top of the
    /// line).
    pub min: [f32; 2],
    /// The bottom right corner of its last character cell (the bottom of
    /// the line).
    pub max: [f32; 2],
    /// The colour of each character (a space has that of the next one).
    pub colors: Vec<[u8; 4]>,
    /// Where each character is: its left and right edge.
    cells: Vec<[f32; 2]>,
    /// Whether its first character is in the font of the texts (not the
    /// font of the values; when both are one font, it counts as the font of
    /// the values).
    pub text_font: bool,
    /// The width of one character of the font of the values.
    char_width: f32,
}

impl Text {
    /// The middle of the characters from `start` (a byte offset), `len`
    /// of them.
    fn middle_at(&self, start: usize, len: usize) -> [f32; 2] {
        let first = self.text[..start].chars().count().min(self.cells.len() - 1);
        let last = (first + len.max(1) - 1).min(self.cells.len() - 1);
        [
            (self.cells[first][0] + self.cells[last][1]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
        ]
    }

    /// The middle of the first `part` of the text.
    fn middle_of(&self, part: &str) -> [f32; 2] {
        self.middle_at(self.text.find(part).unwrap_or(0), part.chars().count())
    }

    /// The middle of the whole text.
    pub fn middle(&self) -> [f32; 2] {
        [
            (self.min[0] + self.max[0]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
        ]
    }

    /// The colour of the character at the byte offset `offset`.
    fn color_at(&self, offset: usize) -> [u8; 4] {
        self.colors[self.text[..offset].chars().count()]
    }

    /// The colour of the first `part` of the text (of its first
    /// character).
    pub fn color_of(&self, part: &str) -> [u8; 4] {
        self.color_at(self.text.find(part).unwrap_or(0))
    }

    /// The words of the text (apart by spaces), each with the colour of its
    /// first character.
    pub fn words(&self) -> Vec<(&str, [u8; 4])> {
        self.word_offsets()
            .into_iter()
            .map(|(first, word)| (word, self.color_at(first)))
            .collect()
    }

    /// The middle of word `index` (see [`Text::words`]).
    pub fn word_middle(&self, index: usize) -> [f32; 2] {
        let (first, word) = self.word_offsets()[index];
        self.middle_at(first, word.chars().count())
    }

    /// The words with their byte offsets.
    fn word_offsets(&self) -> Vec<(usize, &str)> {
        let mut words = Vec::new();
        let mut start = None;
        for (offset, char) in self.text.char_indices().chain([(self.text.len(), ' ')]) {
            match (start, char == ' ') {
                (None, false) => start = Some(offset),
                (Some(first), true) => {
                    words.push((first, &self.text[first..offset]));
                    start = None;
                }
                _ => {}
            }
        }
        words
    }

    /// The left edge of the item (see [`Text::items`]) at `x`, e.g. of the
    /// box of a combo box right of its label; the left edge of the text if
    /// none is there.
    fn item_left_at(&self, x: f32) -> f32 {
        self.items()
            .into_iter()
            .map(|(offset, item)| {
                let first = self.text[..offset]
                    .chars()
                    .count()
                    .min(self.cells.len() - 1);
                let last = (first + item.chars().count().max(1) - 1).min(self.cells.len() - 1);
                (self.cells[first][0], self.cells[last][1])
            })
            .find(|(left, right)| x >= left - 4.0 && x <= right + 4.0)
            .map_or(self.min[0], |(left, _)| left)
    }

    /// The items of the text, as widgets put them side by side: parts
    /// apart by two spaces or more; with their byte offsets.
    fn items(&self) -> Vec<(usize, &str)> {
        let mut items = Vec::new();
        let mut start = 0;
        for (index, _) in self.text.match_indices("  ") {
            if index > start {
                items.push((start, self.text[start..index].trim()));
            }
            start = index + 2;
        }
        items.push((start, self.text[start..].trim()));
        items
            .into_iter()
            .filter(|(_, item)| !item.is_empty())
            .map(|(offset, item)| (offset + self.text[offset..].find(item).unwrap_or(0), item))
            .collect()
    }
}

/// A triangle of one colour (not a character), for the colour at a place.
#[derive(Debug, Clone, Copy)]
struct Triangle {
    points: [[f32; 2]; 3],
    color: [u8; 4],
    clip: [f32; 4],
}

impl Triangle {
    fn contains(&self, at: [f32; 2]) -> bool {
        let [a, b, c] = self.points;
        let side = |p: [f32; 2], q: [f32; 2]| {
            (q[0] - p[0]) * (at[1] - p[1]) - (q[1] - p[1]) * (at[0] - p[0])
        };
        let (ab, bc, ca) = (side(a, b), side(b, c), side(c, a));
        // A triangle without area (Dear ImGui makes some) contains nothing.
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-3 {
            return false;
        }
        let inside = (ab >= 0.0 && bc >= 0.0 && ca >= 0.0) || (ab <= 0.0 && bc <= 0.0 && ca <= 0.0);
        inside && in_rect(at, self.clip)
    }

    fn center(&self) -> [f32; 2] {
        let [a, b, c] = self.points;
        [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0]
    }
}

fn in_rect(at: [f32; 2], rect: [f32; 4]) -> bool {
    (rect[0]..=rect[2]).contains(&at[0]) && (rect[1]..=rect[3]).contains(&at[1])
}

/// What the dot of a pin shows, by its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    /// Green: an input at 1.
    HighInput,
    /// Amber: an output at 1.
    HighOutput,
    /// Grey: a pin at 0.
    Low,
}

/// The colour Dear ImGui draws for `color`.
pub fn rgba(color: [f32; 4]) -> [u8; 4] {
    color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
}

/// A character found in the frame: where its cell is, its colour.
struct Glyph {
    char: char,
    /// Where the character cell starts (the quad minus its bearing).
    pen: f32,
    /// The top of the line (the quad minus its offset from the top).
    top: f32,
    /// How far the pen moves after it, and the width of a space, in its font.
    advance: f32,
    space: f32,
    /// It is in the font of the texts.
    text_font: bool,
    color: [u8; 4],
}

/// A packed colour of Dear ImGui (`ImU32`, red in the lowest byte).
fn unpack(color: u32) -> [u8; 4] {
    color.to_le_bytes()
}

/// The emulator's main window driven by a test.
pub struct Robot {
    // Dropped before the lock: Dear ImGui allows one context at a time.
    context: Context,
    /// The window, with its session.
    pub window: MainWindow,
    time: Rc<Cell<Duration>>,
    /// What the last frame showed.
    texts: Vec<Text>,
    triangles: Vec<Triangle>,
    /// The window did not ask to close.
    pub open: bool,
    /// The layout the emulator started with.
    saved: LayoutFile,
    /// The font drawn with, what it is loaded from, the style without it,
    /// and the file of the settings of the program (as `~/.config/sbc-emu/
    /// settings`), if any.
    fonts: Fonts,
    loaded: FontSettings,
    base_style: Style,
    settings: Option<PathBuf>,
    /// The colour scheme drawn in, and the scheme of the desktop as the
    /// test sets it (dark at the start).
    scheme: Scheme,
    system_scheme: Scheme,
    /// The size of a character in the last frame, and of the picture of
    /// each character of the sample.
    cell: [f32; 2],
    glyphs: HashMap<char, [f32; 2]>,
    _lock: MutexGuard<'static, ()>,
}

/// Builds the font atlas again after a font was loaded: the context without
/// a window has a renderer of the old kind, which takes all glyphs at once
/// (the platform's renderer takes new glyphs while drawing).
fn build_atlas(context: &mut Context) {
    context
        .font_atlas()
        .try_claim_legacy_renderer()
        .expect("the font atlas")
        .build();
}

/// A file of the test data of `sbc-emu` (`crates/sbc-emu/tests/data/…`).
pub fn emu_data(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(path)
}

/// A file of the test data of `sbc-core` (`crates/sbc-core/tests/data/…`).
pub fn core_data(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sbc-core/tests/data")
        .join(path)
}

impl Robot {
    /// Starts the emulator with the configuration `config`, without a
    /// saved layout, as `sbc-emu <config>` the first time; draws the first
    /// frames, until the panels are in their places.
    pub fn start(config: impl Into<PathBuf>) -> Self {
        let startup = StartupOptions {
            config: config.into(),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        Self::start_with(startup, &LayoutFile::default(), None)
    }

    /// Starts the emulator with the configuration `config` and `settings`
    /// as the file of the settings of the program (the fonts, the colours).
    pub fn start_with_settings(config: impl Into<PathBuf>, settings: &Path) -> Self {
        let startup = StartupOptions {
            config: config.into(),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        Self::start_with(
            startup,
            &LayoutFile::default(),
            Some(settings.to_path_buf()),
        )
    }

    /// Starts the emulator with `startup`, the layout `saved` (as read from
    /// the file next to the configuration) and the file of the settings of
    /// the program `settings` (without it, the built-in font, the dark
    /// colours and nothing saved); draws the first frames.
    pub fn start_with(
        startup: StartupOptions,
        saved: &LayoutFile,
        settings: Option<PathBuf>,
    ) -> Self {
        let lock = imgui_lock();
        let setup = power_on(&startup, &DiskFiles, &NoSerialPorts)
            .unwrap_or_else(|error| panic!("{}: {error}", startup.config.display()));
        // A context without a window, as `headless_context`, but with the
        // font loaded as the platform loads it (Dear ImGui would add its
        // default font for the size of the display at the first build).
        let mut context = Context::create();
        context
            .set_ini_filename::<PathBuf>(None)
            .expect("no ini file");
        context.io_mut().set_delta_time(1.0 / 60.0);
        context.io_mut().set_display_size(DISPLAY_SIZE);
        let flags = context.io().config_flags() | ConfigFlags::DOCKING_ENABLE;
        context.io_mut().set_config_flags(flags);
        theme::apply_style(context.style_mut(), Scheme::Dark);
        theme::set_scheme(Scheme::Dark);
        // The font as the platform loads it.
        let base_style = context.style().clone();
        // Without settings of its own, the texts are in the font of the
        // values and the colours dark, which the checks read as they were
        // written for.
        let (font_settings, colours) = settings.as_ref().map_or_else(
            || {
                let font = FontSettings {
                    text: TextFont::Values,
                    ..FontSettings::default()
                };
                (font, SchemeChoice::Dark)
            },
            |file| {
                let text = std::fs::read_to_string(file).unwrap_or_default();
                (FontSettings::parse(&text), SchemeChoice::parse(&text))
            },
        );
        let (fonts, fonts_result) =
            platform::load_fonts(&mut context, &base_style, None, &font_settings);
        build_atlas(&mut context);
        let loaded = fonts_result.applied(&font_settings);
        if !saved.imgui.is_empty() {
            context.load_ini_settings(&saved.imgui);
        }
        let time = Rc::new(Cell::new(Duration::ZERO));
        let layout_dir = startup
            .config
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let mut window = MainWindow::new(
            Session::new(setup, Duration::ZERO),
            startup,
            Clock::Set(Rc::clone(&time)),
            !saved.imgui.trim().is_empty(),
        );
        window.restore(saved, &layout_dir);
        window.font_window = FontWindow::new(font_settings.clone());
        window.settings_path.clone_from(&settings);
        window.saved_font = font_settings;
        window.colours = colours;
        window.saved_colours = colours;
        // The configurations started last, as `run` keeps them.
        if let Some(file) = &settings {
            let recent = Recent::parse(&std::fs::read_to_string(file).unwrap_or_default());
            window.saved_recent = recent.clone();
            window.recent = recent;
            window.recent.opened(&window.startup.config);
        }
        window.font_loaded(fonts_result);
        let mut robot = Self {
            context,
            window,
            time,
            texts: Vec::new(),
            triangles: Vec::new(),
            open: true,
            saved: saved.clone(),
            fonts,
            loaded,
            base_style,
            settings,
            scheme: Scheme::Dark,
            system_scheme: Scheme::Dark,
            cell: [0.0, 0.0],
            glyphs: HashMap::new(),
            _lock: lock,
        };
        // The layout is applied in the first frame, the panels show in the
        // next ones.
        robot.frames(STARTING_FRAMES);
        robot
    }

    /// Closes the emulator and starts it again with the layout it saved,
    /// as a person would.
    pub fn restart(mut self) -> Self {
        let mut imgui = String::new();
        self.context.save_ini_settings(&mut imgui);
        let startup = self.window.startup.clone();
        let layout_dir = startup
            .config
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let file = self
            .window
            .layout_file(imgui, None, &self.saved, &layout_dir);
        let text = file.to_text("robot.cfg");
        let settings = self.settings.take();
        // Dear ImGui allows one context at a time: this one goes first.
        drop(self);
        Self::start_with(startup, &LayoutFile::parse(&text), settings)
    }

    /// Starts the machine the window switched to, as `run` does: the layout
    /// of the machine before is saved next to its configuration (or where
    /// it was saved as), the new one starts with its own layout and the
    /// settings of the program; draws the first frames.
    pub fn switched(mut self) -> Self {
        let switch = self
            .window
            .switch()
            .cloned()
            .expect("the window switches to another machine");
        let mut imgui = String::new();
        self.context.save_ini_settings(&mut imgui);
        let old_layout = self.window.layout_path.clone();
        let dir = old_layout
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let file = self.window.layout_file(imgui, None, &self.saved, &dir);
        std::fs::write(&old_layout, file.to_text("robot.cfg")).expect("the layout is saved");
        let settings = self.settings.take();
        // Dear ImGui allows one context at a time: this one goes first.
        drop(self);
        let saved = std::fs::read_to_string(layout_path(&switch.config))
            .map(|text| LayoutFile::parse(&text))
            .unwrap_or_default();
        let startup = StartupOptions {
            config: switch.config,
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let mut robot = Self::start_with(startup, &saved, settings);
        robot.window.after_start(switch.open_config_window, false);
        robot.frames(2);
        robot
    }

    /// The session of the window.
    pub fn session(&self) -> &Session {
        &self.window.session
    }

    /// The colour `color` of the style.
    pub fn style_color(&self, color: StyleColor) -> [u8; 4] {
        rgba(self.context.style().color(color))
    }

    /// Makes the main window `size` pixels large and draws two frames.
    pub fn resize(&mut self, size: [f32; 2]) {
        self.context.io_mut().set_display_size(size);
        self.frames(2);
    }

    /// The desktop changes its colour scheme to `scheme` (from the next
    /// frame).
    pub fn set_system_scheme(&mut self, scheme: Scheme) {
        self.system_scheme = scheme;
    }

    /// The colour scheme of the last frame.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Draws one frame, 1/60 s after the last one; the machine runs the
    /// cycles of that time (if it is running).
    pub fn frame(&mut self) {
        self.time.set(self.time.get() + FRAME_TIME);
        // The colours may change between frames, as on the platform.
        let system = self.system_scheme;
        let wanted = self.window.scheme(&mut || system);
        if wanted != self.scheme {
            self.scheme = wanted;
            theme::apply_style(&mut self.base_style, wanted);
            platform::size_style(&mut self.context, &self.base_style, &self.loaded);
        }
        theme::set_scheme(self.scheme);
        let sample = sample_chars();
        let ui = self.context.frame();
        // The window in the font of the texts, at the size of the style,
        // the values in theirs (as the platform draws).
        let text_font = ui.push_font_with_size(Some(self.fonts.text), 0.0);
        panel::set_fonts(self.fonts.values, self.fonts.text);
        // The sample of each font, with the width of each character.
        let mut widths = Vec::with_capacity(2 * sample.len());
        let mut spaces = [0.0; 2];
        let mut cell = [0.0; 2];
        for (number, font) in [self.fonts.values, self.fonts.text].into_iter().enumerate() {
            let _font = ui.push_font_with_size(Some(font), 0.0);
            if number == 0 {
                cell = ui.calc_text_size("0");
            }
            spaces[number] = ui.calc_text_size("a b")[0] - ui.calc_text_size("ab")[0];
            let background = ui.get_background_draw_list();
            for (index, char) in sample.iter().enumerate() {
                let text = char.to_string();
                widths.push(ui.calc_text_size(&text)[0]);
                let place = sample_place(number * sample.len() + index);
                background.add_text(place, [1.0, 1.0, 1.0, 1.0], text);
            }
        }
        // SAFETY: no OpenGL is given.
        self.open = unsafe { self.window.draw(ui, None) };
        drop(text_font);
        let frame = self.context.render_legacy();
        let fonts = SampleFonts {
            chars: &sample,
            widths: &widths,
            spaces,
            cell,
        };
        let (texts, triangles, glyphs) = read_frame(frame.draw_data(), &fonts);
        drop(frame);
        self.texts = texts;
        self.triangles = triangles;
        self.glyphs = glyphs;
        self.cell = cell;
        // Between frames the font may change, as on the platform.
        if let Some(request) = self.window.font_request() {
            if platform::reload_needed(&self.loaded, &request) {
                let (fonts, result) = platform::load_fonts(
                    &mut self.context,
                    &self.base_style,
                    Some(self.fonts),
                    &request,
                );
                build_atlas(&mut self.context);
                self.fonts = fonts;
                self.loaded = result.applied(&request);
                self.window.font_loaded(result);
            } else {
                platform::size_style(&mut self.context, &self.base_style, &request);
                self.loaded.size = request.size;
            }
        }
    }

    /// The size of a character of the font of the values (its width and the
    /// height of a line) in the last frame.
    pub fn cell(&self) -> [f32; 2] {
        self.cell
    }

    /// The size of the picture of `char` in the font of the values of the
    /// last frame (it tells one font from another of the same size).
    pub fn glyph_size(&self, char: char) -> [f32; 2] {
        self.glyphs[&char]
    }

    /// Draws `count` frames.
    pub fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame();
        }
    }

    /// Draws the frames of `time`.
    pub fn wait(&mut self, time: Duration) {
        let end = self.time.get() + time;
        while self.time.get() < end {
            self.frame();
        }
    }

    // ---- What the frame shows ----

    /// The texts of the last frame, line by line from the top, for
    /// messages of failed tests.
    pub fn screen(&self) -> String {
        let mut screen = String::new();
        for line in self.lines() {
            let _ = write!(screen, "\n{:4.0}:", line[0].min[1]);
            for text in line {
                let _ = write!(screen, "  [{}]", text.text);
            }
        }
        screen
    }

    /// The texts of the last frame in lines from the top, each from the
    /// left.
    fn lines(&self) -> Vec<Vec<&Text>> {
        let mut texts: Vec<&Text> = self.texts.iter().collect();
        texts.sort_by(|a, b| {
            (a.min[1].round() as i32, a.min[0].round() as i32)
                .cmp(&(b.min[1].round() as i32, b.min[0].round() as i32))
        });
        let mut lines: Vec<Vec<&Text>> = Vec::new();
        for text in texts {
            match lines.last_mut() {
                Some(line) if (text.min[1] - line[0].min[1]).abs() <= 4.0 => line.push(text),
                _ => lines.push(vec![text]),
            }
        }
        for line in &mut lines {
            line.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
        }
        lines
    }

    /// The first line of the frame that shows the texts `texts` one after
    /// the other (e.g. a row of a table): those texts.
    pub fn find_line(&self, texts: &[&str]) -> Option<Vec<Text>> {
        self.lines().iter().find_map(|line| {
            line.windows(texts.len())
                .find(|window| {
                    window
                        .iter()
                        .zip(texts)
                        .all(|(shown, text)| shown.text == *text)
                })
                .map(|window| window.iter().map(|&text| text.clone()).collect())
        })
    }

    /// Whether a line of the frame shows the texts `texts` one after the
    /// other.
    pub fn shows_line(&self, texts: &[&str]) -> bool {
        self.find_line(texts).is_some()
    }

    /// Whether a text of the frame contains `text`.
    pub fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|shown| shown.text.contains(text))
    }

    /// All texts of the frame that contain `text`.
    pub fn find_all(&self, text: &str) -> Vec<Text> {
        self.texts
            .iter()
            .filter(|shown| shown.text.contains(text))
            .cloned()
            .collect()
    }

    /// The one text of the frame that contains `text`; fails if there is
    /// none or more than one.
    pub fn find(&self, text: &str) -> Text {
        self.unique(text, |shown| shown.text.contains(text))
    }

    /// The one text of the frame that is exactly `text`.
    pub fn find_exact(&self, text: &str) -> Text {
        self.unique(text, |shown| shown.text == text)
    }

    fn unique(&self, text: &str, matches: impl Fn(&Text) -> bool) -> Text {
        let found: Vec<&Text> = self.texts.iter().filter(|shown| matches(shown)).collect();
        match found.as_slice() {
            [one] => (*one).clone(),
            [] => panic!("`{text}` is not shown; the frame:{}", self.screen()),
            more => panic!(
                "`{text}` is shown {} times: {:?}; the frame:{}",
                more.len(),
                more.iter().map(|shown| &shown.text).collect::<Vec<_>>(),
                self.screen()
            ),
        }
    }

    /// Fails if the frame shows any of `texts`.
    #[track_caller]
    pub fn expect_not(&self, texts: &[&str]) {
        for text in texts {
            assert!(
                !self.shows(text),
                "`{text}` is shown; the frame:{}",
                self.screen()
            );
        }
    }

    /// The colour of the text `text` (see [`Robot::place_of`]): that of its
    /// first character.
    pub fn color_of(&self, text: &str) -> [u8; 4] {
        let (shown, offset) = self.locate(text);
        shown.color_at(offset)
    }

    /// Whether the text `text` is greyed out: drawn in the colour of
    /// disabled text, or faded as a disabled widget.
    pub fn greyed(&self, text: &str) -> bool {
        let color = self.color_of(text);
        color == self.style_color(StyleColor::TextDisabled) || color[3] < 255
    }

    /// Whether the check box `label` is ticked: its box, left of the
    /// label, shows the check mark.
    pub fn ticked(&self, label: &str) -> bool {
        let (text, offset) = self.locate(label);
        let left = text.middle_at(offset, 0)[0] - text.char_width / 2.0;
        let height = text.max[1] - text.min[1];
        let check_mark = self.style_color(StyleColor::CheckMark);
        self.shows_color_in(
            check_mark,
            [
                left - 2.0 * height,
                text.min[1] - 4.0,
                left,
                text.max[1] + 4.0,
            ],
        )
    }

    /// The text right above the text that is exactly `name`, in its column
    /// (e.g. the direction of a pin, `In` or `Out`).
    pub fn above(&self, name: &str) -> Text {
        let below = self.find_exact(name);
        let middle = below.middle()[0];
        self.texts
            .iter()
            .filter(|text| {
                (text.middle()[0] - middle).abs() < 2.0 * below.char_width
                    && text.max[1] <= below.min[1] + 1.0
            })
            .max_by(|a, b| a.min[1].total_cmp(&b.min[1]))
            .cloned()
            .unwrap_or_else(|| panic!("nothing above `{name}`; the frame:{}", self.screen()))
    }

    /// The texts in the column of the text that is exactly `name` (e.g. the
    /// heading of a table), below it, from the top, as long as they follow
    /// one another (at most three lines apart).
    pub fn below(&self, name: &str) -> Vec<Text> {
        let heading = self.find_exact(name);
        let middle = heading.middle()[0];
        let line = heading.max[1] - heading.min[1];
        let mut texts: Vec<&Text> = self
            .texts
            .iter()
            .filter(|text| {
                (text.middle()[0] - middle).abs() < 2.0 * heading.char_width
                    && text.min[1] >= heading.max[1] - 1.0
                    && **text != heading
            })
            .collect();
        texts.sort_by(|a, b| a.min[1].total_cmp(&b.min[1]));
        let mut bottom = heading.max[1];
        texts
            .into_iter()
            .take_while(|text| {
                let follows = text.min[1] - bottom < 3.0 * line;
                bottom = text.max[1];
                follows
            })
            .cloned()
            .collect()
    }

    /// Fails unless the frame shows every one of `texts`.
    #[track_caller]
    pub fn expect(&self, texts: &[&str]) {
        for text in texts {
            assert!(
                self.shows(text),
                "`{text}` is not shown; the frame:{}",
                self.screen()
            );
        }
    }

    /// The colour drawn at `at` (the topmost shape of one colour there,
    /// not counting characters).
    pub fn color_at(&self, at: [f32; 2]) -> Option<[u8; 4]> {
        self.triangles
            .iter()
            .rev()
            .find(|triangle| triangle.contains(at))
            .map(|triangle| triangle.color)
    }

    /// The shapes of the colours `colors` right under the text that is
    /// exactly `name` (a pin, a bit), and the middle of all of them.
    fn shapes_below(&self, name: &str, colors: &[[f32; 4]]) -> (Vec<Triangle>, [f32; 2]) {
        let heading = self.find_exact(name);
        let middle = heading.middle()[0];
        let colors: Vec<[u8; 4]> = colors.iter().map(|color| rgba(*color)).collect();
        let shapes: Vec<Triangle> = self
            .triangles
            .iter()
            .filter(|triangle| {
                let center = triangle.center();
                (center[0] - middle).abs() < 12.0
                    && center[1] > heading.max[1]
                    && center[1] < heading.max[1] + 24.0
                    && colors.contains(&triangle.color)
            })
            .copied()
            .collect();
        assert!(
            !shapes.is_empty(),
            "nothing under `{name}`; the frame:{}",
            self.screen()
        );
        let count = shapes.len() as f32;
        let sum = shapes.iter().fold([0.0, 0.0], |sum, shape| {
            let center = shape.center();
            [sum[0] + center[0], sum[1] + center[1]]
        });
        (shapes, [sum[0] / count, sum[1] / count])
    }

    /// Where the dot under the pin name `pin` is (the pin's level in the
    /// windows of the VIA, PIA, CIA, RRIOT).
    pub fn dot_place(&self, pin: &str) -> [f32; 2] {
        let colors = self.scheme.palette();
        self.shapes_below(pin, &[colors.high, colors.output, colors.low])
            .1
    }

    /// Whether the switch under the bit name `bit` of a `PORT_IN` is on:
    /// blue with the knob on the right; off is grey with the knob on the
    /// left.
    pub fn switch(&self, bit: &str) -> bool {
        let off = self.scheme.palette().switch_off;
        let (track, middle) = self.shapes_below(bit, &[ON_COLOR, off]);
        let (_, knob) = self.shapes_below(bit, &[KNOB_COLOR]);
        let on = track[0].color == rgba(ON_COLOR);
        assert_eq!(
            on,
            knob[0] > middle[0],
            "the switch of `{bit}` is {} with the knob on the {}",
            if on { "blue" } else { "grey" },
            if knob[0] > middle[0] { "right" } else { "left" }
        );
        on
    }

    /// Where the switch under the bit name `bit` is.
    pub fn switch_place(&self, bit: &str) -> [f32; 2] {
        let off = self.scheme.palette().switch_off;
        self.shapes_below(bit, &[ON_COLOR, off]).1
    }

    /// Whether the LED under the bit name `bit` of a `PORT_OUT` is on.
    pub fn led(&self, bit: &str) -> bool {
        let (shapes, _) = self.shapes_below(bit, &[LED_ON_COLOR, LED_OFF_COLOR]);
        shapes[0].color == rgba(LED_ON_COLOR)
    }

    /// Where the vertical lines and narrow bars of the colour `color` in
    /// `rect` (left, top, right, bottom) are, from the left (e.g. the edges
    /// of a waveform).
    pub fn vertical_lines(&self, color: [u8; 4], rect: [f32; 4]) -> Vec<f32> {
        let mut lines: Vec<f32> = self
            .triangles
            .iter()
            .filter(|triangle| triangle.color == color && in_rect(triangle.center(), rect))
            .filter_map(|triangle| {
                let xs = triangle.points.map(|point| point[0]);
                let ys = triangle.points.map(|point| point[1]);
                let width = xs.iter().copied().fold(f32::MIN, f32::max)
                    - xs.iter().copied().fold(f32::MAX, f32::min);
                let height = ys.iter().copied().fold(f32::MIN, f32::max)
                    - ys.iter().copied().fold(f32::MAX, f32::min);
                (height > 4.0 && height > 3.0 * width).then(|| triangle.center()[0])
            })
            .collect();
        lines.sort_by(f32::total_cmp);
        lines.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        lines
    }

    /// The colours of the shapes drawn in `rect` (left, top, right,
    /// bottom), each once.
    pub fn colors_in(&self, rect: [f32; 4]) -> Vec<[u8; 4]> {
        let mut colors: Vec<[u8; 4]> = self
            .triangles
            .iter()
            .filter(|triangle| in_rect(triangle.center(), rect))
            .map(|triangle| triangle.color)
            .collect();
        colors.sort_unstable();
        colors.dedup();
        colors
    }

    /// Whether a shape of the colour `color` is drawn in `rect` (left, top,
    /// right, bottom), e.g. a scroll bar.
    pub fn shows_color_in(&self, color: [u8; 4], rect: [f32; 4]) -> bool {
        self.triangles
            .iter()
            .any(|triangle| triangle.color == color && in_rect(triangle.center(), rect))
    }

    /// What the dot under the pin name `pin` shows.
    pub fn dot(&self, pin: &str) -> Dot {
        let color = self.color_at(self.dot_place(pin));
        color
            .and_then(|color| self.dot_of(color))
            .unwrap_or_else(|| panic!("the dot of `{pin}` has the colour {color:?}"))
    }

    fn dot_of(&self, color: [u8; 4]) -> Option<Dot> {
        let colors = self.scheme.palette();
        [
            (colors.high, Dot::HighInput),
            (colors.output, Dot::HighOutput),
            (colors.low, Dot::Low),
        ]
        .into_iter()
        .find(|(dot, _)| rgba(*dot) == color)
        .map(|(_, dot)| dot)
    }

    // ---- The mouse and the keyboard ----

    /// Moves the mouse to `at` and draws a frame.
    pub fn move_to(&mut self, at: [f32; 2]) {
        self.context.io_mut().add_mouse_pos_event(at);
        self.frame();
    }

    /// Clicks with `button` at `at`: moves there, presses, releases; draws
    /// two frames more, as a window opened by the click shows only in the
    /// second one (Dear ImGui measures a window of automatic size first).
    pub fn click_with(&mut self, button: MouseButton, at: [f32; 2]) {
        self.move_to(at);
        self.press(button);
        self.release(button);
        self.frames(2);
    }

    /// Clicks at `at` with the left button.
    pub fn click_at(&mut self, at: [f32; 2]) {
        self.click_with(MouseButton::Left, at);
    }

    /// Where the text `text` is: the item (a part of a text two spaces or
    /// more apart from the rest, e.g. a button of the toolbar) that is
    /// exactly `text`, or else the text that contains it. Fails if there is
    /// none or more than one.
    pub fn place_of(&self, text: &str) -> [f32; 2] {
        let (shown, offset) = self.locate(text);
        shown.middle_at(offset, text.chars().count())
    }

    /// All places where an item (see [`Robot::place_of`]) that is exactly
    /// `text` is shown, from the top.
    pub fn places_of(&self, text: &str) -> Vec<[f32; 2]> {
        let mut places: Vec<[f32; 2]> = self
            .texts
            .iter()
            .flat_map(|shown| {
                shown
                    .items()
                    .into_iter()
                    .filter(|(_, item)| *item == text)
                    .map(|(offset, item)| shown.middle_at(offset, item.chars().count()))
                    .collect::<Vec<_>>()
            })
            .collect();
        places.sort_by(|a, b| a[1].total_cmp(&b[1]));
        places
    }

    /// The text of [`Robot::place_of`] and where in it `text` starts.
    fn locate(&self, text: &str) -> (Text, usize) {
        let items: Vec<(&Text, usize)> = self
            .texts
            .iter()
            .flat_map(|shown| {
                shown
                    .items()
                    .into_iter()
                    .filter(|(_, item)| *item == text)
                    .map(move |(offset, _)| (shown, offset))
            })
            .collect();
        match items.as_slice() {
            [(shown, offset)] => ((*shown).clone(), *offset),
            [] => {
                let shown = self.find(text);
                let offset = shown.text.find(text).unwrap_or(0);
                (shown, offset)
            }
            _ => panic!(
                "`{text}` is shown {} times; the frame:{}",
                items.len(),
                self.screen()
            ),
        }
    }

    /// Of the texts that contain `text`, the one nearest to the one text
    /// that contains `anchor`, e.g. in the panel the anchor is in.
    pub fn find_near(&self, text: &str, anchor: &str) -> Text {
        let anchor = self.find(anchor).middle();
        let distance = |shown: &Text| {
            let at = shown.middle_of(text);
            (at[0] - anchor[0]).hypot(at[1] - anchor[1])
        };
        self.texts
            .iter()
            .filter(|shown| shown.text.contains(text))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned()
            .unwrap_or_else(|| panic!("`{text}` is not shown; the frame:{}", self.screen()))
    }

    /// Where the text `text` nearest to `anchor` is (see
    /// [`Robot::find_near`]).
    pub fn place_near(&self, text: &str, anchor: &str) -> [f32; 2] {
        self.find_near(text, anchor).middle_of(text)
    }

    /// Clicks the text `text` nearest to `anchor` (see
    /// [`Robot::place_near`]).
    pub fn click_near(&mut self, text: &str, anchor: &str) {
        let at = self.place_near(text, anchor);
        self.click_at(at);
    }

    /// Double-clicks the text `text` (see [`Robot::place_of`]).
    pub fn double_click(&mut self, text: &str) {
        let at = self.place_of(text);
        self.double_click_at(at);
    }

    /// Double-clicks at `at`.
    pub fn double_click_at(&mut self, at: [f32; 2]) {
        self.move_to(at);
        for _ in 0..2 {
            self.press(MouseButton::Left);
            self.release(MouseButton::Left);
        }
        self.frame();
    }

    /// Types `text` into the field that has the keyboard focus, and draws
    /// two frames (a list the field opens shows in the second).
    pub fn type_text(&mut self, text: &str) {
        for char in text.chars() {
            self.context.io_mut().add_input_character(char);
        }
        self.frames(2);
    }

    /// Clicks the text `text` (see [`Robot::place_of`]).
    pub fn click(&mut self, text: &str) {
        let at = self.place_of(text);
        self.click_at(at);
    }

    /// Clicks the tab of the window `title` (its label may be cut short):
    /// a text on the colour of a tab.
    pub fn click_tab(&mut self, title: &str) {
        let tab_colors = [
            StyleColor::Tab,
            StyleColor::TabHovered,
            StyleColor::TabSelected,
            StyleColor::TabDimmed,
            StyleColor::TabDimmedSelected,
        ]
        .map(|color| self.style_color(color));
        let tabs: Vec<[f32; 2]> = self
            .texts
            .iter()
            .filter(|text| title.starts_with(&text.text))
            .filter(|text| {
                self.color_at(text.middle())
                    .is_some_and(|color| tab_colors.contains(&color))
            })
            .map(Text::middle)
            .collect();
        match tabs.as_slice() {
            [one] => self.click_at(*one),
            _ => panic!(
                "the tab `{title}` is shown {} times; the frame:{}",
                tabs.len(),
                self.screen()
            ),
        }
    }

    /// Clicks the menu `name` of the menu bar (the item of that name at the
    /// top; the toolbar has a `Run` too).
    pub fn click_menu(&mut self, name: &str) {
        let at = self
            .texts
            .iter()
            .flat_map(|text| {
                text.items()
                    .into_iter()
                    .filter(|(_, item)| *item == name)
                    .map(|(offset, item)| text.middle_at(offset, item.chars().count()))
                    .collect::<Vec<_>>()
            })
            .min_by(|a, b| a[1].total_cmp(&b[1]))
            .unwrap_or_else(|| panic!("no menu `{name}`; the frame:{}", self.screen()));
        self.click_at(at);
    }

    /// Clicks the button `label` of the toolbar.
    pub fn click_toolbar(&mut self, label: &str) {
        let toolbar = self.find("Step into");
        let item = toolbar
            .items()
            .into_iter()
            .find(|(_, item)| *item == label)
            .unwrap_or_else(|| panic!("no `{label}` in the toolbar `{}`", toolbar.text));
        let at = toolbar.middle_at(item.0, label.chars().count());
        self.click_at(at);
    }

    /// Drags with the left button from `from` to `to`, in ten steps.
    pub fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        self.move_to(from);
        self.press(MouseButton::Left);
        for step in 1..=10 {
            let part = step as f32 / 10.0;
            self.move_to([
                from[0] + (to[0] - from[0]) * part,
                from[1] + (to[1] - from[1]) * part,
            ]);
        }
        self.release(MouseButton::Left);
        self.frames(2);
    }

    /// Right-clicks the text `text` (see [`Robot::place_of`]).
    pub fn right_click(&mut self, text: &str) {
        let at = self.place_of(text);
        self.click_with(MouseButton::Right, at);
    }

    /// Right-clicks the dot of the pin `pin`.
    pub fn right_click_dot(&mut self, pin: &str) {
        let at = self.dot_place(pin);
        self.click_with(MouseButton::Right, at);
    }

    /// Clicks at `at` with `keys` held (e.g. `Key::ModShift`).
    pub fn click_holding(&mut self, keys: &[Key], at: [f32; 2]) {
        self.move_to(at);
        for &key in keys {
            self.context.io_mut().add_key_event(key, true);
        }
        self.press(MouseButton::Left);
        self.release(MouseButton::Left);
        for &key in keys {
            self.context.io_mut().add_key_event(key, false);
        }
        self.frames(2);
    }

    /// Moves the mouse to `at` and draws a frame more: a tooltip shows in
    /// the second frame (Dear ImGui measures it first).
    pub fn hover_at(&mut self, at: [f32; 2]) {
        self.move_to(at);
        self.frame();
    }

    /// Chooses `item` in the combo box that shows `shown`: opens it,
    /// turns the mouse wheel over its list until `item` shows, clicks it.
    pub fn pick(&mut self, shown: &str, item: &str) {
        let combo = self.place_of(shown);
        self.pick_at(combo, item);
    }

    /// Chooses `item` in the combo box at `combo` (see [`Robot::pick`]).
    /// The list opens below the box or above it, scrolled to the item
    /// chosen: it is turned to its start first. Its items are the texts in
    /// the column of the box that were not there before it opened.
    pub fn pick_at(&mut self, combo: [f32; 2], item: &str) {
        // The texts are in the order of the windows from the back: the
        // last one at the place is in front.
        let preview = self
            .texts
            .iter()
            .rev()
            .find(|text| in_rect(combo, [text.min[0], text.min[1], text.max[0], text.max[1]]))
            .cloned()
            .unwrap_or_else(|| panic!("no combo box at {combo:?}; the frame:{}", self.screen()));
        let line = preview.max[1] - preview.min[1];
        let left = preview.item_left_at(combo[0]);
        let before: Vec<Text> = self.texts.clone();
        self.click_at(combo);
        for turn in 0..60 {
            let list: Vec<&Text> = self
                .texts
                .iter()
                .filter(|text| {
                    let distance = (text.middle()[1] - combo[1]).abs();
                    (text.min[0] - left).abs() < 12.0
                        && distance > 4.0
                        && distance < 12.0 * line
                        && !before.contains(text)
                })
                .collect();
            if let Some(found) = list.iter().find(|text| text.text == item) {
                let at = found.middle();
                self.click_at(at);
                return;
            }
            let Some(middle) = list.get(list.len() / 2).map(|text| text.middle()) else {
                break;
            };
            self.scroll_at(middle, if turn == 0 { 50.0 } else { -1.0 });
        }
        panic!("`{item}` is not in the list; the frame:{}", self.screen());
    }

    /// Clicks the dot of the pin `pin`.
    pub fn click_dot(&mut self, pin: &str) {
        let at = self.dot_place(pin);
        self.click_at(at);
    }

    /// Moves the mouse over the dot of the pin `pin`.
    pub fn hover_dot(&mut self, pin: &str) {
        let at = self.dot_place(pin);
        self.move_to(at);
        self.frame();
    }

    /// Turns the mouse wheel over the text `text` (see
    /// [`Robot::place_of`]): `notches` up (positive) or down (negative).
    pub fn scroll_over(&mut self, text: &str, notches: f32) {
        let at = self.place_of(text);
        self.scroll_at(at, notches);
    }

    /// Turns the mouse wheel at `at`: `notches` up (positive) or down
    /// (negative).
    pub fn scroll_at(&mut self, at: [f32; 2], notches: f32) {
        self.move_to(at);
        self.context.io_mut().add_mouse_wheel_event([0.0, notches]);
        self.frames(2);
    }

    /// Presses `button` where the mouse is and draws a frame.
    pub fn press(&mut self, button: MouseButton) {
        self.context.io_mut().add_mouse_button_event(button, true);
        self.frame();
    }

    /// Releases `button` and draws a frame.
    pub fn release(&mut self, button: MouseButton) {
        self.context.io_mut().add_mouse_button_event(button, false);
        self.frame();
    }

    /// Presses and releases `key`, with `modifiers` held (`Key::ModCtrl`,
    /// `Key::ModShift`). A person presses a key a few frames after what was
    /// done before, and the next one a few frames later: a field that takes
    /// the focus back (after Enter, after a click on its list) has it only
    /// some frames later.
    pub fn key_with(&mut self, modifiers: &[Key], key: Key) {
        self.frames(2);
        for &modifier in modifiers {
            self.context.io_mut().add_key_event(modifier, true);
        }
        self.context.io_mut().add_key_event(key, true);
        self.frame();
        self.context.io_mut().add_key_event(key, false);
        for &modifier in modifiers {
            self.context.io_mut().add_key_event(modifier, false);
        }
        self.frames(3);
    }

    /// Presses `key` (and holds it) and draws a frame.
    pub fn key_down(&mut self, key: Key) {
        self.context.io_mut().add_key_event(key, true);
        self.frame();
    }

    /// Releases `key` and draws a frame.
    pub fn key_up(&mut self, key: Key) {
        self.context.io_mut().add_key_event(key, false);
        self.frame();
    }

    /// Presses and releases `key`.
    pub fn key(&mut self, key: Key) {
        self.key_with(&[], key);
    }
}

/// What the robot drew of the fonts in a frame: the characters of the
/// sample (each font draws all of them, the values first), the width of
/// each in each font, the width of a space in each, the size of a character
/// of the values (its width and the height of a line).
struct SampleFonts<'a> {
    chars: &'a [char],
    widths: &'a [f32],
    spaces: [f32; 2],
    cell: [f32; 2],
}

/// The texts and the triangles of one colour of a frame, and the size of
/// the picture of each character of the font of the values; `fonts` is the
/// sample drawn at [`sample_place`].
fn read_frame(
    data: &dear_imgui_rs::DrawData,
    fonts: &SampleFonts,
) -> (Vec<Text>, Vec<Triangle>, HashMap<char, [f32; 2]>) {
    let key = |a: [f32; 2], b: [f32; 2]| {
        [
            a[0].to_bits(),
            a[1].to_bits(),
            b[0].to_bits(),
            b[1].to_bits(),
        ]
    };
    let count = fonts.chars.len();
    // The sample is all of its list (the background): which quad of the
    // font texture is which character in which font, how far each starts
    // from its pen position and from the top of its line.
    let is_sample = |vertices: &[dear_imgui_rs::DrawVert]| {
        vertices.len() >= 4 * (count / 2)
            && vertices
                .chunks(4)
                .all(|quad| sample_index(quad[0].pos).is_some_and(|index| index < 2 * count))
    };
    let sample_list = data
        .draw_lists()
        .position(|list| is_sample(list.vtx_buffer()))
        .expect("the characters of the font are drawn");
    let mut chars: HashMap<[u32; 4], SampleChar> = HashMap::new();
    let mut sizes = HashMap::new();
    if let Some(list) = data.draw_lists().nth(sample_list) {
        for quad in list.vtx_buffer().chunks(4) {
            let Some(index) = sample_index(quad[0].pos) else {
                continue;
            };
            let place = sample_place(index);
            let font = index / count;
            let char = fonts.chars[index % count];
            // A font drawn twice (the texts in the font of the values)
            // counts as the font of the values.
            chars
                .entry(key(quad[0].uv, quad[2].uv))
                .or_insert(SampleChar {
                    char,
                    offset: [quad[0].pos[0] - place[0], quad[0].pos[1] - place[1]],
                    advance: fonts.widths[index],
                    space: fonts.spaces[font],
                    text_font: font == 1,
                });
            if font == 0 {
                sizes.insert(
                    char,
                    [
                        quad[2].pos[0] - quad[0].pos[0],
                        quad[2].pos[1] - quad[0].pos[1],
                    ],
                );
            }
        }
    }
    let mut texts = Vec::new();
    let mut triangles = Vec::new();
    for (number, list) in data.draw_lists().enumerate() {
        if number == sample_list {
            continue;
        }
        let vertices = list.vtx_buffer();
        let indices = list.idx_buffer();
        // Which commands draw which vertices, with which clip rectangle.
        let mut clips: Vec<Option<[f32; 4]>> = vec![None; vertices.len()];
        for command in list.commands() {
            let DrawCmd::Elements { count, cmd_params } = command else {
                continue;
            };
            for &index in &indices[cmd_params.idx_offset..cmd_params.idx_offset + count] {
                clips[index as usize + cmd_params.vtx_offset] = Some(cmd_params.clip_rect);
            }
        }
        // The characters.
        let mut is_glyph = vec![false; vertices.len()];
        let mut glyphs = Vec::new();
        let mut index = 0;
        while index + 4 <= vertices.len() {
            let quad = &vertices[index..index + 4];
            match chars.get(&key(quad[0].uv, quad[2].uv)) {
                Some(found) => {
                    let min = quad[0].pos;
                    let max = quad[2].pos;
                    let middle = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
                    if clips[index].is_some_and(|clip| in_rect(middle, clip)) {
                        glyphs.push(Glyph {
                            char: found.char,
                            pen: min[0] - found.offset[0],
                            top: min[1] - found.offset[1],
                            color: unpack(quad[0].col),
                            advance: found.advance,
                            space: found.space,
                            text_font: found.text_font,
                        });
                    }
                    is_glyph[index..index + 4].fill(true);
                    index += 4;
                }
                None => index += 1,
            }
        }
        texts.extend(join_glyphs(&glyphs, fonts.cell));
        // The shapes of one colour: filled ones, and lines (Dear ImGui draws
        // some with a texture), not the characters.
        for command in list.commands() {
            let DrawCmd::Elements { count, cmd_params } = command else {
                continue;
            };
            let range = &indices[cmd_params.idx_offset..cmd_params.idx_offset + count];
            for triple in range.chunks(3) {
                let corners = [0, 1, 2].map(|i| triple[i] as usize + cmd_params.vtx_offset);
                if corners.iter().all(|&corner| is_glyph[corner]) {
                    continue;
                }
                let [va, vb, vc] = corners.map(|corner| vertices[corner]);
                if va.col == vb.col && vb.col == vc.col && (va.col >> 24) > 0 {
                    triangles.push(Triangle {
                        points: [va.pos, vb.pos, vc.pos],
                        color: unpack(va.col),
                        clip: cmd_params.clip_rect,
                    });
                }
            }
        }
    }
    (texts, triangles, sizes)
}

/// A character of the sample: what it is, how far its picture starts from
/// its pen position and from the top of its line, how wide it is and a space
/// in its font, which font it is in.
struct SampleChar {
    char: char,
    offset: [f32; 2],
    advance: f32,
    space: f32,
    text_font: bool,
}

/// The texts of a list of characters in the order drawn: a text goes on
/// while the next character is in the same line, after at most two spaces
/// of its font (widgets side by side are farther apart, unless they are
/// close: then they are items of one text). `cell` is the size of a
/// character of the font of the values (the height of a line).
fn join_glyphs(glyphs: &[Glyph], cell: [f32; 2]) -> Vec<Text> {
    let [char_width, line_height] = cell;
    let mut texts: Vec<Text> = Vec::new();
    let mut last_end = 0.0;
    for glyph in glyphs {
        if let Some(text) = texts.last_mut() {
            let gap = glyph.pen - last_end;
            let spaces = (gap / glyph.space.max(1.0)).round();
            if (glyph.top - text.min[1]).abs() < 2.0 && (0.0..=2.0).contains(&spaces) {
                // The spaces share the gap.
                let width = gap / spaces.max(1.0);
                for number in 0..spaces as usize {
                    let left = last_end + number as f32 * width;
                    text.text.push(' ');
                    text.colors.push(glyph.color);
                    text.cells.push([left, left + width]);
                }
                text.text.push(glyph.char);
                text.colors.push(glyph.color);
                text.cells.push([glyph.pen, glyph.pen + glyph.advance]);
                text.max[0] = glyph.pen + glyph.advance;
                last_end = glyph.pen + glyph.advance;
                continue;
            }
        }
        last_end = glyph.pen + glyph.advance;
        texts.push(Text {
            text: glyph.char.to_string(),
            min: [glyph.pen, glyph.top],
            max: [last_end, glyph.top + line_height],
            colors: vec![glyph.color],
            cells: vec![[glyph.pen, last_end]],
            text_font: glyph.text_font,
            char_width,
        });
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_robot_reads_the_window_and_clicks() {
        let mut robot = Robot::start(emu_data("ports/ports.cfg"));
        robot.frames(5);
        robot.expect(&["File", "Run", "Messages", "Running"]);
        // The toolbar: Pause pauses.
        robot.click_toolbar("Pause");
        robot.expect(&["Paused"]);
        assert!(!robot.session().is_running());
        // Spaces are counted: the cycles are grouped by three digits.
        let cycles = robot.find("Cycles ").text;
        assert!(
            cycles
                .split_whitespace()
                .skip(1)
                .all(|group| group.len() <= 3),
            "{cycles}"
        );
        // F5 runs again.
        robot.key(Key::F5);
        robot.expect(&["Running"]);
    }

    #[test]
    fn the_time_of_the_machine_follows_the_frames() {
        let mut robot = Robot::start(emu_data("ports/ports.cfg"));
        let before = robot.session().machine().cycles();
        robot.wait(Duration::from_millis(100));
        let ran = robot.session().machine().cycles() - before;
        // 6.125 MHz: 612 500 cycles in 100 ms, give or take a frame.
        assert!((600_000..=625_000).contains(&ran), "{ran}");
    }
}
