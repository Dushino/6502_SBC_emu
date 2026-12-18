//! The window of a keypad (specification, section 7.10): its keys as
//! keycaps in the lines of `LAYOUT` (or of the matrix). The left mouse
//! button holds a key, the right one locks it; while the window has the
//! focus the keys of the computer bound to the keys press them. The label
//! of a key is coloured while the program selects its row.

use std::time::Duration;

use dear_imgui_rs::{Key, MouseButton, Ui, WindowKey};
use sbc_core::config::KeyLine;
use sbc_core::keypad::{KeyRef, Keypad};

use crate::panel;
use crate::session::Session;
use crate::theme::palette;

/// A key cap, an extra key (wired to RES, NMI or IRQ), the label of a key
/// whose row is selected now: as on the hardware in both colour schemes
/// (the shadow and the frame of a locked key are in the palette).
pub const CAP_COLOR: [f32; 4] = [0.78, 0.78, 0.8, 1.0];
const CAP_PRESSED_COLOR: [f32; 4] = [0.52, 0.52, 0.56, 1.0];
pub const EXTRA_COLOR: [f32; 4] = [0.86, 0.56, 0.46, 1.0];
const EXTRA_PRESSED_COLOR: [f32; 4] = [0.62, 0.38, 0.3, 1.0];
const EDGE_COLOR: [f32; 4] = [0.25, 0.25, 0.28, 1.0];
const LABEL_COLOR: [f32; 4] = [0.08, 0.08, 0.1, 1.0];
pub const SCANNED_COLOR: [f32; 4] = [0.05, 0.3, 0.85, 1.0];

/// The key of Dear ImGui of a key name of the configuration
/// (`sbc_core::keypad::KEY_NAMES`).
pub fn imgui_key(name: &str) -> Option<Key> {
    let key = match name {
        "Enter" => Key::Enter,
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Escape" => Key::Escape,
        "Insert" => Key::Insert,
        "Delete" => Key::Delete,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Up" => Key::UpArrow,
        "Down" => Key::DownArrow,
        "Left" => Key::LeftArrow,
        "Right" => Key::RightArrow,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        "0" => Key::Key0,
        "1" => Key::Key1,
        "2" => Key::Key2,
        "3" => Key::Key3,
        "4" => Key::Key4,
        "5" => Key::Key5,
        "6" => Key::Key6,
        "7" => Key::Key7,
        "8" => Key::Key8,
        "9" => Key::Key9,
        "Keypad0" => Key::Keypad0,
        "Keypad1" => Key::Keypad1,
        "Keypad2" => Key::Keypad2,
        "Keypad3" => Key::Keypad3,
        "Keypad4" => Key::Keypad4,
        "Keypad5" => Key::Keypad5,
        "Keypad6" => Key::Keypad6,
        "Keypad7" => Key::Keypad7,
        "Keypad8" => Key::Keypad8,
        "Keypad9" => Key::Keypad9,
        "KeypadAdd" => Key::KeypadAdd,
        "KeypadSubtract" => Key::KeypadSubtract,
        "KeypadMultiply" => Key::KeypadMultiply,
        "KeypadDivide" => Key::KeypadDivide,
        "KeypadDecimal" => Key::KeypadDecimal,
        "KeypadEnter" => Key::KeypadEnter,
        "Minus" => Key::Minus,
        "Equal" => Key::Equal,
        "Period" => Key::Period,
        "Comma" => Key::Comma,
        "Slash" => Key::Slash,
        "Semicolon" => Key::Semicolon,
        "Apostrophe" => Key::Apostrophe,
        "LeftBracket" => Key::LeftBracket,
        "RightBracket" => Key::RightBracket,
        "Backslash" => Key::Backslash,
        letter if letter.len() == 1 => match letter.as_bytes()[0] {
            b'A' => Key::A,
            b'B' => Key::B,
            b'C' => Key::C,
            b'D' => Key::D,
            b'E' => Key::E,
            b'F' => Key::F,
            b'G' => Key::G,
            b'H' => Key::H,
            b'I' => Key::I,
            b'J' => Key::J,
            b'K' => Key::K,
            b'L' => Key::L,
            b'M' => Key::M,
            b'N' => Key::N,
            b'O' => Key::O,
            b'P' => Key::P,
            b'Q' => Key::Q,
            b'R' => Key::R,
            b'S' => Key::S,
            b'T' => Key::T,
            b'U' => Key::U,
            b'V' => Key::V,
            b'W' => Key::W,
            b'X' => Key::X,
            b'Y' => Key::Y,
            b'Z' => Key::Z,
            _ => return None,
        },
        _ => return None,
    };
    Some(key)
}

