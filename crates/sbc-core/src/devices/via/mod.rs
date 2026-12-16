//! 6522 VIA (Versatile Interface Adapter), specification section 7.3, as
//! described in the WDC W65C22 data sheet.
//!
//! Implemented: ports A and B with data direction registers and input
//! latching, the control lines CA1, CA2, CB1, CB2 with interrupts, handshake
//! and pulse outputs, timer 1 (one-shot and free-running, PB7 output), timer
//! 2 (one-shot and PB6 pulse counting), the shift register in all modes, the
//! interrupt flag and enable registers and the IRQ output.
//!
//! The control lines and the port pins are driven from outside through
//! [`Via::set_control_input`] and [`Via::set_port_a_input`] /
//! [`Via::set_port_b_input`] (the VIA window); an edge takes effect at once.
//! While the shift register is enabled (ACR bits 2-4 not `000`), CB1 and CB2
//! belong to it: their PCR functions (interrupts, handshake) are off.
//!
//! Timing: the timers count CPU cycles. An access by the CPU takes effect
//! before the cycles of its instruction are counted, so timer values seen
//! by the program may differ from the real chip by a few cycles; periods
//! are exact. Timer 1 runs with a period of N + 2 cycles in free-run mode,
//! as on the real chip.

#[cfg(test)]
mod tests;

use std::any::Any;

use crate::bus::Device;

pub use super::lines::{ControlLine, LineState};
use super::lines::{PORT_AND_LINE_PINS, port_pin_levels, with_bit};

/// The pins the debugger can watch (`Device::pin_names`): the ports, the
/// control lines and the IRQ output.
pub const PIN_NAMES: [&str; 21] = [
    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3", "PB4",
    "PB5", "PB6", "PB7", "CA1", "CA2", "CB1", "CB2", "IRQ",
];

/// Register numbers.
pub mod reg {
    /// Output/input register B.
    pub const ORB: u16 = 0;
    /// Output/input register A (with handshake).
    pub const ORA: u16 = 1;
    /// Data direction register B.
    pub const DDRB: u16 = 2;
    /// Data direction register A.
    pub const DDRA: u16 = 3;
    /// Timer 1 counter, low byte (write: latch low).
    pub const T1C_L: u16 = 4;
    /// Timer 1 counter, high byte (write: latch high and start).
    pub const T1C_H: u16 = 5;
    /// Timer 1 latch, low byte.
    pub const T1L_L: u16 = 6;
    /// Timer 1 latch, high byte.
    pub const T1L_H: u16 = 7;
    /// Timer 2 counter, low byte (write: latch low).
    pub const T2C_L: u16 = 8;
    /// Timer 2 counter, high byte (write: start).
    pub const T2C_H: u16 = 9;
    /// Shift register.
    pub const SR: u16 = 10;
    /// Auxiliary control register.
    pub const ACR: u16 = 11;
    /// Peripheral control register.
    pub const PCR: u16 = 12;
    /// Interrupt flag register.
    pub const IFR: u16 = 13;
    /// Interrupt enable register.
    pub const IER: u16 = 14;
    /// Output/input register A without handshake.
    pub const ORA_NH: u16 = 15;
}

/// Bits of the interrupt flag and enable registers.
pub mod irq {
    /// CA2 active edge.
    pub const CA2: u8 = 0x01;
    /// CA1 active edge.
    pub const CA1: u8 = 0x02;
    /// Shift register: 8 bits shifted.
    pub const SR: u8 = 0x04;
    /// CB2 active edge.
    pub const CB2: u8 = 0x08;
    /// CB1 active edge.
    pub const CB1: u8 = 0x10;
    /// Timer 2 time-out.
    pub const T2: u8 = 0x20;
    /// Timer 1 time-out.
    pub const T1: u8 = 0x40;
    /// IFR: any enabled flag is set. IER: set/clear control on write.
    pub const ANY: u8 = 0x80;
}

/// ACR bit: port A input latching on CA1.
const ACR_PA_LATCH: u8 = 0x01;
/// ACR bit: port B input latching on CB1.
const ACR_PB_LATCH: u8 = 0x02;
/// ACR bits of the shift register mode.
const ACR_SR_MODE: u8 = 0x1C;
/// ACR bit: timer 1 free-run (continuous interrupts).
const ACR_T1_FREE_RUN: u8 = 0x40;
/// ACR bit: timer 1 drives PB7.
const ACR_T1_PB7: u8 = 0x80;
/// ACR bit: timer 2 counts pulses on PB6.
const ACR_T2_PULSES: u8 = 0x20;

