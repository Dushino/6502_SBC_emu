//! Errors in the layout of the address space.

use std::fmt;

use crate::address::AddressRange;
use crate::devices::VgaArea;

/// Identifies an item added to a [`BusBuilder`](super::BusBuilder): items are
/// numbered from 0 in the order they were added. The configuration file uses
/// it to find the line an error belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub(crate) usize);

impl ItemId {
    /// Position of the item in the order of adding, starting at 0.
    pub fn index(self) -> usize {
        self.0
    }
}

/// An error in the layout of the address space, found when the bus is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    /// The item the error belongs to.
    pub item: ItemId,
    /// What is wrong.
    pub kind: MapErrorKind,
}

/// What is wrong with an item of the address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapErrorKind {
    /// The device reports a register count that is not a power of two.
    DeviceSize {
        /// Register count of the device.
        register_count: u16,
    },
    /// The start of a device range is not aligned to the device size.
    Misaligned {
        /// Start of the range.
        start: u16,
        /// Register count of the device.
        register_count: u16,
    },
    /// The range size is not an integer multiple of the device size.
    SizeNotMultiple {
        /// Size of the range.
        range_size: u32,
        /// Register count of the device.
        register_count: u16,
    },
    /// The ROM content does not fill the range exactly.
    RomSize {
        /// Size of the range.
        range_size: u32,
        /// Size of the ROM content.
        data_size: usize,
    },
    /// The item shares addresses with another item.
    Overlap {
        /// The other item.
        other: ItemId,
        /// Name of the other item, e.g. `"RAM"` or `"MBANK window"`.
        other_name: String,
        /// Addresses of the other item.
        other_range: AddressRange,
    },
    /// The bank mask is not of the form 2^n - 1.
    InvalidBankMask(u8),
    /// A second `MBANK` was added.
    SecondBankSwitch {
        /// The first `MBANK`.
        other: ItemId,
    },
    /// A `RAM BANK` area was added, but there is no `MBANK`.
    BankMirrorWithoutBankSwitch,
    /// A `RAM BANK` area names a bank that does not exist.
    BankOutOfRange {
        /// The bank named.
        bank: u8,
        /// Number of banks of the `MBANK`.
        bank_count: usize,
    },
    /// A VGA area was added a second time.
    SecondVgaArea {
        /// The area.
        area: VgaArea,
        /// The first item with this area.
        other: ItemId,
    },
    /// A `RAM BANK` area differs in size from the `MBANK` window.
    BankMirrorSize {
        /// Size of the `RAM BANK` range.
        range_size: u32,
        /// Size of the `MBANK` window.
        window_size: u32,
    },
    /// A `MIRROR` repeats addresses of its own range.
    MirrorOfItself,
    /// A `MIRROR` repeats addresses of another `MIRROR`.
    MirrorOfMirror {
        /// The other mirror.
        other: ItemId,
        /// Its addresses.
        other_range: AddressRange,
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            MapErrorKind::DeviceSize { register_count } => write!(
                f,
                "device register count {register_count} is not a power of two"
            ),
            MapErrorKind::Misaligned {
                start,
                register_count,
            } => write!(
                f,
                "start address ${start:04X} is not aligned to the device size ${register_count:04X}"
            ),
            MapErrorKind::SizeNotMultiple {
                range_size,
                register_count,
            } => write!(
                f,
                "range size ${range_size:04X} is not a multiple of the device size ${register_count:04X}"
            ),
            MapErrorKind::RomSize {
                range_size,
                data_size,
            } => write!(
                f,
                "ROM content has ${data_size:04X} bytes, but the range has ${range_size:04X} bytes"
            ),
            MapErrorKind::Overlap {
                other_name,
                other_range,
                ..
            } => write!(f, "overlaps {other_name} {other_range}"),
            MapErrorKind::InvalidBankMask(mask) => write!(
                f,
                "bank mask ${mask:02X} is not of the form 2^n-1 ($00, $01, $03, $07, ..., $FF)"
            ),
            MapErrorKind::SecondBankSwitch { .. } => write!(f, "only one MBANK is allowed"),
            MapErrorKind::SecondVgaArea { area, .. } => {
                write!(f, "only one {} is allowed", area.name())
            }
            MapErrorKind::BankMirrorWithoutBankSwitch => {
                write!(f, "RAM BANK needs an MBANK in the configuration")
            }
            MapErrorKind::BankOutOfRange { bank, bank_count } => write!(
                f,
                "bank {bank} does not exist; MBANK has {bank_count} banks (0-{})",
                bank_count - 1
            ),
            MapErrorKind::BankMirrorSize {
                range_size,
                window_size,
            } => write!(
                f,
                "range size ${range_size:04X} differs from the MBANK window size ${window_size:04X}"
            ),
            MapErrorKind::MirrorOfItself => {
                write!(f, "the mirrored addresses lie in the range of the MIRROR")
            }
            MapErrorKind::MirrorOfMirror { other_range, .. } => write!(
                f,
                "the mirrored addresses lie in the MIRROR {other_range}; mirror the item itself"
            ),
        }
    }
}

impl std::error::Error for MapError {}
