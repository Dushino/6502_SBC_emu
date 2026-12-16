//! 6522 VIA (Versatile Interface Adapter), specification section 7.3.
//!
//! Implemented: ports A and B with data direction registers, timer 1
//! (one-shot and free-running, PB7 output), timer 2 (one-shot and PB6 pulse
//! counting), the interrupt flag and enable registers and the IRQ output.
//! The control lines CA1, CA2, CB1, CB2 and the shift register are only
//! stored as registers for now (plan step 21).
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
            reg::ORB => self.port_b_pins(),
            reg::ORA | reg::ORA_NH => self.port_a_pins(),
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
        // Reading a timer's low counter byte clears its interrupt flag.
        match register {
            reg::T1C_L => self.ifr &= !irq::T1,
            reg::T2C_L => self.ifr &= !irq::T2,
            _ => {}
        }
        value
    }

    fn peek(&self, register: u16) -> u8 {
        self.register_value(register)
    }

    fn write(&mut self, register: u16, value: u8) {
        match register {
            reg::ORB => self.orb = value,
            reg::ORA | reg::ORA_NH => self.ora = value,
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
            reg::SR => self.sr = value,
            reg::ACR => self.acr = value,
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
        for _ in 0..cycles {
            self.tick_timer1();
            self.tick_timer2();
        }
    }

    fn irq(&self) -> bool {
        self.ifr & self.ier != 0
    }

    /// RES clears all registers except the timer counters and latches and
    /// the shift register; the timers stop generating interrupts.
    fn reset(&mut self) {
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
