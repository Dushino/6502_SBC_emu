//! Parsing the text of a configuration file (specification, section 4).

use std::path::Path;

use crate::address::AddressRange;
use crate::cpu::CpuKind;
use crate::devices::VgaArea;
use crate::devices::riot6530::InterruptLine;
use crate::serial::USUAL_PORT_RATES;

use super::display7::parse_display7;
use super::keypad::parse_keypad;
use super::{
    Config, ConfigError, ConfigPath, DEFAULT_VGA_SCALE, DeviceKind, Display7Config, KeypadConfig,
    LoadItem, Located, MAX_VGA_SCALE, MapItem, Origin, RiotPart,
};

/// Address item types that are recognised but not implemented yet, with the
/// step of the implementation plan that brings them.
const LATER_TYPES: [(&str, &str); 1] = [("RIOT6532", "deferred, see todo.md")];

/// All address item types, for messages.
const ALL_TYPES: &str = "RAM, ROM, MBANK, MIRROR, PIA, VIA, CIA, RIOT6530, RIOT6532, ACIA, \
                         PORT_IN, PORT_OUT, VGA_TEXT, VGA_FG, VGA_BG, VGA_FONT";

/// Reads one line, character by character.
struct Cursor<'a> {
    text: &'a str,
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, position: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.position..]
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.position += rest.len() - rest.trim_start().len();
    }

    fn at_end(&mut self) -> bool {
        self.skip_spaces();
        self.rest().is_empty()
    }

    /// The next run of non-space characters.
    fn token(&mut self) -> Option<&'a str> {
        self.skip_spaces();
        let rest = self.rest();
        let length = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if length == 0 {
            return None;
        }
        self.position += length;
        Some(&rest[..length])
    }

    /// A number: `$` hexadecimal, `%` binary or decimal. It ends at a space,
    /// a `-` or the end of the line.
    fn number(&mut self) -> Result<u64, String> {
        self.skip_spaces();
        let rest = self.rest();
        let length = rest
            .find(|c: char| c.is_whitespace() || c == '-')
            .unwrap_or(rest.len());
        let text = &rest[..length];
        if text.is_empty() {
            return Err(match rest.chars().next() {
                Some(c) => format!("expected a number, found `{c}`"),
                None => "expected a number at the end of the line".to_string(),
            });
        }
        let (digits, radix) = if let Some(hex) = text.strip_prefix('$') {
            (hex, 16)
        } else if let Some(binary) = text.strip_prefix('%') {
            (binary, 2)
        } else {
            (text, 10)
        };
        let value = u64::from_str_radix(digits, radix)
            .ok()
            .filter(|_| !digits.starts_with('+'))
            .ok_or_else(|| format!("invalid number `{text}`"))?;
        self.position += length;
        Ok(value)
    }

    /// A number that must not exceed `max`.
    fn number_up_to(&mut self, max: u64, what: &str) -> Result<u64, String> {
        let value = self.number()?;
        if value > max {
            return Err(format!("{what} ${value:X} is too large (at most ${max:X})"));
        }
        Ok(value)
    }

    fn address(&mut self) -> Result<u16, String> {
        Ok(self.number_up_to(0xFFFF, "address")? as u16)
    }

    fn byte(&mut self, what: &str) -> Result<u8, String> {
        Ok(self.number_up_to(0xFF, what)? as u8)
    }

    /// `<from> - <to>`, with or without spaces around the `-`.
    fn range(&mut self) -> Result<AddressRange, String> {
        let start = self.address()?;
        self.skip_spaces();
        if !self.rest().starts_with('-') {
            return Err("expected `-` between the start and the end address".to_string());
        }
        self.position += 1;
        let end = self.address()?;
        AddressRange::new(start, end)
            .ok_or_else(|| format!("the range ${start:04X} - ${end:04X} ends before it starts"))
    }

    /// A path: in double quotes (may contain spaces) or a run of non-space
    /// characters.
    fn path(&mut self) -> Result<&'a str, String> {
        self.skip_spaces();
        let rest = self.rest();
        if let Some(quoted) = rest.strip_prefix('"') {
            let length = quoted
                .find('"')
                .ok_or_else(|| "missing closing `\"` of the path".to_string())?;
            self.position += length + 2;
            if length == 0 {
                return Err("empty path".to_string());
            }
            return Ok(&quoted[..length]);
        }
        self.token()
            .ok_or_else(|| "expected a file name at the end of the line".to_string())
    }

    /// An optional `KEYWORD <number>` pair, e.g. `BANK 2`.
    fn optional_keyword(&mut self, keyword: &str) -> Result<bool, String> {
        if self.at_end() {
            return Ok(false);
        }
        let start = self.position;
        match self.token() {
            Some(word) if word.eq_ignore_ascii_case(keyword) => Ok(true),
            Some(word) => {
                self.position = start;
                Err(format!(
                    "expected `{keyword}` or the end of the line, found `{word}`"
                ))
            }
            None => Ok(false),
        }
    }

    fn expect_end(&mut self) -> Result<(), String> {
        if self.at_end() {
            Ok(())
        } else {
            Err(format!(
                "unexpected `{}` at the end of the line",
                self.rest().trim_end()
            ))
        }
    }
}

