//! The window of a seven-segment display (specification, section 7.11): a
//! dark panel with the digits slanted, segments as elongated hexagons and
//! a round decimal point; a lit segment glows, an unlit one stays dark but
//! visible, the brightness (over the last 20 ms of emulated time) blends
//! between them. The scale (1 to 4) and *Show codes* (the code of each
//! digit under it) are saved with the layout; a tooltip tells about the
//! digit under the mouse.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::config::DisplayColor;
use sbc_core::display7::{DigitView, Display7, PERSISTENCE_MS, SEGMENT_NAMES};

use crate::layout::DisplayLook;
use crate::panel;
use crate::session::Session;

/// The largest scale.
pub const MAX_SCALE: u32 = 4;
/// The scale of a new window.
pub const DEFAULT_SCALE: u32 = 2;

/// The slant of the digits: tan 8°.
const SLANT: f32 = 0.1405;
/// The height of a digit at scale 1, in pixels.
const HEIGHT: f32 = 30.0;
/// The width of a digit at scale 1.
const WIDTH: f32 = 16.0;
/// The thickness of a segment at scale 1.
const THICKNESS: f32 = 3.4;
/// The space between the ends of two segments at scale 1.
const GAP: f32 = 0.7;
/// From one digit to the next at scale 1.
const PITCH: f32 = 26.0;
/// The space added between groups of digits at scale 1.
const GROUP_GAP: f32 = 12.0;
/// The margin of the panel at scale 1.
const MARGIN: f32 = 10.0;
/// The gamma of the eye: a dimly lit segment looks brighter than its share.
const GAMMA: f32 = 2.2;

const PANEL_COLOR: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
const FRAME_COLOR: [f32; 4] = [0.32, 0.32, 0.35, 1.0];
const CODE_COLOR: [f32; 4] = [0.6, 0.6, 0.62, 1.0];

/// The colours of a lit and an unlit segment.
fn colors(color: DisplayColor) -> ([f32; 3], [f32; 3]) {
    match color {
        DisplayColor::Red => ([1.0, 0.16, 0.1], [0.2, 0.045, 0.04]),
        DisplayColor::Green => ([0.3, 1.0, 0.32], [0.05, 0.17, 0.06]),
        DisplayColor::Yellow => ([1.0, 0.86, 0.18], [0.19, 0.16, 0.04]),
        DisplayColor::Blue => ([0.32, 0.58, 1.0], [0.05, 0.09, 0.21]),
    }
}

/// How bright a segment lit `brightness` of the time (0 to 1) looks.
pub fn perceived(brightness: f32) -> f32 {
    brightness.clamp(0.0, 1.0).powf(1.0 / GAMMA)
}

/// The colour of a segment that looks `look` bright (0 to 1).
pub fn segment_color(color: DisplayColor, look: f32) -> [f32; 4] {
    let (lit, unlit) = colors(color);
    let mix = |channel: usize| unlit[channel] + (lit[channel] - unlit[channel]) * look;
    [mix(0), mix(1), mix(2), 1.0]
}

/// The left edge of digit `digit` from the left of the first, at scale 1:
/// the groups (sizes, left to right) are kept apart.
pub fn digit_offset(digit: usize, groups: &[usize]) -> f32 {
    let mut gaps = 0;
    let mut end = 0;
    for size in groups {
        end += size;
        if digit >= end {
            gaps += 1;
        } else {
            break;
        }
    }
    digit as f32 * PITCH + gaps as f32 * GROUP_GAP
}

/// The size of the panel at scale 1 for `digits` digits in `groups`, with
/// a line of codes of `code_height` (0: none).
pub fn panel_size(digits: usize, groups: &[usize], code_height: f32) -> [f32; 2] {
    let width = digit_offset(digits.saturating_sub(1), groups) + PITCH + HEIGHT * SLANT;
    [
        width + 2.0 * MARGIN - (PITCH - WIDTH) + THICKNESS * 2.0,
        HEIGHT + 2.0 * MARGIN + code_height,
    ]
}

