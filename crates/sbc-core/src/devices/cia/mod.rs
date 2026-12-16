//! 6526 CIA (Complex Interface Adapter), specification section 7.4, as the
//! MOS 6526 behaves (no data sheet is in the author's projects; the
//! behaviour is the well-known one of the chip).
//!
//! Implemented: ports A and B with data direction registers (PB6 / PB7 as
//! timer outputs), timers A and B (one-shot and continuous, force load,
//! pulse or toggle output, counting the system clock, CNT edges or timer A
//! underflows), the time-of-day clock with alarm, the serial port and the
//! interrupt control register. The lines CNT, SP and FLAG are driven from
//! outside through [`Cia::set_line_input`] (the CIA window); PC is an
//! output.
//!
//! Choices where the behaviour of the real chip is not pinned down here:
//! a timer counts from the cycle after it was started (the real chip starts
//! two cycles later); the time-of-day clock runs from power-on at 1:00:00.0
//! and counts tenths of seconds of the emulated CPU clock, whatever CRA bit
//! 7 (50 / 60 Hz) says.

#[cfg(test)]
mod tests;

use std::any::Any;

use crate::bus::Device;

use super::lines::{LineState, PORT_AND_LINE_PINS, port_pin_levels, with_bit};

/// The pins the debugger can watch (`Device::pin_names`): the ports, the
/// lines CNT, SP, PC, FLAG and the IRQ output.
pub const PIN_NAMES: [&str; 21] = [
    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3", "PB4",
    "PB5", "PB6", "PB7", "CNT", "SP", "PC", "FLAG", "IRQ",
];

/// Register numbers.
pub mod reg {
    /// Port A.
    pub const PRA: u16 = 0;
    /// Port B.
    pub const PRB: u16 = 1;
    /// Data direction register A.
    pub const DDRA: u16 = 2;
    /// Data direction register B.
    pub const DDRB: u16 = 3;
    /// Timer A, low byte.
    pub const TA_LO: u16 = 4;
    /// Timer A, high byte.
    pub const TA_HI: u16 = 5;
    /// Timer B, low byte.
    pub const TB_LO: u16 = 6;
    /// Timer B, high byte.
    pub const TB_HI: u16 = 7;
    /// Time of day: tenths of seconds.
    pub const TOD_10THS: u16 = 8;
    /// Time of day: seconds.
    pub const TOD_SEC: u16 = 9;
    /// Time of day: minutes.
    pub const TOD_MIN: u16 = 10;
    /// Time of day: hours (bit 7: PM).
    pub const TOD_HR: u16 = 11;
    /// Serial data register.
    pub const SDR: u16 = 12;
    /// Interrupt control register.
    pub const ICR: u16 = 13;
    /// Control register A.
    pub const CRA: u16 = 14;
    /// Control register B.
    pub const CRB: u16 = 15;
}

/// Bits of the interrupt control register.
pub mod icr {
    /// Timer A underflow.
    pub const TA: u8 = 0x01;
    /// Timer B underflow.
    pub const TB: u8 = 0x02;
    /// Time-of-day alarm.
    pub const ALARM: u8 = 0x04;
    /// Serial port: 8 bits shifted.
    pub const SP: u8 = 0x08;
    /// Falling edge on FLAG.
    pub const FLAG: u8 = 0x10;
    /// Read: an enabled flag is set. Write: set (1) or clear (0) the mask.
    pub const IR: u8 = 0x80;
}

/// Bits of the control registers.
pub mod ctrl {
    /// The timer runs.
    pub const START: u8 = 0x01;
    /// The timer drives PB6 (timer A) or PB7 (timer B).
    pub const PBON: u8 = 0x02;
    /// The output toggles at each underflow (otherwise a one-cycle pulse).
    pub const TOGGLE: u8 = 0x04;
    /// One-shot: the timer stops after an underflow.
    pub const ONE_SHOT: u8 = 0x08;
    /// Force load: the latch goes into the counter (strobe, reads as 0).
    pub const LOAD: u8 = 0x10;
    /// CRA: timer A counts rising edges on CNT.
    pub const CRA_CNT: u8 = 0x20;
    /// CRA: the serial port shifts out.
    pub const CRA_SP_OUT: u8 = 0x40;
    /// CRA: the TOD input is 50 Hz (otherwise 60 Hz).
    pub const CRA_TOD_50HZ: u8 = 0x80;
    /// CRB: what timer B counts (bits 6-5).
    pub const CRB_INMODE: u8 = 0x60;
    /// CRB: writing the TOD registers sets the alarm.
    pub const CRB_ALARM: u8 = 0x80;
}