/// Bit of port B driven by timer 1.
const PB7: u8 = 0x80;
/// Bit of port B counted by timer 2.
const PB6: u8 = 0x40;

/// What CA2 or CB2 does, chosen by three bits of the PCR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineMode {
    /// An interrupt input.
    Input {
        /// The rising edge is active (otherwise the falling one).
        positive: bool,
        /// Accessing the output register does not clear the flag.
        independent: bool,
    },
    /// Handshake output: low after the output register is accessed, high
    /// again at the active edge of CA1 / CB1.
    Handshake,
    /// Pulse output: low for one cycle after the output register is
    /// accessed.
    Pulse,
    /// Held low.
    Low,
    /// Held high.
    High,
}

impl LineMode {
    /// The mode of the three PCR bits `bits` (bits 3-1 for CA2, 7-5 for
    /// CB2, shifted down).
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0x07 {
            0 => LineMode::Input {
                positive: false,
                independent: false,
            },
            1 => LineMode::Input {
                positive: false,
                independent: true,
            },
            2 => LineMode::Input {
                positive: true,
                independent: false,
            },
            3 => LineMode::Input {
                positive: true,
                independent: true,
            },
            4 => LineMode::Handshake,
            5 => LineMode::Pulse,
            6 => LineMode::Low,
            _ => LineMode::High,
        }
    }
}

/// The mode of the shift register (ACR bits 4-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftMode {
    /// `000`: no shifting; CB1 and CB2 work as set in the PCR.
    Disabled,
    /// `001`: shift in, clocked by timer 2.
    InT2,
    /// `010`: shift in, clocked by the system clock.
    InPhi2,
    /// `011`: shift in, clocked by CB1 from outside.
    InCb1,
    /// `100`: shift out repeatedly, clocked by timer 2, no interrupt.
    OutFreeT2,
    /// `101`: shift out, clocked by timer 2.
    OutT2,
    /// `110`: shift out, clocked by the system clock.
    OutPhi2,
    /// `111`: shift out, clocked by CB1 from outside.
    OutCb1,
}

impl ShiftMode {
    /// The mode set in `acr`.
    pub fn from_acr(acr: u8) -> Self {
        match (acr & ACR_SR_MODE) >> 2 {
            0 => ShiftMode::Disabled,
            1 => ShiftMode::InT2,
            2 => ShiftMode::InPhi2,
            3 => ShiftMode::InCb1,
            4 => ShiftMode::OutFreeT2,
            5 => ShiftMode::OutT2,
            6 => ShiftMode::OutPhi2,
            _ => ShiftMode::OutCb1,
        }
    }

    /// Whether data goes out on CB2.
    pub fn is_out(self) -> bool {
        matches!(
            self,
            ShiftMode::OutFreeT2 | ShiftMode::OutT2 | ShiftMode::OutPhi2 | ShiftMode::OutCb1
        )
    }

    /// Whether the VIA makes the shift clock itself (on CB1).
    pub fn clock_out(self) -> bool {
        !matches!(
            self,
            ShiftMode::Disabled | ShiftMode::InCb1 | ShiftMode::OutCb1
        )
    }
}

/// A snapshot of all registers, for the debugger and the VIA window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViaRegisters {
    /// Output register A.
    pub ora: u8,
    /// Output register B.
    pub orb: u8,
    /// Data direction register A (1 = output).
    pub ddra: u8,
    /// Data direction register B (1 = output).
    pub ddrb: u8,
    /// Timer 1 counter.
    pub t1_counter: u16,
    /// Timer 1 latch.
    pub t1_latch: u16,
    /// Timer 2 counter.
    pub t2_counter: u16,
    /// Timer 2 latch, low byte.
    pub t2_latch_low: u8,
    /// Shift register.
    pub sr: u8,
    /// Auxiliary control register.
    pub acr: u8,
    /// Peripheral control register.
    pub pcr: u8,
    /// Interrupt flag register as read by the CPU (bit 7 = any enabled).
    pub ifr: u8,
    /// Interrupt enable register as read by the CPU (bit 7 reads as 1).
    pub ier: u8,
}

