//! The forms of the configuration window (plan step 43): the fields of an
//! address item by its type and of a file item, as typed, and the line of
//! the configuration file they give, in the normal form (`docs/manual.md`,
//! section 2). Nothing here draws; `config_window.rs` shows the forms.

use std::path::{Component, Path, PathBuf};

use sbc_core::address::AddressRange;
use sbc_core::config::{DeviceKind, MapItem, RiotPart};
use sbc_core::devices::VgaArea;
use sbc_core::devices::riot6530::InterruptLine;

/// The type of an address item, as the form chooses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapType {
    /// `RAM`
    Ram,
    /// `RAM BANK <n>`
    RamBank,
    /// `ROM <file> [OFFSET <n>]`
    Rom,
    /// `MBANK <mask> <from> - <to>`
    Mbank,
    /// `MIRROR <from> - <to>`
    Mirror,
    /// `PIA`
    Pia,
    /// `VIA`
    Via,
    /// `CIA`
    Cia,
    /// `ACIA [<device>] [BAUD <n>]`
    Acia,
    /// `PORT_IN`
    PortIn,
    /// `PORT_OUT`
    PortOut,
    /// `RIOT6530 <chip> ROM|RAM|IO …`
    Riot6530,
    /// `VGA_TEXT`
    VgaText,
    /// `VGA_FG`
    VgaFg,
    /// `VGA_BG`
    VgaBg,
    /// `VGA_FONT [<file>]`
    VgaFont,
}

impl MapType {
    /// The types in the order of the list.
    pub const ALL: [MapType; 16] = [
        MapType::Ram,
        MapType::RamBank,
        MapType::Rom,
        MapType::Mbank,
        MapType::Mirror,
        MapType::Pia,
        MapType::Via,
        MapType::Cia,
        MapType::Acia,
        MapType::PortIn,
        MapType::PortOut,
        MapType::Riot6530,
        MapType::VgaText,
        MapType::VgaFg,
        MapType::VgaBg,
        MapType::VgaFont,
    ];

    /// The type as the configuration writes it.
    pub fn name(self) -> &'static str {
        match self {
            MapType::Ram => "RAM",
            MapType::RamBank => "RAM BANK",
            MapType::Rom => "ROM",
            MapType::Mbank => "MBANK",
            MapType::Mirror => "MIRROR",
            MapType::Pia => "PIA",
            MapType::Via => "VIA",
            MapType::Cia => "CIA",
            MapType::Acia => "ACIA",
            MapType::PortIn => "PORT_IN",
            MapType::PortOut => "PORT_OUT",
            MapType::Riot6530 => "RIOT6530",
            MapType::VgaText => "VGA_TEXT",
            MapType::VgaFg => "VGA_FG",
            MapType::VgaBg => "VGA_BG",
            MapType::VgaFont => "VGA_FONT",
        }
    }

    /// The item of the list: the type and what it is.
    pub fn label(self) -> &'static str {
        match self {
            MapType::Ram => "RAM",
            MapType::RamBank => "RAM BANK - a bank of MBANK, always",
            MapType::Rom => "ROM - from a file",
            MapType::Mbank => "MBANK - bank switch",
            MapType::Mirror => "MIRROR - repeats other addresses",
            MapType::Pia => "PIA - 6520",
            MapType::Via => "VIA - 6522",
            MapType::Cia => "CIA - 6526",
            MapType::Acia => "ACIA - 6551, terminal or serial device",
            MapType::PortIn => "PORT_IN - switches",
            MapType::PortOut => "PORT_OUT - LEDs",
            MapType::Riot6530 => "RIOT6530 - a part of a 6530",
            MapType::VgaText => "VGA_TEXT - characters",
            MapType::VgaFg => "VGA_FG - foreground colours",
            MapType::VgaBg => "VGA_BG - background colours",
            MapType::VgaFont => "VGA_FONT - font",
        }
    }

    /// The type of `item`.
    pub fn of(item: &MapItem) -> Self {
        match item {
            MapItem::Ram { .. } => MapType::Ram,
            MapItem::RamBank { .. } => MapType::RamBank,
            MapItem::Rom { .. } => MapType::Rom,
            MapItem::BankSwitch { .. } => MapType::Mbank,
            MapItem::Mirror { .. } => MapType::Mirror,
            MapItem::Device { kind, .. } => match kind {
                DeviceKind::Pia => MapType::Pia,
                DeviceKind::Via => MapType::Via,
                DeviceKind::Cia => MapType::Cia,
                DeviceKind::Acia { .. } => MapType::Acia,
                DeviceKind::PortIn => MapType::PortIn,
                DeviceKind::PortOut => MapType::PortOut,
            },
            MapItem::Riot6530 { .. } => MapType::Riot6530,
            MapItem::Vga { area, .. } => match area {
                VgaArea::Text => MapType::VgaText,
                VgaArea::Foreground => MapType::VgaFg,
                VgaArea::Background => MapType::VgaBg,
                VgaArea::Font => MapType::VgaFont,
            },
        }
    }
}

