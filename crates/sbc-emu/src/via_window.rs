//! The window of a 6522 VIA (specification, section 7.1; the mockup
//! `work/image_68132ea7.jpg`): the pins of both ports and the control lines
//! with direction and level, inputs switched by a click, what the control
//! lines and the shift register do, the registers and the IRQ state.

use dear_imgui_rs::{TableColumnFlags, TableFlags, TableOptions, TableSizingPolicy, Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::Via;
use sbc_core::devices::via::{ControlLine, LineMode, ShiftMode};

use crate::panel;
use crate::session::Session;

/// One pin of a port, or a control line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// Its name, e.g. `PA7` or `CA1`.
    pub name: String,
    /// Whether it is an output.
    pub output: bool,
    /// Its level.
    pub high: bool,
    /// Its bit in the port (0 for a control line).
    pub mask: u8,
}

/// The control lines of port `port` (`'A'`: CA1, CA2; `'B'`: CB1, CB2).
pub fn control_lines(via: &Via, port: char) -> [(ControlLine, Pin); 2] {
    let lines = if port == 'A' {
        [ControlLine::Ca1, ControlLine::Ca2]
    } else {
        [ControlLine::Cb1, ControlLine::Cb2]
    };
    lines.map(|line| {
        let state = via.control_line(line);
        let pin = Pin {
            name: line.name().to_string(),
            output: state.output,
            high: state.high,
            mask: 0,
        };
        (line, pin)
    })
}

/// The active edge, as text.
pub fn edge_text(positive: bool) -> &'static str {
    if positive {
        "rising edge"
    } else {
        "falling edge"
    }
}

/// What CA2 or CB2 does, as text.
pub fn line_mode_text(mode: LineMode) -> String {
    match mode {
        LineMode::Input {
            positive,
            independent: false,
        } => format!("input, {}", edge_text(positive)),
        LineMode::Input {
            positive,
            independent: true,
        } => format!("independent, {}", edge_text(positive)),
        LineMode::Handshake => "handshake output".to_string(),
        LineMode::Pulse => "pulse output".to_string(),
        LineMode::Low => "low output".to_string(),
        LineMode::High => "high output".to_string(),
    }
}

/// The mode of the shift register, as text.
pub fn shift_mode_text(mode: ShiftMode) -> &'static str {
    match mode {
        ShiftMode::Disabled => "disabled",
        ShiftMode::InT2 => "in, timer 2",
        ShiftMode::InPhi2 => "in, system clock",
        ShiftMode::InCb1 => "in, clock on CB1",
        ShiftMode::OutFreeT2 => "out, timer 2, free run",
        ShiftMode::OutT2 => "out, timer 2",
        ShiftMode::OutPhi2 => "out, system clock",
        ShiftMode::OutCb1 => "out, clock on CB1",
    }
}

/// The three lines of text next to the control lines of port `port`: what
/// each line does, and the latching of the port or the shift register.
pub fn line_texts(via: &Via, port: char) -> [String; 3] {
    let shift = via.shift_mode();
    if port == 'A' {
        [
            format!("CA1: {}", edge_text(via.ca1_positive())),
            format!("CA2: {}", line_mode_text(via.ca2_mode())),
            if via.port_a_latching() {
                "PA latched on CA1".to_string()
            } else {
                String::new()
            },
        ]
    } else if shift == ShiftMode::Disabled {
        [
            format!("CB1: {}", edge_text(via.cb1_positive())),
            format!("CB2: {}", line_mode_text(via.cb2_mode())),
            if via.port_b_latching() {
                "PB latched on CB1".to_string()
            } else {
                String::new()
            },
        ]
    } else {
        let direction = if shift.is_out() { "out" } else { "in" };
        let clock = if shift.clock_out() { "out" } else { "in" };
        [
            format!("CB1: shift clock {clock}"),
            format!("CB2: shift data {direction}"),
            format!("SR {}: {} of 8", shift_mode_text(shift), via.shift_count()),
        ]
    }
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
    /// Its control lines with the levels driven from outside.
    lines: [(ControlLine, Pin, bool); 2],
    /// What the control lines do.
    texts: [String; 3],
}

impl Port {
    fn new(via: &Via, name: char) -> Self {
        let (outputs, levels, input) = if name == 'A' {
            (via.port_a_outputs(), via.port_a_pins(), via.port_a_input())
        } else {
            (via.port_b_outputs(), via.port_b_pins(), via.port_b_input())
        };
        Self {
            name,
            pins: pins(name, outputs, levels),
            levels,
            input,
            lines: control_lines(via, name).map(|(line, pin)| (line, pin, via.control_input(line))),
            texts: line_texts(via, name),
        }
    }
}

/// What the user clicked.
enum Click {
    /// A port's input pins get these outside levels.
    Port(char, u8),
    /// A control line input gets this outside level.
    Line(ControlLine, bool),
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

