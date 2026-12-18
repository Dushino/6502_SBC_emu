//! Building the machine from the configuration and the command line.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::bus::{BusBuilder, Device};
use crate::cpu::{CpuKind, vectors};
use crate::debugger::{LineStarts, Resolve};
use crate::devices::{Acia, Cia, Pia, PortIn, PortOut, Riot6530, Via};
use crate::display7::{self, Display7};
use crate::formats::{
    DebugInfo, Labels, parse_com, parse_debug_info, parse_font, parse_labels, rom_content,
};
use crate::generator::Generator;
use crate::keypad::{self, Keypad};
use crate::machine::Machine;
use crate::serial::{SerialPorts, TerminalLink};

use super::{
    Config, ConfigError, DeviceKind, FileSource, MapItem, NOMINAL_CLOCK_HZ, Origin, RiotPart,
    parse_config,
};

/// The size of the mask ROM of a 6530.
const RIOT_ROM_SIZE: usize = 0x400;
/// The size of the RAM of a 6530.
const RIOT_RAM_SIZE: u16 = 0x40;

/// Creates the chip of a configuration item in its power-on state, in a
/// machine with the CPU clock `clock_hz`; serial devices are opened through
/// `serial`.
fn create_device(
    kind: &DeviceKind,
    clock_hz: u64,
    serial: &dyn SerialPorts,
) -> Result<Box<dyn Device>, String> {
    Ok(match kind {
        DeviceKind::Pia => Box::new(Pia::new()),
        DeviceKind::Via => Box::new(Via::new()),
        DeviceKind::Cia => Box::new(Cia::new(clock_hz)),
        DeviceKind::PortIn => Box::new(PortIn::new()),
        DeviceKind::PortOut => Box::new(PortOut::new()),
        DeviceKind::Acia { device: None, .. } => {
            let (link, _buffer) = TerminalLink::new();
            Box::new(Acia::new(clock_hz, Box::new(link)))
        }
        DeviceKind::Acia {
            device: Some(path),
            baud,
        } => {
            let link = serial
                .open(&path.resolved, *baud)
                .map_err(|message| format!("serial device `{}`: {message}", path.written))?;
            Box::new(Acia::new(clock_hz, link))
        }
    })
}

/// A `--load` argument of the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLineLoad {
    /// The Atari `.com` file.
    pub file: PathBuf,
    /// The RAM bank.
    pub bank: Option<u8>,
    /// The argument as typed, for messages, e.g. `--load prog.com:2`.
    pub argument: String,
}

/// Everything the emulator is started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupOptions {
    /// The configuration file.
    pub config: PathBuf,
    /// `--load` arguments, in order.
    pub loads: Vec<CommandLineLoad>,
    /// `--labels` files, in order.
    pub labels: Vec<PathBuf>,
    /// `--dbg` files (debug files of ld65), in order.
    pub debug_infos: Vec<PathBuf>,
}

impl StartupOptions {
    /// The configuration file `config` alone, without anything of the
    /// command line.
    pub fn new(config: impl Into<PathBuf>) -> Self {
        Self {
            config: config.into(),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        }
    }
}

/// The labels and the debug files of a machine: the addresses of labels and
/// source lines for breakpoints.
#[derive(Debug, Clone, Copy)]
pub struct Symbols<'a> {
    /// The labels of the label files and the debug files.
    pub labels: &'a Labels,
    /// The debug files.
    pub debug_infos: &'a [LoadedDebugInfo],
}

impl Resolve for Symbols<'_> {
    fn label(&self, name: &str) -> Option<u16> {
        self.labels.address_of(name)
    }

    fn line(&self, file: &str, line: u32) -> Vec<u16> {
        let mut starts: Vec<u16> = self
            .debug_infos
            .iter()
            .filter_map(|debug| {
                let index = debug.info.file_named(file)?;
                Some(debug.info.starts_of(index, line))
            })
            .flatten()
            .collect();
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    fn line_with_code(&self, file: &str, line: u32) -> Option<(String, u32)> {
        self.debug_infos.iter().find_map(|debug| {
            let index = debug.info.file_named(file)?;
            let line = debug.info.line_with_code(index, line)?;
            Some((debug.info.files[index].name.clone(), line))
        })
    }
}

/// Where the source lines of `debug_infos` start, for stepping by lines.
pub fn line_starts(debug_infos: &[LoadedDebugInfo]) -> LineStarts {
    LineStarts::new(debug_infos.iter().flat_map(|debug| debug.info.all_starts()))
}

