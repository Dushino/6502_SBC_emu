//! The window of a 6522 VIA (specification, section 7.1; the mockup
//! `work/image_68132ea7.jpg`): the pins of both ports with direction and
//! level, inputs switched by a click, the registers and the IRQ state.

use dear_imgui_rs::{TableColumnFlags, TableFlags, TableOptions, TableSizingPolicy, Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::Via;

use crate::panel;
use crate::session::Session;

/// One pin of a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// Its name, e.g. `PA7`.
    pub name: String,
    /// Whether it is an output.
    pub output: bool,
    /// Its level.
    pub high: bool,
    /// Its bit in the port.
    pub mask: u8,
}

/// The pins of port `port` (`'A'` or `'B'`), bit 7 first.
pub fn pins(port: char, outputs: u8, levels: u8) -> Vec<Pin> {
    (0..8)
        .rev()
        .map(|bit| {
            let mask = 1 << bit;
            Pin {
                name: format!("P{port}{bit}"),
                output: outputs & mask != 0,
                high: levels & mask != 0,
                mask,
            }
        })
        .collect()
}

/// The outside levels after a click on an input pin: its level is
/// inverted.
pub fn toggled(levels: u8, pin: &Pin) -> u8 {
    levels ^ pin.mask
}

/// The colour of the level dot of a pin, as in the mockup: a high input
/// green, a high output amber, a low pin grey.
pub fn level_color(pin: &Pin) -> [f32; 4] {
    match (pin.high, pin.output) {
        (false, _) => LOW_COLOR,
        (true, false) => INPUT_COLOR_HIGH,
        (true, true) => OUTPUT_COLOR,
    }
}

const INPUT_COLOR: [f32; 4] = [0.4, 0.8, 1.0, 1.0];
const INPUT_COLOR_HIGH: [f32; 4] = [0.3, 0.9, 0.4, 1.0];
const OUTPUT_COLOR: [f32; 4] = [1.0, 0.75, 0.3, 1.0];
const LOW_COLOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];

/// Width of the column of one pin.
const PIN_WIDTH: f32 = 34.0;
/// Space between the two ports when they are side by side.
const PORT_SPACING: f32 = 16.0;

/// One port as the window shows it.
struct Port {
    name: char,
    pins: Vec<Pin>,
    /// The levels of its pins.
    levels: u8,
    /// The outside levels of its inputs, changed by a click.
    input: u8,
}

/// The window of one VIA.
pub struct ViaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
}

impl ViaWindow {
    /// The window of the VIA added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("via {:04X}", range.start()),
                &format!("6522 VIA ({range})"),
            ),
            item,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the window; clicks on input pins change their levels.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self { open, key, item } = self;
        let Some((ports, registers, irq)) = session
            .machine()
            .bus()
            .devices()
            .find(|entry| entry.item == *item)
            .and_then(|entry| {
                let via = entry.device.as_any().downcast_ref::<Via>()?;
                let port = |name, outputs, levels, input| Port {
                    name,
                    pins: pins(name, outputs, levels),
                    levels,
                    input,
                };
                let ports = [
                    port(
                        'A',
                        via.port_a_outputs(),
                        via.port_a_pins(),
                        via.port_a_input(),
                    ),
                    port(
                        'B',
                        via.port_b_outputs(),
                        via.port_b_pins(),
                        via.port_b_input(),
                    ),
                ];
                Some((ports, via.registers(), entry.device.irq()))
            })
        else {
            return;
        };
        panel::window(ui, key, open).build(|| {
            if irq {
                ui.text_colored(OUTPUT_COLOR, "IRQ: active");
            } else {
                ui.text_disabled("IRQ: inactive");
            }
            let port_width = ui.calc_text_size("Port A (PA7 - PA0)  $FF")[0].max(8.0 * PIN_WIDTH);
            let side_by_side = ui.content_region_avail()[0] >= 2.0 * port_width + PORT_SPACING;
            let mut clicked = None;
            for (index, port) in ports.iter().enumerate() {
                if index > 0 && side_by_side {
                    ui.same_line_with_spacing(0.0, PORT_SPACING);
                }
                ui.group(|| {
                    let name = port.name;
                    ui.text(format!("Port {name} (P{name}7 - P{name}0)"));
                    ui.same_line();
                    ui.text_disabled(format!("${:02X}", port.levels));
                    if let Some(pin) = draw_port(ui, port) {
                        clicked = Some((name, toggled(port.input, &pin)));
                    }
                });
            }
            if let Some((port, levels)) = clicked
                && let Some(via) = session
                    .device_mut(*item)
                    .and_then(|device| device.as_any_mut().downcast_mut::<Via>())
            {
                if port == 'A' {
                    via.set_port_a_input(levels);
                } else {
                    via.set_port_b_input(levels);
                }
            }
            ui.separator();
            ui.text(format!(
                "ORB ${:02X}  ORA ${:02X}  DDRB ${:02X}  DDRA ${:02X}",
                registers.orb, registers.ora, registers.ddrb, registers.ddra
            ));
            ui.text(format!(
                "T1C ${:04X}  T1L ${:04X}  T2C ${:04X}  SR ${:02X}",
                registers.t1_counter, registers.t1_latch, registers.t2_counter, registers.sr
            ));
            ui.text(format!(
                "ACR ${:02X}  PCR ${:02X}  IFR ${:02X}  IER ${:02X}",
                registers.acr, registers.pcr, registers.ifr, registers.ier
            ));
        });
    }
}