/// The 6522 VIA.
pub struct Via {
    ora: u8,
    orb: u8,
    ddra: u8,
    ddrb: u8,
    /// Levels driven from outside on port A (for input pins).
    input_a: u8,
    /// Levels driven from outside on port B (for input pins).
    input_b: u8,
    t1_counter: u16,
    t1_latch: u16,
    /// Timer 1 generates an interrupt at the next time-out (one-shot).
    t1_armed: bool,
    /// The counter reloads from the latch in the next cycle.
    t1_reload: bool,
    /// Level of PB7 when driven by timer 1.
    t1_pb7: bool,
    t2_counter: u16,
    t2_latch_low: u8,
    /// Timer 2 generates an interrupt at the next time-out.
    t2_armed: bool,
    sr: u8,
    acr: u8,
    pcr: u8,
    /// Interrupt flags (bits 0-6).
    ifr: u8,
    /// Interrupt enable bits (bits 0-6).
    ier: u8,
    /// Levels driven from outside on CA1, CA2, CB1, CB2 (in this order).
    line_inputs: [bool; 4],
    /// CA2 / CB2 output level in handshake and pulse mode.
    ca2_out: bool,
    cb2_out: bool,
    /// CA2 / CB2 is low for one cycle in pulse mode.
    ca2_pulse: bool,
    cb2_pulse: bool,
    /// Port A / B pins latched at the last active CA1 / CB1 edge, until
    /// the input register is read (it is transparent again then).
    ira_latch: Option<u8>,
    irb_latch: Option<u8>,
    /// Bits shifted since the shift register was last accessed.
    sr_count: u8,
    /// The shift clock made by the VIA runs.
    sr_running: bool,
    /// Cycles until the next edge of that clock.
    sr_timer: u16,
    /// The level of that clock on CB1 (high while idle).
    sr_cb1: bool,
    /// The bit last shifted out, on CB2.
    sr_cb2: bool,
}

impl Via {
    /// A VIA in its power-on state: all registers zero, all pins inputs
    /// read as 1.
    pub fn new() -> Self {
        Self {
            ora: 0,
            orb: 0,
            ddra: 0,
            ddrb: 0,
            input_a: 0xFF,
            input_b: 0xFF,
            t1_counter: 0,
            t1_latch: 0,
            t1_armed: false,
            t1_reload: false,
            t1_pb7: true,
            t2_counter: 0,
            t2_latch_low: 0,
            t2_armed: false,
            sr: 0,
            acr: 0,
            pcr: 0,
            ifr: 0,
            ier: 0,
            line_inputs: [true; 4],
            ca2_out: true,
            cb2_out: true,
            ca2_pulse: false,
            cb2_pulse: false,
            ira_latch: None,
            irb_latch: None,
            sr_count: 0,
            sr_running: false,
            sr_timer: 0,
            sr_cb1: true,
            sr_cb2: true,
        }
    }

    /// All registers as the debugger shows them.
    pub fn registers(&self) -> ViaRegisters {
        ViaRegisters {
            ora: self.ora,
            orb: self.orb,
            ddra: self.ddra,
            ddrb: self.ddrb,
            t1_counter: self.t1_counter,
            t1_latch: self.t1_latch,
            t2_counter: self.t2_counter,
            t2_latch_low: self.t2_latch_low,
            sr: self.sr,
            acr: self.acr,
            pcr: self.pcr,
            ifr: self.ifr_value(),
            ier: self.ier | irq::ANY,
        }
    }

    /// Levels of the port A pins as seen from outside: output pins show
    /// the output register, input pins the level driven from outside.
    pub fn port_a_pins(&self) -> u8 {
        (self.ora & self.ddra) | (self.input_a & !self.ddra)
    }

    /// Levels of the port B pins as seen from outside. With timer 1
    /// driving PB7 (ACR bit 7), PB7 shows the timer output.
    pub fn port_b_pins(&self) -> u8 {
        let pins = (self.orb & self.ddrb) | (self.input_b & !self.ddrb);
        if self.acr & ACR_T1_PB7 != 0 {
            (pins & !PB7) | if self.t1_pb7 { PB7 } else { 0 }
        } else {
            pins
        }
    }

    /// Which port B pins are outputs (1), including PB7 when timer 1
    /// drives it.
    pub fn port_b_outputs(&self) -> u8 {
        if self.acr & ACR_T1_PB7 != 0 {
            self.ddrb | PB7
        } else {
            self.ddrb
        }
    }

