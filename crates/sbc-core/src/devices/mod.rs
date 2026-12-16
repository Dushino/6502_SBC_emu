//! Peripheral chips (specification, section 7). Each chip with registers
//! implements [`Device`](crate::bus::Device) and contains only the logic of
//! the chip: no user interface and no operating system. The VGA4 adapter
//! ([`vga`]) has no registers: it only listens to writes into its areas.

pub mod acia;
pub mod cia;
pub mod lines;
pub mod pia;
pub mod port;
pub mod riot6530;
pub mod vga;
pub mod via;

pub use acia::Acia;
pub use cia::Cia;
pub use lines::{ControlLine, LineState};
pub use pia::Pia;
pub use port::{PortIn, PortOut};
pub use riot6530::Riot6530;
pub use vga::{Vga, VgaArea};
pub use via::Via;
