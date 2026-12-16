//! Host connections of the 6502 SBC emulator.
//!
//! This crate contains the parts that depend on the operating system, such
//! as serial ports. It implements interfaces defined in `sbc-core`, so the
//! emulation core stays independent of the platform.

pub mod serial;

pub use serial::{HostSerialPorts, PortLink, PortSettings};