/// The hexagon of a segment from `from` to `to` (horizontal or vertical),
/// `thickness` thick, in the upright digit (y down).
fn hexagon(from: [f32; 2], to: [f32; 2], thickness: f32) -> [[f32; 2]; 6] {
    let half = thickness / 2.0;
    if from[1] == to[1] {
        let y = from[1];
        [
            [from[0], y],
            [from[0] + half, y - half],
            [to[0] - half, y - half],
            [to[0], y],
            [to[0] - half, y + half],
            [from[0] + half, y + half],
        ]
    } else {
        let x = from[0];
        [
            [x, from[1]],
            [x + half, from[1] + half],
            [x + half, to[1] - half],
            [x, to[1]],
            [x - half, to[1] - half],
            [x - half, from[1] + half],
        ]
    }
}

/// The ends of segment `segment` (0: a … 6: g) in the upright digit at
/// scale 1.
fn segment_ends(segment: usize) -> ([f32; 2], [f32; 2]) {
    let (left, right) = (0.0, WIDTH);
    let (top, middle, bottom) = (0.0, HEIGHT / 2.0, HEIGHT);
    match segment {
        0 => ([left + GAP, top], [right - GAP, top]),
        1 => ([right, top + GAP], [right, middle - GAP]),
        2 => ([right, middle + GAP], [right, bottom - GAP]),
        3 => ([left + GAP, bottom], [right - GAP, bottom]),
        4 => ([left, middle + GAP], [left, bottom - GAP]),
        5 => ([left, top + GAP], [left, middle - GAP]),
        _ => ([left + GAP, middle], [right - GAP, middle]),
    }
}

/// The polygon of segment `segment` of a digit whose upright box has its
/// top left corner at `origin`, at `scale`, `grow` pixels thicker (for the
/// glow): slanted.
pub fn segment_polygon(origin: [f32; 2], scale: f32, segment: usize, grow: f32) -> Vec<[f32; 2]> {
    let (from, to) = segment_ends(segment);
    let horizontal = from[1] == to[1];
    let extend = grow / 2.0 / scale;
    let (from, to) = if horizontal {
        ([from[0] - extend, from[1]], [to[0] + extend, to[1]])
    } else {
        ([from[0], from[1] - extend], [to[0], to[1] + extend])
    };
    hexagon(from, to, THICKNESS + grow / scale)
        .iter()
        .map(|[x, y]| {
            [
                origin[0] + (x + (HEIGHT - y) * SLANT) * scale,
                origin[1] + y * scale,
            ]
        })
        .collect()
}

/// The code of a digit as shown under it: `$4F`, or `--` if it was not
/// selected.
pub fn code_text(code: Option<u8>) -> String {
    code.map_or_else(|| "--".to_string(), |code| format!("${code:02X}"))
}

/// The tooltip of digit `digit`.
pub fn digit_tooltip(display: &Display7, digit: usize, view: &DigitView) -> String {
    let selected = format!(
        "Selected {:.1} % of the last {PERSISTENCE_MS} ms",
        view.selected * 100.0
    );
    let code = match view.code {
        Some(code) => {
            let lit: Vec<&str> = SEGMENT_NAMES
                .iter()
                .enumerate()
                .filter(|(segment, _)| code & 1 << segment != 0)
                .map(|(_, name)| *name)
                .collect();
            let lit = if lit.is_empty() {
                "none lit".to_string()
            } else {
                lit.join(" ")
            };
            format!("Code ${code:02X}: {lit}")
        }
        None => "Not selected".to_string(),
    };
    format!(
        "Digit {digit}: {}\n{selected}\n{code}",
        display.digit_rule(digit)
    )
}

/// The preview of `display` in the configuration window: all its segments
/// lit (`8.` in every digit, the point only with its pin), in its colour
/// and groups; the tooltip of a digit tells its pins.
pub fn draw_preview(ui: &Ui, display: &Display7) {
    let lit = DigitView {
        segments: [1.0; 8],
        selected: 1.0,
        code: Some(0xFF),
    };
    let picture = vec![lit; display.setup().digits];
    if let Some(digit) = draw_panel(ui, display, &picture, DEFAULT_SCALE as f32, false) {
        ui.tooltip_text(preview_tooltip(display, digit));
    }
}