/// A line of the CIA besides the ports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CiaLine {
    /// CNT: counted by the timers, or the serial clock.
    Cnt,
    /// SP: serial data.
    Sp,
    /// PC: low for one cycle after port B was read or written.
    Pc,
    /// FLAG: a falling edge sets the FLAG interrupt flag.
    Flag,
}

impl CiaLine {
    /// All lines.
    pub const ALL: [CiaLine; 4] = [CiaLine::Cnt, CiaLine::Sp, CiaLine::Pc, CiaLine::Flag];

    /// Its name, e.g. `CNT`.
    pub fn name(self) -> &'static str {
        match self {
            CiaLine::Cnt => "CNT",
            CiaLine::Sp => "SP",
            CiaLine::Pc => "PC",
            CiaLine::Flag => "FLAG",
        }
    }
}

/// What timer B counts (CRB bits 6-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerBInput {
    /// The system clock.
    Clock,
    /// Rising edges on CNT.
    Cnt,
    /// Underflows of timer A.
    TimerA,
    /// Underflows of timer A while CNT is high.
    TimerAWithCnt,
}

/// A snapshot of the registers, for the debugger and the CIA window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CiaRegisters {
    /// Port A output register.
    pub pra: u8,
    /// Port B output register.
    pub prb: u8,
    /// Data direction register A (1 = output).
    pub ddra: u8,
    /// Data direction register B (1 = output).
    pub ddrb: u8,
    /// Timer A counter.
    pub ta_counter: u16,
    /// Timer A latch.
    pub ta_latch: u16,
    /// Timer B counter.
    pub tb_counter: u16,
    /// Timer B latch.
    pub tb_latch: u16,
    /// Time of day: tenths, seconds, minutes, hours (BCD, hours bit 7 PM).
    pub tod: [u8; 4],
    /// The alarm, in the same form.
    pub alarm: [u8; 4],
    /// Serial data register.
    pub sdr: u8,
    /// The interrupt flags, as the ICR reads (bit 7: an enabled one set).
    pub icr: u8,
    /// The interrupt mask.
    pub mask: u8,
    /// Control register A.
    pub cra: u8,
    /// Control register B.
    pub crb: u8,
}

/// One of the two timers.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Timer {
    counter: u16,
    latch: u16,
    /// The control register without the LOAD strobe.
    control: u8,
    /// The level of its output on PB6 / PB7.
    output: bool,
    /// The output is high for this cycle only (pulse mode).
    pulse: bool,
}

impl Timer {
    fn new() -> Self {
        Self {
            counter: 0,
            latch: 0xFFFF,
            control: 0,
            output: false,
            pulse: false,
        }
    }

    fn running(&self) -> bool {
        self.control & ctrl::START != 0
    }

    /// One count; returns whether the timer underflowed: it reloads from
    /// the latch, stops in one-shot mode and drives its output.
    fn count(&mut self) -> bool {
        if self.counter > 0 {
            self.counter -= 1;
            return false;
        }
        self.counter = self.latch;
        if self.control & ctrl::ONE_SHOT != 0 {
            self.control &= !ctrl::START;
        }
        if self.control & ctrl::TOGGLE != 0 {
            self.output = !self.output;
        } else {
            self.output = true;
            self.pulse = true;
        }
        true
    }

    /// The end of a cycle: a pulse on the output is over.
    fn end_pulse(&mut self) {
        if std::mem::take(&mut self.pulse) {
            self.output = false;
        }
    }

    fn write_control(&mut self, value: u8) {
        if value & ctrl::LOAD != 0 {
            self.counter = self.latch;
        }
        let starting = value & ctrl::START != 0 && !self.running();
        self.control = value & !ctrl::LOAD;
        if starting && value & ctrl::TOGGLE != 0 {
            // The toggle output goes high when the timer starts.
            self.output = true;
        }
    }

