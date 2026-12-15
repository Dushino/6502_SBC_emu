//! Host connections of the 6502 SBC emulator.
//!
//! This crate contains the parts that depend on the operating system, such
//! as serial ports. It implements interfaces defined in `sbc-core`, so the
//! emulation core stays independent of the platform.

/// Version of the emulation core this crate is built against.
pub fn core_version() -> &'static str {
    sbc_core::VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_same_version_as_the_core() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }
}
