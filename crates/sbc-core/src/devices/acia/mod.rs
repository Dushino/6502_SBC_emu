//! 6551 ACIA as made by WDC (W65C51N), specification section 7.6, after
//! the WDC data sheet (rev. 1.3, 2024-03-18).
//!
//! - The "transmit data register empty" status bit always reads 1 (the
//!   W65C51N transmitter bug); the program must time its writes itself.
//! - A write to the data register sends the byte to the link at once and
//!   keeps the transmitter busy for one frame time; a write during that time
//!   is reported as a transmit overrun warning (the byte is still sent).
//! - Received bytes are taken from the link one per frame time; a byte that
//!   arrives while the previous one has not been read sets the overrun bit
//!   and is lost, as on the real chip.
//! - DCD, DSR and CTS are always active; DTR and RTS are not passed on.
//! - Frame time = frame bits / baud rate, converted to CPU cycles with the
//!   CPU clock given at creation.
//!
//! - With the transmitter off (command bits 2-3 = `00`, or `11` = break),
//!   written bytes are not sent.
//! - No parity: the W65C51N "does not offer parity" (data sheet, p. 8);
//!   the frames have none whatever the command register says.
//! - Baud rate selection `0000` is 115,200 baud (the crystal / 16).
//! - A command the W65C51N does not allow is reported as a warning: the
//!   transmitter interrupt (bits 2-3 = `01`, "Do not use"), echo mode with
//!   bits 2-3 not `00`, parity enabled (bit 5).
//!
//! Not emulated: the transmitter interrupt (the W65C51N must not use it;
//! what the chip does then is not documented), break, framing errors (the
//! link delivers whole bytes), the external receiver clock (RCS = 0 uses
//! the generator rate).

#[cfg(test)]
mod tests;

use std::any::Any;

use crate::bus::{Device, DeviceWarning, DeviceWarningKind};
use crate::serial::{BaudRate, LineSettings, Parity, SerialLink, StopBits};

/// Register numbers.
pub mod reg {
    /// Data: read the receiver data register, write the transmitter.
    pub const DATA: u16 = 0;
    /// Status: read the status; a write is a programmed reset.
    pub const STATUS: u16 = 1;
    /// Command register.
    pub const COMMAND: u16 = 2;
    /// Control register.
    pub const CONTROL: u16 = 3;
}

/// Bits of the status register.
pub mod status {
    /// An interrupt occurred; cleared by reading the status.
    pub const IRQ: u8 = 0x80;
    /// DSR inactive (always 0 here: DSR is active).
    pub const DSR: u8 = 0x40;
    /// DCD inactive (always 0 here: carrier detected).
    pub const DCD: u8 = 0x20;
    /// Transmitter data register empty: always 1 on the W65C51N.
    pub const TDRE: u8 = 0x10;
    /// Receiver data register full.
    pub const RDRF: u8 = 0x08;
    /// Overrun: a byte arrived before the previous one was read.
    pub const OVERRUN: u8 = 0x04;
    /// Framing error (never set here).
    pub const FRAMING: u8 = 0x02;
    /// Parity error (never set here).
    pub const PARITY: u8 = 0x01;
}

/// Command register: data terminal ready (receiver and interrupts on).
const COMMAND_DTR: u8 = 0x01;
/// Command register: receiver interrupt disabled.
const COMMAND_RX_IRQ_DISABLED: u8 = 0x02;
/// Command register: transmitter control (bits 2-3).
const COMMAND_TX_CONTROL: u8 = 0x0C;
/// Command register: receiver echo mode.
const COMMAND_ECHO: u8 = 0x10;
/// Command register: parity enabled.
const COMMAND_PARITY: u8 = 0x20;

/// The registers as the debugger and the ACIA window show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AciaRegisters {
    /// Status as it would be read (reading in the debugger clears nothing).
    pub status: u8,
    /// Command register.
    pub command: u8,
    /// Control register.
    pub control: u8,
    /// Receiver data register.
    pub data: u8,
}

/// The line settings programmed by the control register; the W65C51N has
/// no parity, so the command register does not matter.
fn line_settings(control: u8) -> LineSettings {
    let data_bits = 8 - ((control >> 5) & 0x03);
    let stop_bits = if control & 0x80 == 0 {
        StopBits::One
    } else if data_bits == 5 {
        StopBits::OneAndHalf
    } else {
        StopBits::Two
    };
    LineSettings {
        baud: BaudRate::from_selection(control),
        data_bits,
        parity: Parity::None,
        stop_bits,
    }
}