/// The tooltip of digit `digit` in the preview: the pins that select it
/// and the pins of its segments.
pub fn preview_tooltip(display: &Display7, digit: usize) -> String {
    let setup = display.setup();
    let segments: Vec<String> = setup
        .segment_pins
        .names
        .iter()
        .zip(SEGMENT_NAMES)
        .map(|(pin, segment)| format!("{segment} {pin}"))
        .collect();
    let level = if setup.segment_high { "high" } else { "low" };
    format!(
        "Digit {digit}: {}\nSegments: {} of {}, lit while {level}",
        display.digit_rule(digit),
        segments.join(", "),
        setup.segment_pins.device
    )
}

/// The window of display `index` and what it keeps between frames.
pub struct Display7Window {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    index: usize,
    scale: u32,
    codes: bool,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
}

impl Display7Window {
    /// The window of display `index` of the machine.
    pub fn new(index: usize, display: &Display7) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("display7 {index}"),
                &format!(
                    "Display {} ({})",
                    index + 1,
                    display.setup().segment_pins.device
                ),
            ),
            index,
            scale: DEFAULT_SCALE,
            codes: false,
            #[cfg(test)]
            placement: None,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Its scale and whether it shows the codes.
    pub fn look(&self) -> DisplayLook {
        DisplayLook {
            scale: self.scale,
            codes: self.codes,
        }
    }

    /// Sets the scale (1 to [`MAX_SCALE`]) and whether it shows the codes.
    pub fn set_look(&mut self, look: DisplayLook) {
        self.scale = look.scale.clamp(1, MAX_SCALE);
        self.codes = look.codes;
    }

    /// Takes over the open state and the look of the window of the machine
    /// before a power cycle.
    pub fn keep_from(&mut self, old: &Display7Window) {
        self.open = old.open;
        self.set_look(old.look());
    }

    /// Draws the window (if open).
    pub fn draw(&mut self, ui: &Ui, session: &Session) {
        if !self.open {
            return;
        }
        let Some(display) = session.machine().displays().get(self.index) else {
            return;
        };
        let picture = display.picture(session.machine().cycles());
        let key = self.key.clone();
        let mut open = self.open;
        let window = panel::window(ui, &key, &mut open);
        #[cfg(test)]
        let window = match self.placement {
            Some([position, size]) => window
                .position(position, dear_imgui_rs::Condition::Always)
                .size(size, dear_imgui_rs::Condition::Always),
            None => window,
        };
        window.build(|| {
            ui.set_next_item_width(panel::px(ui, 100.0));
            panel::slider(ui, "Scale", &mut self.scale, 1, MAX_SCALE);
            ui.same_line();
            ui.checkbox("Show codes", &mut self.codes);
            // The codes in the font of the values.
            let values = panel::values_font(ui);
            let hovered = draw_panel(ui, display, &picture, self.scale as f32, self.codes);
            drop(values);
            if let Some(digit) = hovered {
                ui.tooltip_text(digit_tooltip(display, digit, &picture[digit]));
            }
            ui.spacing();
            let _wrap = ui.push_text_wrap_pos(0.0);
            ui.text_disabled(display.rule());
        });
        self.open = open;
    }
}

