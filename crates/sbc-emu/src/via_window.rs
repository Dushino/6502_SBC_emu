//! The window of a 6522 VIA (specification, section 7.1; the mockup
//! `work/image_68132ea7.jpg`): the pins of both ports and the control lines
//! with direction and level, inputs switched by a click, what the control
//! lines and the shift register do, the registers and the IRQ state.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::Via;
use sbc_core::devices::via::{ControlLine, LineMode, ShiftMode};

use crate::panel;
use crate::pin_watch;
use crate::port_view::{self, PortView, edge_text, line_pin, pins, port_lines};
use crate::session::Session;

/// The control lines of port `port` (`'A'`: CA1, CA2; `'B'`: CB1, CB2).
pub fn control_lines(via: &Via, port: char) -> [(ControlLine, port_view::Pin); 2] {
    port_lines(port).map(|line| (line, line_pin(line.name(), via.control_line(line))))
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

/// Port `name` of `via` as the window shows it.
fn port_view(via: &Via, name: char) -> PortView<ControlLine> {
    let (outputs, levels, input) = if name == 'A' {
        (via.port_a_outputs(), via.port_a_pins(), via.port_a_input())
    } else {
        (via.port_b_outputs(), via.port_b_pins(), via.port_b_input())
    };
    PortView {
        name,
        pins: pins(name, outputs, levels),
        levels,
        input,
        lines: control_lines(via, name)
            .map(|(line, pin)| (line, pin, via.control_input(line)))
            .to_vec(),
        texts: line_texts(via, name),
    }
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
        let Some((mut ports, registers, irq)) = session
            .machine()
            .bus()
            .devices()
            .find(|entry| entry.item == *item)
            .and_then(|entry| {
                let via = entry.device.as_any().downcast_ref::<Via>()?;
                let ports = [port_view(via, 'A'), port_view(via, 'B')];
                Some((ports, via.registers(), entry.device.irq()))
            })
        else {
            return;
        };
        let debugger = session.debugger();
        for port in &mut ports {
            port.mark(session, *item);
        }
        let irq_watch = pin_watch::marks_at(debugger, *item, "IRQ");
        panel::window(ui, key, open).build(|| {
            if let Some(request) = port_view::draw_irq(ui, "IRQ", irq, irq_watch) {
                pin_watch::apply(session, *item, &request);
            }
            if let Some(click) = port_view::draw_ports(ui, &ports) {
                port_view::apply::<Via>(session, *item, click);
            }
            ui.separator();
            // The registers in the font of the values.
            let _values = panel::values_font(ui);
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

#[cfg(test)]
mod tests {
    use sbc_core::bus::Device;

    use super::*;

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
    fn the_window_names_the_pins_as_the_chip() {
        let via = Via::new();
        let names = via.pin_names();
        let ports = [port_view(&via, 'A'), port_view(&via, 'B')];
        assert_eq!(
            port_view::unknown_names(&ports, names),
            Vec::<String>::new()
        );
        assert!(names.contains(&"IRQ"));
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
