//! The memory panel (specification, section 9.5): a hexadecimal and ASCII
//! dump of the CPU view or of a chosen bank, editable while paused. Only RAM
//! can be changed; the change goes in like a loaded program, without bus
//! events (ROM, device registers and unmapped addresses are read-only here).

use dear_imgui_rs::{ListClipper, Ui, WindowKey};
use sbc_core::bus::Bus;
use sbc_core::debugger::parse_location;

use crate::label_field::LabelField;
use crate::layout::Options;
use crate::panel::{self, Editing, Input, parse_hex};
use crate::session::Session;
use crate::theme::palette;

/// Bytes in one row of the dump.
pub const BYTES_PER_ROW: usize = 16;

/// Number of rows of the whole address space.
const ROWS: usize = 0x10000 / BYTES_PER_ROW;

/// What the dump shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// What the CPU sees: the `MBANK` window shows the selected bank.
    Cpu,
    /// The `MBANK` window shows this bank.
    Bank(u8),
}

/// The names of the views for a machine with `bank_count` banks (0 without
/// `MBANK`): `CPU view`, `Bank 0`, …
pub fn view_names(bank_count: usize) -> Vec<String> {
    std::iter::once("CPU view".to_string())
        .chain((0..bank_count).map(|bank| format!("Bank {bank}")))
        .collect()
}

/// The view of a position in [`view_names`].
pub fn view_at(index: usize) -> View {
    match index {
        0 => View::Cpu,
        bank => View::Bank((bank - 1) as u8),
    }
}

/// A byte as the view shows it; never has side effects.
pub fn read(bus: &Bus, view: View, address: u16) -> u8 {
    match view {
        View::Cpu => bus.peek(address),
        View::Bank(bank) => bus
            .peek_in_bank(address, bank)
            .unwrap_or_else(|| bus.peek(address)),
    }
}

/// The bank to write through in a view: the selected or the chosen one;
/// `None` without `MBANK`.
pub fn write_bank(bus: &Bus, view: View) -> Option<u8> {
    match view {
        View::Cpu => bus.selected_bank(),
        View::Bank(bank) => Some(bank),
    }
}

/// A byte as an ASCII character; `.` for the others.
pub fn ascii(byte: u8) -> char {
    if (0x20..0x7F).contains(&byte) {
        char::from(byte)
    } else {
        '.'
    }
}

/// The panel and what it remembers between frames.
pub struct MemoryPanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    view: usize,
    goto: LabelField,
    /// A row to scroll to in the next frame.
    scroll_to: Option<usize>,
    /// The first row shown.
    top_row: usize,
    editing: Option<Editing<u16>>,
    error: Option<String>,
}

impl Default for MemoryPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("memory", "Memory"),
            view: 0,
            goto: LabelField::default(),
            scroll_to: None,
            top_row: 0,
            editing: None,
            error: None,
        }
    }
}

impl MemoryPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Keeps the view, the first row shown and the *Go to* field.
    pub fn save_options(&self, options: &mut Options) {
        options.set("memory.view", self.view);
        options.set_address("memory.top", (self.top_row * BYTES_PER_ROW) as u16);
        options.set("memory.goto", &self.goto.text);
    }

    /// Takes the view, the first row and the *Go to* field back.
    pub fn load_options(&mut self, options: &Options) {
        if let Some(view) = options.number("memory.view") {
            self.view = view;
        }
        if let Some(top) = options.address("memory.top") {
            self.top_row = usize::from(top) / BYTES_PER_ROW;
            self.scroll_to = Some(self.top_row);
        }
        if let Some(text) = options.get("memory.goto") {
            self.goto.text = text.to_string();
        }
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            view,
            goto,
            scroll_to,
            top_row,
            editing,
            error,
        } = self;
        panel::window(ui, key, open).build(|| {
            let entered = goto.input(
                ui,
                session.labels(),
                "##goto",
                "Go to address or label",
                panel::px(ui, 160.0),
            );
            let names = view_names(session.machine().bus().bank_count());
            if *view >= names.len() {
                // The bank is gone (a power cycle with a changed configuration).
                *view = 0;
            }
            if names.len() > 1 {
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 110.0));
                ui.combo_simple_string("##view", view, &names);
            }
            if goto.draw_list(ui) || entered {
                let text = &goto.text;
                match parse_location(text).and_then(|location| {
                    location
                        .resolve(session.labels())
                        .ok_or_else(|| format!("unknown label in `{text}`"))
                }) {
                    Ok(address) => {
                        *scroll_to = Some(usize::from(address) / BYTES_PER_ROW);
                        *error = None;
                    }
                    Err(message) => *error = Some(message),
                }
            }
            if let Some(message) = error {
                ui.text_colored(palette().error, message.as_str());
            }
            let current = view_at(*view);
            if session.is_running() {
                *editing = None;
            }
            ui.child_window("##rows").build(|| {
                let _values = panel::values_font(ui);
                draw_rows(ui, session, current, scroll_to, editing, error);
                let row_height = ui.text_line_height_with_spacing();
                *top_row = (ui.scroll_y() / row_height).round() as usize;
            });
        });
    }
}