    fn write_latch(&mut self, high: bool, value: u8) {
        self.latch = if high {
            (self.latch & 0x00FF) | (u16::from(value) << 8)
        } else {
            (self.latch & 0xFF00) | u16::from(value)
        };
        if high && !self.running() {
            // Writing the high byte of a stopped timer loads the counter.
            self.counter = self.latch;
        }
    }

    /// The level the timer drives on its port B pin, if it drives it.
    fn pin(&self) -> Option<bool> {
        (self.control & ctrl::PBON != 0).then_some(self.output)
    }
}

/// Increments a BCD number.
fn bcd_increment(value: u8) -> u8 {
    if value & 0x0F == 9 {
        (value & 0xF0) + 0x10
    } else {
        value + 1
    }
}

/// The time-of-day clock.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tod {
    /// Tenths, seconds, minutes, hours.
    time: [u8; 4],
    alarm: [u8; 4],
    running: bool,
    /// The time latched by reading the hours, until the tenths are read.
    latched: Option<[u8; 4]>,
    cycles: u64,
    cycles_per_tenth: u64,
}

impl Tod {
    fn new(clock_hz: u64) -> Self {
        Self {
            time: [0x00, 0x00, 0x00, 0x01],
            alarm: [0; 4],
            running: true,
            latched: None,
            cycles: 0,
            cycles_per_tenth: (clock_hz / 10).max(1),
        }
    }

    /// One tenth of a second later.
    fn advance(&mut self) {
        let [tenths, seconds, minutes, hours] = &mut self.time;
        *tenths = bcd_increment(*tenths);
        if *tenths < 0x10 {
            return;
        }
        *tenths = 0;
        *seconds = if *seconds >= 0x59 {
            0
        } else {
            bcd_increment(*seconds)
        };
        if *seconds != 0 {
            return;
        }
        *minutes = if *minutes >= 0x59 {
            0
        } else {
            bcd_increment(*minutes)
        };
        if *minutes != 0 {
            return;
        }
        let pm = *hours & 0x80;
        *hours = match *hours & 0x1F {
            0x11 => 0x12 | (pm ^ 0x80),
            0x12 => 0x01 | pm,
            hour => bcd_increment(hour) | pm,
        };
    }

    /// One cycle; returns whether the alarm time was reached.
    fn tick(&mut self) -> bool {
        self.cycles += 1;
        if self.cycles < self.cycles_per_tenth {
            return false;
        }
        self.cycles = 0;
        if !self.running {
            return false;
        }
        self.advance();
        self.time == self.alarm
    }
}

/// The 6526 CIA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cia {
    pra: u8,
    prb: u8,
    ddra: u8,
    ddrb: u8,
    /// Levels driven from outside on the ports.
    input_a: u8,
    input_b: u8,
    timer_a: Timer,
    timer_b: Timer,
    tod: Tod,
    sdr: u8,
    /// The shift register of the serial port.
    shift: u8,
    /// Bits still to shift out, or bits shifted in.
    shift_bits: u8,
    /// A byte written to SDR while another one is shifted out.
    sdr_pending: Option<u8>,
    /// The next timer A underflow is the second half of a bit.
    shift_half: bool,
    /// Interrupt flags (bits 0-4).
    flags: u8,
    mask: u8,
    /// Levels driven from outside on CNT, SP, FLAG.
    cnt_input: bool,
    sp_input: bool,
    flag_input: bool,
    /// CNT and SP as outputs of the serial port.
    cnt_out: bool,
    sp_out: bool,
    /// PC is low for this cycle.
    pc_low: bool,
}

impl Cia {
    /// A CIA in its power-on state, in a machine with the CPU clock
    /// `clock_hz` (for the time-of-day clock).
    pub fn new(clock_hz: u64) -> Self {
        Self {
            pra: 0,
            prb: 0,
            ddra: 0,
            ddrb: 0,
            input_a: 0xFF,
            input_b: 0xFF,
            timer_a: Timer::new(),
            timer_b: Timer::new(),
            tod: Tod::new(clock_hz),
            sdr: 0,
            shift: 0,
            shift_bits: 0,
            sdr_pending: None,
            shift_half: false,
            flags: 0,
            mask: 0,
            cnt_input: true,
            sp_input: true,
            flag_input: true,
            cnt_out: true,
            sp_out: true,
            pc_low: false,
        }
    }

