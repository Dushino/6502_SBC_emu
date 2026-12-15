//! 64 KiB of plain RAM, for tests and tools.

use super::CpuBus;

/// 64 KiB of RAM covering the whole address space, with no peripherals.
/// Used by the CPU tests, which assume memory without side effects.
pub struct FlatMemory {
    bytes: Box<[u8; 0x10000]>,
}

impl FlatMemory {
    /// Memory filled with `$00`.
    pub fn new() -> Self {
        Self {
            bytes: Box::new([0; 0x10000]),
        }
    }

    /// Copies `data` to memory starting at `address`, wrapping at `$FFFF`.
    pub fn load(&mut self, address: u16, data: &[u8]) {
        let mut at = address;
        for &byte in data {
            self.bytes[usize::from(at)] = byte;
            at = at.wrapping_add(1);
        }
    }

    /// Reads a byte without the [`CpuBus`] trait.
    pub fn get(&self, address: u16) -> u8 {
        self.bytes[usize::from(address)]
    }

    /// Writes a byte without the [`CpuBus`] trait.
    pub fn set(&mut self, address: u16, value: u8) {
        self.bytes[usize::from(address)] = value;
    }
}

impl Default for FlatMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuBus for FlatMemory {
    fn read(&mut self, address: u16) -> u8 {
        self.get(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.set(address, value);
    }
}