    /// Which port A pins are outputs (1).
    pub fn port_a_outputs(&self) -> u8 {
        self.ddra
    }

    /// The levels driven from outside on port A (1 until set).
    pub fn port_a_input(&self) -> u8 {
        self.input_a
    }

    /// The levels driven from outside on port B (1 until set).
    pub fn port_b_input(&self) -> u8 {
        self.input_b
    }

    /// Sets the levels driven from outside on port A; they matter for the
    /// pins programmed as inputs.
    pub fn set_port_a_input(&mut self, levels: u8) {
        self.input_a = levels;
    }

    /// Sets the levels driven from outside on port B. A falling edge on
    /// PB6 (as input) is counted by timer 2 in pulse-counting mode.
    pub fn set_port_b_input(&mut self, levels: u8) {
        let falling = self.input_b & PB6 != 0 && levels & PB6 == 0 && self.ddrb & PB6 == 0;
        self.input_b = levels;
        if falling && self.acr & ACR_T2_PULSES != 0 {
            self.t2_counter = self.t2_counter.wrapping_sub(1);
            if self.t2_counter == 0 && self.t2_armed {
                self.ifr |= irq::T2;
                self.t2_armed = false;
            }
        }
    }

    /// The mode of the shift register.
    pub fn shift_mode(&self) -> ShiftMode {
        ShiftMode::from_acr(self.acr)
    }

    /// Bits shifted since the shift register was last accessed (0-7; the
    /// interrupt flag tells when 8 were shifted).
    pub fn shift_count(&self) -> u8 {
        self.sr_count
    }

    /// What CA2 does (PCR bits 3-1).
    pub fn ca2_mode(&self) -> LineMode {
        LineMode::from_bits(self.pcr >> 1)
    }

    /// What CB2 does (PCR bits 7-5), when the shift register is disabled.
    pub fn cb2_mode(&self) -> LineMode {
        LineMode::from_bits(self.pcr >> 5)
    }

    /// Whether port A is latched at the active edge of CA1 (ACR bit 0).
    pub fn port_a_latching(&self) -> bool {
        self.acr & ACR_PA_LATCH != 0
    }

    /// Whether port B is latched at the active edge of CB1 (ACR bit 1).
    pub fn port_b_latching(&self) -> bool {
        self.acr & ACR_PB_LATCH != 0
    }

    /// Whether the rising edge of CA1 is active (PCR bit 0).
    pub fn ca1_positive(&self) -> bool {
        self.pcr & 0x01 != 0
    }

    /// Whether the rising edge of CB1 is active (PCR bit 4).
    pub fn cb1_positive(&self) -> bool {
        self.pcr & 0x10 != 0
    }

    /// The level driven from outside on `line` (1 until set).
    pub fn control_input(&self, line: ControlLine) -> bool {
        self.line_inputs[line as usize]
    }

    /// The direction and level of `line`.
    pub fn control_line(&self, line: ControlLine) -> LineState {
        let input = LineState {
            output: false,
            high: self.control_input(line),
        };
        let output = |high| LineState { output: true, high };
        let by_mode = |mode, level| match mode {
            LineMode::Input { .. } => input,
            LineMode::Handshake | LineMode::Pulse => output(level),
            LineMode::Low => output(false),
            LineMode::High => output(true),
        };
        let shift = self.shift_mode();
        match line {
            ControlLine::Ca1 => input,
            ControlLine::Ca2 => by_mode(self.ca2_mode(), self.ca2_out),
            ControlLine::Cb1 if shift.clock_out() => output(self.sr_cb1),
            ControlLine::Cb1 => input,
            ControlLine::Cb2 if shift.is_out() => output(self.sr_cb2),
            ControlLine::Cb2 if shift != ShiftMode::Disabled => input,
            ControlLine::Cb2 => by_mode(self.cb2_mode(), self.cb2_out),
        }
    }

