//! The registers of a 6530 RRIOT (ROM-RAM-I/O-Timer; specification, section
//! 7.5): ports A and B with their data direction registers and the interval
//! timer. The ROM and the RAM of the chip are memory of the bus.
//!
//! Address lines A0-A3 select the register (A4 and A5 are not decoded):
//!
//! - A2 = 0: A1A0 selects PA, PADD, PB or PBDD; a read of a port gives the
//!   levels of its pins.
//! - A2 = 1, write: starts the timer with the count written; A1A0 selects
//!   the divider (1, 8, 64, 1024), A3 enables the interrupt.
//! - A2 = 1, read: A0 = 0 gives the count (A3 enables or disables the
//!   interrupt), A0 = 1 the interrupt flag in bit 7.
//!
//! The count goes down one cycle after the write and then every divider
//! cycles; when it passes zero the flag is set and the count goes on at one
//! cycle (`$FF`, `$FE`, …): after writing N the flag comes N × divider + 1
//! cycles later. A read or a write of the count clears the flag (a read
//! also restores the divider); reading the flag does not clear it (the data
//! sheet does not say: chosen). While the flag is set and the interrupt
//! enabled, PB7 is pulled low (open collector); PB7 may be wired to IRQ or
//! NMI of the CPU. PB5 and PB6 may be chip selects (mask options): then
//! they are not pins of the port. RES clears the port registers (all pins
//! inputs) and disables the interrupt; the timer runs on (not stated:
//! chosen). At power-on the count is `$FF` with the divider 1024.

#[cfg(test)]
mod tests;

use std::any::Any;

use super::lines::{PORT_PIN_NAMES, port_pin_levels, with_bit};
use crate::bus::Device;

/// Register numbers (A0-A3).
pub mod reg {
    /// Port A data.
    pub const PA: u16 = 0;
    /// Port A data direction.
    pub const PADD: u16 = 1;
    /// Port B data.
    pub const PB: u16 = 2;
    /// Port B data direction.
    pub const PBDD: u16 = 3;
    /// A2: the timer.
    pub const TIMER: u16 = 4;
    /// A0 of a timer read: the interrupt flag.
    pub const FLAG: u16 = 1;
    /// A3 of a timer access: the interrupt enabled.
    pub const ENABLE: u16 = 8;
}

/// The dividers selected by A1A0 of a timer write.
pub const DIVIDERS: [u16; 4] = [1, 8, 64, 1024];

/// PB7: the interrupt output (bit of port B).
const PB7: u8 = 0x80;

/// The input of the CPU the interrupt output PB7 is wired to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptLine {
    /// IRQ.
    Irq,
    /// NMI.
    Nmi,
}

impl InterruptLine {
    /// Its name, `IRQ` or `NMI`.
    pub fn name(self) -> &'static str {
        match self {
            InterruptLine::Irq => "IRQ",
            InterruptLine::Nmi => "NMI",
        }
    }
}

/// The interval timer as the window shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    /// The count.
    pub count: u8,
    /// The divider of the last write (1, 8, 64, 1024).
    pub divider: u16,
    /// The count passed zero and goes on at one cycle.
    pub timed_out: bool,
    /// The interrupt flag.
    pub flag: bool,
    /// The interrupt is enabled (PB7 pulled low while the flag is set).
    pub enabled: bool,
}

/// The registers as the window shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registers {
    /// Port A output register.
    pub pa: u8,
    /// Port A data direction.
    pub padd: u8,
    /// Port B output register.
    pub pb: u8,
    /// Port B data direction.
    pub pbdd: u8,
}

/// The I/O part of a 6530.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Riot6530 {
    name: String,
    pa: u8,
    padd: u8,
    pb: u8,
    pbdd: u8,
    /// Levels driven from outside on the pins.
    input_a: u8,
    input_b: u8,
    /// The pins of port B that are chip selects (bits 5 and 6).
    chip_selects: u8,
    /// Where PB7 is wired to.
    line: Option<InterruptLine>,
    count: u8,
    divider: u16,
    /// Cycles until the count goes down.
    until: u16,
    timed_out: bool,
    flag: bool,
    enabled: bool,
}

impl Riot6530 {
    /// The chip called `chip` in the configuration, with the pins of port
    /// B in `chip_selects` (bits 5 and 6) used as chip selects and PB7
    /// wired to `line`, in its power-on state.
    pub fn new(chip: &str, chip_selects: u8, line: Option<InterruptLine>) -> Self {
        Self {
            name: format!("6530 RRIOT {chip}"),
            pa: 0,
            padd: 0,
            pb: 0,
            pbdd: 0,
            input_a: 0xFF,
            input_b: 0xFF,
            chip_selects: chip_selects & 0x60,
            line,
            count: 0xFF,
            divider: 1024,
            until: 1024,
            timed_out: false,
            flag: false,
            enabled: false,
        }
    }

    /// Levels of the port A pins as seen from outside.
    pub fn port_a_pins(&self) -> u8 {
        (self.pa & self.padd) | (self.input_a & !self.padd)
    }

    /// Levels of the port B pins as seen from outside: chip selects read
    /// high, PB7 is low while the interrupt pulls it.
    pub fn port_b_pins(&self) -> u8 {
        let levels = (self.pb & self.pbdd) | (self.input_b & !self.pbdd) | self.chip_selects;
        if self.pulling() {
            levels & !PB7
        } else {
            levels
        }
    }

