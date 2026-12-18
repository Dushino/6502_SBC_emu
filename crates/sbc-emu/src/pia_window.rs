//! The window of a 6520 PIA (specification, sections 7.1 and 7.2): the pins
//! of both ports and the control lines with direction and level, inputs
//! switched by a click, what the control lines do, the registers and the
//! state of IRQA and IRQB.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::pia::C2Mode;
use sbc_core::devices::{ControlLine, Pia};

use crate::panel;
use crate::pin_watch;
use crate::port_view::{self, PortView, edge_text, line_pin, pins, port_lines};
use crate::session::Session;

/// What CA1 / CB1 does, as text.
pub fn c1_text(positive: bool, interrupt: bool) -> String {
    let irq = if interrupt { "IRQ on" } else { "IRQ off" };
    format!("{}, {irq}", edge_text(positive))
}

/// What CA2 (`port` `'A'`, read strobe) or CB2 (write strobe) does, as text.
pub fn c2_text(mode: C2Mode, port: char) -> String {
    let strobe = if port == 'A' { "read" } else { "write" };
    match mode {
        C2Mode::Input {
            positive,
            interrupt,
        } => format!("input, {}", c1_text(positive, interrupt)),
        C2Mode::Strobe { pulse: false } => format!("{strobe} strobe until C{port}1"),
        C2Mode::Strobe { pulse: true } => format!("{strobe} strobe, pulse"),
        C2Mode::Manual { high: false } => "low output".to_string(),
        C2Mode::Manual { high: true } => "high output".to_string(),
    }
}

/// The three lines of text next to the control lines of port `port`: what
/// C1 and C2 do, and whether the port register or the DDR is selected.
pub fn line_texts(pia: &Pia, port: char) -> [String; 3] {
    [
        format!(
            "C{port}1: {}",
            c1_text(pia.c1_positive(port), pia.c1_interrupt(port))
        ),
        format!("C{port}2: {}", c2_text(pia.c2_mode(port), port)),
        if pia.ddr_selected(port) {
            format!("DDR{port} selected")
        } else {
            format!("Port {port} selected")
        },
    ]
}

/// Port `name` of `pia` as the window shows it.
fn port_view(pia: &Pia, name: char) -> PortView<ControlLine> {
    let (outputs, levels, input) = if name == 'A' {
        (pia.port_a_outputs(), pia.port_a_pins(), pia.port_a_input())
    } else {
        (pia.port_b_outputs(), pia.port_b_pins(), pia.port_b_input())
    };
    PortView {
        name,
        pins: pins(name, outputs, levels),
        levels,
        input,
        lines: port_lines(name)
            .map(|line| {
                (
                    line,
                    line_pin(line.name(), pia.control_line(line)),
                    pia.control_input(line),
                )
            })
            .to_vec(),
        texts: line_texts(pia, name),
    }
}

/// The window of one PIA.
pub struct PiaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
}

impl PiaWindow {
    /// The window of the PIA added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("pia {:04X}", range.start()),
                &format!("6520 PIA ({range})"),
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
                let pia = entry.device.as_any().downcast_ref::<Pia>()?;
                let ports = [port_view(pia, 'A'), port_view(pia, 'B')];
                Some((ports, pia.registers(), [pia.irq_a(), pia.irq_b()]))
            })
        else {
            return;
        };
        let debugger = session.debugger();
        for port in &mut ports {
            port.mark(session, *item);
        }
        let irq_watches = ["IRQA", "IRQB"].map(|name| pin_watch::marks_at(debugger, *item, name));
        panel::window(ui, key, open).build(|| {
            let mut request = port_view::draw_irq(ui, "IRQA", irq[0], irq_watches[0]);
            ui.same_line_with_spacing(0.0, panel::px(ui, 24.0));
            request = port_view::draw_irq(ui, "IRQB", irq[1], irq_watches[1]).or(request);
            if let Some(request) = request {
                pin_watch::apply(session, *item, &request);
            }
            if let Some(click) = port_view::draw_ports(ui, &ports) {
                port_view::apply::<Pia>(session, *item, click);
            }
            ui.separator();
            // The registers in the font of the values.
            let _values = panel::values_font(ui);
            ui.text(format!(
                "ORA ${:02X}  DDRA ${:02X}  CRA ${:02X}",
                registers.ora, registers.ddra, registers.cra
            ));
            ui.text(format!(
                "ORB ${:02X}  DDRB ${:02X}  CRB ${:02X}",
                registers.orb, registers.ddrb, registers.crb
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::Device;
    use sbc_core::devices::pia::{cr, reg};

    use super::*;

    #[test]
    fn the_window_names_the_pins_as_the_chip() {
        let pia = Pia::new();
        let names = pia.pin_names();
        let ports = [port_view(&pia, 'A'), port_view(&pia, 'B')];
        assert_eq!(
            port_view::unknown_names(&ports, names),
            Vec::<String>::new()
        );
        assert!(names.contains(&"IRQA") && names.contains(&"IRQB"));
    }

    #[test]
    fn what_the_control_lines_do() {
        let mut pia = Pia::new();
        assert_eq!(
            line_texts(&pia, 'A'),
            [
                "CA1: falling edge, IRQ off",
                "CA2: input, falling edge, IRQ off",
                "DDRA selected"
            ]
        );
        pia.write(
            reg::CRA,
            cr::PORT | cr::C1_EDGE | cr::C1_ENABLE | cr::C2_OUTPUT,
        );
        pia.write(
            reg::CRB,
            cr::C2_OUTPUT | cr::C2_ENABLE_OR_LEVEL | cr::C1_ENABLE,
        );
        assert_eq!(
            line_texts(&pia, 'A'),
            [
                "CA1: rising edge, IRQ on",
                "CA2: read strobe until CA1",
                "Port A selected"
            ]
        );
        assert_eq!(line_texts(&pia, 'B')[1], "CB2: write strobe, pulse");
        pia.write(reg::CRB, cr::C2_EDGE_OR_MANUAL | cr::C2_ENABLE_OR_LEVEL);
        assert_eq!(line_texts(&pia, 'B')[1], "CB2: input, rising edge, IRQ on");
    }

    #[test]
    fn manual_outputs_as_text() {
        assert_eq!(c2_text(C2Mode::Manual { high: true }, 'A'), "high output");
        assert_eq!(c2_text(C2Mode::Manual { high: false }, 'B'), "low output");
    }

    #[test]
    fn the_view_of_a_port() {
        let mut pia = Pia::new();
        pia.write(reg::PORT_A, 0x0F); // DDRA
        pia.write(reg::CRA, cr::PORT);
        pia.write(reg::PORT_A, 0x05);
        pia.set_port_a_input(0x80);
        pia.set_control_input(ControlLine::Ca2, false);
        let view = port_view(&pia, 'A');
        assert_eq!(view.levels, 0x85);
        assert_eq!(view.input, 0x80);
        assert!(
            view.pins[7].output && !view.pins[0].output,
            "PA0 out, PA7 in"
        );
        let (line, pin, outside) = &view.lines[1];
        assert_eq!(
            (*line, pin.name.as_str(), pin.high, *outside),
            (ControlLine::Ca2, "CA2", false, false)
        );
    }
}