    /// Drives `line` from outside. An active edge on an input sets its
    /// interrupt flag; CA1 / CB1 also latch the port (if enabled in the
    /// ACR) and end a handshake on CA2 / CB2; CB1 clocks the shift register
    /// in the external clock modes. The level of an output is only kept for
    /// when it becomes an input.
    pub fn set_control_input(&mut self, line: ControlLine, high: bool) {
        let before = self.control_line(line);
        self.line_inputs[line as usize] = high;
        if before.output || before.high == high {
            return;
        }
        match line {
            ControlLine::Ca1 => {
                if high == self.ca1_positive() {
                    self.ifr |= irq::CA1;
                    if self.acr & ACR_PA_LATCH != 0 {
                        self.ira_latch = Some(self.port_a_pins());
                    }
                    if self.ca2_mode() == LineMode::Handshake {
                        self.ca2_out = true;
                    }
                }
            }
            ControlLine::Ca2 => {
                if let LineMode::Input { positive, .. } = self.ca2_mode()
                    && high == positive
                {
                    self.ifr |= irq::CA2;
                }
            }
            ControlLine::Cb1 => match self.shift_mode() {
                ShiftMode::InCb1 if high => {
                    self.shift_in();
                    self.count_shift(false);
                }
                ShiftMode::OutCb1 if high => self.count_shift(false),
                ShiftMode::OutCb1 => self.shift_out(),
                ShiftMode::Disabled if high == self.cb1_positive() => {
                    self.ifr |= irq::CB1;
                    if self.acr & ACR_PB_LATCH != 0 {
                        self.irb_latch = Some(self.port_b_pins());
                    }
                    if self.cb2_mode() == LineMode::Handshake {
                        self.cb2_out = true;
                    }
                }
                _ => {}
            },
            ControlLine::Cb2 => {
                if self.shift_mode() == ShiftMode::Disabled
                    && let LineMode::Input { positive, .. } = self.cb2_mode()
                    && high == positive
                {
                    self.ifr |= irq::CB2;
                }
            }
        }
    }

    /// Input register A as read: the latched pins, or the pins now.
    fn ira(&self) -> u8 {
        match self.ira_latch {
            Some(latched) if self.acr & ACR_PA_LATCH != 0 => latched,
            _ => self.port_a_pins(),
        }
    }

    /// Input register B as read: output pins read ORB (or the timer 1
    /// output on PB7), input pins the latched or the present level.
    fn irb(&self) -> u8 {
        let pins = self.port_b_pins();
        match self.irb_latch {
            Some(latched) if self.acr & ACR_PB_LATCH != 0 => {
                let outputs = self.port_b_outputs();
                (pins & outputs) | (latched & !outputs)
            }
            _ => pins,
        }
    }

    /// Register 1 (ORA with handshake) was read or written: clears the CA1
    /// flag and the CA2 flag (unless independent); starts a handshake or a
    /// pulse on CA2.
    fn port_a_accessed(&mut self) {
        self.ifr &= !irq::CA1;
        match self.ca2_mode() {
            LineMode::Input {
                independent: false, ..
            } => self.ifr &= !irq::CA2,
            LineMode::Handshake => self.ca2_out = false,
            LineMode::Pulse => {
                self.ca2_out = false;
                self.ca2_pulse = true;
            }
            _ => {}
        }
    }

    /// Register 0 (ORB) was read or written: clears the CB1 flag and the
    /// CB2 flag (unless independent); a write starts a handshake or a pulse
    /// on CB2.
    fn port_b_accessed(&mut self, write: bool) {
        self.ifr &= !irq::CB1;
        if self.shift_mode() != ShiftMode::Disabled {
            return;
        }
        match self.cb2_mode() {
            LineMode::Input {
                independent: false, ..
            } => self.ifr &= !irq::CB2,
            LineMode::Handshake if write => self.cb2_out = false,
            LineMode::Pulse if write => {
                self.cb2_out = false;
                self.cb2_pulse = true;
            }
            _ => {}
        }
    }

    /// The shift register was read or written: clears its flag, counts 8
    /// bits anew and starts the clock the VIA makes itself.
    fn shift_register_accessed(&mut self) {
        self.ifr &= !irq::SR;
        self.sr_count = 0;
        self.sr_running = self.shift_mode().clock_out();
        self.sr_timer = self.shift_half_period();
        self.sr_cb1 = true;
    }

    /// Cycles between two edges of the shift clock the VIA makes: N + 2
    /// with timer 2 (N = timer 2 latch, low byte), 1 with the system clock.
    fn shift_half_period(&self) -> u16 {
        match self.shift_mode() {
            ShiftMode::InPhi2 | ShiftMode::OutPhi2 => 1,
            _ => u16::from(self.t2_latch_low) + 2,
        }
    }

