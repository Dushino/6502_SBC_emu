//! 6520 PIA (Peripheral Interface Adapter), specification section 7.2. The
//! programming model is the same in the MC6820/6821 and the W65C21.
//!
//! Four registers: port A (the peripheral register or the data direction
//! register, chosen by bit 2 of CRA), CRA, port B, CRB. Each control
//! register holds the two interrupt flags (bits 7 and 6, read only) and the
//! functions of the control lines:
//!
//! | Bits | Meaning |
//! | --- | --- |
//! | 7 | IRQ1 flag: active edge of CA1 / CB1 |
//! | 6 | IRQ2 flag: active edge of CA2 / CB2 as input (0 while an output) |
//! | 5-3 | CA2 / CB2: `0 e i` input (e: rising edge active, i: interrupt enabled); `1 0 p` strobe output (p = 0: restored by the C1 edge, p = 1: one-cycle pulse); `1 1 l` manual output at level l |
//! | 2 | 0: the data direction register, 1: the peripheral register |
//! | 1 | C1: rising edge active |
//! | 0 | C1: interrupt enabled |
//!
//! Reading the peripheral register clears both flags of its port. CA2
//! strobes after a read of port A (read strobe), CB2 after a write of port B
//! (write strobe). IRQA and IRQB are both connected to the CPU's IRQ.
//!
//! The control lines and the input pins are driven from outside through
//! [`Pia::set_control_input`] and [`Pia::set_port_a_input`] /
//! [`Pia::set_port_b_input`] (the PIA window); they read as 1 until driven.

#[cfg(test)]
mod tests;

use std::any::Any;

use crate::bus::Device;

use super::lines::{ControlLine, LineState, PORT_AND_LINE_PINS, port_pin_levels, with_bit};

/// The pins the debugger can watch (`Device::pin_names`): the ports, the
/// control lines and the two IRQ outputs.
pub const PIN_NAMES: [&str; 22] = [
    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3", "PB4",
    "PB5", "PB6", "PB7", "CA1", "CA2", "CB1", "CB2", "IRQA", "IRQB",
];

/// Register numbers.
pub mod reg {
    /// Port A: the peripheral register or DDRA (CRA bit 2).
    pub const PORT_A: u16 = 0;
    /// Control register A.
    pub const CRA: u16 = 1;
    /// Port B: the peripheral register or DDRB (CRB bit 2).
    pub const PORT_B: u16 = 2;
    /// Control register B.
    pub const CRB: u16 = 3;
}

/// Control register bits.
pub mod cr {
    /// IRQ1 flag: active edge of C1.
    pub const IRQ1: u8 = 0x80;
    /// IRQ2 flag: active edge of C2 as input.
    pub const IRQ2: u8 = 0x40;
    /// C2 is an output.
    pub const C2_OUTPUT: u8 = 0x20;
    /// C2 input: rising edge active. C2 output: manual mode.
    pub const C2_EDGE_OR_MANUAL: u8 = 0x10;
    /// C2 input: interrupt enabled. Strobe: pulse. Manual: the level.
    pub const C2_ENABLE_OR_LEVEL: u8 = 0x08;
    /// Port access: 1 the peripheral register, 0 the DDR.
    pub const PORT: u8 = 0x04;
    /// C1: rising edge active.
    pub const C1_EDGE: u8 = 0x02;
    /// C1: interrupt enabled.
    pub const C1_ENABLE: u8 = 0x01;
}

/// What CA2 or CB2 does (control register bits 5-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum C2Mode {
    /// An input.
    Input {
        /// The rising edge is active (otherwise the falling one).
        positive: bool,
        /// Its flag requests an interrupt.
        interrupt: bool,
    },
    /// A strobe: low after the port is read (CA2) or written (CB2).
    Strobe {
        /// High again after one cycle (otherwise at the active C1 edge).
        pulse: bool,
    },
    /// Held at a level.
    Manual {
        /// The level.
        high: bool,
    },
}