/// The name of a line an extra key is wired to.
pub fn line_name(line: KeyLine) -> &'static str {
    match line {
        KeyLine::Reset => "RES",
        KeyLine::Nmi => "NMI",
        KeyLine::Irq => "IRQ",
    }
}

/// The tooltip of a key in the window of the keypad.
pub fn key_tooltip(keypad: &Keypad, key: KeyRef) -> String {
    format!(
        "{}\nLeft button: hold; right button: lock",
        key_info(keypad, key)
    )
}

/// The preview of `keypad` in the configuration window: its keycaps as its
/// window draws them, with the row, column, pins and keys of the computer
/// of each in its tooltip; clicks do nothing.
pub fn draw_preview(ui: &Ui, keypad: &Keypad) {
    let setup = keypad.setup();
    for line in &setup.layout {
        for (number, &key) in line.iter().enumerate() {
            if number > 0 {
                ui.same_line();
            }
            let (label, extra) = match key {
                KeyRef::Matrix(index) => (setup.keys[index].label.as_str(), false),
                KeyRef::Extra(index) => (setup.extras[index].label.as_str(), true),
            };
            draw_key(ui, key, label, false, false, extra, false);
            if ui.is_item_hovered() {
                ui.tooltip_text(key_info(keypad, key));
            }
        }
    }
}

/// What a key is: its row and column with their pins (or the line an
/// extra key is wired to) and the keys of the computer bound to it.
fn key_info(keypad: &Keypad, key: KeyRef) -> String {
    let setup = keypad.setup();
    let bound = |keys: &[&str]| {
        if keys.is_empty() {
            "none".to_string()
        } else {
            keys.join(", ")
        }
    };
    match key {
        KeyRef::Matrix(index) => {
            let key = &setup.keys[index];
            let row = setup.row_select.line_rule(key.row);
            format!(
                "{}: row {} ({row}), column {} (pin {})\nKeys of the computer: {}",
                key.label,
                key.row,
                key.column,
                setup.column_pins.names[key.column],
                bound(&key.keys)
            )
        }
        KeyRef::Extra(index) => {
            let extra = &setup.extras[index];
            format!(
                "{}: wired to {}\nKeys of the computer: {}",
                extra.label,
                line_name(extra.line),
                bound(&extra.keys)
            )
        }
    }
}

/// The window of keypad `index` and what it keeps between frames.
pub struct KeypadWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    index: usize,
    /// The keys locked by a right click: matrix keys, extra keys.
    locked: Vec<bool>,
    locked_extras: Vec<bool>,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
}