/// Removes a `;` comment, unless the `;` is inside a quoted path.
pub(super) fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (index, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => return &line[..index],
            _ => {}
        }
    }
    line
}

/// Parses a clock frequency such as `6.125MHz`, `1 MHz`, `500kHz` or
/// `6125000` (hertz). The result must be a whole number of hertz above 0.
pub fn parse_frequency(text: &str) -> Result<u64, String> {
    let text = text.trim();
    let number_length = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(number_length);
    let factor: u128 = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "hz" => 1,
        "khz" => 1_000,
        "mhz" => 1_000_000,
        other => {
            return Err(format!("unknown unit `{other}`; expected Hz, kHz or MHz"));
        }
    };
    let invalid = || format!("invalid frequency `{text}`");
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() || (number.contains('.') && fraction.is_empty()) {
        return Err(invalid());
    }
    let whole: u128 = whole.parse().map_err(|_| invalid())?;
    let scale = 10u128
        .checked_pow(fraction.len() as u32)
        .ok_or_else(invalid)?;
    let fraction: u128 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().map_err(|_| invalid())?
    };
    if !(fraction * factor).is_multiple_of(scale) {
        return Err(format!("`{text}` is not a whole number of hertz"));
    }
    let hz = whole
        .checked_mul(factor)
        .and_then(|hz| hz.checked_add(fraction * factor / scale))
        .and_then(|hz| u64::try_from(hz).ok())
        .ok_or_else(|| format!("frequency `{text}` is too high"))?;
    if hz == 0 {
        return Err("the frequency must be above 0".to_string());
    }
    Ok(hz)
}

/// Collects the parts of a configuration while it is read.
struct Collector<'p> {
    file: &'p Path,
    directory: &'p Path,
    cpu: Option<Located<CpuKind>>,
    clock_hz: Option<Located<u64>>,
    vga_scale: Option<Located<u32>>,
    labels: Vec<Located<ConfigPath>>,
    debug_infos: Vec<Located<ConfigPath>>,
    loads: Vec<Located<LoadItem>>,
    items: Vec<Located<MapItem>>,
    stimuli: Option<Located<ConfigPath>>,
    keypads: Vec<Located<KeypadConfig>>,
    displays: Vec<Located<Display7Config>>,
}