    /// Shifts the level of CB2 into bit 0.
    fn shift_in(&mut self) {
        self.sr = (self.sr << 1) | u8::from(self.control_input(ControlLine::Cb2));
    }

    /// Puts bit 7 out on CB2 and rotates it back into bit 0.
    fn shift_out(&mut self) {
        self.sr_cb2 = self.sr & 0x80 != 0;
        self.sr = self.sr.rotate_left(1);
    }

    /// Counts a shifted bit; after 8 sets the flag (not in the free-running
    /// mode). `stop` ends the clock the VIA makes.
    fn count_shift(&mut self, stop: bool) {
        self.sr_count += 1;
        if self.sr_count < 8 {
            return;
        }
        self.sr_count = 0;
        if self.shift_mode() != ShiftMode::OutFreeT2 {
            self.ifr |= irq::SR;
            self.sr_running &= !stop;
        }
    }

    /// One cycle of the shift clock the VIA makes: data goes out at the
    /// falling edge of CB1 and comes in at the rising edge.
    fn tick_shift(&mut self) {
        self.sr_timer -= 1;
        if self.sr_timer > 0 {
            return;
        }
        self.sr_timer = self.shift_half_period();
        self.sr_cb1 = !self.sr_cb1;
        let out = self.shift_mode().is_out();
        if !self.sr_cb1 {
            if out {
                self.shift_out();
            }
        } else {
            if !out {
                self.shift_in();
            }
            self.count_shift(true);
        }
    }

    /// The IFR as read: bit 7 is set when any enabled flag is set.
    fn ifr_value(&self) -> u8 {
        if self.ifr & self.ier != 0 {
            self.ifr | irq::ANY
        } else {
            self.ifr
        }
    }

    /// The value of a register as the CPU reads it, without side effects.
    fn register_value(&self, register: u16) -> u8 {
        match register {
            reg::ORB => self.irb(),
            reg::ORA | reg::ORA_NH => self.ira(),
            reg::DDRB => self.ddrb,
            reg::DDRA => self.ddra,
            reg::T1C_L => self.t1_counter as u8,
            reg::T1C_H => (self.t1_counter >> 8) as u8,
            reg::T1L_L => self.t1_latch as u8,
            reg::T1L_H => (self.t1_latch >> 8) as u8,
            reg::T2C_L => self.t2_counter as u8,
            reg::T2C_H => (self.t2_counter >> 8) as u8,
            reg::SR => self.sr,
            reg::ACR => self.acr,
            reg::PCR => self.pcr,
            reg::IFR => self.ifr_value(),
            reg::IER => self.ier | irq::ANY,
            _ => unreachable!("the VIA has 16 registers"),
        }
    }

    /// One cycle of timer 1.
    fn tick_timer1(&mut self) {
        if self.t1_reload {
            self.t1_reload = false;
            self.t1_counter = self.t1_latch;
            return;
        }
        let (counter, underflow) = self.t1_counter.overflowing_sub(1);
        self.t1_counter = counter;
        if !underflow {
            return;
        }
        // Time-out: the counter reloads from the latch in the next cycle.
        self.t1_reload = true;
        if self.acr & ACR_T1_FREE_RUN != 0 {
            self.ifr |= irq::T1;
            self.t1_pb7 = !self.t1_pb7;
        } else if self.t1_armed {
            self.ifr |= irq::T1;
            self.t1_pb7 = true;
            self.t1_armed = false;
        }
    }

    /// One cycle of timer 2 (timer mode only).
    fn tick_timer2(&mut self) {
        if self.acr & ACR_T2_PULSES != 0 {
            return;
        }
        let (counter, underflow) = self.t2_counter.overflowing_sub(1);
        self.t2_counter = counter;
        if underflow && self.t2_armed {
            self.ifr |= irq::T2;
            self.t2_armed = false;
        }
    }
}

impl Default for Via {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Via {
    fn name(&self) -> &str {
        "6522 VIA"
    }

    fn register_count(&self) -> u16 {
        16
    }

    fn read(&mut self, register: u16) -> u8 {
        let value = self.register_value(register);
        match register {
            reg::ORB => {
                self.irb_latch = None;
                self.port_b_accessed(false);
            }
            reg::ORA => {
                self.ira_latch = None;
                self.port_a_accessed();
            }
            reg::ORA_NH => self.ira_latch = None,
            // Reading a timer's low counter byte clears its interrupt flag.
            reg::T1C_L => self.ifr &= !irq::T1,
            reg::T2C_L => self.ifr &= !irq::T2,
            reg::SR => self.shift_register_accessed(),
            _ => {}
        }
        value
    }