impl C2Mode {
    /// The mode in control register `cr`.
    pub fn from_cr(control: u8) -> Self {
        let level = control & cr::C2_ENABLE_OR_LEVEL != 0;
        match (
            control & cr::C2_OUTPUT != 0,
            control & cr::C2_EDGE_OR_MANUAL != 0,
        ) {
            (false, positive) => C2Mode::Input {
                positive,
                interrupt: level,
            },
            (true, false) => C2Mode::Strobe { pulse: level },
            (true, true) => C2Mode::Manual { high: level },
        }
    }
}

/// A snapshot of the registers, for the debugger and the PIA window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PiaRegisters {
    /// Output register A.
    pub ora: u8,
    /// Data direction register A (1 = output).
    pub ddra: u8,
    /// Control register A as read (with the flags).
    pub cra: u8,
    /// Output register B.
    pub orb: u8,
    /// Data direction register B (1 = output).
    pub ddrb: u8,
    /// Control register B as read (with the flags).
    pub crb: u8,
}

/// One port with its control register and control lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Port {
    output: u8,
    ddr: u8,
    /// Control register bits 5-0.
    control: u8,
    /// Interrupt flags (bits 7 and 6).
    flags: u8,
    /// Levels driven from outside on the pins.
    input: u8,
    /// Levels driven from outside on C1 and C2.
    c1_input: bool,
    c2_input: bool,
    /// C2 output level in strobe mode.
    c2_out: bool,
    /// C2 is low for one cycle (strobe with pulse).
    c2_pulse: bool,
}

impl Port {
    fn new() -> Self {
        Self {
            output: 0,
            ddr: 0,
            control: 0,
            flags: 0,
            input: 0xFF,
            c1_input: true,
            c2_input: true,
            c2_out: true,
            c2_pulse: false,
        }
    }

    fn c2_mode(&self) -> C2Mode {
        C2Mode::from_cr(self.control)
    }

    /// The pins: outputs show the output register, inputs the outside.
    fn pins(&self) -> u8 {
        (self.output & self.ddr) | (self.input & !self.ddr)
    }

    /// The control register as read.
    fn control_value(&self) -> u8 {
        self.flags | self.control
    }

    fn irq(&self) -> bool {
        let c1 = self.flags & cr::IRQ1 != 0 && self.control & cr::C1_ENABLE != 0;
        let c2 = self.flags & cr::IRQ2 != 0
            && matches!(
                self.c2_mode(),
                C2Mode::Input {
                    interrupt: true,
                    ..
                }
            );
        c1 || c2
    }

    fn c1(&self) -> LineState {
        LineState {
            output: false,
            high: self.c1_input,
        }
    }

    fn c2(&self) -> LineState {
        match self.c2_mode() {
            C2Mode::Input { .. } => LineState {
                output: false,
                high: self.c2_input,
            },
            C2Mode::Strobe { .. } => LineState {
                output: true,
                high: self.c2_out,
            },
            C2Mode::Manual { high } => LineState { output: true, high },
        }
    }

    /// C1 driven from outside: the active edge sets the IRQ1 flag and ends
    /// a strobe on C2.
    fn set_c1(&mut self, high: bool) {
        let edge = self.c1_input != high;
        self.c1_input = high;
        if edge && high == (self.control & cr::C1_EDGE != 0) {
            self.flags |= cr::IRQ1;
            if matches!(self.c2_mode(), C2Mode::Strobe { pulse: false }) {
                self.c2_out = true;
            }
        }
    }

    /// C2 driven from outside: as an input, the active edge sets the IRQ2
    /// flag.
    fn set_c2(&mut self, high: bool) {
        let before = self.c2();
        self.c2_input = high;
        if let C2Mode::Input { positive, .. } = self.c2_mode()
            && before.high != high
            && high == positive
        {
            self.flags |= cr::IRQ2;
        }
    }

    /// The peripheral register was accessed in a way that strobes C2.
    fn strobe(&mut self) {
        if let C2Mode::Strobe { pulse } = self.c2_mode() {
            self.c2_out = false;
            self.c2_pulse = pulse;
        }
    }

    fn write_control(&mut self, value: u8) {
        self.control = value & 0x3F;
        if value & cr::C2_OUTPUT != 0 {
            // The IRQ2 flag is 0 while C2 is an output.
            self.flags &= !cr::IRQ2;
        }
    }