impl Collector<'_> {
    fn config_path(&self, written: &str) -> ConfigPath {
        ConfigPath {
            written: written.to_string(),
            resolved: self.directory.join(written),
        }
    }

    /// Parses one line (without comment); `line` is its number.
    fn line(&mut self, text: &str, line: usize) -> Result<(), String> {
        let mut cursor = Cursor::new(text);
        let starts_with_number = cursor
            .rest()
            .trim_start()
            .starts_with(|c: char| c == '$' || c == '%' || c.is_ascii_digit());
        if starts_with_number {
            return self.address_item(&mut cursor, line);
        }

        let keyword = cursor.token().expect("the line is not empty");
        match keyword.to_ascii_uppercase().as_str() {
            "CPU" => {
                let cpu = match cursor.token() {
                    Some(name) if name.eq_ignore_ascii_case("6502") => CpuKind::Nmos6502,
                    Some(name) if name.eq_ignore_ascii_case("65C02") => CpuKind::Wdc65c02,
                    Some(name) => {
                        return Err(format!("unknown CPU `{name}`; expected 6502 or 65C02"));
                    }
                    None => return Err("expected 6502 or 65C02 after CPU".to_string()),
                };
                cursor.expect_end()?;
                set_once(&mut self.cpu, "CPU", cpu, line)
            }
            "CLOCK" => {
                let rest = cursor.rest().trim();
                if rest.is_empty() {
                    return Err("expected a frequency after CLOCK, e.g. 6.125MHz".to_string());
                }
                let hz = parse_frequency(rest)?;
                set_once(&mut self.clock_hz, "CLOCK", hz, line)
            }
            "VGA_SCALE" => {
                let scale = cursor.number()?;
                if !(1..=u64::from(MAX_VGA_SCALE)).contains(&scale) {
                    return Err(format!("VGA_SCALE must be 1 to {MAX_VGA_SCALE}"));
                }
                cursor.expect_end()?;
                set_once(&mut self.vga_scale, "VGA_SCALE", scale as u32, line)
            }
            "LABELS" => {
                let file = self.config_path(cursor.path()?);
                cursor.expect_end()?;
                self.labels.push(Located { line, value: file });
                Ok(())
            }
            "DEBUGINFO" => {
                let file = self.config_path(cursor.path()?);
                cursor.expect_end()?;
                self.debug_infos.push(Located { line, value: file });
                Ok(())
            }
            "LOAD" => {
                let file = self.config_path(cursor.path()?);
                let bank = if cursor.optional_keyword("BANK")? {
                    Some(cursor.byte("bank")?)
                } else {
                    None
                };
                cursor.expect_end()?;
                self.loads.push(Located {
                    line,
                    value: LoadItem { file, bank },
                });
                Ok(())
            }
            "STIMULI" => {
                let file = self.config_path(cursor.path()?);
                cursor.expect_end()?;
                set_once(&mut self.stimuli, "STIMULI", file, line)
            }
            "KEYPAD" => {
                let keypad = parse_keypad(cursor.rest())?;
                self.keypads.push(Located {
                    line,
                    value: keypad,
                });
                Ok(())
            }
            "DISPLAY7" => {
                let display = parse_display7(cursor.rest())?;
                self.displays.push(Located {
                    line,
                    value: display,
                });
                Ok(())
            }
            _ => Err(format!(
                "unknown item `{keyword}`; expected CPU, CLOCK, VGA_SCALE, LABELS, DEBUGINFO, \
                 LOAD, STIMULI, KEYPAD, DISPLAY7 or an address range"
            )),
        }
    }

    /// Parses `<from> - <to> <TYPE> [<parameters>]`.
    fn address_item(&mut self, cursor: &mut Cursor, line: usize) -> Result<(), String> {
        let range = cursor.range()?;
        let Some(kind) = cursor.token() else {
            return Err(format!(
                "expected a type after the range; types: {ALL_TYPES}"
            ));
        };
        let upper = kind.to_ascii_uppercase();
        let item = match upper.as_str() {
            "RAM" => {
                if cursor.optional_keyword("BANK")? {
                    MapItem::RamBank {
                        range,
                        bank: cursor.byte("bank")?,
                    }
                } else {
                    MapItem::Ram { range }
                }
            }
            "ROM" => {
                let file = self.config_path(cursor.path()?);
                let offset = if cursor.optional_keyword("OFFSET")? {
                    cursor.number_up_to(u64::from(u32::MAX), "offset")? as usize
                } else {
                    0
                };
                MapItem::Rom {
                    range,
                    file,
                    offset,
                }
            }
            "PIA" => MapItem::Device {
                range,
                kind: DeviceKind::Pia,
            },
            "VIA" => MapItem::Device {
                range,
                kind: DeviceKind::Via,
            },
            "CIA" => MapItem::Device {
                range,
                kind: DeviceKind::Cia,
            },
            "ACIA" => MapItem::Device {
                range,
                kind: self.acia(cursor)?,
            },
            "PORT_IN" => MapItem::Device {
                range,
                kind: DeviceKind::PortIn,
            },
            "PORT_OUT" => MapItem::Device {
                range,
                kind: DeviceKind::PortOut,
            },
            "VGA_TEXT" | "VGA_FG" | "VGA_BG" | "VGA_FONT" => {
                let area = VgaArea::ALL
                    .into_iter()
                    .find(|area| area.name() == upper)
                    .expect("a VGA area name");
                let font = if area == VgaArea::Font && !cursor.at_end() {
                    Some(self.config_path(cursor.path()?))
                } else {
                    None
                };
                MapItem::Vga { range, area, font }
            }
            "MBANK" => {
                let mask = cursor.byte("bank mask")?;
                let window = cursor.range()?;
                MapItem::BankSwitch {
                    register: range,
                    mask,
                    window,
                }
            }
            "MIRROR" => MapItem::Mirror {
                range,
                target: cursor.range()?,
            },
            "RIOT6530" => self.riot6530(cursor, range)?,
            "RIOT" => {
                return Err("say which RIOT: RIOT6530 (or RIOT6532, deferred)".to_string());
            }
            _ => {
                return Err(match LATER_TYPES.iter().find(|(name, _)| *name == upper) {
                    Some((name, when)) => format!("{name} is not implemented yet ({when})"),
                    None => format!("unknown type `{kind}`; types: {ALL_TYPES}"),
                });
            }
        };
        cursor.expect_end()?;
        self.items.push(Located { line, value: item });
        Ok(())
    }
}

