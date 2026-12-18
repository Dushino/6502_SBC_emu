//! What the panels share: their window, values typed in hexadecimal, and
//! cell editing.

use std::cell::RefCell;
use std::collections::HashMap;

#[cfg(test)]
use dear_imgui_rs::Condition;
use dear_imgui_rs::{Ui, Window, WindowFlags, WindowKey};

use crate::fonts::DEFAULT_FONT_SIZE;
use crate::platform::PANEL_MIN_SIZE;

/// `pixels` meant for the built-in font at its size, for a font of
/// `font_size` pixels.
pub fn scaled(pixels: f32, font_size: f32) -> f32 {
    pixels * font_size / DEFAULT_FONT_SIZE as f32
}

/// `pixels` meant for the built-in font at its size, at the size of the
/// current font: fixed widths of the panels grow and shrink with the font
/// (*View → Font*).
pub fn px(ui: &Ui, pixels: f32) -> f32 {
    scaled(pixels, ui.current_font_size())
}

/// The key of a panel in the saved layout: a stable `id` and the title.
pub fn key(id: &str, title: &str) -> WindowKey {
    WindowKey::new(id, title).expect("a valid window key")
}

/// The window of a panel: closable, never smaller than
/// [`PANEL_MIN_SIZE`] (scaled with the font) while not docked, and back at
/// its size after it was collapsed (see [`PanelWindow::build`]).
pub fn window<'ui>(ui: &'ui Ui, key: &'ui WindowKey, open: &'ui mut bool) -> PanelWindow<'ui> {
    PanelWindow {
        window: ui.window(key).opened(open).size_constraints(
            PANEL_MIN_SIZE.map(|size| px(ui, size)),
            [f32::MAX, f32::MAX],
        ),
        ui,
        key,
    }
}

/// The window of a panel before it is built.
pub struct PanelWindow<'ui> {
    window: Window<'ui>,
    ui: &'ui Ui,
    key: &'ui WindowKey,
}

impl<'ui> PanelWindow<'ui> {
    /// Places the window.
    #[cfg(test)]
    pub fn position(self, position: [f32; 2], condition: Condition) -> Self {
        Self {
            window: self.window.position(position, condition),
            ..self
        }
    }

    /// Sizes the window.
    #[cfg(test)]
    pub fn size(self, size: [f32; 2], condition: Condition) -> Self {
        Self {
            window: self.window.size(size, condition),
            ..self
        }
    }

    /// Sets the flags of the window.
    pub fn flags(self, flags: WindowFlags) -> Self {
        Self {
            window: self.window.flags(flags),
            ..self
        }
    }

    /// Builds the window with the content `f` (not called while it is
    /// collapsed). A window that is not docked gets back the size it had
    /// when it was last drawn, if it comes back from being collapsed with
    /// another size: Dear ImGui takes every size the window manager reports
    /// for a desktop window as the window's full size, also the small size
    /// of the collapsed window, so it would open smaller.
    pub fn build<F: FnOnce() -> R, R>(self, f: F) -> Option<R> {
        let (ui, key) = (self.ui, self.key);
        self.window.build(|| {
            keep_full_size(ui, key.stable_id());
            f()
        })
    }
}

thread_local! {
    /// The size of every panel that is not docked when it was last drawn,
    /// with that frame, by the stable id of its window.
    static FULL_SIZES: RefCell<HashMap<String, (usize, [f32; 2])>> = RefCell::new(HashMap::new());
}

/// The size to give back to a window drawn in frame `frame` with `size`,
/// remembered as `last` (the frame and the size it was last drawn with): a
/// window that was not drawn in the frame before (collapsed or closed) and
/// comes back with another size gets its size back.
pub fn size_to_restore(
    last: Option<(usize, [f32; 2])>,
    frame: usize,
    size: [f32; 2],
) -> Option<[f32; 2]> {
    match last {
        Some((drawn, full)) if drawn + 1 < frame && full != size => Some(full),
        _ => None,
    }
}