    fn reset(&mut self) {
        let input = self.input;
        let (c1_input, c2_input) = (self.c1_input, self.c2_input);
        *self = Self::new();
        self.input = input;
        self.c1_input = c1_input;
        self.c2_input = c2_input;
    }
}

/// The 6520 PIA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pia {
    a: Port,
    b: Port,
}

impl Default for Pia {
    fn default() -> Self {
        Self::new()
    }
}

impl Pia {
    /// A PIA in its power-on state: all registers zero (the DDRs selected,
    /// all pins and control lines inputs read as 1).
    pub fn new() -> Self {
        Self {
            a: Port::new(),
            b: Port::new(),
        }
    }

    /// All registers as the debugger shows them.
    pub fn registers(&self) -> PiaRegisters {
        PiaRegisters {
            ora: self.a.output,
            ddra: self.a.ddr,
            cra: self.a.control_value(),
            orb: self.b.output,
            ddrb: self.b.ddr,
            crb: self.b.control_value(),
        }
    }

    /// Levels of the port A pins as seen from outside.
    pub fn port_a_pins(&self) -> u8 {
        self.a.pins()
    }

    /// Levels of the port B pins as seen from outside.
    pub fn port_b_pins(&self) -> u8 {
        self.b.pins()
    }

    /// Which port A pins are outputs (1).
    pub fn port_a_outputs(&self) -> u8 {
        self.a.ddr
    }

    /// Which port B pins are outputs (1).
    pub fn port_b_outputs(&self) -> u8 {
        self.b.ddr
    }

    /// The levels driven from outside on port A (1 until set).
    pub fn port_a_input(&self) -> u8 {
        self.a.input
    }

    /// The levels driven from outside on port B (1 until set).
    pub fn port_b_input(&self) -> u8 {
        self.b.input
    }

    /// Sets the levels driven from outside on port A.
    pub fn set_port_a_input(&mut self, levels: u8) {
        self.a.input = levels;
    }

    /// Sets the levels driven from outside on port B.
    pub fn set_port_b_input(&mut self, levels: u8) {
        self.b.input = levels;
    }

    /// Whether port A requests an interrupt (IRQA).
    pub fn irq_a(&self) -> bool {
        self.a.irq()
    }

    /// Whether port B requests an interrupt (IRQB).
    pub fn irq_b(&self) -> bool {
        self.b.irq()
    }

    /// What CA2 (`'A'`) or CB2 (`'B'`) does.
    pub fn c2_mode(&self, port: char) -> C2Mode {
        self.port(port).c2_mode()
    }

    /// Whether the rising edge of CA1 (`'A'`) or CB1 (`'B'`) is active.
    pub fn c1_positive(&self, port: char) -> bool {
        self.port(port).control & cr::C1_EDGE != 0
    }

    /// Whether the edge of CA1 / CB1 requests an interrupt.
    pub fn c1_interrupt(&self, port: char) -> bool {
        self.port(port).control & cr::C1_ENABLE != 0
    }

    /// Whether port A / B accesses its data direction register.
    pub fn ddr_selected(&self, port: char) -> bool {
        self.port(port).control & cr::PORT == 0
    }

    fn port(&self, port: char) -> &Port {
        if port == 'A' { &self.a } else { &self.b }
    }

    /// The direction and level of `line`.
    pub fn control_line(&self, line: ControlLine) -> LineState {
        match line {
            ControlLine::Ca1 => self.a.c1(),
            ControlLine::Ca2 => self.a.c2(),
            ControlLine::Cb1 => self.b.c1(),
            ControlLine::Cb2 => self.b.c2(),
        }
    }

    /// The level driven from outside on `line` (1 until set).
    pub fn control_input(&self, line: ControlLine) -> bool {
        match line {
            ControlLine::Ca1 => self.a.c1_input,
            ControlLine::Ca2 => self.a.c2_input,
            ControlLine::Cb1 => self.b.c1_input,
            ControlLine::Cb2 => self.b.c2_input,
        }
    }

