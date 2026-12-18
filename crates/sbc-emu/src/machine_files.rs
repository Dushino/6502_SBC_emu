//! The configuration files of the program (plan step 45): the ones started
//! last (*Machine → Open recent*, the start without an argument), the empty
//! machine, and a configuration written to another directory with its paths
//! moved, so that it finds the same files.

use std::path::{Component, Path, PathBuf};

use sbc_core::config::document::ConfigDocument;
use sbc_core::config::{ParsedItem, parse_item};

use crate::config_form::{FileForm, FileKind, MapForm, relative_path};

/// How many configurations *Open recent* keeps.
pub const RECENT_COUNT: usize = 10;

/// The empty machine: a new configuration starts from it, and the emulator
/// started without one has it until one is opened.
pub const EMPTY_CONFIG: &str = "\
; A new machine: a 65C02 at 1 MHz with RAM at all addresses.
CPU   65C02
CLOCK 1MHz

$0000 - $FFFF RAM
";

/// The name of the empty machine in the settings directory.
const EMPTY_NAME: &str = "empty.cfg";

/// `path` as an absolute path (from the current directory), with `.` and
/// `..` taken away by the names alone.
pub fn absolute(path: &Path) -> PathBuf {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other.as_os_str()),
        }
    }
    clean
}

/// The configurations started last, the last one first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    paths: Vec<PathBuf>,
}

impl Recent {
    /// Reads them from the settings file (`recent=` lines).
    pub fn parse(text: &str) -> Self {
        let mut recent = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let value = value.trim();
            if key.trim() == "recent" && !value.is_empty() && recent.paths.len() < RECENT_COUNT {
                recent.paths.push(PathBuf::from(value));
            }
        }
        recent
    }

    /// The lines of the settings file.
    pub fn to_text(&self) -> String {
        self.paths
            .iter()
            .map(|path| format!("recent={}\n", path.display()))
            .collect()
    }

    /// The configuration `path` was started: it goes first (once), the
    /// oldest beyond [`RECENT_COUNT`] goes away. The empty machine is not
    /// kept.
    pub fn opened(&mut self, path: &Path) {
        let path = absolute(path);
        if path.file_name().is_some_and(|name| name == EMPTY_NAME)
            && path.parent().is_some_and(|dir| dir.ends_with("sbc-emu"))
        {
            return;
        }
        self.paths.retain(|other| *other != path);
        self.paths.insert(0, path);
        self.paths.truncate(RECENT_COUNT);
    }

    /// The configuration started last.
    pub fn last(&self) -> Option<&Path> {
        self.paths.first().map(PathBuf::as_path)
    }

    /// All of them, the last one first.
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
}

/// The empty machine in the settings directory `home`
/// (`sbc-emu/empty.cfg`), written if it is not there.
pub fn empty_config(home: &Path) -> std::io::Result<PathBuf> {
    let path = home.join("sbc-emu").join(EMPTY_NAME);
    if !path.is_file() {
        std::fs::create_dir_all(home.join("sbc-emu"))?;
        std::fs::write(&path, EMPTY_CONFIG)?;
    }
    Ok(path)
}

/// The text of the configuration `text` of the file `from` for the file
/// `to`: the relative paths of its items written relative to the directory
/// of `to`, so that it finds the same files (an item with such a path is
/// written in the normal form, with its comment). Everything else stays.
pub fn moved_config(text: &str, from: &Path, to: &Path) -> String {
    let from_dir = absolute(from)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let to_dir = absolute(to)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    if from_dir == to_dir {
        return text.to_string();
    }
    let moved = |written: &str| -> String {
        let written = written.trim();
        if written.is_empty() || Path::new(written).is_absolute() {
            written.to_string()
        } else {
            relative_path(&to_dir, &absolute(&from_dir.join(written)))
                .display()
                .to_string()
        }
    };
    let mut document = ConfigDocument::new(text);
    for entry in document.entries() {
        let text = match parse_item(&entry.text, from) {
            Ok(ParsedItem::Map(item)) => {
                let mut form = MapForm::of(&item, &entry.comment);
                form.file = moved(&form.file);
                form.device = moved(&form.device);
                form.text()
            }
            Ok(ParsedItem::Labels(file)) => file_text(FileKind::Labels, &moved(&file.written), ""),
            Ok(ParsedItem::DebugInfo(file)) => {
                file_text(FileKind::DebugInfo, &moved(&file.written), "")
            }
            Ok(ParsedItem::Stimuli(file)) => {
                file_text(FileKind::Stimuli, &moved(&file.written), "")
            }
            Ok(ParsedItem::Load(load)) => {
                let bank = load.bank.map_or_else(String::new, |bank| bank.to_string());
                file_text(FileKind::Load, &moved(&load.file.written), &bank)
            }
            _ => continue,
        };
        // Only an item whose path changed is written again.
        if parse_item(&text, to) != parse_item(&entry.text, to) {
            document.set_item(entry.id, &text, &entry.comment);
        }
    }
    document.text()
}

