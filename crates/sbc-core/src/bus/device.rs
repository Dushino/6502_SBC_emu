//! The interface of peripheral chips connected to the bus.

use std::any::Any;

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

    /// Hardware reset, as by the RES line of the computer.
    fn reset(&mut self) {}

    /// The device as [`Any`], to reach the concrete chip (e.g. for its
    /// window): `device.as_any().downcast_ref::<Via>()`.
    fn as_any(&self) -> &dyn Any;

    /// The device as mutable [`Any`].
    fn as_any_mut(&mut self) -> &mut dyn Any;
}
