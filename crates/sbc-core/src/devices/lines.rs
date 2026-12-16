//! The control lines of the parallel interface chips (6520 PIA, 6522 VIA):
//! CA1, CA2, CB1, CB2.

/// The pins of ports A and B in the order of `Device::pin_names` of the
/// PIA, the VIA and the CIA: `PA0`-`PA7` are bits 0-7, `PB0`-`PB7` bits 8-15.
pub const PORT_PIN_NAMES: [&str; 16] = [
    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3", "PB4",
    "PB5", "PB6", "PB7",
];

/// The levels of ports A and B as bits 0-15 of `Device::pin_levels`.
pub fn port_pin_levels(port_a: u8, port_b: u8) -> u64 {
    u64::from(port_a) | u64::from(port_b) << 8
}

/// The pins of ports A and B and of the four lines after them (16-19) as
/// in `Device::input_pins` of the PIA, the VIA and the CIA.
pub const PORT_AND_LINE_PINS: u64 = 0xF_FFFF;

/// `levels` with bit `bit` set to `high`.
pub fn with_bit(levels: u8, bit: usize, high: bool) -> u8 {
    let mask = 1 << bit;
    if high { levels | mask } else { levels & !mask }
}

/// A control line of a VIA or a PIA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ControlLine {
    /// CA1: an input with an active edge.
    Ca1,
    /// CA2: an input or an output (handshake, strobe, manual).
    Ca2,
    /// CB1: an input like CA1 (on the VIA also the shift clock).
    Cb1,
    /// CB2: an input or an output like CA2 (on the VIA also the shift
    /// register data).
    Cb2,
}

impl ControlLine {
    /// All control lines, in the order of the data sheet.
    pub const ALL: [ControlLine; 4] = [
        ControlLine::Ca1,
        ControlLine::Ca2,
        ControlLine::Cb1,
        ControlLine::Cb2,
    ];

    /// Its name, e.g. `CA1`.
    pub fn name(self) -> &'static str {
        match self {
            ControlLine::Ca1 => "CA1",
            ControlLine::Ca2 => "CA2",
            ControlLine::Cb1 => "CB1",
            ControlLine::Cb2 => "CB2",
        }
    }
}

/// A control line as seen from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineState {
    /// The VIA drives it.
    pub output: bool,
    /// Its level.
    pub high: bool,
}