/// Where stepping by the lines of `debug_infos` stops (plan step 50): the
/// start of every place of the code of a line, and every address that no
/// line covers, so that code without a source is stepped by instructions
/// instead of being run through.
pub fn line_stops(debug_infos: &[LoadedDebugInfo]) -> LineStarts {
    let mut covered = vec![false; 0x1_0000];
    for debug in debug_infos {
        for line in &debug.info.lines {
            for range in &line.ranges {
                for address in range.start()..=range.end() {
                    covered[usize::from(address)] = true;
                }
            }
        }
    }
    let uncovered = (0..=u16::MAX).filter(|&address| !covered[usize::from(address)]);
    LineStarts::new(
        debug_infos
            .iter()
            .flat_map(|debug| debug.info.all_starts())
            .chain(uncovered),
    )
}

impl MachineSetup {
    /// Its labels and debug files, for the addresses of labels and source
    /// lines.
    pub fn symbols(&self) -> Symbols<'_> {
        Symbols {
            labels: &self.labels,
            debug_infos: &self.debug_infos,
        }
    }
}

/// A debug file of ld65 read at power-on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedDebugInfo {
    /// The file, as written in the configuration or on the command line.
    pub written: String,
    /// The file to open (its source files are looked for next to it).
    pub path: PathBuf,
    /// What it tells.
    pub info: DebugInfo,
}

/// A program loaded at power-on, for the summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProgram {
    /// The file as written in the configuration or on the command line.
    pub file: String,
    /// The bank it went to.
    pub bank: Option<u8>,
    /// Number of segments.
    pub segments: usize,
    /// Number of bytes loaded.
    pub bytes: usize,
}

/// A machine ready to run, with what it was built from.
pub struct MachineSetup {
    /// The machine after the power-on reset.
    pub machine: Machine,
    /// The configuration.
    pub config: Config,
    /// Labels of all label files and debug files.
    pub labels: Labels,
    /// The debug files of ld65, the configuration first, then the command
    /// line.
    pub debug_infos: Vec<LoadedDebugInfo>,
    /// Programs loaded, configuration first, then command line.
    pub programs: Vec<LoadedProgram>,
    /// What was left out without stopping the power-on, for people, e.g.
    /// a label that is not an address.
    pub warnings: Vec<String>,
}

/// Reads a text file.
fn read_text(files: &dyn FileSource, path: &Path) -> Result<String, String> {
    let bytes = files.read(path).map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_string())
}

