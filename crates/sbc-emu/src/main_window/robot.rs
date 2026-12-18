//! A test robot for the main window (plan step 33): it draws the whole
//! window with Dear ImGui, without a screen and without OpenGL, while the
//! machine runs on a clock the test moves; it reads the texts and colours
//! of the drawn frame and works the mouse and the keyboard, as a person
//! doing a manual check would.
//!
//! The texts are read from the vertices of the frame: every frame also
//! draws all characters of the font, each in a cell of its own, hidden under
//! the window, so the robot knows which part of the font texture is which
//! character (the texture changes when Dear ImGui adds glyphs). The font is
//! monospaced, so the spaces between the characters are counted too.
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

use dear_imgui_rs::{ConfigFlags, Context, DrawCmd, Key, MouseButton};
use sbc_core::config::{DiskFiles, StartupOptions, power_on};
use sbc_core::serial::NoSerialPorts;

use super::{Clock, MainWindow};
use crate::layout::LayoutFile;
use crate::platform;
use crate::port_view::{INPUT_COLOR_HIGH, LOW_COLOR, OUTPUT_COLOR};
use crate::session::Session;
use crate::test_support::{headless_context, imgui_lock};

/// The size of the main window, as at the first start of the emulator.
const DISPLAY_SIZE: [f32; 2] = [1280.0, 800.0];
/// Frames drawn at the start.
const STARTING_FRAMES: usize = 3;
/// The time of one frame: 60 frames per second.
const FRAME_TIME: Duration = Duration::from_nanos(16_666_667);
/// Where the characters of the font are drawn, hidden under the window:
/// each in a cell of this size, so many in a row.
const SAMPLE_POS: [f32; 2] = [8.0, 240.0];
const SAMPLE_CELL: [f32; 2] = [32.0, 40.0];
const SAMPLE_COLUMNS: usize = 36;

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
    let column = ((at[0] - SAMPLE_POS[0] + 8.0) / SAMPLE_CELL[0]).floor();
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
    /// The top left corner of its first character cell.
    pub min: [f32; 2],
    /// The bottom right corner of its last character cell.
    pub max: [f32; 2],
    /// The width of one character.
    char_width: f32,
}

impl Text {
    /// The middle of the characters from `start` (a byte offset), `len`
    /// of them.
    fn middle_at(&self, start: usize, len: usize) -> [f32; 2] {
        let chars_before = self.text[..start].chars().count() as f32;
        [
            self.min[0] + (chars_before + len.max(1) as f32 / 2.0) * self.char_width,
            (self.min[1] + self.max[1]) / 2.0,
        ]
    }

    /// The middle of the first `part` of the text.
    fn middle_of(&self, part: &str) -> [f32; 2] {
        self.middle_at(self.text.find(part).unwrap_or(0), part.chars().count())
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

/// A character found in the frame: its quad and the pen position.
struct Glyph {
    char: char,
    min: [f32; 2],
    max: [f32; 2],
    /// Where the character cell starts (the quad minus its bearing).
    pen: f32,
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
    _lock: MutexGuard<'static, ()>,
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
        };
        Self::start_with(startup, &LayoutFile::default())
    }

    /// Starts the emulator with `startup` and the layout `saved` (as read
    /// from the file next to the configuration); draws the first frames.
    pub fn start_with(startup: StartupOptions, saved: &LayoutFile) -> Self {
        let lock = imgui_lock();
        let setup = power_on(&startup, &DiskFiles, &NoSerialPorts)
            .unwrap_or_else(|error| panic!("{}: {error}", startup.config.display()));
        let mut context = headless_context();
        context.io_mut().set_display_size(DISPLAY_SIZE);
        let flags = context.io().config_flags() | ConfigFlags::DOCKING_ENABLE;
        context.io_mut().set_config_flags(flags);
        platform::apply_style(context.style_mut());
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
        let mut robot = Self {
            context,
            window,
            time,
            texts: Vec::new(),
            triangles: Vec::new(),
            open: true,
            _lock: lock,
        };
        // The layout is applied in the first frame, the panels show in the
        // next ones.
        robot.frames(STARTING_FRAMES);
        robot
    }

    /// The session of the window.
    pub fn session(&self) -> &Session {
        &self.window.session
    }

