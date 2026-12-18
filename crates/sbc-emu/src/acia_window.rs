//! The window of a 6551 ACIA (specification, sections 7.1 and 7.6): its
//! registers, line settings, IRQ output (a right click sets a pin point) and
//! connection; on the terminal also the terminal: the bytes the ACIA sent as
//! text, and keys typed to it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use dear_imgui_rs::{InputTextCallback, InputTextCallbackHandler, Key, Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::{Device, ItemId};
use sbc_core::devices::Acia;
use sbc_core::serial::{OfflineLink, TerminalBuffer, TerminalLink};
use sbc_host::PortLink;

use crate::panel;
use crate::pin_watch::{self, PinRequest};
use crate::port_view;
use crate::session::Session;

/// Lines kept by the terminal.
pub const TERMINAL_LINES: usize = 1000;

/// The text of the terminal: printable ASCII as it is, CR returns to the
/// start of the line, LF starts a new line, backspace moves one character
/// back; other bytes are shown as `<XX>` in hexadecimal.
#[derive(Debug, Clone)]
pub struct TerminalScreen {
    lines: VecDeque<String>,
    /// Where the next character goes in the last line.
    column: usize,
    max_lines: usize,
}

impl TerminalScreen {
    /// An empty screen keeping the last `max_lines` lines.
    pub fn new(max_lines: usize) -> Self {
        Self {
            lines: VecDeque::from([String::new()]),
            column: 0,
            max_lines: max_lines.max(1),
        }
    }

    /// The lines, oldest first.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(String::as_str)
    }

    /// Empties the screen.
    pub fn clear(&mut self) {
        *self = Self::new(self.max_lines);
    }

    fn put(&mut self, text: &str) {
        let line = self.lines.back_mut().expect("at least one line");
        for character in text.chars() {
            // Only ASCII is put, so byte positions are character positions.
            if self.column < line.len() {
                line.replace_range(self.column..=self.column, &character.to_string());
            } else {
                line.push(character);
            }
            self.column += 1;
        }
    }

    /// Adds the bytes the ACIA sent.
    pub fn feed(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for byte in bytes {
            match byte {
                0x20..=0x7E => self.put(&char::from(byte).to_string()),
                b'\r' => self.column = 0,
                b'\n' => {
                    self.lines.push_back(String::new());
                    self.column = 0;
                    while self.lines.len() > self.max_lines {
                        self.lines.pop_front();
                    }
                }
                0x08 => self.column = self.column.saturating_sub(1),
                other => self.put(&format!("<{other:02X}>")),
            }
        }
    }
}

/// The byte of a character typed into the terminal: ASCII as it is,
/// other characters as `?`.
pub fn typed_byte(character: char) -> u8 {
    if character.is_ascii() {
        character as u8
    } else {
        b'?'
    }
}

/// Takes the characters typed (or pasted) into the input field of the
/// terminal and keeps the field empty: Dear ImGui keeps its own copy of
/// the text while the field is active, so emptying the string afterwards
/// would not do.
struct TypedBytes<'a>(&'a mut Vec<u8>);

impl InputTextCallbackHandler for TypedBytes<'_> {
    fn char_filter(&mut self, character: char) -> Option<char> {
        self.0.push(typed_byte(character));
        None
    }
}

/// The terminal of an ACIA without a serial device.
struct Terminal {
    buffer: Rc<RefCell<TerminalBuffer>>,
    screen: TerminalScreen,
    /// The text of the input field: always empty, see [`TypedBytes`].
    input: String,
    /// The input field takes the keyboard focus in the next frame.
    focus: bool,
    /// Lines shown in the last frame: new ones scroll down.
    shown: usize,
}

/// The window of one ACIA.
pub struct AciaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
    terminal: Option<Terminal>,
}