impl Collector<'_> {
    /// The parameters of `RIOT6530`: `<chip> ROM <file> [OFFSET <n>]`,
    /// `<chip> RAM` or `<chip> IO [CS PB5|PB6 …] [IRQ|NMI]`. A part may be
    /// given once per chip.
    fn riot6530(&self, cursor: &mut Cursor, range: AddressRange) -> Result<MapItem, String> {
        let usage = "RIOT6530 needs the name of the chip and its part: \
                     `RIOT6530 <chip> ROM <file>`, `… RAM` or `… IO`";
        let chip = cursor.token().ok_or(usage)?.to_string();
        if !chip
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "`{chip}` is not a name of a chip (letters, digits, `_` and `-`)"
            ));
        }
        let part = match cursor.token().map(str::to_ascii_uppercase).as_deref() {
            Some("ROM") => {
                let file = self.config_path(cursor.path()?);
                let offset = if cursor.optional_keyword("OFFSET")? {
                    cursor.number_up_to(u64::from(u32::MAX), "offset")? as usize
                } else {
                    0
                };
                RiotPart::Rom { file, offset }
            }
            Some("RAM") => RiotPart::Ram,
            Some("IO") => {
                let mut chip_selects = 0u8;
                let mut line = None;
                while let Some(word) = cursor.token() {
                    match word.to_ascii_uppercase().as_str() {
                        "CS" => {
                            let pin = cursor.token().map(str::to_ascii_uppercase);
                            chip_selects |= match pin.as_deref() {
                                Some("PB5") => 0x20,
                                Some("PB6") => 0x40,
                                _ => return Err("`CS` is followed by PB5 or PB6".to_string()),
                            };
                        }
                        "IRQ" | "NMI" if line.is_some() => {
                            return Err("PB7 is wired to IRQ or to NMI, not both".to_string());
                        }
                        "IRQ" => line = Some(InterruptLine::Irq),
                        "NMI" => line = Some(InterruptLine::Nmi),
                        _ => {
                            return Err(format!(
                                "unexpected `{word}`; the IO part takes `CS PB5`, `CS PB6`, \
                                 `IRQ` or `NMI`"
                            ));
                        }
                    }
                }
                RiotPart::Io { chip_selects, line }
            }
            _ => return Err(usage.to_string()),
        };
        if let Some(first) = self.items.iter().find(|item| {
            matches!(&item.value, MapItem::Riot6530 { chip: other, part: other_part, .. }
                if *other == chip && other_part.name() == part.name())
        }) {
            return Err(format!(
                "the {} of RIOT6530 `{chip}` is given twice (first on line {})",
                part.name(),
                first.line
            ));
        }
        Ok(MapItem::Riot6530 { range, chip, part })
    }

    /// The parameters of `ACIA`: `[<serial-device>] [BAUD <n>]`.
    fn acia(&self, cursor: &mut Cursor) -> Result<DeviceKind, String> {
        let mut device = None;
        if !cursor.at_end() {
            let start = cursor.position;
            let word = cursor.token().unwrap_or_default();
            cursor.position = start;
            if !word.eq_ignore_ascii_case("BAUD") {
                device = Some(self.config_path(cursor.path()?));
            }
        }
        let baud = if cursor.optional_keyword("BAUD")? {
            let rate = cursor.number()?;
            if !USUAL_PORT_RATES
                .iter()
                .any(|&usual| u64::from(usual) == rate)
            {
                return Err(format!(
                    "BAUD {rate} is not a usual rate; use one of {}",
                    USUAL_PORT_RATES.map(|rate| rate.to_string()).join(", ")
                ));
            }
            Some(rate as u32)
        } else {
            None
        };
        if device.is_none() && baud.is_some() {
            return Err(
                "BAUD needs a serial device, e.g. `ACIA /dev/ttyUSB0 BAUD 19200`".to_string(),
            );
        }
        Ok(DeviceKind::Acia { device, baud })
    }
}