    /// Draws one frame, 1/60 s after the last one; the machine runs the
    /// cycles of that time (if it is running).
    pub fn frame(&mut self) {
        self.time.set(self.time.get() + FRAME_TIME);
        let sample = sample_chars();
        let ui = self.context.frame();
        let char_width = ui.calc_text_size("0")[0];
        let background = ui.get_background_draw_list();
        for (index, char) in sample.iter().enumerate() {
            background.add_text(sample_place(index), [1.0, 1.0, 1.0, 1.0], char.to_string());
        }
        drop(background);
        // SAFETY: no OpenGL is given.
        self.open = unsafe { self.window.draw(ui, None) };
        let frame = self.context.render_legacy();
        let (texts, triangles) = read_frame(frame.draw_data(), &sample, char_width);
        self.texts = texts;
        self.triangles = triangles;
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
        let mut texts: Vec<&Text> = self.texts.iter().collect();
        texts.sort_by(|a, b| {
            (a.min[1].round() as i32, a.min[0].round() as i32)
                .cmp(&(b.min[1].round() as i32, b.min[0].round() as i32))
        });
        let mut screen = String::new();
        let mut row = f32::NEG_INFINITY;
        for text in texts {
            if (text.min[1] - row).abs() > 4.0 {
                row = text.min[1];
                let _ = write!(screen, "\n{:4.0}:", row);
            }
            let _ = write!(screen, "  [{}]", text.text);
        }
        screen
    }