    /// Draws the window; clicks on input pins and control lines change
    /// their levels.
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
                let ports = [Port::new(via, 'A'), Port::new(via, 'B')];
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
                    if let Some(click) = draw_port(ui, port) {
                        clicked = Some(click);
                    }
                });
            }
            if let Some(click) = clicked
                && let Some(via) = session
                    .device_mut(*item)
                    .and_then(|device| device.as_any_mut().downcast_mut::<Via>())
            {
                match click {
                    Click::Port('A', levels) => via.set_port_a_input(levels),
                    Click::Port(_, levels) => via.set_port_b_input(levels),
                    Click::Line(line, high) => via.set_control_input(line, high),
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

/// A port: its pins, its control lines and what they do; returns what was
/// clicked.
fn draw_port(ui: &Ui, port: &Port) -> Option<Click> {
    let name = port.name;
    ui.text(format!("Port {name} (P{name}7 - P{name}0)"));
    ui.same_line();
    ui.text_disabled(format!("${:02X}", port.levels));
    let mut clicked = draw_pins(ui, &format!("port {name}"), &port.pins)
        .map(|index| Click::Port(name, toggled(port.input, &port.pins[index])));
    let lines: Vec<Pin> = port.lines.iter().map(|(_, pin, _)| pin.clone()).collect();
    if let Some(index) = draw_pins(ui, &format!("lines {name}"), &lines) {
        let (line, _, outside) = port.lines[index];
        clicked = Some(Click::Line(line, !outside));
    }
    ui.same_line();
    ui.group(|| {
        for text in &port.texts {
            ui.text_disabled(text);
        }
    });
    clicked
}

/// A table of pins: direction, name and level dot; returns the index of the
/// input clicked.
fn draw_pins(ui: &Ui, id: &str, pins: &[Pin]) -> Option<usize> {
    let mut clicked = None;
    let flags = TableOptions::new()
        .flags(TableFlags::BORDERS | TableFlags::NO_HOST_EXTEND_X)
        .sizing_policy(TableSizingPolicy::FixedFit);
    let _table = ui.begin_table_with_flags(id, pins.len(), flags)?;
    for pin in pins {
        ui.table_setup_column_fixed_width(&pin.name, TableColumnFlags::NONE, PIN_WIDTH);
    }
    ui.table_next_row();
    for pin in pins {
        ui.table_next_column();
        if pin.output {
            ui.text_colored(OUTPUT_COLOR, " O");
        } else {
            ui.text_colored(INPUT_COLOR, " I");
        }
    }
    ui.table_next_row();
    for pin in pins {
        ui.table_next_column();
        ui.text(&pin.name);
    }
    ui.table_next_row();
    let height = ui.text_line_height();
    for (index, pin) in pins.iter().enumerate() {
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
                clicked = Some(index);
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
    use sbc_core::bus::Device;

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

    fn write(via: &mut Via, register: u16, value: u8) {
        Device::write(via, register, value);
    }

    #[test]
    fn control_lines_of_each_port() {
        let mut via = Via::new();
        write(&mut via, 12, 0b0000_1100); // CA2 low output
        let [(ca1, pin1), (ca2, pin2)] = control_lines(&via, 'A');
        assert_eq!(
            (ca1, pin1.name.as_str(), pin1.output, pin1.high),
            (ControlLine::Ca1, "CA1", false, true)
        );
        assert_eq!(
            (ca2, pin2.output, pin2.high),
            (ControlLine::Ca2, true, false)
        );
        let names = control_lines(&via, 'B').map(|(_, pin)| pin.name);
        assert_eq!(names, ["CB1", "CB2"]);
    }

    #[test]
    fn what_the_control_lines_do() {
        let mut via = Via::new();
        assert_eq!(
            line_texts(&via, 'A'),
            ["CA1: falling edge", "CA2: input, falling edge", ""]
        );
        write(&mut via, 12, 0b0111_1001); // CB2 independent rising, CB1 rising, CA2 handshake, CA1 rising
        write(&mut via, 11, 0x03); // both ports latched
        assert_eq!(
            line_texts(&via, 'A'),
            [
                "CA1: rising edge",
                "CA2: handshake output",
                "PA latched on CA1"
            ]
        );
        assert_eq!(
            line_texts(&via, 'B'),
            [
                "CB1: rising edge",
                "CB2: independent, rising edge",
                "PB latched on CB1"
            ]
        );
        write(&mut via, 11, 0b0001_1000); // shift out under the system clock
        write(&mut via, 10, 0xFF);
        via.tick(4);
        assert_eq!(
            line_texts(&via, 'B'),
            [
                "CB1: shift clock out",
                "CB2: shift data out",
                "SR out, system clock: 2 of 8"
            ]
        );
        write(&mut via, 11, 0b0000_1100);
        assert_eq!(line_texts(&via, 'B')[0], "CB1: shift clock in");
    }

    #[test]
    fn line_modes_as_text() {
        assert_eq!(line_mode_text(LineMode::Pulse), "pulse output");
        assert_eq!(line_mode_text(LineMode::High), "high output");
        assert_eq!(line_mode_text(LineMode::Low), "low output");
        assert_eq!(
            shift_mode_text(ShiftMode::OutFreeT2),
            "out, timer 2, free run"
        );
        assert_eq!(shift_mode_text(ShiftMode::InT2), "in, timer 2");
    }
}