/// Stores a system item that may appear only once.
fn set_once<T>(
    slot: &mut Option<Located<T>>,
    name: &str,
    value: T,
    line: usize,
) -> Result<(), String> {
    if let Some(first) = slot {
        return Err(format!("{name} given twice (first on line {})", first.line));
    }
    *slot = Some(Located { line, value });
    Ok(())
}

/// One item of a configuration read alone (by the configuration window).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedItem {
    /// `CPU`
    Cpu(CpuKind),
    /// `CLOCK`, in hertz.
    Clock(u64),
    /// `VGA_SCALE`
    VgaScale(u32),
    /// `LABELS`
    Labels(ConfigPath),
    /// `DEBUGINFO`
    DebugInfo(ConfigPath),
    /// `LOAD`
    Load(LoadItem),
    /// `STIMULI`
    Stimuli(ConfigPath),
    /// `KEYPAD`
    Keypad(KeypadConfig),
    /// `DISPLAY7`
    Display7(Display7Config),
    /// An address item.
    Map(MapItem),
}

/// Reads one item (without comment, its lines joined) of the configuration
/// file `file`; what only the whole file can tell (overlaps, a part of a
/// 6530 given twice) is not checked.
pub fn parse_item(text: &str, file: &Path) -> Result<ParsedItem, String> {
    let directory = file.parent().unwrap_or(Path::new(""));
    let mut collector = Collector {
        file,
        directory,
        cpu: None,
        clock_hz: None,
        vga_scale: None,
        labels: Vec::new(),
        debug_infos: Vec::new(),
        loads: Vec::new(),
        items: Vec::new(),
        stimuli: None,
        keypads: Vec::new(),
        displays: Vec::new(),
    };
    let text = text.trim();
    if text.is_empty() {
        return Err("the item is empty".to_string());
    }
    collector.line(text, 1)?;
    let item = if let Some(cpu) = collector.cpu {
        ParsedItem::Cpu(cpu.value)
    } else if let Some(clock) = collector.clock_hz {
        ParsedItem::Clock(clock.value)
    } else if let Some(scale) = collector.vga_scale {
        ParsedItem::VgaScale(scale.value)
    } else if let Some(stimuli) = collector.stimuli {
        ParsedItem::Stimuli(stimuli.value)
    } else if let Some(labels) = collector.labels.pop() {
        ParsedItem::Labels(labels.value)
    } else if let Some(debug) = collector.debug_infos.pop() {
        ParsedItem::DebugInfo(debug.value)
    } else if let Some(load) = collector.loads.pop() {
        ParsedItem::Load(load.value)
    } else if let Some(keypad) = collector.keypads.pop() {
        ParsedItem::Keypad(keypad.value)
    } else if let Some(display) = collector.displays.pop() {
        ParsedItem::Display7(display.value)
    } else {
        ParsedItem::Map(collector.items.pop().expect("one item was read").value)
    };
    Ok(item)
}