    /// All registers as the debugger shows them.
    pub fn registers(&self) -> CiaRegisters {
        CiaRegisters {
            pra: self.pra,
            prb: self.prb,
            ddra: self.ddra,
            ddrb: self.ddrb,
            ta_counter: self.timer_a.counter,
            ta_latch: self.timer_a.latch,
            tb_counter: self.timer_b.counter,
            tb_latch: self.timer_b.latch,
            tod: self.tod.time,
            alarm: self.tod.alarm,
            sdr: self.sdr,
            icr: self.icr_value(),
            mask: self.mask,
            cra: self.timer_a.control,
            crb: self.timer_b.control,
        }
    }

    /// Levels of the port A pins as seen from outside.
    pub fn port_a_pins(&self) -> u8 {
        (self.pra & self.ddra) | (self.input_a & !self.ddra)
    }

    /// Levels of the port B pins as seen from outside; a timer driving PB6
    /// or PB7 shows its output there.
    pub fn port_b_pins(&self) -> u8 {
        let mut pins = (self.prb & self.ddrb) | (self.input_b & !self.ddrb);
        for (timer, bit) in [(&self.timer_a, 0x40), (&self.timer_b, 0x80)] {
            if let Some(high) = timer.pin() {
                pins = (pins & !bit) | if high { bit } else { 0 };
            }
        }
        pins
    }

    /// Which port A pins are outputs (1).
    pub fn port_a_outputs(&self) -> u8 {
        self.ddra
    }