/// Draws the panel with the digits; returns the digit under the mouse.
fn draw_panel(
    ui: &Ui,
    display: &Display7,
    picture: &[DigitView],
    scale: f32,
    codes: bool,
) -> Option<usize> {
    let setup = display.setup();
    let code_height = if codes {
        (ui.text_line_height() + 4.0) / scale
    } else {
        0.0
    };
    let [width, height] = panel_size(setup.digits, &setup.groups, code_height);
    let size = [width * scale, height * scale];
    ui.invisible_button("##display", size);
    let hovered = ui.is_item_hovered();
    let [left, top] = ui.item_rect_min();
    let mouse = ui.io().mouse_pos();
    let digit_left = |digit: usize| left + (MARGIN + digit_offset(digit, &setup.groups)) * scale;
    let mut under = None;
    ui.with_window_draw_list(|draw| {
        draw.add_rect([left, top], [left + size[0], top + size[1]], PANEL_COLOR)
            .filled(true)
            .rounding(4.0 * scale)
            .build();
        draw.add_rect([left, top], [left + size[0], top + size[1]], FRAME_COLOR)
            .rounding(4.0 * scale)
            .thickness(scale.max(1.0))
            .build();
        for (digit, view) in picture.iter().enumerate() {
            let origin = [digit_left(digit), top + MARGIN * scale];
            if hovered
                && mouse[0] >= origin[0] - 3.0 * scale
                && mouse[0] < origin[0] + (PITCH - 3.0) * scale
            {
                under = Some(digit);
            }
            let look = |segment: usize| perceived(view.segments[segment]);
            // The glow first, under the segments.
            for segment in 0..7 {
                let look = look(segment);
                if look > 0.0 {
                    let [r, g, b] = colors(setup.color).0;
                    let glow = segment_polygon(origin, scale, segment, 3.0 * scale);
                    draw.add_polyline(glow, [r, g, b, 0.22 * look])
                        .filled(true)
                        .build();
                }
            }
            for segment in 0..7 {
                let polygon = segment_polygon(origin, scale, segment, 0.0);
                draw.add_polyline(polygon, segment_color(setup.color, look(segment)))
                    .filled(true)
                    .build();
            }
            if setup.segment_pins.pins.len() > 7 {
                let center = [
                    origin[0] + (WIDTH + THICKNESS * 1.3) * scale,
                    origin[1] + (HEIGHT - THICKNESS * 0.2) * scale,
                ];
                let radius = THICKNESS * 0.62 * scale;
                let look = look(7);
                if look > 0.0 {
                    let [r, g, b] = colors(setup.color).0;
                    draw.add_circle(center, radius + 1.5 * scale, [r, g, b, 0.22 * look])
                        .filled(true)
                        .build();
                }
                draw.add_circle(center, radius, segment_color(setup.color, look))
                    .filled(true)
                    .build();
            }
            if codes {
                let text = code_text(view.code);
                let x = origin[0] + (WIDTH / 2.0 + HEIGHT * SLANT / 2.0) * scale
                    - ui.calc_text_size(&text)[0] / 2.0;
                let y = origin[1] + (HEIGHT + 4.0) * scale;
                draw.add_text([x, y], CODE_COLOR, &text);
            }
        }
    });
    under
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_kept_apart_in_groups() {
        assert_eq!(digit_offset(0, &[]), 0.0);
        assert_eq!(digit_offset(3, &[]), 3.0 * PITCH);
        assert_eq!(digit_offset(3, &[4, 2]), 3.0 * PITCH);
        assert_eq!(digit_offset(4, &[4, 2]), 4.0 * PITCH + GROUP_GAP);
        assert_eq!(digit_offset(5, &[2, 2, 2]), 5.0 * PITCH + 2.0 * GROUP_GAP);
        let [one, _] = panel_size(6, &[], 0.0);
        let [two, _] = panel_size(6, &[4, 2], 0.0);
        assert_eq!(two - one, GROUP_GAP);
        assert_eq!(
            panel_size(1, &[], 12.0)[1] - panel_size(1, &[], 0.0)[1],
            12.0
        );
    }

    #[test]
    fn segments_are_slanted_hexagons_within_the_digit() {
        // Segment a at the top: shifted right by the slant of the height.
        let a = segment_polygon([0.0, 0.0], 1.0, 0, 0.0);
        assert_eq!(a.len(), 6);
        assert!((a[0][0] - (GAP + HEIGHT * SLANT)).abs() < 1e-4);
        assert_eq!(a[0][1], 0.0);
        // Segment d at the bottom: not shifted; twice as big at scale 2.
        let d = segment_polygon([10.0, 20.0], 2.0, 3, 0.0);
        assert!((d[0][0] - (10.0 + GAP * 2.0)).abs() < 1e-4);
        assert_eq!(d[0][1], 20.0 + HEIGHT * 2.0);
        // The glow is bigger.
        let glow = segment_polygon([0.0, 0.0], 1.0, 6, 3.0);
        let plain = segment_polygon([0.0, 0.0], 1.0, 6, 0.0);
        assert!(glow[0][0] < plain[0][0] && glow[3][0] > plain[3][0]);
        assert!(glow[1][1] < plain[1][1]);
    }

    #[test]
    fn brightness_looks_brighter_than_its_share() {
        assert_eq!(perceived(0.0), 0.0);
        assert_eq!(perceived(1.0), 1.0);
        assert_eq!(perceived(2.0), 1.0);
        assert!(perceived(0.05) > 0.2);
        let unlit = segment_color(DisplayColor::Red, 0.0);
        let lit = segment_color(DisplayColor::Red, 1.0);
        assert!(
            lit[0] > unlit[0] && unlit[0] > 0.0,
            "the unlit one is visible"
        );
    }

    #[test]
    fn codes_as_text() {
        assert_eq!(code_text(Some(0x4F)), "$4F");
        assert_eq!(code_text(None), "--");
    }
}

