//! The window of a 6526 CIA (specification, sections 7.1 and 7.4): the pins
//! of both ports, the lines CNT and SP (under port A) and PC and FLAG (under
//! port B) with direction and level, inputs switched by a click, what the
//! timers and the serial port do, the registers with the time of day and
//! the IRQ state.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::Cia;
use sbc_core::devices::cia::{CiaLine, TimerBInput, ctrl};

use crate::panel;
use crate::pin_watch;
use crate::port_view::{self, PortView, line_pin, pins};
use crate::session::Session;

/// A time of day (tenths, seconds, minutes, hours in BCD; hours bit 7 PM),
/// e.g. `1:00:00.0 AM`.
pub fn tod_text([tenths, seconds, minutes, hours]: [u8; 4]) -> String {
    let half = if hours & 0x80 != 0 { "PM" } else { "AM" };
    format!(
        "{:X}:{minutes:02X}:{seconds:02X}.{:X} {half}",
        hours & 0x1F,
        tenths & 0x0F
    )
}

/// What a timer does: whether it runs, its mode, what it counts and its
/// output on port B (`pin`, e.g. `PB6`), from its control register.
pub fn timer_text(control: u8, counts: &str, pin: &str) -> String {
    let state = if control & ctrl::START != 0 {
        "running"
    } else {
        "stopped"
    };
    let mode = if control & ctrl::ONE_SHOT != 0 {
        "one-shot"
    } else {
        "continuous"
    };
    let mut text = format!("{state}, {mode}, {counts}");
    if control & ctrl::PBON != 0 {
        let output = if control & ctrl::TOGGLE != 0 {
            "toggle"
        } else {
            "pulse"
        };
        text.push_str(&format!(", {pin} {output}"));
    }
    text
}

/// What timer B counts, as text.
pub fn timer_b_counts(input: TimerBInput) -> &'static str {
    match input {
        TimerBInput::Clock => "clock",
        TimerBInput::Cnt => "CNT",
        TimerBInput::TimerA => "TA underflows",
        TimerBInput::TimerAWithCnt => "TA underflows with CNT",
    }
}

/// The three lines of text next to the lines of port `port`: under port A
/// CNT, SP and timer A; under port B PC, FLAG and timer B.
pub fn line_texts(cia: &Cia, port: char) -> [String; 3] {
    let registers = cia.registers();
    if port == 'A' {
        let (cnt, sp) = if cia.serial_out() {
            (
                "CNT: shift clock out".to_string(),
                format!("SP: serial out, {} bits left", cia.serial_bits()),
            )
        } else {
            (
                "CNT: input".to_string(),
                format!("SP: serial in, {} of 8", cia.serial_bits()),
            )
        };
        let counts = if cia.timer_a_counts_cnt() {
            "CNT"
        } else {
            "clock"
        };
        [
            cnt,
            sp,
            format!("TA: {}", timer_text(registers.cra, counts, "PB6")),
        ]
    } else {
        [
            "PC: low after port B access".to_string(),
            "FLAG: falling edge".to_string(),
            format!(
                "TB: {}",
                timer_text(registers.crb, timer_b_counts(cia.timer_b_input()), "PB7")
            ),
        ]
    }
}

/// Port `name` of `cia` as the window shows it.
fn port_view(cia: &Cia, name: char) -> PortView<CiaLine> {
    let (outputs, levels, input, lines) = if name == 'A' {
        (
            cia.port_a_outputs(),
            cia.port_a_pins(),
            cia.port_a_input(),
            [CiaLine::Cnt, CiaLine::Sp],
        )
    } else {
        (
            cia.port_b_outputs(),
            cia.port_b_pins(),
            cia.port_b_input(),
            [CiaLine::Pc, CiaLine::Flag],
        )
    };
    PortView {
        name,
        pins: pins(name, outputs, levels),
        levels,
        input,
        lines: lines
            .map(|line| {
                (
                    line,
                    line_pin(line.name(), cia.line(line)),
                    cia.line_input(line),
                )
            })
            .to_vec(),
        texts: line_texts(cia, name),
    }
}

/// The window of one CIA.
pub struct CiaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
}