/// Builds the machine: reads the configuration file and every file it and
/// the command line name, opens the serial devices through `serial`, builds
/// the bus, loads the programs (those of the configuration first), reads the
/// labels and resets the machine.
///
/// Calling it again is the power cycle: everything is read and opened anew.
/// The serial devices of a previous machine must be closed first (the
/// machine dropped), as a serial device can be open only once.
pub fn power_on(
    options: &StartupOptions,
    files: &dyn FileSource,
    serial: &dyn SerialPorts,
) -> Result<MachineSetup, ConfigError> {
    let config_error = |line: Option<usize>, message: String| ConfigError {
        origin: Origin::Config {
            file: options.config.clone(),
            line,
        },
        message,
    };
    let text = read_text(files, &options.config).map_err(|message| config_error(None, message))?;
    let config = parse_config(&text, &options.config)?;

    // The address space.
    let mut builder = BusBuilder::new();
    for item in &config.items {
        match &item.value {
            MapItem::Ram { range } => {
                builder.add_ram(*range);
            }
            MapItem::RamBank { range, bank } => {
                builder.add_bank_mirror(*range, *bank);
            }
            MapItem::Rom {
                range,
                file,
                offset,
            } => {
                let content = files
                    .read(&file.resolved)
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        rom_content(&bytes, *offset, range.size()).map_err(|e| e.to_string())
                    })
                    .map_err(|message| {
                        config_error(
                            Some(item.line),
                            format!("ROM file `{}`: {message}", file.written),
                        )
                    })?;
                builder.add_rom(*range, content);
            }
            MapItem::BankSwitch {
                register,
                mask,
                window,
            } => {
                builder.add_bank_switch(*register, *mask, *window);
            }
            MapItem::Vga { range, area, font } => {
                let content = match font {
                    None => None,
                    Some(file) => Some(
                        files
                            .read(&file.resolved)
                            .map_err(|error| error.to_string())
                            .and_then(|bytes| parse_font(&bytes).map_err(|e| e.to_string()))
                            .map_err(|message| {
                                config_error(
                                    Some(item.line),
                                    format!("font file `{}`: {message}", file.written),
                                )
                            })?,
                    ),
                };
                builder.add_vga_area(*range, *area, content);
            }
            MapItem::Device { range, kind } => {
                let clock_hz = config.clock_hz.unwrap_or(NOMINAL_CLOCK_HZ);
                let device = create_device(kind, clock_hz, serial)
                    .map_err(|message| config_error(Some(item.line), message))?;
                builder.add_device(*range, device);
            }
            MapItem::Riot6530 { range, chip, part } => match part {
                RiotPart::Rom { file, offset } => {
                    let content = files
                        .read(&file.resolved)
                        .map_err(|error| error.to_string())
                        .and_then(|bytes| {
                            rom_content(&bytes, *offset, RIOT_ROM_SIZE as u32)
                                .map_err(|e| e.to_string())
                        })
                        .map_err(|message| {
                            config_error(
                                Some(item.line),
                                format!("ROM file `{}`: {message}", file.written),
                            )
                        })?;
                    let id = builder.add_repeated_rom(*range, content);
                    builder.set_name(id, &format!("ROM of 6530 {chip}"));
                }
                RiotPart::Ram => {
                    let id = builder.add_repeated_ram(*range, RIOT_RAM_SIZE);
                    builder.set_name(id, &format!("RAM of 6530 {chip}"));
                }
                RiotPart::Io { chip_selects, line } => {
                    builder.add_device(*range, Box::new(Riot6530::new(chip, *chip_selects, *line)));
                }
            },
            MapItem::Mirror { range, target } => {
                builder.add_mirror(*range, *target);
            }
        }
    }
    let mut bus = builder.build().map_err(|error| {
        config_error(
            Some(config.items[error.item.index()].line),
            error.to_string(),
        )
    })?;

    // Programs: the configuration first, then the command line.
    let mut programs = Vec::new();
    let mut load = |path: &Path, written: &str, bank: Option<u8>| -> Result<(), String> {
        let bytes = files.read(path).map_err(|error| error.to_string())?;
        let segments = parse_com(&bytes).map_err(|error| error.to_string())?;
        bus.load(&segments, bank)
            .map_err(|error| error.to_string())?;
        programs.push(LoadedProgram {
            file: written.to_string(),
            bank,
            segments: segments.len(),
            bytes: segments.iter().map(|segment| segment.data.len()).sum(),
        });
        Ok(())
    };
    for item in &config.loads {
        load(
            &item.value.file.resolved,
            &item.value.file.written,
            item.value.bank,
        )
        .map_err(|message| {
            config_error(
                Some(item.line),
                format!("program `{}`: {message}", item.value.file.written),
            )
        })?;
    }
    for request in &options.loads {
        load(
            &request.file,
            &request.file.display().to_string(),
            request.bank,
        )
        .map_err(|message| ConfigError {
            origin: Origin::CommandLine {
                argument: request.argument.clone(),
            },
            message,
        })?;
    }

    // Labels: the configuration first, then the command line.
    let mut labels = Labels::new();
    let mut warnings = Vec::new();
    for item in &config.labels {
        let parsed = read_text(files, &item.value.resolved)
            .and_then(|text| parse_labels(&text).map_err(|error| error.to_string()))
            .map_err(|message| {
                config_error(
                    Some(item.line),
                    format!("label file `{}`: {message}", item.value.written),
                )
            })?;
        labels.merge(&parsed.labels);
        warnings.extend(
            parsed
                .warnings
                .iter()
                .map(|warning| format!("label file `{}`, {warning}", item.value.written)),
        );
    }
    // The debug files of the configuration; their labels join.
    let mut debug_infos = Vec::new();
    for item in &config.debug_infos {
        let info = read_text(files, &item.value.resolved)
            .and_then(|text| parse_debug_info(&text))
            .map_err(|message| {
                config_error(
                    Some(item.line),
                    format!("debug file `{}`: {message}", item.value.written),
                )
            })?;
        labels.merge(&info.labels);
        debug_infos.push(LoadedDebugInfo {
            written: item.value.written.clone(),
            path: item.value.resolved.clone(),
            info,
        });
    }
    for path in &options.labels {
        let parsed = read_text(files, path)
            .and_then(|text| parse_labels(&text).map_err(|error| error.to_string()))
            .map_err(|message| ConfigError {
                origin: Origin::CommandLine {
                    argument: format!("--labels {}", path.display()),
                },
                message,
            })?;
        labels.merge(&parsed.labels);
        warnings.extend(
            parsed
                .warnings
                .iter()
                .map(|warning| format!("label file `{}`, {warning}", path.display())),
        );
    }
    for path in &options.debug_infos {
        let info = read_text(files, path)
            .and_then(|text| parse_debug_info(&text))
            .map_err(|message| ConfigError {
                origin: Origin::CommandLine {
                    argument: format!("--dbg {}", path.display()),
                },
                message,
            })?;
        labels.merge(&info.labels);
        debug_infos.push(LoadedDebugInfo {
            written: path.display().to_string(),
            path: path.clone(),
            info,
        });
    }

    let mut machine = Machine::new(config.cpu, bus);

    // Keypads: their column pins belong to one keypad each.
    let clock_hz = config.clock_hz.unwrap_or(NOMINAL_CLOCK_HZ);
    for item in &config.keypads {
        let setup = keypad::bind(&item.value, machine.bus(), clock_hz)
            .map_err(|message| config_error(Some(item.line), format!("KEYPAD: {message}")))?;
        let keypad = Keypad::new(setup);
        let (device, mask) = keypad.column_mask();
        if machine
            .keypads()
            .iter()
            .any(|other| other.column_mask().0 == device && other.column_mask().1 & mask != 0)
        {
            return Err(config_error(
                Some(item.line),
                "KEYPAD: a column pin belongs to another keypad already".to_string(),
            ));
        }
        machine.add_keypad(keypad);
    }

    // Seven-segment displays: they only watch pins.
    for item in &config.displays {
        let setup = display7::bind(&item.value, machine.bus(), clock_hz)
            .map_err(|message| config_error(Some(item.line), format!("DISPLAY7: {message}")))?;
        machine.add_display(Display7::new(setup));
    }

    // The pattern generator starts at power-on.
    if let Some(stimuli) = &config.stimuli {
        let clock_hz = config.clock_hz.unwrap_or(NOMINAL_CLOCK_HZ);
        let generator = Generator::load(&stimuli.value.resolved, files, machine.bus(), clock_hz)
            .map_err(|errors| {
                let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
                config_error(
                    Some(stimuli.line),
                    format!(
                        "stimuli file `{}`: {}",
                        stimuli.value.written,
                        errors.join("; ")
                    ),
                )
            })?;
        machine.set_generator(Some(generator));
        machine.start_generator();
    }

    Ok(MachineSetup {
        machine,
        config,
        labels,
        debug_infos,
        programs,
        warnings,
    })
}