/// Why the W65C51N does not allow the command `command` (data sheet,
/// pp. 13-14), one text per reason.
pub fn command_problems(command: u8) -> Vec<String> {
    let mut problems = Vec::new();
    let transmitter = (command & COMMAND_TX_CONTROL) >> 2;
    if transmitter == 0b01 {
        problems.push(format!(
            "transmitter interrupt enabled (command ${command:02X}: bits 2-3 = 01); the \
             W65C51N must not use it (data sheet: \"Do not use\"); no interrupt is emulated"
        ));
    }
    if command & COMMAND_ECHO != 0 && transmitter != 0 {
        problems.push(format!(
            "receiver echo mode with bits 2-3 = {transmitter:02b} (command ${command:02X}); \
             the W65C51N needs bits 2-3 = 00 in echo mode"
        ));
    }
    if command & COMMAND_PARITY != 0 {
        problems.push(format!(
            "parity enabled (command ${command:02X}: bit 5 = 1); the W65C51N has no parity: \
             the frames are sent and received without it"
        ));
    }
    problems
}

/// The W65C51N ACIA.
pub struct Acia {
    /// CPU clock, to convert bit times to cycles.
    clock_hz: u64,
    link: Box<dyn SerialLink>,
    command: u8,
    control: u8,
    /// Receiver data register.
    data: u8,
    receiver_full: bool,
    overrun: bool,
    irq_flag: bool,
    settings: LineSettings,
    /// Cycles of one frame with the current settings.
    frame_cycles: u64,
    /// Cycles until the transmitter has sent its byte.
    tx_remaining: u64,
    /// The byte being received and the cycles until it is complete.
    receiving: Option<(u8, u64)>,
    /// Cycles until the link is asked again for a byte.
    poll_wait: u64,
    warnings: Vec<DeviceWarning>,
}

impl Acia {
    /// An ACIA in its power-on state, connected to `link`, in a machine
    /// with a CPU clock of `clock_hz`.
    pub fn new(clock_hz: u64, link: Box<dyn SerialLink>) -> Self {
        let mut acia = Self {
            clock_hz,
            link,
            command: 0,
            control: 0,
            data: 0,
            receiver_full: false,
            overrun: false,
            irq_flag: false,
            settings: line_settings(0),
            frame_cycles: 0,
            tx_remaining: 0,
            receiving: None,
            poll_wait: 0,
            warnings: Vec::new(),
        };
        acia.update_settings(false);
        acia
    }

    /// The registers as the debugger shows them.
    pub fn registers(&self) -> AciaRegisters {
        AciaRegisters {
            status: self.status(),
            command: self.command,
            control: self.control,
            data: self.data,
        }
    }

    /// The line settings currently programmed.
    pub fn settings(&self) -> LineSettings {
        self.settings
    }

    /// CPU cycles of one frame with the current settings.
    pub fn frame_cycles(&self) -> u64 {
        self.frame_cycles
    }

    /// Whether the transmitter is still sending a byte.
    pub fn transmitting(&self) -> bool {
        self.tx_remaining > 0
    }

    /// What the ACIA is connected to.
    pub fn link(&self) -> &dyn SerialLink {
        self.link.as_ref()
    }

    /// The status register value (without clearing anything).
    fn status(&self) -> u8 {
        let mut value = status::TDRE;
        if self.irq_flag {
            value |= status::IRQ;
        }
        if self.receiver_full {
            value |= status::RDRF;
        }
        if self.overrun {
            value |= status::OVERRUN;
        }
        value
    }

    fn dtr(&self) -> bool {
        self.command & COMMAND_DTR != 0
    }

    /// Recomputes the line settings; tells the link when `notify` is set
    /// and the settings changed.
    fn update_settings(&mut self, notify: bool) {
        let settings = line_settings(self.control);
        let changed = settings != self.settings;
        self.settings = settings;
        self.frame_cycles = settings
            .baud
            .cycles_for_half_bits(settings.frame_half_bits(), self.clock_hz)
            .max(1);
        if notify
            && changed
            && let Some(message) = self.link.configure(settings)
        {
            self.warnings.push(DeviceWarning {
                kind: DeviceWarningKind::AciaUnsupportedSettings,
                message,
            });
        }
    }