impl KeypadWindow {
    /// The window of keypad `index` of the machine.
    pub fn new(index: usize, keypad: &Keypad) -> Self {
        let setup = keypad.setup();
        Self {
            open: true,
            key: panel::key(
                &format!("keypad {index}"),
                &format!("Keypad {} ({})", index + 1, setup.column_pins.device),
            ),
            index,
            locked: vec![false; setup.keys.len()],
            locked_extras: vec![false; setup.extras.len()],
            #[cfg(test)]
            placement: None,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// The labels of the locked keys of `keypad` (the keypad of this
    /// window).
    pub fn locked_labels(&self, keypad: &Keypad) -> Vec<String> {
        let setup = keypad.setup();
        let matrix = setup
            .keys
            .iter()
            .zip(&self.locked)
            .filter(|(_, locked)| **locked)
            .map(|(key, _)| key.label.clone());
        let extras = setup
            .extras
            .iter()
            .zip(&self.locked_extras)
            .filter(|(_, locked)| **locked)
            .map(|(extra, _)| extra.label.clone());
        matrix.chain(extras).collect()
    }

    /// Releases every locked key.
    pub fn unlock_all(&mut self) {
        self.locked.fill(false);
        self.locked_extras.fill(false);
    }

    /// Locks the keys of `keypad` with `labels`; returns the labels that
    /// are no keys of it.
    pub fn lock_labels(&mut self, keypad: &Keypad, labels: &[String]) -> Vec<String> {
        let setup = keypad.setup();
        let mut missing = Vec::new();
        for label in labels {
            if let Some(index) = setup.keys.iter().position(|key| key.label == *label) {
                self.locked[index] = true;
            } else if let Some(index) = setup.extras.iter().position(|extra| extra.label == *label)
            {
                self.locked_extras[index] = true;
            } else {
                missing.push(label.clone());
            }
        }
        missing
    }

    /// Takes over the open state and the locked keys of the window of the
    /// machine before a power cycle.
    pub fn keep_from(&mut self, old: &KeypadWindow) {
        self.open = old.open;
        if old.locked.len() == self.locked.len() {
            self.locked.clone_from(&old.locked);
        }
        if old.locked_extras.len() == self.locked_extras.len() {
            self.locked_extras.clone_from(&old.locked_extras);
        }
    }

    /// Draws the window (if open) and gives the keypad the keys held: by
    /// the mouse, locked, by the keys of the computer while focused.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session, now: Duration) {
        let Some(keypad) = session.machine().keypads().get(self.index).cloned() else {
            return;
        };
        let setup = keypad.setup();
        let mut held = vec![false; setup.keys.len()];
        let mut held_extras = vec![false; setup.extras.len()];
        if self.open {
            let rows = keypad.active_rows(session.machine().bus());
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
                let focused = ui.is_window_focused();
                for line in &setup.layout {
                    for (number, &key) in line.iter().enumerate() {
                        if number > 0 {
                            ui.same_line();
                        }
                        let (label, pressed, scanned, extra, locked) = match key {
                            KeyRef::Matrix(index) => {
                                let matrix = &setup.keys[index];
                                (
                                    matrix.label.as_str(),
                                    keypad.pressed(index),
                                    rows & 1 << matrix.row != 0,
                                    false,
                                    &mut self.locked[index],
                                )
                            }
                            KeyRef::Extra(index) => (
                                setup.extras[index].label.as_str(),
                                keypad.extra_held(index),
                                false,
                                true,
                                &mut self.locked_extras[index],
                            ),
                        };
                        let mouse = draw_key(ui, key, label, pressed, scanned, extra, *locked);
                        if ui.is_item_clicked_with_button(MouseButton::Right) {
                            *locked = !*locked;
                        }
                        if ui.is_item_hovered() {
                            ui.tooltip_text(key_tooltip(&keypad, key));
                        }
                        let keys = match key {
                            KeyRef::Matrix(index) => &setup.keys[index].keys,
                            KeyRef::Extra(index) => &setup.extras[index].keys,
                        };
                        let typed = focused
                            && keys
                                .iter()
                                .filter_map(|name| imgui_key(name))
                                .any(|key| ui.is_key_down(key));
                        let want = mouse || typed;
                        match key {
                            KeyRef::Matrix(index) => held[index] = want,
                            KeyRef::Extra(index) => held_extras[index] = want,
                        }
                    }
                }
                ui.spacing();
                let _wrap = ui.push_text_wrap_pos(0.0);
                ui.text_disabled(
                    "Keys of the computer go to the keypad while this window has the focus.",
                );
                ui.text_disabled(keypad.rule());
            });
            self.open = open;
        }
        for (index, held) in held.iter().enumerate() {
            let want = *held || self.locked[index];
            if want != keypad.pressed(index) {
                session.press_key(self.index, index, want);
            }
        }
        for (index, held) in held_extras.iter().enumerate() {
            let want = *held || self.locked_extras[index];
            if want != keypad.extra_held(index) {
                session.hold_extra(self.index, index, want, now);
            }
        }
    }
}

/// A keycap of `label`; returns whether the left mouse button holds it.
fn draw_key(
    ui: &Ui,
    key: KeyRef,
    label: &str,
    pressed: bool,
    scanned: bool,
    extra: bool,
    locked: bool,
) -> bool {
    let text = ui.calc_text_size(label);
    let size = [
        (text[0] + panel::px(ui, 18.0)).max(panel::px(ui, 44.0)),
        panel::px(ui, 34.0),
    ];
    ui.invisible_button(format!("##key {key:?}"), size);
    let held = ui.is_item_active();
    let [left, top] = ui.item_rect_min();
    let depth = panel::px(ui, 3.0);
    let shift = if pressed { depth * 0.7 } else { 0.0 };
    let face = match (extra, pressed) {
        (false, false) => CAP_COLOR,
        (false, true) => CAP_PRESSED_COLOR,
        (true, false) => EXTRA_COLOR,
        (true, true) => EXTRA_PRESSED_COLOR,
    };
    let rounding = panel::px(ui, 5.0);
    let face_min = [left + 1.0, top + 1.0 + shift];
    let face_max = [left + size[0] - 1.0, top + size[1] - depth - 1.0 + shift];
    ui.with_window_draw_list(|draw| {
        if !pressed {
            draw.add_rect(
                [left + 1.0, top + depth],
                [left + size[0] - 1.0, top + size[1] - 1.0],
                palette().key_shadow,
            )
            .filled(true)
            .rounding(rounding)
            .build();
        }
        draw.add_rect(face_min, face_max, face)
            .filled(true)
            .rounding(rounding)
            .build();
        let edge = if locked {
            palette().key_locked
        } else {
            EDGE_COLOR
        };
        draw.add_rect(face_min, face_max, edge)
            .rounding(rounding)
            .thickness(if locked { 2.0 } else { 1.0 })
            .build();
        let color = if scanned { SCANNED_COLOR } else { LABEL_COLOR };
        let x = (face_min[0] + face_max[0] - text[0]) / 2.0;
        let y = (face_min[1] + face_max[1] - text[1]) / 2.0;
        draw.add_text([x, y], color, label);
    });
    held
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbc_core::keypad::{KEY_NAMES, MORE_KEY_NAMES};

    #[test]
    fn every_key_name_has_a_key() {
        for name in KEY_NAMES.iter().chain(MORE_KEY_NAMES.iter()) {
            assert!(imgui_key(name).is_some(), "{name}");
        }
        assert_eq!(imgui_key("Hyper"), None);
        assert_eq!(imgui_key("a"), None, "the names are canonical");
    }
}