/// The part of a 6530 in the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiotPartChoice {
    /// The mask ROM.
    Rom,
    /// The 64 bytes of RAM.
    Ram,
    /// The ports and the timer.
    Io,
}

impl RiotPartChoice {
    /// The parts in the order of the list.
    pub const ALL: [RiotPartChoice; 3] =
        [RiotPartChoice::Rom, RiotPartChoice::Ram, RiotPartChoice::Io];

    /// The part as the configuration writes it.
    pub fn name(self) -> &'static str {
        match self {
            RiotPartChoice::Rom => "ROM",
            RiotPartChoice::Ram => "RAM",
            RiotPartChoice::Io => "IO",
        }
    }
}

/// The masks of `MBANK`: 1, 2, 4, … 256 banks.
pub const MASKS: [u8; 9] = [0x00, 0x01, 0x03, 0x07, 0x0F, 0x1F, 0x3F, 0x7F, 0xFF];

/// An address as the form shows it: `$8000`.
pub fn address_text(address: u16) -> String {
    format!("${address:04X}")
}

/// A path as the configuration writes it: in double quotes if it has a
/// space or a `;`.
pub fn quote_path(path: &str) -> String {
    let path = path.trim();
    if path.contains(char::is_whitespace) || path.contains(';') {
        format!("\"{path}\"")
    } else {
        path.to_string()
    }
}

/// `path` relative to the directory `dir` (with `..` where needed), as the
/// configuration writes files; `path` itself if they share nothing.
pub fn relative_path(dir: &Path, path: &Path) -> PathBuf {
    fn parts(path: &Path) -> Vec<Component<'_>> {
        path.components()
            .filter(|part| *part != Component::CurDir)
            .collect()
    }
    let (from, to) = (parts(dir), parts(path));
    if from.first() != to.first() {
        return path.to_path_buf();
    }
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut relative = PathBuf::new();
    for _ in common..from.len() {
        relative.push("..");
    }
    for part in &to[common..] {
        relative.push(part.as_os_str());
    }
    relative
}

/// The fields of an address item, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapForm {
    /// The type.
    pub kind: MapType,
    /// The first address (of the register of `MBANK`).
    pub from: String,
    /// The last address.
    pub to: String,
    /// The bank of `RAM BANK`.
    pub bank: String,
    /// The file of `ROM`, `VGA_FONT` and the ROM of a 6530.
    pub file: String,
    /// The first byte of the file used (`OFFSET`); empty: 0.
    pub offset: String,
    /// The bank mask of `MBANK`.
    pub mask: u8,
    /// The window of `MBANK`, the addresses repeated by `MIRROR`.
    pub target_from: String,
    /// The end of the window or of the addresses repeated.
    pub target_to: String,
    /// The serial device of `ACIA`; empty: the terminal.
    pub device: String,
    /// The fixed speed of the serial device (`BAUD`).
    pub baud: Option<u32>,
    /// The name of the 6530.
    pub chip: String,
    /// The part of the 6530.
    pub part: RiotPartChoice,
    /// PB5 and PB6 of a 6530 are chip selects.
    pub chip_selects: [bool; 2],
    /// Where PB7 of a 6530 is wired to.
    pub line: Option<InterruptLine>,
    /// The comment of the item.
    pub comment: String,
}