/// The visible rows of the dump.
fn draw_rows(
    ui: &Ui,
    session: &mut Session,
    view: View,
    scroll_to: &mut Option<usize>,
    editing: &mut Option<Editing<u16>>,
    error: &mut Option<String>,
) {
    let row_height = ui.text_line_height_with_spacing();
    if let Some(row) = scroll_to.take() {
        ui.set_scroll_y(row as f32 * row_height);
    }
    let cell_width = ui.calc_text_size("FF")[0];
    let paused = !session.is_running();
    let mut clipper = ListClipper::new(ROWS).items_height(row_height).begin(ui);
    while clipper.step() {
        for row in clipper.display_start()..clipper.display_end() {
            let start = (row * BYTES_PER_ROW) as u16;
            ui.text(format!("{start:04X} "));
            let mut text = String::with_capacity(BYTES_PER_ROW);
            for column in 0..BYTES_PER_ROW {
                let address = start + column as u16;
                let byte = read(session.machine().bus(), view, address);
                text.push(ascii(byte));
                ui.same_line_with_spacing(0.0, panel::px(ui, if column == 8 { 12.0 } else { 6.0 }));
                match editing {
                    Some(edit) if edit.cell == address => {
                        // An ID of its own: after Enter the next byte is
                        // edited in the same frame, and with the ID of the
                        // field before it would count as deactivated.
                        let id = format!("byte {address:04X}");
                        match panel::edit_field(ui, &id, edit, cell_width + panel::px(ui, 8.0)) {
                            Input::Typing => {}
                            Input::Cancelled => *editing = None,
                            Input::Done => {
                                let bank = write_bank(session.machine().bus(), view);
                                let result = parse_hex(&edit.text, 0xFF)
                                    .and_then(|value| session.poke(address, value as u8, bank));
                                match result {
                                    Ok(()) => {
                                        *error = None;
                                        // Go on with the next byte.
                                        let next = address.wrapping_add(1);
                                        let value = read(session.machine().bus(), view, next);
                                        *editing = Some(Editing::new(next, format!("{value:02X}")));
                                    }
                                    Err(message) => {
                                        *error = Some(message);
                                        *editing = None;
                                    }
                                }
                            }
                        }
                    }
                    _ => {
                        let editable = paused && session.machine().bus().is_ram(address);
                        if editable {
                            let clicked = ui
                                // `###`: the ID of the address, not of the byte.
                                .selectable_config(format!("{byte:02X}###{address:04X}"))
                                .size([cell_width, 0.0])
                                .build();
                            if clicked {
                                *editing = Some(Editing::new(address, format!("{byte:02X}")));
                            }
                        } else if session.machine().bus().is_ram(address) {
                            ui.text(format!("{byte:02X}"));
                        } else {
                            ui.text_disabled(format!("{byte:02X}"));
                        }
                    }
                }
            }
            ui.same_line_with_spacing(0.0, panel::px(ui, 12.0));
            ui.text(&text);
        }
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::address::AddressRange;
    use sbc_core::bus::BusBuilder;

    use super::*;

    fn banked_bus() -> Bus {
        let range = |start, end| AddressRange::new(start, end).unwrap();
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x3FFF));
        builder.add_ram(range(0x4000, 0x7FFF));
        builder.build().unwrap()
    }

    #[test]
    fn views_of_a_banked_machine() {
        assert_eq!(view_names(0), ["CPU view"]);
        assert_eq!(
            view_names(4),
            ["CPU view", "Bank 0", "Bank 1", "Bank 2", "Bank 3"]
        );
        assert_eq!(view_at(0), View::Cpu);
        assert_eq!(view_at(3), View::Bank(2));
    }

    #[test]
    fn reading_and_writing_through_views() {
        let mut bus = banked_bus();
        bus.write(0x8200, 1); // bank 1 selected
        bus.write(0x0010, 0x11);
        bus.write(0x8200, 2);
        bus.write(0x0010, 0x22);
        assert_eq!(read(&bus, View::Cpu, 0x0010), 0x22, "the selected bank");
        assert_eq!(read(&bus, View::Bank(1), 0x0010), 0x11);
        assert_eq!(
            read(&bus, View::Bank(1), 0x4000),
            0x00,
            "outside the window"
        );
        assert_eq!(write_bank(&bus, View::Cpu), Some(2));
        assert_eq!(write_bank(&bus, View::Bank(3)), Some(3));
    }

    #[test]
    fn ascii_column() {
        assert_eq!(ascii(b'A'), 'A');
        assert_eq!(ascii(b' '), ' ');
        assert_eq!(ascii(0x00), '.');
        assert_eq!(ascii(0x7F), '.');
        assert_eq!(ascii(0xC1), '.');
    }
}