    /// A received byte is complete.
    fn byte_received(&mut self, byte: u8) {
        let byte = byte & self.settings.data_mask();
        if self.receiver_full {
            self.overrun = true;
        } else {
            self.data = byte;
            self.receiver_full = true;
        }
        if self.command & COMMAND_RX_IRQ_DISABLED == 0 {
            self.irq_flag = true;
        }
        if self.command & COMMAND_ECHO != 0 && self.command & COMMAND_TX_CONTROL == 0 {
            self.link.send(byte);
        }
    }

    /// Advances the receiver by `cycles`.
    fn tick_receiver(&mut self, cycles: u64) {
        let mut left = cycles;
        loop {
            if let Some((byte, remaining)) = self.receiving {
                if remaining > left {
                    self.receiving = Some((byte, remaining - left));
                    return;
                }
                left -= remaining;
                self.receiving = None;
                self.byte_received(byte);
            }
            if !self.dtr() {
                return;
            }
            if self.poll_wait > left {
                self.poll_wait -= left;
                return;
            }
            left -= self.poll_wait;
            self.poll_wait = 0;
            match self.link.receive() {
                Some(byte) => self.receiving = Some((byte, self.frame_cycles)),
                None => {
                    // Ask again a quarter frame later.
                    self.poll_wait = (self.frame_cycles / 4).max(1);
                    if self.poll_wait > left {
                        self.poll_wait -= left;
                        return;
                    }
                    left -= self.poll_wait;
                    self.poll_wait = 0;
                }
            }
        }
    }
}

impl Device for Acia {
    fn name(&self) -> &str {
        "6551 ACIA"
    }

    fn register_count(&self) -> u16 {
        4
    }

    fn read(&mut self, register: u16) -> u8 {
        let value = self.peek(register);
        match register {
            reg::DATA => {
                self.receiver_full = false;
                self.overrun = false;
            }
            reg::STATUS => self.irq_flag = false,
            _ => {}
        }
        value
    }

    fn peek(&self, register: u16) -> u8 {
        match register {
            reg::DATA => self.data,
            reg::STATUS => self.status(),
            reg::COMMAND => self.command,
            reg::CONTROL => self.control,
            _ => unreachable!("the ACIA has 4 registers"),
        }
    }

    fn write(&mut self, register: u16, value: u8) {
        match register {
            reg::DATA => {
                let enabled = matches!(self.command & COMMAND_TX_CONTROL, 0x04 | 0x08);
                if !enabled {
                    return;
                }
                if self.tx_remaining > 0 {
                    self.warnings.push(DeviceWarning {
                        kind: DeviceWarningKind::AciaTransmitOverrun,
                        message: format!(
                            "byte ${value:02X} written {} cycles before the previous \
                             byte was sent; the real W65C51N corrupts it",
                            self.tx_remaining
                        ),
                    });
                }
                self.link.send(value & self.settings.data_mask());
                self.tx_remaining = self.frame_cycles;
            }
            reg::STATUS => {
                // Programmed reset.
                self.command &= 0xE0;
                self.overrun = false;
                self.update_settings(true);
            }
            reg::COMMAND => {
                self.command = value;
                for message in command_problems(value) {
                    self.warnings.push(DeviceWarning {
                        kind: DeviceWarningKind::AciaCommandNotAllowed,
                        message,
                    });
                }
                self.update_settings(true);
            }
            reg::CONTROL => {
                self.control = value;
                self.update_settings(true);
            }
            _ => unreachable!("the ACIA has 4 registers"),
        }
    }

    fn tick(&mut self, cycles: u32) {
        let cycles = u64::from(cycles);
        self.tx_remaining = self.tx_remaining.saturating_sub(cycles);
        self.tick_receiver(cycles);
        if let Some(message) = self.link.take_error() {
            self.warnings.push(DeviceWarning {
                kind: DeviceWarningKind::SerialDeviceError,
                message,
            });
        }
    }

    fn irq(&self) -> bool {
        self.irq_flag && self.dtr()
    }

    fn pin_names(&self) -> &'static [&'static str] {
        &["IRQ"]
    }

    fn pin_levels(&self) -> u64 {
        u64::from(!self.irq())
    }

    fn output_pins(&self) -> u64 {
        1
    }

    fn reset(&mut self) {
        self.command = 0;
        self.control = 0;
        self.receiver_full = false;
        self.overrun = false;
        self.irq_flag = false;
        self.tx_remaining = 0;
        self.receiving = None;
        self.poll_wait = 0;
        self.update_settings(false);
    }

    fn take_warnings(&mut self) -> Vec<DeviceWarning> {
        std::mem::take(&mut self.warnings)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