impl MapForm {
    /// A new item of `kind` at `range`, with the other fields empty.
    pub fn new(kind: MapType, range: AddressRange) -> Self {
        Self {
            kind,
            from: address_text(range.start()),
            to: address_text(range.end()),
            bank: "0".to_string(),
            file: String::new(),
            offset: String::new(),
            mask: 0x01,
            target_from: String::new(),
            target_to: String::new(),
            device: String::new(),
            baud: None,
            chip: String::new(),
            part: RiotPartChoice::Io,
            chip_selects: [false; 2],
            line: None,
            comment: String::new(),
        }
    }

    /// The fields of `item` with `comment`.
    pub fn of(item: &MapItem, comment: &str) -> Self {
        let mut form = Self::new(MapType::of(item), item.range());
        form.comment = comment.to_string();
        let offset_text = |offset: usize| {
            if offset == 0 {
                String::new()
            } else {
                format!("${offset:04X}")
            }
        };
        match item {
            MapItem::RamBank { bank, .. } => form.bank = bank.to_string(),
            MapItem::Rom { file, offset, .. } => {
                form.file.clone_from(&file.written);
                form.offset = offset_text(*offset);
            }
            MapItem::BankSwitch { mask, window, .. } => {
                form.mask = *mask;
                form.target_from = address_text(window.start());
                form.target_to = address_text(window.end());
            }
            MapItem::Mirror { target, .. } => {
                form.target_from = address_text(target.start());
                form.target_to = address_text(target.end());
            }
            MapItem::Device {
                kind: DeviceKind::Acia { device, baud },
                ..
            } => {
                form.device = device
                    .as_ref()
                    .map_or_else(String::new, |device| device.written.clone());
                form.baud = *baud;
            }
            MapItem::Vga {
                font: Some(font), ..
            } => form.file.clone_from(&font.written),
            MapItem::Riot6530 { chip, part, .. } => {
                form.chip.clone_from(chip);
                match part {
                    RiotPart::Rom { file, offset } => {
                        form.part = RiotPartChoice::Rom;
                        form.file.clone_from(&file.written);
                        form.offset = offset_text(*offset);
                    }
                    RiotPart::Ram => form.part = RiotPartChoice::Ram,
                    RiotPart::Io { chip_selects, line } => {
                        form.part = RiotPartChoice::Io;
                        form.chip_selects = [chip_selects & 0x20 != 0, chip_selects & 0x40 != 0];
                        form.line = *line;
                    }
                }
            }
            _ => {}
        }
        form
    }

    /// The item in the normal form of the configuration (without its
    /// comment).
    pub fn text(&self) -> String {
        let mut text = format!(
            "{} - {} {}",
            self.from.trim(),
            self.to.trim(),
            self.kind.name()
        );
        let mut push = |part: &str| {
            if !part.trim().is_empty() {
                text.push(' ');
                text.push_str(part.trim());
            }
        };
        let offset = |offset: &str| {
            if offset.trim().is_empty() {
                String::new()
            } else {
                format!("OFFSET {}", offset.trim())
            }
        };
        let target = format!("{} - {}", self.target_from.trim(), self.target_to.trim());
        match self.kind {
            MapType::RamBank => push(&self.bank),
            MapType::Rom => {
                push(&quote_path(&self.file));
                push(&offset(&self.offset));
            }
            MapType::Mbank => {
                push(&format!("${:02X}", self.mask));
                push(&target);
            }
            MapType::Mirror => push(&target),
            MapType::Acia => {
                push(&quote_path(&self.device));
                if let Some(baud) = self.baud {
                    push(&format!("BAUD {baud}"));
                }
            }
            MapType::VgaFont => push(&quote_path(&self.file)),
            MapType::Riot6530 => {
                push(&self.chip);
                push(self.part.name());
                match self.part {
                    RiotPartChoice::Rom => {
                        push(&quote_path(&self.file));
                        push(&offset(&self.offset));
                    }
                    RiotPartChoice::Ram => {}
                    RiotPartChoice::Io => {
                        for (pin, on) in ["PB5", "PB6"].into_iter().zip(self.chip_selects) {
                            if on {
                                push(&format!("CS {pin}"));
                            }
                        }
                        match self.line {
                            Some(InterruptLine::Irq) => push("IRQ"),
                            Some(InterruptLine::Nmi) => push("NMI"),
                            None => {}
                        }
                    }
                }
            }
            MapType::Ram
            | MapType::Pia
            | MapType::Via
            | MapType::Cia
            | MapType::PortIn
            | MapType::PortOut
            | MapType::VgaText
            | MapType::VgaFg
            | MapType::VgaBg => {}
        }
        text
    }
}