    /// Which port A pins are outputs (1).
    pub fn port_a_outputs(&self) -> u8 {
        self.padd
    }

    /// Which port B pins are outputs (1); chip selects are not.
    pub fn port_b_outputs(&self) -> u8 {
        self.pbdd & !self.chip_selects
    }

    /// The levels driven from outside on port A (1 until set).
    pub fn port_a_input(&self) -> u8 {
        self.input_a
    }

    /// The levels driven from outside on port B (1 until set).
    pub fn port_b_input(&self) -> u8 {
        self.input_b
    }

    /// Sets the levels driven from outside on port A.
    pub fn set_port_a_input(&mut self, levels: u8) {
        self.input_a = levels;
    }

    /// Sets the levels driven from outside on port B (not on chip
    /// selects).
    pub fn set_port_b_input(&mut self, levels: u8) {
        self.input_b = (levels & !self.chip_selects) | (self.input_b & self.chip_selects);
    }

    /// The pins of port B that are chip selects.
    pub fn chip_selects(&self) -> u8 {
        self.chip_selects
    }

    /// Where PB7 is wired to.
    pub fn interrupt_line(&self) -> Option<InterruptLine> {
        self.line
    }

    /// Whether the interrupt pulls PB7 low.
    pub fn pulling(&self) -> bool {
        self.flag && self.enabled
    }

    /// The interval timer.
    pub fn timer(&self) -> Timer {
        Timer {
            count: self.count,
            divider: self.divider,
            timed_out: self.timed_out,
            flag: self.flag,
            enabled: self.enabled,
        }
    }

    /// The registers.
    pub fn registers(&self) -> Registers {
        Registers {
            pa: self.pa,
            padd: self.padd,
            pb: self.pb,
            pbdd: self.pbdd,
        }
    }

    /// Whether PB7, the wire to the interrupt input, is low.
    fn pb7_low(&self) -> bool {
        self.port_b_pins() & PB7 == 0
    }

    /// One cycle of the timer.
    fn tick_timer(&mut self) {
        self.until -= 1;
        if self.until > 0 {
            return;
        }
        let (count, wrapped) = self.count.overflowing_sub(1);
        self.count = count;
        if wrapped && !self.timed_out {
            self.flag = true;
            self.timed_out = true;
        }
        self.until = if self.timed_out { 1 } else { self.divider };
    }
}

impl Device for Riot6530 {
    fn name(&self) -> &str {
        &self.name
    }

    fn register_count(&self) -> u16 {
        16
    }

    fn read(&mut self, register: u16) -> u8 {
        if register & reg::TIMER != 0 && register & reg::FLAG == 0 {
            // The count: clears the flag, restores the divider.
            self.enabled = register & reg::ENABLE != 0;
            self.flag = false;
            if self.timed_out {
                self.timed_out = false;
                self.until = self.divider;
            }
            return self.count;
        }
        self.peek(register)
    }

    fn peek(&self, register: u16) -> u8 {
        if register & reg::TIMER != 0 {
            return if register & reg::FLAG != 0 {
                u8::from(self.flag) << 7
            } else {
                self.count
            };
        }
        match register & 3 {
            reg::PA => self.port_a_pins(),
            reg::PADD => self.padd,
            reg::PB => self.port_b_pins(),
            _ => self.pbdd,
        }
    }

    fn write(&mut self, register: u16, value: u8) {
        if register & reg::TIMER != 0 {
            self.count = value;
            self.divider = DIVIDERS[usize::from(register & 3)];
            self.enabled = register & reg::ENABLE != 0;
            self.flag = false;
            self.timed_out = false;
            self.until = 1;
            return;
        }
        match register & 3 {
            reg::PA => self.pa = value,
            reg::PADD => self.padd = value,
            reg::PB => self.pb = value,
            _ => self.pbdd = value,
        }
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.tick_timer();
        }
    }

    fn irq(&self) -> bool {
        self.line == Some(InterruptLine::Irq) && self.pb7_low()
    }

    fn nmi(&self) -> bool {
        self.line == Some(InterruptLine::Nmi) && self.pb7_low()
    }

    fn pin_names(&self) -> &'static [&'static str] {
        &PORT_PIN_NAMES
    }

    fn pin_levels(&self) -> u64 {
        port_pin_levels(self.port_a_pins(), self.port_b_pins())
    }

    fn input_pins(&self) -> u64 {
        0xFFFF & !(u64::from(self.chip_selects) << 8)
    }

    fn output_pins(&self) -> u64 {
        let pulled = if self.pulling() { PB7 } else { 0 };
        port_pin_levels(self.port_a_outputs(), self.port_b_outputs() | pulled)
    }

    fn drive_pin(&mut self, pin: usize, high: bool) -> bool {
        match pin {
            0..=7 => self.input_a = with_bit(self.input_a, pin, high),
            8..=15 if self.chip_selects & 1 << (pin - 8) == 0 => {
                self.input_b = with_bit(self.input_b, pin - 8, high);
            }
            _ => return false,
        }
        true
    }

    /// RES clears the port registers and disables the interrupt; the
    /// levels driven from outside stay, the timer runs on.
    fn reset(&mut self) {
        self.pa = 0;
        self.padd = 0;
        self.pb = 0;
        self.pbdd = 0;
        self.enabled = false;
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