/// The pins of a port: direction, name and level dot; returns the input
/// pin clicked.
fn draw_port(ui: &Ui, port: &Port) -> Option<Pin> {
    let mut clicked = None;
    let flags = TableOptions::new()
        .flags(TableFlags::BORDERS | TableFlags::NO_HOST_EXTEND_X)
        .sizing_policy(TableSizingPolicy::FixedFit);
    let _table =
        ui.begin_table_with_flags(format!("port {}", port.name), port.pins.len(), flags)?;
    for pin in &port.pins {
        ui.table_setup_column_fixed_width(&pin.name, TableColumnFlags::NONE, PIN_WIDTH);
    }
    ui.table_next_row();
    for pin in &port.pins {
        ui.table_next_column();
        if pin.output {
            ui.text_colored(OUTPUT_COLOR, " O");
        } else {
            ui.text_colored(INPUT_COLOR, " I");
        }
    }
    ui.table_next_row();
    for pin in &port.pins {
        ui.table_next_column();
        ui.text(&pin.name);
    }
    ui.table_next_row();
    let height = ui.text_line_height();
    for pin in &port.pins {
        ui.table_next_column();
        let size = [PIN_WIDTH - 8.0, height];
        let level = u8::from(pin.high);
        if pin.output {
            ui.dummy(size);
            if ui.is_item_hovered() {
                ui.tooltip_text(format!("{}: output, {level}", pin.name));
            }
        } else {
            if ui.invisible_button(format!("##{}", pin.name), size) {
                clicked = Some(pin.clone());
            }
            if ui.is_item_hovered() {
                ui.tooltip_text(format!("{}: input, {level}; click to switch", pin.name));
            }
        }
        let [left, top] = ui.item_rect_min();
        let center = [left + size[0] / 2.0, top + height / 2.0];
        ui.with_window_draw_list(|draw| {
            draw.add_circle(center, height * 0.3, level_color(pin))
                .filled(true)
                .build();
        });
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_from_bit_7_down() {
        let pins = pins('A', 0b1100_0000, 0b1010_0101);
        let names: Vec<&str> = pins.iter().map(|pin| pin.name.as_str()).collect();
        assert_eq!(
            names,
            ["PA7", "PA6", "PA5", "PA4", "PA3", "PA2", "PA1", "PA0"]
        );
        assert!(pins[0].output && pins[1].output && !pins[2].output);
        let levels: Vec<bool> = pins.iter().map(|pin| pin.high).collect();
        assert_eq!(levels, [true, false, true, false, false, true, false, true]);
        assert_eq!(pins[7].mask, 0x01);
    }

    #[test]
    fn a_click_inverts_the_input_level() {
        let pins = pins('B', 0x00, 0xFF);
        assert_eq!(toggled(0xFF, &pins[0]), 0x7F, "PB7");
        assert_eq!(toggled(0x7F, &pins[0]), 0xFF);
        assert_eq!(toggled(0xFF, &pins[7]), 0xFE, "PB0");
    }

    #[test]
    fn level_colours_as_in_the_mockup() {
        let pins = pins('A', 0b1010_0000, 0b1100_0000);
        assert_eq!(level_color(&pins[0]), OUTPUT_COLOR, "high output");
        assert_eq!(level_color(&pins[1]), INPUT_COLOR_HIGH, "high input");
        assert_eq!(level_color(&pins[2]), LOW_COLOR, "low output");
        assert_eq!(level_color(&pins[3]), LOW_COLOR, "low input");
    }
}
