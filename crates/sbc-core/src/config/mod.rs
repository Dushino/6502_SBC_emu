//! The machine configuration file and building the machine from it
//! (specification, sections 3, 4 and 12).
//!
//! [`parse_config`] turns the text of a configuration file into a
//! [`Config`]. [`power_on`] reads the configuration file and every file it
//! names, builds the bus and the machine and loads programs and labels; it
//! is also the power cycle.

mod build;
mod display7;
pub mod document;
mod keypad;
mod parse;
mod words;

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};

pub use build::{
    CommandLineLoad, LoadedDebugInfo, LoadedProgram, MachineSetup, StartupOptions, Symbols,
    line_starts, line_stops, power_on, summary,
};
pub use parse::{ParsedItem, parse_config, parse_frequency, parse_item};

use crate::address::AddressRange;
use crate::cpu::CpuKind;
use crate::devices::VgaArea;
use crate::devices::riot6530::InterruptLine;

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

/// A part of a 6530 RRIOT (`RIOT6530 <chip> ROM|RAM|IO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiotPart {
    /// `ROM <file> [OFFSET <n>]`: the 1 KB mask ROM.
    Rom {
        /// The image file.
        file: ConfigPath,
        /// First byte of the file used.
        offset: usize,
    },
    /// `RAM`: the 64 bytes of RAM.
    Ram,
    /// `IO [CS PB5|PB6 …] [IRQ|NMI]`: the ports and the timer.
    Io {
        /// The pins of port B used as chip selects (bits 5 and 6).
        chip_selects: u8,
        /// Where PB7, the interrupt output, is wired to.
        line: Option<InterruptLine>,
    },
}

impl RiotPart {
    /// Its name in the configuration: `ROM`, `RAM` or `IO`.
    pub fn name(&self) -> &'static str {
        match self {
            RiotPart::Rom { .. } => "ROM",
            RiotPart::Ram => "RAM",
            RiotPart::Io { .. } => "IO",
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
    /// `RIOT6530 <chip> ROM|RAM|IO …`: a part of a 6530.
    Riot6530 {
        /// Addresses (the part repeats over them).
        range: AddressRange,
        /// The name of the chip, binding its parts.
        chip: String,
        /// Which part.
        part: RiotPart,
    },
    /// `MIRROR <from> - <to>`: the range repeats the addresses of
    /// `target` (address lines not decoded).
    Mirror {
        /// Addresses.
        range: AddressRange,
        /// The addresses repeated.
        target: AddressRange,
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
            | MapItem::Vga { range, .. }
            | MapItem::Riot6530 { range, .. }
            | MapItem::Mirror { range, .. } => *range,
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

/// Pins of a device named in the configuration: an address of the device
/// and the pin names as the device names them (`PB0`, `CA2`, `D3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinList {
    /// An address in the range of the device.
    pub address: u16,
    /// The pins, in the order written (ranges such as `PB0-PB3` expanded).
    pub pins: Vec<String>,
}

/// How lines (the rows of a keypad, the digits of a display) are
/// selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineSelect {
    /// One pin per line; a line is selected while its pin is at this level
    /// (`true`: high).
    Pins {
        /// The pins, line 0 first.
        pins: PinList,
        /// The active level.
        high: bool,
    },
    /// The pins form a binary number (bit 0 first) into a decoder; line l
    /// is selected while the number is `first + l` (`first - l` with
    /// `down`).
    Decoder {
        /// The pins, bit 0 first.
        pins: PinList,
        /// The decoder output of line 0.
        first: u32,
        /// The outputs go down from `first` (`DECODER 7-0`).
        down: bool,
    },
}

/// A key of a keypad: its label and, optionally, the key of the computer
/// that presses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyLabel {
    /// The label, e.g. `GO`.
    pub label: String,
    /// The key of the computer, e.g. `Enter`.
    pub key: Option<String>,
}

/// What an extra key of a keypad is wired to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyLine {
    /// The RES line.
    Reset,
    /// The NMI line.
    Nmi,
    /// The IRQ line (held while the key is held).
    Irq,
}

/// A key outside the matrix of a keypad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraKey {
    /// The label and the key of the computer.
    pub key: KeyLabel,
    /// What it is wired to.
    pub line: KeyLine,
}

/// A `KEYPAD` item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeypadConfig {
    /// Rows of the matrix.
    pub rows: usize,
    /// Columns of the matrix.
    pub columns: usize,
    /// How the rows are selected.
    pub row_select: LineSelect,
    /// The column pins, column 0 first.
    pub column_pins: PinList,
    /// The level of a column while a key of an active row is pressed
    /// (`true`: high); otherwise the opposite.
    pub column_high: bool,
    /// The keys, row by row (`None`: no key there).
    pub keys: Vec<Vec<Option<KeyLabel>>>,
    /// The lines of the window, by label; `None`: the matrix.
    pub layout: Option<Vec<Vec<String>>>,
    /// Keys outside the matrix.
    pub extras: Vec<ExtraKey>,
    /// A matrix without diodes: phantom keys.
    pub ghosting: bool,
    /// Contact bounce after a press and a release, in microseconds
    /// (`BOUNCE` is written in milliseconds).
    pub bounce_us: Option<u32>,
}

/// The colour of the LEDs of a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayColor {
    /// Red (the default).
    #[default]
    Red,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
    /// Blue.
    Blue,
}

/// A `DISPLAY7` item: a seven-segment LED display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display7Config {
    /// The number of digits, 1 to 16.
    pub digits: usize,
    /// The segment pins: a, b, c, d, e, f, g and maybe dp.
    pub segments: PinList,
    /// The level of a pin while its segment is lit (`true`: high).
    pub segment_high: bool,
    /// How the digits are selected; `None`: one digit, always selected.
    pub digit_select: Option<LineSelect>,
    /// The sizes of the groups of digits, left to right (empty: one group).
    pub groups: Vec<usize>,
    /// The colour of the LEDs.
    pub color: DisplayColor,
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
    /// `DEBUGINFO` files (debug files of ld65), in order.
    pub debug_infos: Vec<Located<ConfigPath>>,
    /// `LOAD` items, in order.
    pub loads: Vec<Located<LoadItem>>,
    /// Address-mapped items, in order.
    pub items: Vec<Located<MapItem>>,
    /// `STIMULI`: the stimuli file the pattern generator starts at
    /// power-on.
    pub stimuli: Option<Located<ConfigPath>>,
    /// `KEYPAD` items, in order.
    pub keypads: Vec<Located<KeypadConfig>>,
    /// `DISPLAY7` items, in order.
    pub displays: Vec<Located<Display7Config>>,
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