impl AciaWindow {
    /// The window of the ACIA added as `item` at `range`; `acia` tells
    /// whether it is on the terminal.
    pub fn new(item: ItemId, range: AddressRange, acia: &Acia) -> Self {
        let terminal = acia
            .link()
            .as_any()
            .downcast_ref::<TerminalLink>()
            .map(|link| Terminal {
                buffer: link.buffer(),
                screen: TerminalScreen::new(TERMINAL_LINES),
                input: String::new(),
                focus: false,
                shown: 0,
            });
        let title = format!("6551 ACIA ({range})");
        Self {
            open: true,
            key: panel::key(&format!("acia {:04X}", range.start()), &title),
            item,
            terminal,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Keeps what the user saw in `old`, the window of the same ACIA
    /// before a power cycle: whether it is shown and the terminal text.
    pub fn keep_from(&mut self, old: AciaWindow) {
        self.open = old.open;
        if let (Some(terminal), Some(old)) = (&mut self.terminal, old.terminal) {
            terminal.screen = old.screen;
        }
    }

    /// Draws the window.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            item,
            terminal,
        } = self;
        let Some(acia) = session
            .machine()
            .bus()
            .devices()
            .find(|entry| entry.item == *item)
            .and_then(|entry| entry.device.as_any().downcast_ref::<Acia>())
        else {
            return;
        };
        let irq_watch = pin_watch::marks_at(session.debugger(), *item, "IRQ");
        let mut request: Option<PinRequest> = None;
        panel::window(ui, key, open).build(|| {
            let registers = acia.registers();
            let values = panel::values_font(ui);
            ui.text(format!(
                "Status ${:02X}  Command ${:02X}  Control ${:02X}  Data ${:02X}",
                registers.status, registers.command, registers.control, registers.data
            ));
            drop(values);
            ui.text(format!("Line   {}", acia.settings()));
            ui.same_line_with_spacing(0.0, panel::px(ui, 24.0));
            request = port_view::draw_irq(ui, "IRQ", Device::irq(acia), irq_watch);
            let link = acia.link().as_any();
            if let Some(port) = link.downcast_ref::<PortLink>() {
                let state = if port.is_connected() {
                    format!("connected, {}", port.settings())
                } else {
                    "disconnected (power cycle to reconnect)".to_string()
                };
                ui.text_wrapped(format!("Device {}: {state}", port.name()));
            } else if let Some(offline) = link.downcast_ref::<OfflineLink>() {
                ui.text_wrapped(format!(
                    "Device {}: not connected (power cycle to try again)",
                    offline.path().display()
                ));
            } else if terminal.is_some() {
                ui.text("Device terminal");
            }
            if let Some(terminal) = terminal {
                ui.separator();
                draw_terminal(ui, terminal);
            }
        });
        if let Some(request) = request {
            pin_watch::apply(session, *item, &request);
        }
    }
}