    fn peek(&self, register: u16) -> u8 {
        self.register_value(register)
    }

    fn write(&mut self, register: u16, value: u8) {
        match register {
            reg::ORB => {
                self.orb = value;
                self.port_b_accessed(true);
            }
            reg::ORA => {
                self.ora = value;
                self.port_a_accessed();
            }
            reg::ORA_NH => self.ora = value,
            reg::DDRB => self.ddrb = value,
            reg::DDRA => self.ddra = value,
            reg::T1C_L | reg::T1L_L => self.t1_latch = (self.t1_latch & 0xFF00) | u16::from(value),
            reg::T1C_H => {
                self.t1_latch = (self.t1_latch & 0x00FF) | (u16::from(value) << 8);
                self.t1_counter = self.t1_latch;
                self.t1_reload = false;
                self.t1_armed = true;
                self.ifr &= !irq::T1;
                self.t1_pb7 = false;
            }
            reg::T1L_H => {
                self.t1_latch = (self.t1_latch & 0x00FF) | (u16::from(value) << 8);
                self.ifr &= !irq::T1;
            }
            reg::T2C_L => self.t2_latch_low = value,
            reg::T2C_H => {
                self.t2_counter = (u16::from(value) << 8) | u16::from(self.t2_latch_low);
                self.t2_armed = true;
                self.ifr &= !irq::T2;
            }
            reg::SR => {
                self.sr = value;
                self.shift_register_accessed();
            }
            reg::ACR => {
                let before = self.shift_mode();
                self.acr = value;
                if self.shift_mode() != before {
                    // A new mode waits for an access to the shift register.
                    self.sr_running = false;
                    self.sr_cb1 = true;
                    self.sr_count = 0;
                }
                if self.shift_mode() == ShiftMode::Disabled {
                    // IFR2 is held low while the shift register is disabled.
                    self.ifr &= !irq::SR;
                }
            }
            reg::PCR => self.pcr = value,
            reg::IFR => self.ifr &= !(value & !irq::ANY),
            reg::IER => {
                if value & irq::ANY != 0 {
                    self.ier |= value & !irq::ANY;
                } else {
                    self.ier &= !value;
                }
            }
            _ => unreachable!("the VIA has 16 registers"),
        }
    }

    fn tick(&mut self, cycles: u32) {
        if cycles > 0 {
            // A pulse on CA2 / CB2 lasts one cycle.
            if std::mem::take(&mut self.ca2_pulse) {
                self.ca2_out = true;
            }
            if std::mem::take(&mut self.cb2_pulse) {
                self.cb2_out = true;
            }
        }
        for _ in 0..cycles {
            self.tick_timer1();
            self.tick_timer2();
            if self.sr_running {
                self.tick_shift();
            }
        }
    }

    fn irq(&self) -> bool {
        self.ifr & self.ier != 0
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
            | u64::from(!self.irq()) << 20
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
        port_pin_levels(self.port_a_outputs(), self.port_b_outputs()) | lines << 16 | 1 << 20
    }

    fn drive_pin(&mut self, pin: usize, high: bool) -> bool {
        match pin {
            0..=7 => self.set_port_a_input(with_bit(self.input_a, pin, high)),
            8..=15 => self.set_port_b_input(with_bit(self.input_b, pin - 8, high)),
            16..=19 => self.set_control_input(ControlLine::ALL[pin - 16], high),
            _ => return false,
        }
        true
    }

    /// RES clears all registers except the timer counters and latches and
    /// the shift register; the timers stop generating interrupts, the
    /// control lines are inputs again. The levels driven from outside stay.
    fn reset(&mut self) {
        self.ca2_out = true;
        self.cb2_out = true;
        self.ca2_pulse = false;
        self.cb2_pulse = false;
        self.ira_latch = None;
        self.irb_latch = None;
        self.sr_count = 0;
        self.sr_running = false;
        self.sr_cb1 = true;
        self.ora = 0;
        self.orb = 0;
        self.ddra = 0;
        self.ddrb = 0;
        self.acr = 0;
        self.pcr = 0;
        self.ifr = 0;
        self.ier = 0;
        self.t1_armed = false;
        self.t2_armed = false;
        self.t1_pb7 = true;
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