/// The kind of a file item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `LABELS <file>`
    Labels,
    /// `DEBUGINFO <file>`
    DebugInfo,
    /// `LOAD <file> [BANK <n>]`
    Load,
    /// `STIMULI <file>`
    Stimuli,
}

impl FileKind {
    /// The kinds in the order of the buttons.
    pub const ALL: [FileKind; 4] = [
        FileKind::Labels,
        FileKind::DebugInfo,
        FileKind::Load,
        FileKind::Stimuli,
    ];

    /// The item as the configuration writes it.
    pub fn name(self) -> &'static str {
        match self {
            FileKind::Labels => "LABELS",
            FileKind::DebugInfo => "DEBUGINFO",
            FileKind::Load => "LOAD",
            FileKind::Stimuli => "STIMULI",
        }
    }

    /// What the file is, for people.
    pub fn label(self) -> &'static str {
        match self {
            FileKind::Labels => "Labels",
            FileKind::DebugInfo => "Debug info",
            FileKind::Load => "Program",
            FileKind::Stimuli => "Stimuli",
        }
    }

    /// The extensions offered by the file browser.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            FileKind::Labels => &["lbl"],
            FileKind::DebugInfo => &["dbg"],
            FileKind::Load => &["com", "xex"],
            FileKind::Stimuli => &["stim"],
        }
    }
}

/// The fields of a file item, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileForm {
    /// What the file is.
    pub kind: FileKind,
    /// The file, relative to the configuration.
    pub file: String,
    /// The RAM bank of `LOAD`; empty: none.
    pub bank: String,
    /// The comment of the item.
    pub comment: String,
}

impl FileForm {
    /// The item in the normal form of the configuration (without its
    /// comment).
    pub fn text(&self) -> String {
        let mut text = format!("{} {}", self.kind.name(), quote_path(&self.file));
        if self.kind == FileKind::Load && !self.bank.trim().is_empty() {
            text.push_str(&format!(" BANK {}", self.bank.trim()));
        }
        text
    }
}