    /// Which port B pins are outputs (1), with PB6 / PB7 driven by a timer.
    pub fn port_b_outputs(&self) -> u8 {
        let mut outputs = self.ddrb;
        if self.timer_a.pin().is_some() {
            outputs |= 0x40;
        }
        if self.timer_b.pin().is_some() {
            outputs |= 0x80;
        }
        outputs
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

    /// Sets the levels driven from outside on port B.
    pub fn set_port_b_input(&mut self, levels: u8) {
        self.input_b = levels;
    }

    /// Whether the serial port shifts out (CRA bit 6).
    pub fn serial_out(&self) -> bool {
        self.timer_a.control & ctrl::CRA_SP_OUT != 0
    }

    /// Bits shifted so far: still to go out, or come in.
    pub fn serial_bits(&self) -> u8 {
        self.shift_bits
    }

    /// Whether timer A counts CNT edges (otherwise the system clock).
    pub fn timer_a_counts_cnt(&self) -> bool {
        self.timer_a.control & ctrl::CRA_CNT != 0
    }

    /// What timer B counts.
    pub fn timer_b_input(&self) -> TimerBInput {
        match (self.timer_b.control & ctrl::CRB_INMODE) >> 5 {
            0 => TimerBInput::Clock,
            1 => TimerBInput::Cnt,
            2 => TimerBInput::TimerA,
            _ => TimerBInput::TimerAWithCnt,
        }
    }

    /// The direction and level of `line`.
    pub fn line(&self, line: CiaLine) -> LineState {
        let input = |high| LineState {
            output: false,
            high,
        };
        let output = |high| LineState { output: true, high };
        match line {
            CiaLine::Cnt if self.serial_out() => output(self.cnt_out),
            CiaLine::Cnt => input(self.cnt_input),
            CiaLine::Sp if self.serial_out() => output(self.sp_out),
            CiaLine::Sp => input(self.sp_input),
            CiaLine::Pc => output(!self.pc_low),
            CiaLine::Flag => input(self.flag_input),
        }
    }

    /// The level driven from outside on `line` (1 until set).
    pub fn line_input(&self, line: CiaLine) -> bool {
        match line {
            CiaLine::Cnt => self.cnt_input,
            CiaLine::Sp => self.sp_input,
            CiaLine::Pc => true,
            CiaLine::Flag => self.flag_input,
        }
    }

    /// Drives `line` from outside: a falling edge on FLAG sets its flag; a
    /// rising edge on CNT is counted by the timers set to count it and
    /// shifts SP into the serial port while it shifts in. PC is an output.
    pub fn set_line_input(&mut self, line: CiaLine, high: bool) {
        match line {
            CiaLine::Flag => {
                if self.flag_input && !high {
                    self.flags |= icr::FLAG;
                }
                self.flag_input = high;
            }
            CiaLine::Sp => self.sp_input = high,
            CiaLine::Cnt => {
                let rising = !self.cnt_input && high;
                self.cnt_input = high;
                if rising && !self.serial_out() {
                    self.cnt_rising_edge();
                }
            }
            CiaLine::Pc => {}
        }
    }

    /// A rising edge on CNT from outside.
    fn cnt_rising_edge(&mut self) {
        if self.timer_a.running() && self.timer_a_counts_cnt() && self.timer_a.count() {
            self.timer_a_underflow();
        }
        if self.timer_b.running()
            && self.timer_b_input() == TimerBInput::Cnt
            && self.timer_b.count()
        {
            self.flags |= icr::TB;
        }
        self.shift = (self.shift << 1) | u8::from(self.sp_input);
        self.shift_bits += 1;
        if self.shift_bits == 8 {
            self.sdr = self.shift;
            self.shift_bits = 0;
            self.flags |= icr::SP;
        }
    }

    /// Timer A underflowed: its flag, timer B counting it, and the clock of
    /// the serial port when it shifts out (one bit per two underflows).
    fn timer_a_underflow(&mut self) {
        self.flags |= icr::TA;
        let count_b = match self.timer_b_input() {
            TimerBInput::TimerA => true,
            TimerBInput::TimerAWithCnt => self.cnt_input,
            _ => false,
        };
        if count_b && self.timer_b.running() && self.timer_b.count() {
            self.flags |= icr::TB;
        }
        if !self.serial_out() || self.shift_bits == 0 {
            return;
        }
        self.shift_half = !self.shift_half;
        if self.shift_half {
            // First half of a bit: CNT low, the bit on SP.
            self.cnt_out = false;
            self.sp_out = self.shift & 0x80 != 0;
            return;
        }
        // Second half: CNT high, the bit is shifted.
        self.cnt_out = true;
        self.shift <<= 1;
        self.shift_bits -= 1;
        if self.shift_bits == 0 {
            self.flags |= icr::SP;
            if let Some(next) = self.sdr_pending.take() {
                self.shift = next;
                self.shift_bits = 8;
            }
        }
    }

    /// The ICR as read: bit 7 is set when an enabled flag is set.
    fn icr_value(&self) -> u8 {
        if self.flags & self.mask != 0 {
            self.flags | icr::IR
        } else {
            self.flags
        }
    }

    /// The time-of-day register `index` (0 = tenths) as read.
    fn tod_value(&self, index: usize) -> u8 {
        self.tod.latched.unwrap_or(self.tod.time)[index]
    }

    /// The value of a register as the CPU reads it, without side effects.
    fn register_value(&self, register: u16) -> u8 {
        match register {
            reg::PRA => self.port_a_pins(),
            reg::PRB => self.port_b_pins(),
            reg::DDRA => self.ddra,
            reg::DDRB => self.ddrb,
            reg::TA_LO => self.timer_a.counter as u8,
            reg::TA_HI => (self.timer_a.counter >> 8) as u8,
            reg::TB_LO => self.timer_b.counter as u8,
            reg::TB_HI => (self.timer_b.counter >> 8) as u8,
            reg::TOD_10THS..=reg::TOD_HR => self.tod_value(usize::from(register - reg::TOD_10THS)),
            reg::SDR => self.sdr,
            reg::ICR => self.icr_value(),
            reg::CRA => self.timer_a.control,
            reg::CRB => self.timer_b.control,
            _ => unreachable!("the CIA has 16 registers"),
        }
    }
}

impl Device for Cia {
    fn name(&self) -> &str {
        "6526 CIA"
    }

    fn register_count(&self) -> u16 {
        16
    }

    fn read(&mut self, register: u16) -> u8 {
        let value = self.register_value(register);
        match register {
            reg::PRB => self.pc_low = true,
            // Reading the hours latches the time until the tenths are read.
            reg::TOD_HR => self.tod.latched = Some(self.tod.latched.unwrap_or(self.tod.time)),
            reg::TOD_10THS => self.tod.latched = None,
            reg::ICR => self.flags = 0,
            _ => {}
        }
        value
    }

    fn peek(&self, register: u16) -> u8 {
        self.register_value(register)
    }