/// Parses the text of the configuration file `file`. Relative paths in it
/// are taken from the directory of `file`.
pub fn parse_config(text: &str, file: &Path) -> Result<Config, ConfigError> {
    let directory = file.parent().unwrap_or(Path::new(""));
    let mut collector = Collector {
        file,
        directory,
        cpu: None,
        clock_hz: None,
        vga_scale: None,
        labels: Vec::new(),
        debug_infos: Vec::new(),
        loads: Vec::new(),
        items: Vec::new(),
        stimuli: None,
        keypads: Vec::new(),
        displays: Vec::new(),
    };
    // A line ending with `\` goes on on the next line (empty and comment
    // lines between are skipped); an item is reported at its first line.
    let mut continued: Option<(usize, String)> = None;
    let error = |line: usize, message: String| ConfigError {
        origin: Origin::Config {
            file: file.to_path_buf(),
            line: Some(line),
        },
        message,
    };
    for (index, raw) in text.lines().enumerate() {
        let content = strip_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        let (first, item) = match continued.take() {
            Some((first, mut item)) => {
                item.push(' ');
                item.push_str(content);
                (first, item)
            }
            None => (index + 1, content.to_string()),
        };
        if let Some(start) = item.strip_suffix('\\') {
            continued = Some((first, start.trim_end().to_string()));
            continue;
        }
        if item.trim().is_empty() {
            continue;
        }
        collector
            .line(item.trim(), first)
            .map_err(|message| error(first, message))?;
    }
    if let Some((first, _)) = continued {
        return Err(error(
            first,
            "the item goes on with `\\` at the end of a line, but the file ends".to_string(),
        ));
    }

    let Some(cpu) = collector.cpu else {
        return Err(ConfigError {
            origin: Origin::Config {
                file: collector.file.to_path_buf(),
                line: None,
            },
            message: "CPU is missing; add `CPU 6502` or `CPU 65C02`".to_string(),
        });
    };
    Ok(Config {
        file: file.to_path_buf(),
        cpu: cpu.value,
        debug_infos: collector.debug_infos,
        clock_hz: collector.clock_hz.map(|clock| clock.value),
        vga_scale: collector
            .vga_scale
            .map_or(DEFAULT_VGA_SCALE, |scale| scale.value),
        labels: collector.labels,
        loads: collector.loads,
        items: collector.items,
        stimuli: collector.stimuli,
        keypads: collector.keypads,
        displays: collector.displays,
    })
}
