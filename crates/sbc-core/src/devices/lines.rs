//! The control lines of the parallel interface chips (6520 PIA, 6522 VIA):
//! CA1, CA2, CB1, CB2.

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
