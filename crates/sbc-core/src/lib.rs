//! Emulation core of the 6502 SBC emulator.
//!
//! This crate contains all emulation logic: CPU, bus and memory map,
//! peripheral chips, configuration, file formats and the debugger core.
//! It does not depend on the user interface or on the operating system,
//! so everything in it can be tested without a window or hardware.

#![forbid(unsafe_code)]

pub mod address;
pub mod bus;
pub mod config;
pub mod cpu;
pub mod debugger;
pub mod devices;
pub mod display7;
pub mod formats;
pub mod generator;
pub mod keypad;
pub mod machine;
pub mod serial;
pub mod wiring;

#[cfg(test)]
mod test_support;

/// Version of the emulator, taken from the workspace `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_semantic() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "version must have three parts: {VERSION}");
        for part in parts {
            assert!(part.parse::<u32>().is_ok(), "not a number: {part}");
        }
    }
}