/// Remembers the size of the current window (`id`) or gives it back (see
/// [`PanelWindow::build`]); a docked window is forgotten, as the dock node
/// decides its size.
fn keep_full_size(ui: &Ui, id: &str) {
    FULL_SIZES.with(|sizes| {
        let mut sizes = sizes.borrow_mut();
        if ui.is_window_docked() {
            sizes.remove(id);
            return;
        }
        let frame = ui.frame_count();
        let size = ui.window_size();
        let kept = match size_to_restore(sizes.get(id).copied(), frame, size) {
            Some(full) => {
                ui.set_window_size(full);
                full
            }
            None => size,
        };
        sizes.insert(id.to_string(), (frame, kept));
    });
}

/// How many lines a view scrolls (down positive) after the mouse wheel
/// turned by `wheel` (up positive), 3 lines a notch. A touchpad or a smooth
/// wheel gives parts of a notch: they add up in `rest` until a whole line is
/// there, so that a touch moves nothing (and switches nothing off).
pub fn wheel_lines(rest: &mut f32, wheel: f32) -> i32 {
    if !wheel.is_finite() {
        return 0;
    }
    *rest -= wheel * 3.0;
    let lines = rest.trunc();
    *rest -= lines;
    lines as i32
}

/// The value after the mouse wheel turned by `wheel` (up positive): one
/// step per notch (at least one for a little turn of a touchpad), within
/// `min..=max`.
pub fn wheel_step(value: u32, wheel: f32, min: u32, max: u32) -> u32 {
    if wheel == 0.0 || !wheel.is_finite() {
        return value;
    }
    let steps = if wheel.abs() >= 1.0 {
        wheel.round()
    } else {
        wheel.signum()
    } as i64;
    (i64::from(value) + steps).clamp(i64::from(min), i64::from(max)) as u32
}

/// A slider of whole numbers `min..=max` that also follows the mouse
/// wheel while the mouse is over it: up adds one, down takes one away
/// (author's wish, 2026-12-16). The wheel then belongs to the slider, so
/// the window does not scroll. Returns whether the value changed.
pub fn slider(ui: &Ui, label: &str, value: &mut u32, min: u32, max: u32) -> bool {
    let mut changed = ui.slider(label, value, min, max);
    if ui.is_item_hovered() {
        // SAFETY: called while the context of `ui` is current (bound), for
        // the last item, as Dear ImGui's SetItemKeyOwner() requires.
        ui.with_bound_context(|| unsafe {
            dear_imgui_rs::sys::igSetItemKeyOwner_Nil(dear_imgui_rs::sys::ImGuiKey_MouseWheelY);
        });
        let turned = wheel_step(*value, ui.io().mouse_wheel(), min, max);
        if turned != *value {
            *value = turned;
            changed = true;
        }
    }
    changed
}

/// Reads a value typed into a register or memory field: hexadecimal, with
/// an optional `$`, at most `max`.
pub fn parse_hex(text: &str, max: u32) -> Result<u32, String> {
    let text = text.trim();
    let digits = text.strip_prefix('$').unwrap_or(text);
    if digits.is_empty() {
        return Err("enter a hexadecimal value".to_string());
    }
    let value = u32::from_str_radix(digits, 16)
        .map_err(|_| format!("`{text}` is not a hexadecimal value"))?;
    if value > max {
        return Err(format!("${value:X} is too large (at most ${max:X})"));
    }
    Ok(value)
}

/// A cell being edited: which one and the text typed so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing<T> {
    /// The cell.
    pub cell: T,
    /// The text typed.
    pub text: String,
    /// The input field still has to take the keyboard focus.
    pub focus: bool,
}

impl<T> Editing<T> {
    /// Starts editing `cell` with `text`.
    pub fn new(cell: T, text: String) -> Self {
        Self {
            cell,
            text,
            focus: true,
        }
    }
}

/// What happened to an input field in this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Still typing.
    Typing,
    /// Enter was pressed: take the value.
    Done,
    /// The field lost the focus without Enter: forget the value.
    Cancelled,
}

thread_local! {
    /// The fonts of the window drawn now: of values and code, of the texts.
    static FONTS: std::cell::Cell<Option<(dear_imgui_rs::FontId, dear_imgui_rs::FontId)>> =
        const { std::cell::Cell::new(None) };
}

