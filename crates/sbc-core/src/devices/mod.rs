//! Peripheral chips (specification, section 7). Each implements
//! [`Device`](crate::bus::Device) and contains only the logic of the chip:
//! no user interface and no operating system.

pub mod via;

pub use via::Via;