/// The terminal: the text received so far and the input line.
fn draw_terminal(ui: &Ui, terminal: &mut Terminal) {
    {
        let mut buffer = terminal.buffer.borrow_mut();
        terminal.screen.feed(buffer.output());
        buffer.clear_output();
    }
    let input_height = ui.frame_height_with_spacing() * 1.5;
    let [_, height] = ui.content_region_avail();
    ui.child_window("##screen")
        .size([0.0, (height - input_height).max(40.0)])
        .build(|| {
            let _values = panel::values_font(ui);
            let lines: Vec<&str> = terminal.screen.lines().collect();
            for line in &lines {
                ui.text(line);
            }
            if lines.len() != terminal.shown {
                ui.set_scroll_here_y(1.0);
                terminal.shown = lines.len();
            }
            if ui.is_window_hovered() && ui.is_mouse_clicked(dear_imgui_rs::MouseButton::Left) {
                terminal.focus = true;
            }
        });
    if std::mem::take(&mut terminal.focus) {
        ui.set_keyboard_focus_here();
    }
    ui.set_next_item_width(-panel::px(ui, 60.0));
    let mut bytes = Vec::new();
    let values = panel::values_font(ui);
    let enter = ui
        .input_text("##keys", &mut terminal.input)
        .hint("Type here: keys go to the ACIA, Enter sends CR")
        .enter_returns_true(true)
        .callback_flags(InputTextCallback::CHAR_FILTER)
        .callback(TypedBytes(&mut bytes))
        .build();
    drop(values);
    let active = ui.is_item_active();
    if enter {
        bytes.push(b'\r');
        terminal.focus = true;
    } else if active && ui.is_key_pressed(Key::Backspace) {
        bytes.push(0x08);
    } else if active && ui.is_key_pressed(Key::Escape) {
        bytes.push(0x1B);
        terminal.focus = true;
    }
    if !bytes.is_empty() {
        terminal.buffer.borrow_mut().type_bytes(&bytes);
    }
    ui.same_line();
    if ui.button("Clear##terminal") {
        terminal.screen.clear();
        terminal.shown = 0;
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::BusBuilder;

    use super::*;

    /// The window of a new ACIA on the terminal.
    fn window() -> AciaWindow {
        let range = AddressRange::new(0x8100, 0x81FF).unwrap();
        let (link, _buffer) = TerminalLink::new();
        let acia = Acia::new(1_000_000, Box::new(link));
        let mut builder = BusBuilder::new();
        let item = builder.add_device(range, Box::new(acia));
        let bus = builder.build().unwrap();
        let entry = bus.devices().next().unwrap();
        let acia = entry.device.as_any().downcast_ref::<Acia>().unwrap();
        AciaWindow::new(item, range, acia)
    }

    #[test]
    fn the_irq_output_is_a_pin_of_the_acia() {
        let (link, _buffer) = TerminalLink::new();
        let acia = Acia::new(1_000_000, Box::new(link));
        assert_eq!(acia.pin_names(), ["IRQ"]);
    }

    #[test]
    fn the_terminal_text_stays_after_a_power_cycle() {
        let mut old = window();
        assert_eq!(old.key().stable_id(), "acia 8100");
        old.open = false;
        old.terminal
            .as_mut()
            .unwrap()
            .screen
            .feed(*b"BIOS 1.0\r\n> ");
        let mut new = window();
        new.keep_from(old);
        assert!(!new.open);
        let terminal = new.terminal.unwrap();
        assert_eq!(
            terminal.screen.lines().collect::<Vec<_>>(),
            ["BIOS 1.0", "> "]
        );
        assert_eq!(terminal.shown, 0, "scrolls to the end when drawn");
    }

    fn screen(bytes: &[u8]) -> Vec<String> {
        let mut screen = TerminalScreen::new(100);
        screen.feed(bytes.iter().copied());
        screen.lines().map(str::to_string).collect()
    }

    #[test]
    fn text_and_line_breaks() {
        assert_eq!(screen(b"Hello\r\nG3!"), ["Hello", "G3!"]);
        assert_eq!(screen(b"a\nb\n"), ["a", "b", ""]);
        assert_eq!(screen(b""), [""]);
    }

    #[test]
    fn carriage_return_and_backspace_overwrite() {
        assert_eq!(screen(b"12345\rab"), ["ab345"]);
        assert_eq!(screen(b"abc\x08X"), ["abX"]);
        assert_eq!(screen(b"\x08\x08a"), ["a"], "not before the start");
    }

    #[test]
    fn other_bytes_in_hexadecimal() {
        assert_eq!(screen(&[b'A', 0x1B, 0xFF, 0x00]), ["A<1B><FF><00>"]);
    }

    #[test]
    fn only_the_last_lines_are_kept() {
        let mut screen = TerminalScreen::new(3);
        screen.feed(b"1\n2\n3\n4\n5".iter().copied());
        let lines: Vec<&str> = screen.lines().collect();
        assert_eq!(lines, ["3", "4", "5"]);
        screen.clear();
        assert_eq!(screen.lines().collect::<Vec<_>>(), [""]);
    }

    #[test]
    fn typed_characters_as_bytes() {
        assert_eq!(typed_byte('H'), b'H');
        assert_eq!(typed_byte('~'), b'~');
        assert_eq!(typed_byte('č'), b'?');
        assert_eq!(typed_byte('µ'), b'?');
    }

    #[test]
    fn the_input_field_keeps_nothing() {
        let mut bytes = Vec::new();
        let mut typed = TypedBytes(&mut bytes);
        assert_eq!(typed.char_filter('a'), None);
        assert_eq!(typed.char_filter('ž'), None);
        assert_eq!(bytes, b"a?");
    }
}
