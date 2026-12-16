//! The machine configuration file and building the machine from it
//! (specification, sections 3, 4 and 12).
//!
//! [`parse_config`] turns the text of a configuration file into a
//! [`Config`]. [`power_on`] reads the configuration file and every file it
//! names, builds the bus and the machine and loads programs and labels; it
//! is also the power cycle.

mod build;
mod parse;

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};

pub use build::{CommandLineLoad, LoadedProgram, MachineSetup, StartupOptions, power_on, summary};
pub use parse::{parse_config, parse_frequency};

use crate::address::AddressRange;
use crate::cpu::CpuKind;
use crate::devices::VgaArea;

/// Default of `VGA_SCALE`.
pub const DEFAULT_VGA_SCALE: u32 = 2;
/// Largest `VGA_SCALE`.
pub const MAX_VGA_SCALE: u32 = 8;
/// CPU clock assumed for the timing of peripherals (e.g. ACIA bit times)
/// when the configuration has no `CLOCK`.
pub const NOMINAL_CLOCK_HZ: u64 = 1_000_000;

/// Where an error was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// The configuration file; `line` is `None` for the file as a whole.
    Config {
        /// The configuration file.
        file: PathBuf,
        /// Line number, starting at 1.
        line: Option<usize>,
    },
    /// An argument of the command line, as typed.
    CommandLine {
        /// The argument, e.g. `--load prog.com:2`.
        argument: String,
    },
}

/// An error in the configuration, the command line or a file they name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// Where the error was found.
    pub origin: Origin,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.origin {
            Origin::Config {
                file,
                line: Some(line),
            } => write!(f, "{}:{line}: {}", file.display(), self.message),
            Origin::Config { file, line: None } => {
                write!(f, "{}: {}", file.display(), self.message)
            }
            Origin::CommandLine { argument } => {
                write!(f, "command line `{argument}`: {}", self.message)
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// A file named in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPath {
    /// The path as written in the configuration, for messages.
    pub written: String,
    /// The path to open: relative paths are taken from the directory of
    /// the configuration file.
    pub resolved: PathBuf,
}

/// A value with the line of the configuration file it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located<T> {
    /// Line number, starting at 1.
    pub line: usize,
    /// The value.
    pub value: T,
}

/// A peripheral chip of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceKind {
    /// 6520 PIA.
    Pia,
    /// 6522 VIA.
    Via,
    /// 6526 CIA.
    Cia,
    /// 6551 ACIA (W65C51N).
    Acia {
        /// The serial device; `None` connects the terminal window.
        device: Option<ConfigPath>,
        /// A fixed speed of the serial device (`BAUD <n>`).
        baud: Option<u32>,
    },
    /// `PORT_IN`: 8 input bits.
    PortIn,
    /// `PORT_OUT`: 8 output bits.
    PortOut,
}

impl DeviceKind {
    /// Name of the chip for people.
    pub fn name(&self) -> &'static str {
        match self {
            DeviceKind::Pia => "6520 PIA",
            DeviceKind::Via => "6522 VIA",
            DeviceKind::Cia => "6526 CIA",
            DeviceKind::Acia { .. } => "6551 ACIA",
            DeviceKind::PortIn => "PORT_IN",
            DeviceKind::PortOut => "PORT_OUT",
        }
    }
}

/// An address-mapped item of the configuration (specification, 4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapItem {
    /// `RAM`
    Ram {
        /// Addresses.
        range: AddressRange,
    },
    /// `RAM BANK <n>`
    RamBank {
        /// Addresses.
        range: AddressRange,
        /// The bank shown.
        bank: u8,
    },
    /// `ROM <file> [OFFSET <n>]`
    Rom {
        /// Addresses.
        range: AddressRange,
        /// The image file.
        file: ConfigPath,
        /// First byte of the file used.
        offset: usize,
    },
    /// A peripheral chip, e.g. `VIA`.
    Device {
        /// Addresses (the registers repeat over them).
        range: AddressRange,
        /// Which chip.
        kind: DeviceKind,
    },
    /// An area of the VGA adapter, e.g. `VGA_TEXT`, or `VGA_FONT [<file>]`.
    Vga {
        /// Addresses (the area repeats over them).
        range: AddressRange,
        /// Which area.
        area: VgaArea,
        /// The font file of `VGA_FONT`; always `None` for the other areas.
        font: Option<ConfigPath>,
    },
    /// `MBANK <mask> <from> - <to>`
    BankSwitch {
        /// Addresses of the register.
        register: AddressRange,
        /// Bank number mask.
        mask: u8,
        /// The banked window.
        window: AddressRange,
    },
}

impl MapItem {
    /// Addresses of the item (for `MBANK` its register).
    pub fn range(&self) -> AddressRange {
        match self {
            MapItem::Ram { range }
            | MapItem::RamBank { range, .. }
            | MapItem::Rom { range, .. }
            | MapItem::Device { range, .. }
            | MapItem::Vga { range, .. } => *range,
            MapItem::BankSwitch { register, .. } => *register,
        }
    }
}

/// A `LOAD` item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadItem {
    /// The Atari `.com` file.
    pub file: ConfigPath,
    /// The RAM bank; required when the machine has `MBANK`.
    pub bank: Option<u8>,
}

/// A parsed configuration file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The configuration file.
    pub file: PathBuf,
    /// `CPU`
    pub cpu: CpuKind,
    /// `CLOCK` in hertz; `None` means maximum speed.
    pub clock_hz: Option<u64>,
    /// `VGA_SCALE`
    pub vga_scale: u32,
    /// `LABELS` files, in order.
    pub labels: Vec<Located<ConfigPath>>,
    /// `LOAD` items, in order.
    pub loads: Vec<Located<LoadItem>>,
    /// Address-mapped items, in order.
    pub items: Vec<Located<MapItem>>,
    /// `STIMULI`: the stimuli file the pattern generator starts at
    /// power-on.
    pub stimuli: Option<Located<ConfigPath>>,
}

/// Reads files for [`power_on`]. The emulator reads from disk
/// ([`DiskFiles`]); tests provide files from memory.
pub trait FileSource {
    /// Reads the whole file.
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>>;
}

/// Reads files from disk.
pub struct DiskFiles;

impl FileSource for DiskFiles {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }
}