    /// Drives `line` from outside. An active edge sets the flag of the
    /// line; an active C1 edge ends a strobe on C2. The level of an output
    /// is only kept for when it becomes an input.
    pub fn set_control_input(&mut self, line: ControlLine, high: bool) {
        match line {
            ControlLine::Ca1 => self.a.set_c1(high),
            ControlLine::Ca2 => self.a.set_c2(high),
            ControlLine::Cb1 => self.b.set_c1(high),
            ControlLine::Cb2 => self.b.set_c2(high),
        }
    }

    /// The value of a register as the CPU reads it, without side effects.
    fn register_value(&self, register: u16) -> u8 {
        let port = |port: &Port| {
            if port.control & cr::PORT != 0 {
                port.pins()
            } else {
                port.ddr
            }
        };
        match register {
            reg::PORT_A => port(&self.a),
            reg::CRA => self.a.control_value(),
            reg::PORT_B => port(&self.b),
            reg::CRB => self.b.control_value(),
            _ => unreachable!("the PIA has 4 registers"),
        }
    }
}

impl Device for Pia {
    fn name(&self) -> &str {
        "6520 PIA"
    }

    fn register_count(&self) -> u16 {
        4
    }

    fn read(&mut self, register: u16) -> u8 {
        let value = self.register_value(register);
        let port = match register {
            reg::PORT_A => &mut self.a,
            reg::PORT_B => &mut self.b,
            _ => return value,
        };
        if port.control & cr::PORT != 0 {
            // Reading the peripheral register clears the flags; port A
            // strobes CA2 (read strobe).
            port.flags = 0;
            if register == reg::PORT_A {
                port.strobe();
            }
        }
        value
    }

    fn peek(&self, register: u16) -> u8 {
        self.register_value(register)
    }

    fn write(&mut self, register: u16, value: u8) {
        match register {
            reg::PORT_A | reg::PORT_B => {
                let port = if register == reg::PORT_A {
                    &mut self.a
                } else {
                    &mut self.b
                };
                if port.control & cr::PORT == 0 {
                    port.ddr = value;
                } else {
                    port.output = value;
                    // Port B strobes CB2 (write strobe).
                    if register == reg::PORT_B {
                        port.strobe();
                    }
                }
            }
            reg::CRA => self.a.write_control(value),
            reg::CRB => self.b.write_control(value),
            _ => unreachable!("the PIA has 4 registers"),
        }
    }

    fn tick(&mut self, cycles: u32) {
        if cycles == 0 {
            return;
        }
        for port in [&mut self.a, &mut self.b] {
            if std::mem::take(&mut port.c2_pulse) {
                port.c2_out = true;
            }
        }
    }

    fn irq(&self) -> bool {
        self.a.irq() || self.b.irq()
    }

    fn pin_names(&self) -> &'static [&'static str] {
        &PIN_NAMES
    }

    fn pin_levels(&self) -> u64 {
        let lines = ControlLine::ALL
            .iter()
            .enumerate()
            .filter(|(_, line)| self.control_line(**line).high)
            .fold(0, |levels, (bit, _)| levels | 1 << bit);
        port_pin_levels(self.port_a_pins(), self.port_b_pins())
            | lines << 16
            | u64::from(!self.irq_a()) << 20
            | u64::from(!self.irq_b()) << 21
    }

    fn input_pins(&self) -> u64 {
        PORT_AND_LINE_PINS
    }

    fn output_pins(&self) -> u64 {
        let lines = ControlLine::ALL
            .iter()
            .enumerate()
            .filter(|(_, line)| self.control_line(**line).output)
            .fold(0, |pins, (bit, _)| pins | 1 << bit);
        port_pin_levels(self.port_a_outputs(), self.port_b_outputs()) | lines << 16 | 0b11 << 20
    }

    fn drive_pin(&mut self, pin: usize, high: bool) -> bool {
        match pin {
            0..=7 => self.set_port_a_input(with_bit(self.port_a_input(), pin, high)),
            8..=15 => self.set_port_b_input(with_bit(self.port_b_input(), pin - 8, high)),
            16..=19 => self.set_control_input(ControlLine::ALL[pin - 16], high),
            _ => return false,
        }
        true
    }

    /// RES clears all registers; the levels driven from outside stay.
    fn reset(&mut self) {
        self.a.reset();
        self.b.reset();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