/// Sets the fonts of values and code and of the texts for the frames drawn
/// from now on (the platform and the test robot do, before each frame).
pub fn set_fonts(values: dear_imgui_rs::FontId, text: dear_imgui_rs::FontId) {
    FONTS.with(|cell| cell.set(Some((values, text))));
}

/// Draws in the monospaced font of values and code until the returned
/// token is dropped (the window is drawn in the font of the texts). Nothing
/// changes where none is set, e.g. in unit tests.
pub fn values_font(ui: &Ui) -> Option<dear_imgui_rs::FontStackToken<'_>> {
    FONTS
        .with(std::cell::Cell::get)
        .map(|(values, _)| ui.push_font_with_size(Some(values), 0.0))
}

/// Draws in the font of the texts until the returned token is dropped, e.g.
/// a menu opened among values.
pub fn text_font(ui: &Ui) -> Option<dear_imgui_rs::FontStackToken<'_>> {
    FONTS
        .with(std::cell::Cell::get)
        .map(|(_, text)| ui.push_font_with_size(Some(text), 0.0))
}

/// Draws the input field of a cell being edited, `width` pixels wide.
pub fn edit_field<T>(ui: &Ui, id: &str, editing: &mut Editing<T>, width: f32) -> Input {
    if std::mem::take(&mut editing.focus) {
        ui.set_keyboard_focus_here();
    }
    ui.set_next_item_width(width);
    let done = ui
        .input_text(format!("##{id}"), &mut editing.text)
        .enter_returns_true(true)
        .auto_select_all(true)
        .chars_uppercase(true)
        .build();
    if done {
        Input::Done
    } else if ui.is_item_deactivated() {
        Input::Cancelled
    } else {
        Input::Typing
    }
}

