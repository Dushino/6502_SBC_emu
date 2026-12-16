//! The simple ports (specification, sections 7.7 and 7.8): `PORT_IN`, eight
//! input bits set from outside (the switches and push-buttons of its
//! window), and `PORT_OUT`, an 8-bit output latch (the LEDs of its window).
//! Both have one register, repeated over their address range. RES changes
//! neither: the switches are outside the computer, and the output latch has
//! no reset input.

use std::any::Any;

use crate::bus::Device;

/// The pins the debugger can watch (`Device::pin_names`): `D0`-`D7`.
pub const PIN_NAMES: [&str; 8] = ["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"];

/// Value of a read that finds nothing (as at an unmapped address).
const NOTHING: u8 = 0xFF;

/// `PORT_IN`: a read returns the eight input bits; a write is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortIn {
    value: u8,
}

impl PortIn {
    /// The port with all bits 0 (all switches off).
    pub fn new() -> Self {
        Self::default()
    }

    /// The input bits.
    pub fn value(&self) -> u8 {
        self.value
    }

    /// Sets the input bits from outside.
    pub fn set_value(&mut self, value: u8) {
        self.value = value;
    }
}

impl Device for PortIn {
    fn pin_names(&self) -> &'static [&'static str] {
        &PIN_NAMES
    }

    fn pin_levels(&self) -> u64 {
        u64::from(self.value)
    }

    fn input_pins(&self) -> u64 {
        0xFF
    }

    fn drive_pin(&mut self, pin: usize, high: bool) -> bool {
        if pin >= 8 {
            return false;
        }
        self.value = super::lines::with_bit(self.value, pin, high);
        true
    }

    fn name(&self) -> &str {
        "PORT_IN"
    }

    fn register_count(&self) -> u16 {
        1
    }

    fn read(&mut self, _register: u16) -> u8 {
        self.value
    }

    fn peek(&self, _register: u16) -> u8 {
        self.value
    }

    fn write(&mut self, _register: u16, _value: u8) {}

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// `PORT_OUT`: a write latches the eight output bits; the port cannot be
/// read (a read behaves like one of an unmapped address).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortOut {
    value: u8,
}

impl PortOut {
    /// The port with all bits 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// The output bits.
    pub fn value(&self) -> u8 {
        self.value
    }
}

impl Device for PortOut {
    fn pin_names(&self) -> &'static [&'static str] {
        &PIN_NAMES
    }

    fn pin_levels(&self) -> u64 {
        u64::from(self.value)
    }

    fn output_pins(&self) -> u64 {
        0xFF
    }

    fn name(&self) -> &str {
        "PORT_OUT"
    }

    fn register_count(&self) -> u16 {
        1
    }

    fn readable(&self, _register: u16) -> bool {
        false
    }

    fn read(&mut self, _register: u16) -> u8 {
        NOTHING
    }

    fn peek(&self, _register: u16) -> u8 {
        NOTHING
    }

    fn write(&mut self, _register: u16, value: u8) {
        self.value = value;
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_port_reads_its_bits_and_ignores_writes() {
        let mut port = PortIn::new();
        assert_eq!(port.read(0), 0x00, "all switches off");
        port.set_value(0x5A);
        assert_eq!(
            (port.read(0), port.peek(0), port.value()),
            (0x5A, 0x5A, 0x5A)
        );
        port.write(0, 0xFF);
        assert_eq!(port.read(0), 0x5A);
        port.reset();
        assert_eq!(port.read(0), 0x5A, "RES does not change the switches");
        assert!(port.readable(0));
    }

    #[test]
    fn the_output_port_latches_and_cannot_be_read() {
        let mut port = PortOut::new();
        assert_eq!(port.value(), 0x00);
        port.write(0, 0xA5);
        assert_eq!(port.value(), 0xA5);
        assert!(!port.readable(0));
        assert_eq!(port.peek(0), 0xFF);
        port.reset();
        assert_eq!(port.value(), 0xA5, "the latch has no reset");
    }

    #[test]
    fn the_pins_are_the_bits() {
        let mut input = PortIn::new();
        input.set_value(0x81);
        assert_eq!(input.pin_names(), PIN_NAMES);
        assert_eq!(PIN_NAMES[0], "D0");
        assert_eq!(input.pin_levels(), 0x81);
        let mut output = PortOut::new();
        output.write(0, 0x42);
        assert_eq!(output.pin_names(), PIN_NAMES);
        assert_eq!(output.pin_levels(), 0x42);
    }

    #[test]
    fn the_input_port_is_driven_and_the_output_port_drives() {
        let mut input = PortIn::new();
        assert_eq!((input.input_pins(), input.output_pins()), (0xFF, 0));
        assert!(input.drive_pin(7, true) && input.drive_pin(0, true));
        assert_eq!(input.value(), 0x81);
        assert!(input.drive_pin(0, false));
        assert_eq!(input.value(), 0x80);
        assert!(!input.drive_pin(8, true));
        let mut output = PortOut::new();
        assert_eq!((output.input_pins(), output.output_pins()), (0, 0xFF));
        assert!(!output.drive_pin(0, true));
    }
}
