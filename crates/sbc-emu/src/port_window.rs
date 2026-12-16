//! The windows of the simple ports (specification, sections 7.7 and 7.8;
//! the mockup `work/image_68132ea7.jpg`): `PORT_IN` with a switch for every
//! bit, each one a switch or a push-button, and `PORT_OUT` with an LED for
//! every bit.

use dear_imgui_rs::{TableColumnFlags, TableFlags, TableOptions, TableSizingPolicy, Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::{PortIn, PortOut};

use crate::panel;
use crate::session::Session;

/// Width of the column of one bit.
const BIT_WIDTH: f32 = 42.0;
const ON_COLOR: [f32; 4] = [0.26, 0.59, 0.98, 1.0];
const OFF_COLOR: [f32; 4] = [0.35, 0.35, 0.40, 1.0];
const LED_ON_COLOR: [f32; 4] = [0.3, 0.9, 0.4, 1.0];
const LED_OFF_COLOR: [f32; 4] = [0.22, 0.24, 0.26, 1.0];
const HIGH_TEXT_COLOR: [f32; 4] = [0.3, 0.9, 0.4, 1.0];

/// The names of the bits, bit 7 first.
pub fn bit_names() -> [String; 8] {
    std::array::from_fn(|index| format!("D{}", 7 - index))
}

/// The mask of the bit in column `column` (bit 7 first).
fn column_mask(column: usize) -> u8 {
    0x80 >> column
}

/// A value in hexadecimal and binary, e.g. `$5A  %01011010`.
pub fn value_text(value: u8) -> String {
    format!("${value:02X}  %{value:08b}")
}

/// The input bits: the levels of the switches, with the push-buttons
/// (`push`) held down (`held`) inverted.
pub fn input_value(switches: u8, push: u8, held: u8) -> u8 {
    switches ^ (push & held)
}

/// The table of the 8 bits with fixed columns; `None` if not shown.
fn bit_table<'ui>(ui: &'ui Ui, id: &str) -> Option<impl Drop + 'ui> {
    let flags = TableOptions::new()
        .flags(TableFlags::BORDERS | TableFlags::NO_HOST_EXTEND_X)
        .sizing_policy(TableSizingPolicy::FixedFit);
    let table = ui.begin_table_with_flags(id, 8, flags)?;
    for name in bit_names() {
        ui.table_setup_column_fixed_width(&name, TableColumnFlags::NONE, panel::px(ui, BIT_WIDTH));
    }
    ui.table_next_row();
    for name in bit_names() {
        ui.table_next_column();
        ui.text(format!(" {name}"));
    }
    Some(table)
}

/// The level of a bit as `0` or `1`, green when high.
fn level_text(ui: &Ui, high: bool) {
    if high {
        ui.text_colored(HIGH_TEXT_COLOR, "  1");
    } else {
        ui.text_disabled("  0");
    }
}

/// The window of a `PORT_IN`.
pub struct PortInWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
    /// The levels of the switches (the rest levels of the push-buttons).
    switches: u8,
    /// The bits that are push-buttons.
    push: u8,
    /// The push-buttons held down in this frame.
    held: u8,
}

impl PortInWindow {
    /// The window of the port added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange, port: &PortIn) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("port_in {:04X}", range.start()),
                &format!("PORT_IN ({range})"),
            ),
            item,
            switches: port.value(),
            push: 0,
            held: 0,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Keeps the switches of `old`, the window of the same port before a
    /// power cycle: they are outside the computer.
    pub fn keep_from(&mut self, old: &PortInWindow) {
        self.open = old.open;
        self.switches = old.switches;
        self.push = old.push;
    }

    /// Draws the window and gives the port the levels of its switches and
    /// buttons (also while the window is hidden).
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        self.held = 0;
        if self.open {
            let value = input_value(self.switches, self.push, self.held);
            let Self {
                open,
                key,
                switches,
                push,
                held,
                ..
            } = self;
            panel::window(ui, key, open).build(|| {
                ui.text(value_text(value));
                let Some(_table) = bit_table(ui, "inputs") else {
                    return;
                };
                ui.table_next_row();
                for column in 0..8 {
                    ui.table_next_column();
                    let mask = column_mask(column);
                    let size = [panel::px(ui, BIT_WIDTH - 8.0), ui.frame_height()];
                    let clicked = ui.invisible_button(format!("##switch{column}"), size);
                    let is_push = *push & mask != 0;
                    if is_push && ui.is_item_active() {
                        *held |= mask;
                    } else if !is_push && clicked {
                        *switches ^= mask;
                    }
                    let on = input_value(*switches, *push, *held) & mask != 0;
                    draw_switch(ui, on);
                    if ui.is_item_hovered() {
                        ui.tooltip_text(if is_push {
                            "Push-button: hold to invert the bit"
                        } else {
                            "Switch: click to switch the bit"
                        });
                    }
                }
                ui.table_next_row();
                for column in 0..8 {
                    ui.table_next_column();
                    let mask = column_mask(column);
                    let label = if *push & mask != 0 { "PUSH" } else { "SW" };
                    if ui.small_button(format!("{label}##mode{column}")) {
                        *push ^= mask;
                    }
                    if ui.is_item_hovered() {
                        ui.tooltip_text("Switch (SW) or push-button (PUSH)");
                    }
                }
                ui.table_next_row();
                for column in 0..8 {
                    ui.table_next_column();
                    level_text(
                        ui,
                        input_value(*switches, *push, *held) & column_mask(column) != 0,
                    );
                }
            });
        }
        let value = input_value(self.switches, self.push, self.held);
        if let Some(port) = session
            .device_mut(self.item)
            .and_then(|device| device.as_any_mut().downcast_mut::<PortIn>())
            && port.value() != value
        {
            port.set_value(value);
        }
    }
}

