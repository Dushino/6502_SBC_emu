//! The interface of peripheral chips connected to the bus.

use std::any::Any;
use std::fmt;

/// Kinds of warnings a device reports (specification, section 9.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceWarningKind {
    /// The ACIA got the next byte while still transmitting one.
    AciaTransmitOverrun,
    /// The program selected line settings the serial device does not
    /// support (an unusual baud rate, mark or space parity, 1.5 stop bits).
    AciaUnsupportedSettings,
    /// The serial device failed, e.g. the USB adapter was unplugged.
    SerialDeviceError,
    /// The program wrote a command the W65C51N does not allow (the
    /// transmitter interrupt, echo with the transmitter controls, parity).
    AciaCommandNotAllowed,
}

/// A warning reported by a device, e.g. a transmit overrun of the ACIA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceWarning {
    /// What happened, for the stop settings of the debugger.
    pub kind: DeviceWarningKind,
    /// Description for people.
    pub message: String,
}

impl fmt::Display for DeviceWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A peripheral chip connected to the bus, e.g. a 6522 VIA.
///
/// The bus calls the device with the register number, already reduced to
/// the device's register count: a device with 16 registers mapped to
/// `$8000-$80FF` sees `$8003` and `$8013` both as register 3.
pub trait Device {
    /// Name of the chip for messages and windows, e.g. `"6522 VIA"`.
    fn name(&self) -> &str;

    /// Number of registers; must be a power of two.
    fn register_count(&self) -> u16;

    /// Whether the CPU can read `register`. Reading one that cannot (e.g.
    /// a write-only output port) behaves like reading an unmapped address:
    /// `$FF` and a warning; [`Device::read`] is not called.
    fn readable(&self, _register: u16) -> bool {
        true
    }

    /// Reads a register as the CPU does. May have side effects, such as
    /// clearing a status flag.
    fn read(&mut self, register: u16) -> u8;

    /// Reads a register without any side effect, for the debugger.
    fn peek(&self, register: u16) -> u8;

    /// Writes a register.
    fn write(&mut self, register: u16, value: u8);

    /// Advances the device by the given number of CPU cycles.
    fn tick(&mut self, _cycles: u32) {}

    /// Whether the device requests an interrupt (its IRQ output is active).
    fn irq(&self) -> bool {
        false
    }

    /// Whether the device pulls the NMI input of the CPU low (e.g. the
    /// interrupt output of a 6530 wired to NMI). The CPU reacts to the
    /// change to active.
    fn nmi(&self) -> bool {
        false
    }

    /// The pins the debugger can watch, in a fixed order, e.g. `PA0` or
    /// `IRQ`; bit n of [`Device::pin_levels`] is pin n (at most 64).
    fn pin_names(&self) -> &'static [&'static str] {
        &[]
    }

    /// The levels of the pins of [`Device::pin_names`]: bit n is pin n,
    /// 1 when it is high. An `IRQ` pin is active low as on the chip: 0
    /// while the device requests an interrupt.
    fn pin_levels(&self) -> u64 {
        0
    }

    /// The pins of [`Device::pin_names`] that can be driven from outside
    /// (inputs, also those the program can switch to outputs): bit n is
    /// pin n. Pins that are always outputs (`IRQ`, `PORT_OUT`) are not.
    fn input_pins(&self) -> u64 {
        0
    }

    /// The pins the device drives itself now (outputs, by its registers or
    /// always): bit n is pin n.
    fn output_pins(&self) -> u64 {
        0
    }

    /// Sets the level driven from outside on pin `pin` of
    /// [`Device::input_pins`], as a switch or another chip would. While the
    /// device drives the pin itself, the level waits until the pin is an
    /// input again. Returns false (and changes nothing) for a pin that
    /// cannot be driven.
    fn drive_pin(&mut self, _pin: usize, _high: bool) -> bool {
        false
    }

    /// Hardware reset, as by the RES line of the computer.
    fn reset(&mut self) {}

    /// Returns and clears the warnings since the last call.
    fn take_warnings(&mut self) -> Vec<DeviceWarning> {
        Vec::new()
    }

    /// The device as [`Any`], to reach the concrete chip (e.g. for its
    /// window): `device.as_any().downcast_ref::<Via>()`.
    fn as_any(&self) -> &dyn Any;

    /// The device as mutable [`Any`].
    fn as_any_mut(&mut self) -> &mut dyn Any;
}