/// Draws the input field of a cell being edited as free text (upper and
/// lower case kept), `width` pixels wide.
pub fn edit_text_field<T>(ui: &Ui, id: &str, editing: &mut Editing<T>, width: f32) -> Input {
    if std::mem::take(&mut editing.focus) {
        ui.set_keyboard_focus_here();
    }
    ui.set_next_item_width(width);
    let done = ui
        .input_text(format!("##{id}"), &mut editing.text)
        .enter_returns_true(true)
        .auto_select_all(true)
        .build();
    if done {
        Input::Done
    } else if ui.is_item_deactivated() {
        Input::Cancelled
    } else {
        Input::Typing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_notch_add_up_to_lines() {
        let mut rest = 0.0;
        assert_eq!(wheel_lines(&mut rest, -1.0), 3, "a notch down: 3 lines");
        assert_eq!(wheel_lines(&mut rest, 1.0), -3);
        assert_eq!(wheel_lines(&mut rest, -0.1), 0, "a touch");
        assert_eq!(wheel_lines(&mut rest, -0.1), 0);
        assert_eq!(wheel_lines(&mut rest, -0.2), 1, "together more than a line");
        assert_eq!(wheel_lines(&mut rest, f32::NAN), 0);
        assert_eq!(wheel_lines(&mut rest, 0.0), 0);
    }

    #[test]
    fn the_wheel_steps_within_the_range() {
        assert_eq!(wheel_step(2, 1.0, 1, 4), 3, "up adds");
        assert_eq!(wheel_step(2, -1.0, 1, 4), 1, "down takes away");
        assert_eq!(wheel_step(4, 1.0, 1, 4), 4, "not above the top");
        assert_eq!(wheel_step(1, -3.0, 1, 4), 1, "not below the bottom");
        assert_eq!(wheel_step(12, 2.0, 10, 24), 14, "two notches at once");
        assert_eq!(
            wheel_step(12, 0.2, 10, 24),
            13,
            "a little turn of a touchpad"
        );
        assert_eq!(wheel_step(12, -0.2, 10, 24), 11);
        assert_eq!(wheel_step(12, 0.0, 10, 24), 12);
        assert_eq!(wheel_step(12, f32::NAN, 10, 24), 12);
    }

    #[test]
    #[allow(clippy::items_after_statements)]
    fn the_slider_follows_the_wheel_and_the_window_does_not_scroll() {
        let _lock = crate::test_support::imgui_lock();
        let mut context = crate::test_support::headless_context();
        let mut value = 2;
        // Draws a frame; returns where the slider is and the scroll of the
        // window.
        fn frame(context: &mut dear_imgui_rs::Context, value: &mut u32) -> ([f32; 2], f32) {
            let ui = context.frame();
            let mut seen = ([0.0; 2], 0.0);
            ui.window("slider test")
                .position([0.0, 0.0], Condition::Always)
                .size([300.0, 120.0], Condition::Always)
                .build(|| {
                    slider(ui, "Scale", value, 1, 4);
                    let [left, top] = ui.item_rect_min();
                    // Content taller than the window: it could scroll.
                    ui.dummy([10.0, 1000.0]);
                    seen = ([left + 20.0, top + 5.0], ui.scroll_y());
                });
            let _ = context.render_legacy();
            seen
        }
        let (place, _) = frame(&mut context, &mut value);
        context.io_mut().add_mouse_pos_event(place);
        frame(&mut context, &mut value);
        frame(&mut context, &mut value);
        context.io_mut().add_mouse_wheel_event([0.0, 1.0]);
        frame(&mut context, &mut value);
        assert_eq!(value, 3, "up adds");
        context.io_mut().add_mouse_wheel_event([0.0, -1.0]);
        frame(&mut context, &mut value);
        context.io_mut().add_mouse_wheel_event([0.0, -1.0]);
        frame(&mut context, &mut value);
        assert_eq!(value, 1, "down takes away");
        let (_, scroll) = frame(&mut context, &mut value);
        assert_eq!(scroll, 0.0, "the window did not scroll");
    }

    #[test]
    fn a_window_back_from_being_collapsed_gets_its_size_back() {
        let full = [400.0, 460.0];
        assert_eq!(size_to_restore(None, 7, [320.0, 140.0]), None, "new");
        assert_eq!(
            size_to_restore(Some((6, full)), 7, [320.0, 140.0]),
            None,
            "drawn just before: resized by the user"
        );
        assert_eq!(
            size_to_restore(Some((4, full)), 7, [320.0, 140.0]),
            Some(full),
            "collapsed for two frames"
        );
        assert_eq!(size_to_restore(Some((4, full)), 7, full), None);

        // In a context: drawn at 400 × 460, collapsed (not drawn) for two
        // frames, back with the size of the collapsed window.
        let _lock = crate::test_support::imgui_lock();
        let mut context = crate::test_support::headless_context();
        let key = key("size test", "Size test");
        let mut open = true;
        let mut sizes = Vec::new();
        for frame in 0..8 {
            let ui = context.frame();
            let window = window(ui, &key, &mut open).position([10.0, 10.0], Condition::Always);
            let window = match frame {
                0 => window.size(full, Condition::Always),
                // Dear ImGui took the reported size of the collapsed window.
                5 => window.size([320.0, 140.0], Condition::Always),
                _ => window,
            };
            if !(3..5).contains(&frame) {
                window.build(|| sizes.push(ui.window_size()));
            }
            let _ = context.render_legacy();
        }
        assert_eq!(sizes[2], full);
        assert_eq!(sizes[3], [320.0, 140.0], "back smaller");
        assert_eq!(sizes[4], full, "and its size given back");
        assert_eq!(sizes[5], full);
    }

    #[test]
    fn hexadecimal_values() {
        assert_eq!(parse_hex("41", 0xFF), Ok(0x41));
        assert_eq!(parse_hex(" $ff ", 0xFF), Ok(0xFF));
        assert_eq!(parse_hex("8524", 0xFFFF), Ok(0x8524));
        assert_eq!(parse_hex("0", 0xFF), Ok(0));
        assert_eq!(
            parse_hex("100", 0xFF),
            Err("$100 is too large (at most $FF)".to_string())
        );
        assert_eq!(
            parse_hex("12G", 0xFF),
            Err("`12G` is not a hexadecimal value".to_string())
        );
        assert_eq!(
            parse_hex("", 0xFF),
            Err("enter a hexadecimal value".to_string())
        );
        assert_eq!(
            parse_hex("$", 0xFF),
            Err("enter a hexadecimal value".to_string())
        );
    }

    #[test]
    fn editing_starts_with_the_focus() {
        let editing = Editing::new(3, "41".to_string());
        assert!(editing.focus);
        assert_eq!(editing.cell, 3);
    }
}