    /// Whether a text of the frame contains `text`.
    pub fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|shown| shown.text.contains(text))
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

    /// Where the dot under the pin name `pin` is (the pin's level in the
    /// windows of the VIA, PIA, CIA, RRIOT).
    pub fn dot_place(&self, pin: &str) -> [f32; 2] {
        let name = self.find_exact(pin);
        let middle = (name.min[0] + name.max[0]) / 2.0;
        let below = |triangle: &&Triangle| {
            let center = triangle.center();
            (center[0] - middle).abs() < 8.0
                && center[1] > name.max[1]
                && center[1] < name.max[1] + 24.0
        };
        let dots: Vec<[f32; 2]> = self
            .triangles
            .iter()
            .filter(below)
            .filter(|triangle| self.dot_of(triangle.color).is_some())
            .map(Triangle::center)
            .collect();
        assert!(
            !dots.is_empty(),
            "no dot under `{pin}`; the frame:{}",
            self.screen()
        );
        let count = dots.len() as f32;
        let sum = dots
            .iter()
            .fold([0.0, 0.0], |sum, dot| [sum[0] + dot[0], sum[1] + dot[1]]);
        [sum[0] / count, sum[1] / count]
    }

    /// What the dot under the pin name `pin` shows.
    pub fn dot(&self, pin: &str) -> Dot {
        let color = self.color_at(self.dot_place(pin));
        color
            .and_then(|color| self.dot_of(color))
            .unwrap_or_else(|| panic!("the dot of `{pin}` has the colour {color:?}"))
    }

    fn dot_of(&self, color: [u8; 4]) -> Option<Dot> {
        [
            (INPUT_COLOR_HIGH, Dot::HighInput),
            (OUTPUT_COLOR, Dot::HighOutput),
            (LOW_COLOR, Dot::Low),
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

    /// Clicks with `button` at `at`: moves there, presses, releases.
    pub fn click_with(&mut self, button: MouseButton, at: [f32; 2]) {
        self.move_to(at);
        self.press(button);
        self.release(button);
        self.frame();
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
        let items: Vec<[f32; 2]> = self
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
        match items.as_slice() {
            [one] => *one,
            [] => self.find(text).middle_of(text),
            _ => panic!(
                "`{text}` is shown {} times; the frame:{}",
                items.len(),
                self.screen()
            ),
        }
    }

    /// Clicks the text `text` (see [`Robot::place_of`]).
    pub fn click(&mut self, text: &str) {
        let at = self.place_of(text);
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
    /// `Key::ModShift`).
    pub fn key_with(&mut self, modifiers: &[Key], key: Key) {
        for &modifier in modifiers {
            self.context.io_mut().add_key_event(modifier, true);
        }
        self.context.io_mut().add_key_event(key, true);
        self.frame();
        self.context.io_mut().add_key_event(key, false);
        for &modifier in modifiers {
            self.context.io_mut().add_key_event(modifier, false);
        }
        self.frame();
    }

    /// Presses and releases `key`.
    pub fn key(&mut self, key: Key) {
        self.key_with(&[], key);
    }
}

/// The texts and the triangles of one colour of a frame; `sample` are the
/// characters drawn at [`sample_place`], `char_width` the width of one.
fn read_frame(
    data: &dear_imgui_rs::DrawData,
    sample: &[char],
    char_width: f32,
) -> (Vec<Text>, Vec<Triangle>) {
    // The sample: which quad of the font texture is which character, and
    // how far each starts from its pen position.
    let mut chars: HashMap<[u32; 4], (char, f32)> = HashMap::new();
    let key = |a: [f32; 2], b: [f32; 2]| {
        [
            a[0].to_bits(),
            a[1].to_bits(),
            b[0].to_bits(),
            b[1].to_bits(),
        ]
    };
    let mut glyph_lists = Vec::new();
    let mut triangles = Vec::new();
    // The sample is all of its list (the background).
    let is_sample = |vertices: &[dear_imgui_rs::DrawVert]| {
        vertices.len() >= 4 * (sample.len() / 2)
            && vertices
                .chunks(4)
                .all(|quad| sample_index(quad[0].pos).is_some_and(|index| index < sample.len()))
    };
    let sample_list = data
        .draw_lists()
        .position(|list| is_sample(list.vtx_buffer()))
        .expect("the characters of the font are drawn");
    for (number, list) in data.draw_lists().enumerate() {
        let vertices = list.vtx_buffer();
        let indices = list.idx_buffer();
        if number == sample_list {
            for quad in vertices.chunks(4) {
                let Some(index) = sample_index(quad[0].pos) else {
                    continue;
                };
                let bearing = quad[0].pos[0] - sample_place(index)[0];
                chars
                    .entry(key(quad[0].uv, quad[2].uv))
                    .or_insert((sample[index], bearing));
            }
            continue;
        }
        // Which commands draw which vertices, with which clip rectangle.
        let mut clips: Vec<Option<[f32; 4]>> = vec![None; vertices.len()];
        for command in list.commands() {
            let DrawCmd::Elements { count, cmd_params } = command else {
                continue;
            };
            let clip = cmd_params.clip_rect;
            let range = &indices[cmd_params.idx_offset..cmd_params.idx_offset + count];
            for triple in range.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| triple[i] as usize + cmd_params.vtx_offset);
                for index in [a, b, c] {
                    clips[index] = Some(clip);
                }
                let (va, vb, vc) = (vertices[a], vertices[b], vertices[c]);
                let one_colour = va.col == vb.col && vb.col == vc.col;
                let no_texture = va.uv == vb.uv && vb.uv == vc.uv;
                if one_colour && no_texture && (va.col >> 24) > 0 {
                    let col = va.col;
                    triangles.push(Triangle {
                        points: [va.pos, vb.pos, vc.pos],
                        color: [
                            col as u8,
                            (col >> 8) as u8,
                            (col >> 16) as u8,
                            (col >> 24) as u8,
                        ],
                        clip,
                    });
                }
            }
        }
        glyph_lists.push((vertices.to_vec(), clips));
    }
    let mut texts = Vec::new();
    for (vertices, clips) in &glyph_lists {
        let mut glyphs = Vec::new();
        let mut index = 0;
        while index + 4 <= vertices.len() {
            let quad = &vertices[index..index + 4];
            match chars.get(&key(quad[0].uv, quad[2].uv)) {
                Some(&(char, bearing)) => {
                    let min = quad[0].pos;
                    let max = quad[2].pos;
                    let middle = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
                    let visible = clips[index].is_some_and(|clip| in_rect(middle, clip));
                    if visible {
                        glyphs.push(Glyph {
                            char,
                            min,
                            max,
                            pen: min[0] - bearing,
                        });
                    }
                    index += 4;
                }
                None => index += 1,
            }
        }
        texts.extend(join_glyphs(&glyphs, char_width));
    }
    (texts, triangles)
}

/// The texts of a list of characters in the order drawn: a text goes on
/// while the next character is in the same line, after at most two spaces
/// (widgets side by side are farther apart, unless they are close: then
/// they are items of one text).
fn join_glyphs(glyphs: &[Glyph], char_width: f32) -> Vec<Text> {
    let mut texts: Vec<Text> = Vec::new();
    let mut last_pen = 0.0;
    for glyph in glyphs {
        let middle = (glyph.min[1] + glyph.max[1]) / 2.0;
        if let Some(text) = texts.last_mut() {
            let line_middle = text.min[1] + char_width;
            let cells = ((glyph.pen - last_pen) / char_width).round();
            if (middle - line_middle).abs() < char_width && (1.0..=3.0).contains(&cells) {
                for _ in 1..cells as usize {
                    text.text.push(' ');
                }
                text.text.push(glyph.char);
                text.max = [glyph.pen + char_width, text.max[1].max(glyph.max[1])];
                last_pen = glyph.pen;
                continue;
            }
        }
        last_pen = glyph.pen;
        texts.push(Text {
            text: glyph.char.to_string(),
            min: [glyph.pen, middle - char_width],
            max: [glyph.pen + char_width, glyph.max[1]],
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