#[cfg(test)]
mod window_tests {
    use std::path::{Path, PathBuf};

    use dear_imgui_rs::Context;
    use sbc_core::config::{FileSource, StartupOptions, power_on};
    use sbc_core::serial::NoSerialPorts;

    use super::*;
    use crate::test_support::{headless_context, imgui_lock};

    /// The configuration and a ROM with `BRA *` at `$F000`.
    struct Files(String);

    impl FileSource for Files {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            match path.to_str() {
                Some("/m/machine.cfg") => Ok(self.0.clone().into_bytes()),
                Some("/m/rom.bin") => {
                    let mut rom = vec![0xEA; 0x1000];
                    rom[..2].copy_from_slice(&[0x80, 0xFE]);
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
                      KEYPAD 2x2 ROWS $8000 PB0-PB1 LOW COLUMNS $8000 PB4-PB5 LOW \
                      KEYS \"1 2\" \"3 GO:Enter\" EXTRA ST:NMI\n";
        let options = StartupOptions {
            config: PathBuf::from("/m/machine.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let setup = power_on(&options, &Files(config.to_string()), &NoSerialPorts).unwrap();
        Session::new(setup, Duration::ZERO)
    }

    fn frame(context: &mut Context, window: &mut KeypadWindow, session: &mut Session) {
        let ui = context.frame();
        window.draw(ui, session, Duration::ZERO);
        let _ = context.render_legacy();
    }

    #[test]
    fn the_mouse_holds_and_locks_keys_and_the_keyboard_presses_them() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let mut session = session();
        let keypad = &session.machine().keypads()[0];
        let mut window = KeypadWindow::new(0, keypad);
        assert_eq!(
            window.key().default_title(),
            "Keypad 1 (6522 VIA ($8000-$800F))"
        );
        window.placement = Some([[0.0, 0.0], [400.0, 300.0]]);
        frame(&mut context, &mut window, &mut session);
        // The first key (1) is at the top left of the window's content.
        let on_one = [20.0, 35.0];
        context.io_mut().add_mouse_pos_event(on_one);
        frame(&mut context, &mut window, &mut session);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, true);
        frame(&mut context, &mut window, &mut session);
        frame(&mut context, &mut window, &mut session);
        assert!(session.machine().keypads()[0].pressed(0), "held");
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, false);
        frame(&mut context, &mut window, &mut session);
        assert!(!session.machine().keypads()[0].pressed(0), "released");

        // The right button locks it.
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Right, true);
        frame(&mut context, &mut window, &mut session);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Right, false);
        frame(&mut context, &mut window, &mut session);
        assert!(session.machine().keypads()[0].pressed(0), "locked");

        // Enter presses GO while the window has the focus.
        context.io_mut().add_key_event(Key::Enter, true);
        frame(&mut context, &mut window, &mut session);
        assert!(session.machine().keypads()[0].pressed(3));
        context.io_mut().add_key_event(Key::Enter, false);
        frame(&mut context, &mut window, &mut session);
        assert!(!session.machine().keypads()[0].pressed(3));

        // Closed, a locked key stays held.
        window.open = false;
        frame(&mut context, &mut window, &mut session);
        assert!(session.machine().keypads()[0].pressed(0));
        assert!(
            key_tooltip(&session.machine().keypads()[0], KeyRef::Matrix(3)).starts_with(
                "GO: row 1 (pin PB1), column 1 (pin PB5)\nKeys of the computer: Enter"
            )
        );
    }
}