/// A file item in the normal form.
fn file_text(kind: FileKind, file: &str, bank: &str) -> String {
    FileForm {
        kind,
        file: file.to_string(),
        bank: bank.to_string(),
        comment: String::new(),
    }
    .text()
}

/// The directory of the configurations to copy offered first: `machines/`
/// of the emulator (found above the configuration `config`, the current
/// directory or the program), else the directory of `config`.
pub fn machines_dir(config: &Path) -> PathBuf {
    let config_dir = absolute(config)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut starts = vec![config_dir.clone()];
    starts.extend(std::env::current_dir().ok());
    starts.extend(
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
    );
    starts
        .iter()
        .flat_map(|start| start.ancestors())
        .map(|dir| dir.join("machines"))
        .find(|dir| dir.is_dir())
        .unwrap_or(config_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbc_core::config::parse_config;

    #[test]
    fn the_recent_configurations_last_first() {
        let mut recent = Recent::parse("font=\nrecent=/m/a.cfg\nrecent=/m/b.cfg\n");
        assert_eq!(recent.last(), Some(Path::new("/m/a.cfg")));
        recent.opened(Path::new("/m/b.cfg"));
        assert_eq!(recent.to_text(), "recent=/m/b.cfg\nrecent=/m/a.cfg\n");
        for number in 0..12 {
            recent.opened(Path::new(&format!("/m/{number}.cfg")));
        }
        assert_eq!(recent.paths().len(), RECENT_COUNT);
        assert_eq!(recent.last(), Some(Path::new("/m/11.cfg")));
        recent.opened(Path::new("/home/u/.config/sbc-emu/empty.cfg"));
        assert_eq!(
            recent.last(),
            Some(Path::new("/m/11.cfg")),
            "not the empty one"
        );
        assert_eq!(Recent::parse(&recent.to_text()), recent);
    }

    #[test]
    fn paths_are_made_absolute_by_their_names() {
        assert_eq!(absolute(Path::new("/a/./b/../c")), Path::new("/a/c"));
        let here = std::env::current_dir().unwrap();
        assert_eq!(absolute(Path::new("x/../y")), here.join("y"));
    }

    #[test]
    fn a_configuration_moved_finds_the_same_files() {
        let text = "\
; The machine.
CPU 65C02
$8400 - $FFFF ROM ../../bios/out/bios.0 OFFSET $0400   ; the BIOS
$F000 - $F7FF VGA_FONT font.bin
$8100 - $81FF ACIA /dev/ttyUSB0
$1C00 - $1FFF RIOT6530 002 ROM \"6530-002 fillerbyte00.bin\"
$0000 - $3FFF RAM
LABELS ../../bios/out/bios.lbl
LOAD /abs/p.com BANK 1
";
        let from = Path::new("/home/u/emu/machines/G3/g3.cfg");
        let to = Path::new("/home/u/work/my.cfg");
        let moved = moved_config(text, from, to);
        assert_eq!(
            moved,
            "\
; The machine.
CPU 65C02
$8400 - $FFFF ROM ../emu/bios/out/bios.0 OFFSET $0400  ; the BIOS
$F000 - $F7FF VGA_FONT ../emu/machines/G3/font.bin
$8100 - $81FF ACIA /dev/ttyUSB0
$1C00 - $1FFF RIOT6530 002 ROM \"../emu/machines/G3/6530-002 fillerbyte00.bin\"
$0000 - $3FFF RAM
LABELS ../emu/bios/out/bios.lbl
LOAD /abs/p.com BANK 1
"
        );
        // Read at the new place, every file is where it was.
        let before = parse_config(text, from).unwrap();
        let after = parse_config(&moved, to).unwrap();
        let resolved = |config: &sbc_core::config::Config| {
            config
                .labels
                .iter()
                .map(|labels| absolute(&labels.value.resolved))
                .collect::<Vec<_>>()
        };
        assert_eq!(resolved(&before), resolved(&after));
        // In the same directory nothing changes.
        assert_eq!(
            moved_config(text, from, Path::new("/home/u/emu/machines/G3/x.cfg")),
            text
        );
    }

    #[test]
    fn the_empty_machine_is_made_once() {
        let temp = crate::test_support::TempDir::new("empty-machine");
        let path = empty_config(temp.path()).unwrap();
        assert_eq!(path, temp.path().join("sbc-emu/empty.cfg"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), EMPTY_CONFIG);
        std::fs::write(&path, "CPU 6502\n").unwrap();
        empty_config(temp.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "CPU 6502\n",
            "kept"
        );
        assert!(parse_config(EMPTY_CONFIG, &path).is_ok());
    }

    #[test]
    fn the_machines_of_the_emulator_are_found() {
        let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ports/ports.cfg");
        let dir = machines_dir(&config);
        assert!(dir.ends_with("machines"), "{}", dir.display());
        assert!(dir.join("KIM-1/kim1.cfg").is_file());
    }
}