/// The first `size` bytes on a multiple of `size` that none of `ranges`
/// covers; `None` if there are none.
pub fn free_range(ranges: &[AddressRange], size: u32) -> Option<AddressRange> {
    (0..0x1_0000u32).step_by(size as usize).find_map(|start| {
        let end = (start + size - 1).min(0xFFFF);
        let range = AddressRange::new(start as u16, end as u16)?;
        (!ranges.iter().any(|other| other.overlaps(range))).then_some(range)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbc_core::config::{ParsedItem, parse_item};

    fn range(start: u16, end: u16) -> AddressRange {
        AddressRange::new(start, end).unwrap()
    }

    fn map_item(text: &str) -> MapItem {
        match parse_item(text, Path::new("/m/machine.cfg")) {
            Ok(ParsedItem::Map(item)) => item,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn every_type_of_item_is_written_in_the_normal_form() {
        for text in [
            "$0000 - $7FFF RAM",
            "$4000 - $7FFF RAM BANK 0",
            "$8400 - $FFFF ROM ../../bios.0 OFFSET $0400",
            "$E000 - $FFFF ROM \"my files/bios.0\"",
            "$8200 - $82FF MBANK $07 $0000 - $3FFF",
            "$2000 - $FFFF MIRROR $0000 - $1FFF",
            "$8000 - $80FF PIA",
            "$8000 - $80FF VIA",
            "$8000 - $80FF CIA",
            "$8100 - $81FF ACIA",
            "$8100 - $81FF ACIA /dev/ttyUSB0 BAUD 19200",
            "$8300 - $8300 PORT_IN",
            "$8301 - $8301 PORT_OUT",
            "$1C00 - $1FFF RIOT6530 002 ROM \"6530-002 fillerbyte00.bin\"",
            "$1800 - $1BFF RIOT6530 003 ROM rom.bin OFFSET $0400",
            "$17C0 - $17FF RIOT6530 002 RAM",
            "$1740 - $177F RIOT6530 002 IO CS PB6",
            "$1700 - $173F RIOT6530 K3 IO CS PB5 CS PB6 NMI",
            "$1700 - $173F RIOT6530 K3 IO IRQ",
            "$6800 - $6FFF VGA_TEXT",
            "$7000 - $77FF VGA_FG",
            "$7800 - $7FFF VGA_BG",
            "$F000 - $F7FF VGA_FONT",
            "$F000 - $F7FF VGA_FONT font.bin",
        ] {
            let item = map_item(text);
            let form = MapForm::of(&item, "a comment");
            assert_eq!(form.text(), text);
            assert_eq!(form.comment, "a comment");
            assert_eq!(map_item(&form.text()), item, "{text}");
        }
    }

    #[test]
    fn the_type_changes_and_the_range_stays() {
        let mut form = MapForm::new(MapType::Ram, range(0x8000, 0x80FF));
        assert_eq!(form.text(), "$8000 - $80FF RAM");
        form.kind = MapType::Via;
        assert_eq!(form.text(), "$8000 - $80FF VIA");
        form.kind = MapType::Rom;
        form.file = "my rom.bin".to_string();
        assert_eq!(form.text(), "$8000 - $80FF ROM \"my rom.bin\"");
        form.kind = MapType::Mbank;
        form.target_from = "$0000".to_string();
        form.target_to = "$3FFF".to_string();
        assert_eq!(form.text(), "$8000 - $80FF MBANK $01 $0000 - $3FFF");
        form.kind = MapType::Riot6530;
        form.chip = "002".to_string();
        assert_eq!(form.text(), "$8000 - $80FF RIOT6530 002 IO");
        // The labels of the list start with the name.
        for kind in MapType::ALL {
            assert!(kind.label().starts_with(kind.name()), "{kind:?}");
        }
    }

    #[test]
    fn file_items_in_the_normal_form() {
        let form = |kind, file: &str, bank: &str| FileForm {
            kind,
            file: file.to_string(),
            bank: bank.to_string(),
            comment: String::new(),
        };
        assert_eq!(form(FileKind::Labels, "a.lbl", "").text(), "LABELS a.lbl");
        assert_eq!(
            form(FileKind::Load, "p.com", "2").text(),
            "LOAD p.com BANK 2"
        );
        assert_eq!(
            form(FileKind::Load, "my p.com", "").text(),
            "LOAD \"my p.com\""
        );
        assert_eq!(
            form(FileKind::Stimuli, "s.stim", "1").text(),
            "STIMULI s.stim"
        );
    }

    #[test]
    fn files_are_written_relative_to_the_configuration() {
        let dir = Path::new("/home/u/src/emu/machines/G3");
        assert_eq!(
            relative_path(dir, Path::new("/home/u/src/emu/machines/G3/bios.0")),
            Path::new("bios.0")
        );
        assert_eq!(
            relative_path(dir, Path::new("/home/u/src/G3/BIOS/out/bios.0")),
            Path::new("../../../G3/BIOS/out/bios.0")
        );
        assert_eq!(
            relative_path(Path::new("rel/dir"), Path::new("/abs/file")),
            Path::new("/abs/file"),
            "nothing in common"
        );
    }

    #[test]
    fn the_first_free_range() {
        let used = [
            range(0x0000, 0x7FFF),
            range(0x8000, 0x80FF),
            range(0x8300, 0x8300),
        ];
        assert_eq!(free_range(&used, 0x100), Some(range(0x8100, 0x81FF)));
        assert_eq!(free_range(&[], 0x100), Some(range(0x0000, 0x00FF)));
        assert_eq!(free_range(&[range(0x0000, 0xFFFF)], 0x100), None);
    }
}
