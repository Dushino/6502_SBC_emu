//! The windows of the simple ports (specification, sections 7.7 and 7.8;
//! the mockup `work/image_68132ea7.jpg`): `PORT_IN` with a switch for every
//! bit, each one a switch or a push-button, and `PORT_OUT` with an LED for
//! every bit. A right click on a switch or an LED sets a pin point.

use dear_imgui_rs::{TableColumnFlags, TableFlags, TableOptions, TableSizingPolicy, Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::{PortIn, PortOut};

use crate::panel;
use crate::pin_watch::{self, PinMarks, PinRequest};
use crate::session::Session;

/// Width of the column of one bit.
const BIT_WIDTH: f32 = 42.0;
/// The track of a switch that is on, and off.
pub const ON_COLOR: [f32; 4] = [0.26, 0.59, 0.98, 1.0];
pub const OFF_COLOR: [f32; 4] = [0.35, 0.35, 0.40, 1.0];
/// The knob of a switch.
pub const KNOB_COLOR: [f32; 4] = [0.95, 0.95, 0.95, 1.0];
/// An LED that is on, and off.
pub const LED_ON_COLOR: [f32; 4] = [0.3, 0.9, 0.4, 1.0];
pub const LED_OFF_COLOR: [f32; 4] = [0.22, 0.24, 0.26, 1.0];
const HIGH_TEXT_COLOR: [f32; 4] = [0.3, 0.9, 0.4, 1.0];

/// The names of the bits, bit 7 first.
pub fn bit_names() -> [String; 8] {
    std::array::from_fn(|index| format!("D{}", 7 - index))
}

/// The mask of the bit in column `column` (bit 7 first).
fn column_mask(column: usize) -> u8 {
    0x80 >> column
}

/// The pin points and analyser channels at the bits of the port added as
/// `item`, bit 7 first.
fn bit_watches(session: &Session, item: ItemId) -> [PinMarks; 8] {
    let debugger = session.debugger();
    bit_names().map(|name| pin_watch::marks_at(debugger, item, &name))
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
    let values = panel::values_font(ui);
    for name in bit_names() {
        ui.table_next_column();
        ui.text(format!(" {name}"));
    }
    drop(values);
    Some(table)
}

/// The level of a bit as `0` or `1`, green when high.
fn level_text(ui: &Ui, high: bool) {
    let _values = panel::values_font(ui);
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
    /// The configuration item of the port.
    pub fn item(&self) -> ItemId {
        self.item
    }

    /// The bits that are push-buttons.
    pub fn push_buttons(&self) -> u8 {
        self.push
    }

    /// Makes the bits `push` push-buttons, the others switches.
    pub fn set_push_buttons(&mut self, push: u8) {
        self.push = push;
    }

    /// The levels of the switches (the rest levels of the push-buttons).
    pub fn switches(&self) -> u8 {
        self.switches
    }

    /// Sets the switches; the port gets them when the window is drawn.
    pub fn set_switches(&mut self, switches: u8) {
        self.switches = switches;
    }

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
        // The value at the top is drawn before the buttons tell whether
        // they are held: it shows those held in the last frame.
        let held_before = std::mem::take(&mut self.held);
        // The bits the pattern generator drives keep its levels.
        let owners = session.pin_owners(self.item);
        let driven = (owners.iter().fold(0, |mask, (pins, _)| mask | pins) & 0xFF) as u8;
        let owner = |mask: u8| {
            owners
                .iter()
                .find(|(pins, _)| pins & u64::from(mask) != 0)
                .map(|(_, owner)| owner.clone())
        };
        let port_value = session
            .machine()
            .bus()
            .device(self.item)
            .map_or(0, |device| device.pin_levels() as u8);
        let shown = |switched: u8| (switched & !driven) | (port_value & driven);
        if self.open {
            let value = shown(input_value(self.switches, self.push, held_before));
            let watches = bit_watches(session, self.item);
            let mut request: Option<PinRequest> = None;
            let Self {
                open,
                key,
                switches,
                push,
                held,
                ..
            } = self;
            panel::window(ui, key, open).build(|| {
                {
                    let _values = panel::values_font(ui);
                    ui.text(value_text(value));
                }
                let Some(_table) = bit_table(ui, "inputs") else {
                    return;
                };
                ui.table_next_row();
                for (column, &watch) in watches.iter().enumerate() {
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
                    pin_watch::draw_frame(ui, watch);
                    if ui.is_item_hovered() {
                        let what = match (owner(mask), driven & mask != 0) {
                            (Some(owner), true) => {
                                format!("Driven by {owner}: the switch waits")
                            }
                            _ if is_push => "Push-button: hold to invert the bit".to_string(),
                            _ => "Switch: click to switch the bit".to_string(),
                        };
                        ui.tooltip_text(format!("{what}\n{}", pin_watch::tooltip_line(watch)));
                    }
                    let name = &bit_names()[column];
                    if let Some(choice) = pin_watch::context_menu(ui, name, watch) {
                        request = Some(choice);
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
                        shown(input_value(*switches, *push, *held)) & column_mask(column) != 0,
                    );
                }
            });
            if let Some(request) = request {
                pin_watch::apply(session, self.item, &request);
            }
        }
        let switched = input_value(self.switches, self.push, self.held);
        if let Some(port) = session
            .device_mut(self.item)
            .and_then(|device| device.as_any_mut().downcast_mut::<PortIn>())
        {
            let value = (switched & !driven) | (port.value() & driven);
            if port.value() != value {
                port.set_value(value);
            }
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
        draw.add_circle([knob, y + radius], radius - 2.0, KNOB_COLOR)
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
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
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
        let watches = bit_watches(session, self.item);
        let mut request: Option<PinRequest> = None;
        let Self { open, key, .. } = self;
        panel::window(ui, key, open).build(|| {
            {
                let _values = panel::values_font(ui);
                ui.text(value_text(value));
            }
            let Some(_table) = bit_table(ui, "outputs") else {
                return;
            };
            ui.table_next_row();
            let height = ui.frame_height();
            for (column, &watch) in watches.iter().enumerate() {
                ui.table_next_column();
                let on = value & column_mask(column) != 0;
                let width = panel::px(ui, BIT_WIDTH - 8.0);
                ui.invisible_button(format!("##led{column}"), [width, height]);
                let [left, top] = ui.item_rect_min();
                let center = [left + width / 2.0, top + height / 2.0];
                let radius = height * 0.35;
                ui.with_window_draw_list(|draw| {
                    let color = if on { LED_ON_COLOR } else { LED_OFF_COLOR };
                    draw.add_circle(center, radius, color).filled(true).build();
                    draw.add_circle(center, radius, [0.5, 0.5, 0.55, 1.0])
                        .build();
                });
                pin_watch::draw_ring(ui, center, height * 0.5, watch);
                let name = &bit_names()[column];
                if ui.is_item_hovered() {
                    let level = u8::from(on);
                    ui.tooltip_text(format!(
                        "{name}: output, {level}\n{}",
                        pin_watch::tooltip_line(watch)
                    ));
                }
                if let Some(choice) = pin_watch::context_menu(ui, name, watch) {
                    request = Some(choice);
                }
            }
            ui.table_next_row();
            for column in 0..8 {
                ui.table_next_column();
                level_text(ui, value & column_mask(column) != 0);
            }
        });
        if let Some(request) = request {
            pin_watch::apply(session, self.item, &request);
        }
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::Device;

    use super::*;

    #[test]
    fn the_bits_are_named_as_the_pins_of_the_ports() {
        let names = bit_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut pins = PortIn::new().pin_names().to_vec();
        pins.reverse();
        assert_eq!(names, pins, "bit 7 first");
        assert_eq!(PortOut::new().pin_names(), PortIn::new().pin_names());
    }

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