#[cfg(test)]
mod window_tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use dear_imgui_rs::Context;
    use sbc_core::config::{FileSource, StartupOptions, power_on};
    use sbc_core::serial::NoSerialPorts;

    use super::*;
    use crate::test_support::{headless_context, imgui_lock};

    /// The configuration and a ROM that shows `1` on digit 1 of 2 (segments
    /// PA0-PA7 low, digits PB0-PB1 high), then waits.
    struct Files(String);

    impl FileSource for Files {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            match path.to_str() {
                Some("/m/machine.cfg") => Ok(self.0.clone().into_bytes()),
                Some("/m/rom.bin") => {
                    let mut rom = vec![0xEA; 0x1000];
                    let program = [
                        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0x8D, 0x02, 0x80, // DDRA, DDRB
                        0xA9, 0xF9, 0x8D, 0x01, 0x80, // ORA = !`1`
                        0xA9, 0x02, 0x8D, 0x00, 0x80, // ORB: digit 1
                        0x80, 0xFE, // BRA *
                    ];
                    rom[..program.len()].copy_from_slice(&program);
                    rom[0xFFA..].copy_from_slice(&[0x00, 0xF0, 0x00, 0xF0, 0x00, 0xF0]);
                    Ok(rom)
                }
                _ => Err(std::io::ErrorKind::NotFound.into()),
            }
        }
    }

    fn session() -> Session {
        let config = "CPU 65C02\nCLOCK 1MHz\n$0000-$7FFF RAM\n$8000-$800F VIA\n\
                      $F000-$FFFF ROM rom.bin\n\
                      DISPLAY7 2 SEGMENTS $8000 PA0-PA7 LOW DIGITS $8000 PB0-PB1 HIGH \
                      COLOR GREEN\n";
        let options = StartupOptions {
            config: PathBuf::from("/m/machine.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let setup = power_on(&options, &Files(config.to_string()), &NoSerialPorts).unwrap();
        Session::new(setup, Duration::ZERO)
    }

    fn frame(context: &mut Context, window: &mut Display7Window, session: &Session) {
        let ui = context.frame();
        window.draw(ui, session);
        let _ = context.render_legacy();
    }

    #[test]
    fn the_window_draws_the_digits_and_tells_about_them() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let mut session = session();
        // 5 ms at 1 MHz.
        session.frame(&mut || Duration::from_millis(5));
        let display = &session.machine().displays()[0];
        let mut window = Display7Window::new(0, display);
        assert_eq!(
            window.key().default_title(),
            "Display 1 (6522 VIA ($8000-$800F))"
        );
        assert_eq!(
            window.look(),
            DisplayLook {
                scale: DEFAULT_SCALE,
                codes: false
            }
        );
        window.set_look(DisplayLook {
            scale: 9,
            codes: true,
        });
        assert_eq!(window.look().scale, MAX_SCALE);
        window.placement = Some([[0.0, 0.0], [500.0, 300.0]]);
        frame(&mut context, &mut window, &session);
        // The mouse over the panel, then a frame: the tooltip is shown.
        context.io_mut().add_mouse_pos_event([60.0, 100.0]);
        frame(&mut context, &mut window, &session);
        frame(&mut context, &mut window, &session);

        let display = &session.machine().displays()[0];
        let picture = display.picture(session.machine().cycles());
        assert_eq!(picture[1].code, Some(0x06));
        assert_eq!(
            digit_tooltip(display, 1, &picture[1]),
            format!(
                "Digit 1: selected while pin PB1 is high\nSelected {:.1} % of the last 20 ms\nCode $06: b c",
                picture[1].selected * 100.0
            )
        );
        let mut closed = Display7Window::new(0, display);
        closed.keep_from(&window);
        assert_eq!(closed.look().scale, MAX_SCALE);
        assert!(closed.look().codes);
    }
}