/// A switch on the rectangle of the last item: a rounded track with a knob,
/// right and blue when on.
fn draw_switch(ui: &Ui, on: bool) {
    let [left, top] = ui.item_rect_min();
    let [right, bottom] = ui.item_rect_max();
    let height = (bottom - top) * 0.7;
    let width = (height * 2.0).min(right - left);
    let x = left + (right - left - width) / 2.0;
    let y = top + (bottom - top - height) / 2.0;
    let radius = height / 2.0;
    let knob = if on { x + width - radius } else { x + radius };
    ui.with_window_draw_list(|draw| {
        draw.add_rect(
            [x, y],
            [x + width, y + height],
            if on { ON_COLOR } else { OFF_COLOR },
        )
        .filled(true)
        .rounding(radius)
        .build();
        draw.add_circle([knob, y + radius], radius - 2.0, [0.95, 0.95, 0.95, 1.0])
            .filled(true)
            .build();
    });
}

/// The window of a `PORT_OUT`.
pub struct PortOutWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
}

impl PortOutWindow {
    /// The window of the port added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("port_out {:04X}", range.start()),
                &format!("PORT_OUT ({range})"),
            ),
            item,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the window: an LED for every bit.
    pub fn draw(&mut self, ui: &Ui, session: &Session) {
        if !self.open {
            return;
        }
        let Some(value) = session
            .machine()
            .bus()
            .devices()
            .find(|entry| entry.item == self.item)
            .and_then(|entry| entry.device.as_any().downcast_ref::<PortOut>())
            .map(PortOut::value)
        else {
            return;
        };
        let Self { open, key, .. } = self;
        panel::window(ui, key, open).build(|| {
            ui.text(value_text(value));
            let Some(_table) = bit_table(ui, "outputs") else {
                return;
            };
            ui.table_next_row();
            let height = ui.frame_height();
            for column in 0..8 {
                ui.table_next_column();
                let on = value & column_mask(column) != 0;
                let width = panel::px(ui, BIT_WIDTH - 8.0);
                ui.dummy([width, height]);
                let [left, top] = ui.item_rect_min();
                let center = [left + width / 2.0, top + height / 2.0];
                let radius = height * 0.35;
                ui.with_window_draw_list(|draw| {
                    let color = if on { LED_ON_COLOR } else { LED_OFF_COLOR };
                    draw.add_circle(center, radius, color).filled(true).build();
                    draw.add_circle(center, radius, [0.5, 0.5, 0.55, 1.0])
                        .build();
                });
            }
            ui.table_next_row();
            for column in 0..8 {
                ui.table_next_column();
                level_text(ui, value & column_mask(column) != 0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_from_7_down() {
        assert_eq!(bit_names()[0], "D7");
        assert_eq!(bit_names()[7], "D0");
        assert_eq!(column_mask(0), 0x80);
        assert_eq!(column_mask(7), 0x01);
    }

    #[test]
    fn values_in_hexadecimal_and_binary() {
        assert_eq!(value_text(0x5A), "$5A  %01011010");
        assert_eq!(value_text(0x00), "$00  %00000000");
    }

    #[test]
    fn push_buttons_invert_their_bit_while_held() {
        let switches = 0b1000_0001;
        let push = 0b0000_0011;
        assert_eq!(input_value(switches, push, 0), 0b1000_0001, "at rest");
        assert_eq!(
            input_value(switches, push, 0b0000_0010),
            0b1000_0011,
            "D1 held: 1"
        );
        assert_eq!(
            input_value(switches, push, 0b0000_0001),
            0b1000_0000,
            "D0 held: 0"
        );
        assert_eq!(
            input_value(switches, push, 0b1000_0000),
            0b1000_0001,
            "D7 is a switch: holding does nothing"
        );
    }
}
