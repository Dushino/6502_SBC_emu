//! Events the bus reports for the debugger.

/// Kind of a bus event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusEventKind {
    /// Read from an address where nothing is connected (or from a
    /// write-only register).
    UnmappedRead,
    /// Write to an address where nothing is connected.
    UnmappedWrite,
    /// Write to ROM; the write has no effect.
    RomWrite,
}

/// Something noteworthy that happened on the bus, e.g. an access to an
/// unmapped address. The machine adds the program counter and cycle count
/// when it turns the event into a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusEvent {
    /// What happened.
    pub kind: BusEventKind,
    /// The address accessed.
    pub address: u16,
    /// The value read (as returned to the CPU) or written.
    pub value: u8,
}
