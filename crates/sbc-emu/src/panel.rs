//! What the panels share: their window, values typed in hexadecimal, and
//! cell editing.

use dear_imgui_rs::{Ui, Window, WindowKey};

use crate::platform::PANEL_MIN_SIZE;

/// The key of a panel in the saved layout: a stable `id` and the title.
pub fn key(id: &str, title: &str) -> WindowKey {
    WindowKey::new(id, title).expect("a valid window key")
}

/// The window of a panel: closable, never smaller than
/// [`PANEL_MIN_SIZE`] while not docked.
pub fn window<'ui>(ui: &'ui Ui, key: &'ui WindowKey, open: &'ui mut bool) -> Window<'ui> {
    ui.window(key)
        .opened(open)
        .size_constraints(PANEL_MIN_SIZE, [f32::MAX, f32::MAX])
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

#[cfg(test)]
mod tests {
    use super::*;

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