/// Name of the CPU for people.
fn cpu_name(kind: CpuKind) -> &'static str {
    match kind {
        CpuKind::Nmos6502 => "MOS 6502 (NMOS)",
        CpuKind::Wdc65c02 => "WDC 65C02",
    }
}

/// Formats a frequency in hertz for people, e.g. `6.125 MHz`.
pub(super) fn format_frequency(hz: u64) -> String {
    let (value, unit) = if hz >= 1_000_000 {
        (hz as f64 / 1e6, "MHz")
    } else if hz >= 1_000 {
        (hz as f64 / 1e3, "kHz")
    } else {
        (hz as f64, "Hz")
    };
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} {unit}")
}

/// A summary of the machine for people (`sbc-emu --check`).
pub fn summary(setup: &MachineSetup) -> String {
    let config = &setup.config;
    let mut text = String::new();
    let _ = writeln!(text, "Configuration: {}", config.file.display());
    let _ = writeln!(
        text,
        "CPU:           {}, {}",
        cpu_name(config.cpu),
        config
            .clock_hz
            .map_or("maximum speed".to_string(), format_frequency)
    );

    let mut lines: Vec<(u16, String)> = Vec::new();
    for item in &config.items {
        match &item.value {
            MapItem::Ram { range } => lines.push((range.start(), format!("{range}  RAM"))),
            MapItem::RamBank { range, bank } => {
                lines.push((range.start(), format!("{range}  RAM BANK {bank}")));
            }
            MapItem::Rom {
                range,
                file,
                offset,
            } => {
                let offset = if *offset == 0 {
                    String::new()
                } else {
                    format!(" from offset ${offset:04X}")
                };
                lines.push((
                    range.start(),
                    format!("{range}  ROM {}{offset}", file.written),
                ));
            }
            MapItem::BankSwitch {
                register,
                mask,
                window,
            } => {
                let banks = usize::from(*mask) + 1;
                lines.push((register.start(), format!("{register}  MBANK register")));
                lines.push((
                    window.start(),
                    format!("{window}  MBANK window, {banks} banks"),
                ));
            }
            MapItem::Device { range, kind } => {
                let connection = match kind {
                    DeviceKind::Acia { device: None, .. } => ", terminal".to_string(),
                    DeviceKind::Acia {
                        device: Some(path),
                        baud,
                    } => match baud {
                        Some(baud) => format!(", {} at {baud} baud", path.written),
                        None => format!(", {}", path.written),
                    },
                    DeviceKind::Pia
                    | DeviceKind::Via
                    | DeviceKind::Cia
                    | DeviceKind::PortIn
                    | DeviceKind::PortOut => String::new(),
                };
                lines.push((
                    range.start(),
                    format!("{range}  {}{connection}", kind.name()),
                ));
            }
            MapItem::Vga { range, area, font } => {
                let font = font
                    .as_ref()
                    .map_or(String::new(), |file| format!(", font {}", file.written));
                lines.push((range.start(), format!("{range}  {}{font}", area.name())));
            }
            MapItem::Riot6530 { range, chip, part } => {
                let what = match part {
                    RiotPart::Rom { file, offset } => {
                        let offset = if *offset == 0 {
                            String::new()
                        } else {
                            format!(" from offset ${offset:04X}")
                        };
                        format!("ROM {}{offset}", file.written)
                    }
                    RiotPart::Ram => "RAM, 64 bytes".to_string(),
                    RiotPart::Io { chip_selects, line } => {
                        let mut text = "ports and timer".to_string();
                        for (mask, pin) in [(0x20, "PB5"), (0x40, "PB6")] {
                            if chip_selects & mask != 0 {
                                let _ = write!(text, ", {pin} chip select");
                            }
                        }
                        if let Some(line) = line {
                            let _ = write!(text, ", PB7 to {}", line.name());
                        }
                        text
                    }
                };
                lines.push((range.start(), format!("{range}  6530 RRIOT {chip}: {what}")));
            }
            MapItem::Mirror { range, target } => {
                lines.push((range.start(), format!("{range}  MIRROR of {target}")));
            }
        }
    }
    lines.sort_by_key(|(start, _)| *start);
    let _ = writeln!(text, "Memory map:");
    for (_, line) in &lines {
        let _ = writeln!(text, "  {line}");
    }

    for program in &setup.programs {
        let bank = program
            .bank
            .map_or(String::new(), |bank| format!(" into bank {bank}"));
        let _ = writeln!(
            text,
            "Program:       {}{bank}: {} segments, {} bytes",
            program.file, program.segments, program.bytes
        );
    }
    let _ = writeln!(text, "Labels:        {}", setup.labels.len());
    for debug in &setup.debug_infos {
        let lines: usize = debug.info.lines.len();
        let _ = writeln!(
            text,
            "Debug file:    {} ({} source files, {lines} lines)",
            debug.written,
            debug.info.files.len()
        );
    }
    if let Some(stimuli) = &config.stimuli {
        let _ = writeln!(
            text,
            "Stimuli:       {} (started at power-on)",
            stimuli.value.written
        );
    }
    for keypad in setup.machine.keypads() {
        let keys = keypad.setup();
        let _ = writeln!(
            text,
            "Keypad:        {}x{}, {} keys, {} extra: {}",
            keys.rows,
            keys.columns,
            keys.keys.len(),
            keys.extras.len(),
            keypad.rule()
        );
    }
    for display in setup.machine.displays() {
        let parts = display.setup();
        let _ = writeln!(
            text,
            "Display:       {} digit{}, {} segments: {}",
            parts.digits,
            if parts.digits == 1 { "" } else { "s" },
            parts.segment_pins.pins.len(),
            display.rule()
        );
    }
    let bus = setup.machine.bus();
    let reset = u16::from_le_bytes([bus.peek(vectors::RESET), bus.peek(vectors::RESET + 1)]);
    let _ = writeln!(text, "Reset vector:  ${reset:04X}");
    text
}