impl CiaWindow {
    /// The window of the CIA added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange) -> Self {
        Self {
            open: true,
            key: panel::key(
                &format!("cia {:04X}", range.start()),
                &format!("6526 CIA ({range})"),
            ),
            item,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the window; clicks on input pins and lines change their
    /// levels.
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
                let cia = entry.device.as_any().downcast_ref::<Cia>()?;
                let ports = [port_view(cia, 'A'), port_view(cia, 'B')];
                Some((ports, cia.registers(), entry.device.irq()))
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
                port_view::apply::<Cia>(session, *item, click);
            }
            ui.separator();
            // The registers in the font of the values.
            let _values = panel::values_font(ui);
            ui.text(format!(
                "PRA ${:02X}  DDRA ${:02X}  PRB ${:02X}  DDRB ${:02X}",
                registers.pra, registers.ddra, registers.prb, registers.ddrb
            ));
            ui.text(format!(
                "TA ${:04X} (latch ${:04X})  CRA ${:02X}",
                registers.ta_counter, registers.ta_latch, registers.cra
            ));
            ui.text(format!(
                "TB ${:04X} (latch ${:04X})  CRB ${:02X}",
                registers.tb_counter, registers.tb_latch, registers.crb
            ));
            ui.text(format!(
                "TOD {}  alarm {}",
                tod_text(registers.tod),
                tod_text(registers.alarm)
            ));
            ui.text(format!(
                "SDR ${:02X}  ICR ${:02X}  mask ${:02X}",
                registers.sdr, registers.icr, registers.mask
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::Device;
    use sbc_core::devices::cia::reg;

    use super::*;

    #[test]
    fn the_window_names_the_pins_as_the_chip() {
        let cia = Cia::new(1_000_000);
        let names = cia.pin_names();
        let ports = [port_view(&cia, 'A'), port_view(&cia, 'B')];
        assert_eq!(
            port_view::unknown_names(&ports, names),
            Vec::<String>::new()
        );
        assert!(names.contains(&"IRQ"));
    }

    #[test]
    fn times_of_day() {
        assert_eq!(tod_text([0x00, 0x00, 0x00, 0x01]), "1:00:00.0 AM");
        assert_eq!(tod_text([0x09, 0x59, 0x30, 0x92]), "12:30:59.9 PM");
    }

    #[test]
    fn what_the_timers_do() {
        assert_eq!(timer_text(0, "clock", "PB6"), "stopped, continuous, clock");
        assert_eq!(
            timer_text(
                ctrl::START | ctrl::ONE_SHOT | ctrl::PBON | ctrl::TOGGLE,
                "CNT",
                "PB6"
            ),
            "running, one-shot, CNT, PB6 toggle"
        );
        assert_eq!(
            timer_b_counts(TimerBInput::TimerAWithCnt),
            "TA underflows with CNT"
        );
    }

    #[test]
    fn what_the_lines_do() {
        let mut cia = Cia::new(1_000_000);
        assert_eq!(
            line_texts(&cia, 'A'),
            [
                "CNT: input",
                "SP: serial in, 0 of 8",
                "TA: stopped, continuous, clock"
            ]
        );
        cia.write(reg::CRA, ctrl::START | ctrl::CRA_SP_OUT);
        cia.write(reg::SDR, 0x55);
        cia.write(reg::CRB, ctrl::PBON | 0x40);
        assert_eq!(
            line_texts(&cia, 'A'),
            [
                "CNT: shift clock out",
                "SP: serial out, 8 bits left",
                "TA: running, continuous, clock"
            ]
        );
        assert_eq!(
            line_texts(&cia, 'B')[2],
            "TB: stopped, continuous, TA underflows, PB7 pulse"
        );
    }

    #[test]
    fn the_lines_under_each_port() {
        let cia = Cia::new(1_000_000);
        let names = |port| {
            port_view(&cia, port)
                .lines
                .iter()
                .map(|(_, pin, _)| pin.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names('A'), ["CNT", "SP"]);
        assert_eq!(names('B'), ["PC", "FLAG"]);
        let view = port_view(&cia, 'B');
        assert!(view.lines[0].1.output, "PC is an output");
    }
}