    fn write(&mut self, register: u16, value: u8) {
        match register {
            reg::PRA => self.pra = value,
            reg::PRB => {
                self.prb = value;
                self.pc_low = true;
            }
            reg::DDRA => self.ddra = value,
            reg::DDRB => self.ddrb = value,
            reg::TA_LO | reg::TA_HI => self.timer_a.write_latch(register == reg::TA_HI, value),
            reg::TB_LO | reg::TB_HI => self.timer_b.write_latch(register == reg::TB_HI, value),
            reg::TOD_10THS..=reg::TOD_HR => {
                let index = usize::from(register - reg::TOD_10THS);
                let value = value & [0x0F, 0x7F, 0x7F, 0x9F][index];
                if self.timer_b.control & ctrl::CRB_ALARM != 0 {
                    self.tod.alarm[index] = value;
                } else {
                    self.tod.time[index] = value;
                    // Writing the hours stops the clock, the tenths start it.
                    match register {
                        reg::TOD_HR => self.tod.running = false,
                        reg::TOD_10THS => {
                            self.tod.running = true;
                            self.tod.cycles = 0;
                        }
                        _ => {}
                    }
                }
            }
            reg::SDR => {
                self.sdr = value;
                if self.serial_out() {
                    if self.shift_bits == 0 {
                        self.shift = value;
                        self.shift_bits = 8;
                        self.shift_half = false;
                    } else {
                        self.sdr_pending = Some(value);
                    }
                }
            }
            reg::ICR => {
                if value & icr::IR != 0 {
                    self.mask |= value & 0x1F;
                } else {
                    self.mask &= !value;
                }
            }
            reg::CRA => {
                let was_out = self.serial_out();
                self.timer_a.write_control(value);
                if self.serial_out() != was_out {
                    // The serial port changes direction: it starts anew.
                    self.shift_bits = 0;
                    self.sdr_pending = None;
                    self.shift_half = false;
                    self.cnt_out = true;
                }
            }
            reg::CRB => self.timer_b.write_control(value),
            _ => unreachable!("the CIA has 16 registers"),
        }
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.pc_low = false;
            self.timer_a.end_pulse();
            self.timer_b.end_pulse();
            if self.timer_a.running() && !self.timer_a_counts_cnt() && self.timer_a.count() {
                self.timer_a_underflow();
            }
            if self.timer_b.running()
                && self.timer_b_input() == TimerBInput::Clock
                && self.timer_b.count()
            {
                self.flags |= icr::TB;
            }
            if self.tod.tick() {
                self.flags |= icr::ALARM;
            }
        }
    }

    fn irq(&self) -> bool {
        self.flags & self.mask != 0
    }

    fn pin_names(&self) -> &'static [&'static str] {
        &PIN_NAMES
    }

    fn pin_levels(&self) -> u64 {
        let lines = CiaLine::ALL
            .iter()
            .enumerate()
            .filter(|(_, line)| self.line(**line).high)
            .fold(0, |levels, (bit, _)| levels | 1 << bit);
        port_pin_levels(self.port_a_pins(), self.port_b_pins())
            | lines << 16
            | u64::from(!self.irq()) << 20
    }

    fn input_pins(&self) -> u64 {
        // PC is an output only.
        PORT_AND_LINE_PINS & !(1 << 18)
    }

    fn output_pins(&self) -> u64 {
        let lines = CiaLine::ALL
            .iter()
            .enumerate()
            .filter(|(_, line)| self.line(**line).output)
            .fold(0, |pins, (bit, _)| pins | 1 << bit);
        port_pin_levels(self.port_a_outputs(), self.port_b_outputs()) | lines << 16 | 1 << 20
    }

    fn drive_pin(&mut self, pin: usize, high: bool) -> bool {
        match pin {
            0..=7 => self.set_port_a_input(with_bit(self.input_a, pin, high)),
            8..=15 => self.set_port_b_input(with_bit(self.input_b, pin - 8, high)),
            16 | 17 | 19 => self.set_line_input(CiaLine::ALL[pin - 16], high),
            _ => return false,
        }
        true
    }

    /// RES clears the registers and the time of day, stops the timers and
    /// sets their latches to `$FFFF`; the levels driven from outside stay.
    fn reset(&mut self) {
        let fresh = Cia::new(self.tod.cycles_per_tenth * 10);
        *self = Cia {
            input_a: self.input_a,
            input_b: self.input_b,
            cnt_input: self.cnt_input,
            sp_input: self.sp_input,
            flag_input: self.flag_input,
            ..fresh
        };
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
