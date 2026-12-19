//! The source files of the debug files of ld65 (plan step 47): found next
//! to the debug file or in the directories above it (ld65 names them
//! relative to the directory it ran in), read when the machine is powered
//! on, with a note when one is missing or newer than the build. And the
//! `.zap` level (plan step 49): the `.zap` sources whose lines `zapc` wrote
//! as comments into the assembly, as debug files of their own, followed by
//! the assembly of the code without `.zap` lines (plan step 50).

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sbc_core::address::AddressRange;
use sbc_core::config::LoadedDebugInfo;
use sbc_core::formats::{SourceFile, SourceLine, ZapCall, zap_calls, zap_debug_info, zap_lines};

use crate::syntax::{self, Piece};

/// The level of the source shown and stepped: the `.zap` lines of `zapc`,
/// or the lines of the debug files (the assembly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceLevel {
    /// The `.zap` lines (where the assembly has the comments of `zapc`).
    #[default]
    Zap,
    /// The lines of the debug files.
    Assembly,
}

impl SourceLevel {
    /// Both, in the order of the list.
    pub const ALL: [SourceLevel; 2] = [SourceLevel::Zap, SourceLevel::Assembly];

    /// Its name in the list.
    pub fn label(self) -> &'static str {
        match self {
            SourceLevel::Zap => "Zap",
            SourceLevel::Assembly => "Assembly",
        }
    }

    /// As the layout keeps it.
    pub fn key(self) -> &'static str {
        match self {
            SourceLevel::Zap => "zap",
            SourceLevel::Assembly => "assembly",
        }
    }

    /// The level of a [`SourceLevel::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|level| level.key() == key.trim())
    }
}

/// How many directories above the debug file a source file is looked for
/// in.
const LEVELS_UP: usize = 4;

/// A source line of the machine: the source file (an index into
/// [`Sources::files`]) and the line number, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceRef {
    /// The source file.
    pub file: usize,
    /// The line number, from 1.
    pub line: u32,
}

/// A source file of a debug file, with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The debug file it belongs to (an index into the debug files of the
    /// machine) and its number there.
    pub debug: usize,
    pub file: usize,
    /// The name as ld65 wrote it.
    pub name: String,
    /// Where it was found.
    pub path: Option<PathBuf>,
    /// Its lines.
    pub lines: Vec<String>,
    /// The coloured pieces of each line (none for a language without
    /// colours).
    pub pieces: Vec<Vec<Piece>>,
    /// Why it may not match the program: missing, or changed since the
    /// build.
    pub note: Option<String>,
    /// An assembly file at the `.zap` level, for the code without `.zap`
    /// lines and the instructions of a `.zap` line.
    pub fallback: bool,
}

/// The source files of the debug files of the machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    /// The files that made code, in the order of the debug files.
    pub files: Vec<Source>,
}

/// The file `name` of the debug file `debug`: as given if absolute,
/// otherwise next to the debug file or in one of the directories above it.
pub fn find_source(debug: &Path, name: &str) -> Option<PathBuf> {
    let name = Path::new(name);
    if name.is_absolute() {
        return name.is_file().then(|| name.to_path_buf());
    }
    debug
        .parent()?
        .ancestors()
        .take(LEVELS_UP + 1)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Why the source file at `path` may not match the program built from
/// `file`: another size, or a later modification time.
fn changed(path: &Path, file: &SourceFile) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|time| time.as_secs());
    let newer = modified.is_some_and(|modified| file.mtime != 0 && modified > file.mtime);
    let other_size = file.size != 0 && metadata.len() != file.size;
    (newer || other_size).then(|| {
        format!(
            "`{}` changed since the program was built: the lines may not match it",
            file.name
        )
    })
}

/// The modification time of `path` (seconds since 1970).
fn modified(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|time| time.as_secs())
}

/// The `.zap` level of the sources `assembly` of `debug_infos`: for each
/// debug file whose assembly has comments of `zapc`, a debug file of the
/// `.zap` lines (its files named by the last part of their paths), the
/// `.zap` sources, and the calls in the code of the lines. A `.zap` file is read from the path of its comments, or
/// else found by its name next to the assembly or above it; one changed
/// after the debug file was written gets a note.
pub fn zap_level(
    debug_infos: &[LoadedDebugInfo],
    assembly: &Sources,
) -> (Vec<LoadedDebugInfo>, Sources, Vec<ZapCall>) {
    let mut infos = Vec::new();
    let mut files = Vec::new();
    let mut calls = Vec::new();
    for (debug, loaded) in debug_infos.iter().enumerate() {
        let sources: Vec<&Source> = assembly
            .files
            .iter()
            .filter(|source| source.debug == debug)
            .collect();
        let mut lines = Vec::new();
        for source in &sources {
            let text = source.lines.join("\n");
            let found = zap_lines(&loaded.info, source.file, &text);
            calls.extend(zap_calls(&loaded.info, source.file, &text, &found));
            lines.extend(found);
        }
        let (info, paths) = zap_debug_info(&lines);
        if info.lines.is_empty() {
            continue;
        }
        let built = modified(&loaded.path);
        let index = infos.len();
        for (number, (file, written)) in info.files.iter().zip(&paths).enumerate() {
            let written_path = Path::new(written);
            let path = if written_path.is_file() {
                Some(written_path.to_path_buf())
            } else {
                let name = written_path.file_name().unwrap_or_default();
                sources
                    .iter()
                    .filter_map(|source| source.path.as_deref())
                    .find_map(|assembly| {
                        assembly
                            .parent()?
                            .ancestors()
                            .take(LEVELS_UP + 1)
                            .map(|dir| dir.join(name))
                            .find(|path| path.is_file())
                    })
            };
            let (lines, note) = match &path {
                Some(path) => match std::fs::read(path) {
                    Ok(bytes) => {
                        let changed = modified(path)
                            .zip(built)
                            .is_some_and(|(source, build)| source > build);
                        (
                            String::from_utf8_lossy(&bytes)
                                .lines()
                                .map(str::to_string)
                                .collect(),
                            changed.then(|| {
                                format!(
                                    "`{}` changed since the program was built: the lines may \
                                     not match it",
                                    file.name
                                )
                            }),
                        )
                    }
                    Err(error) => (
                        Vec::new(),
                        Some(format!("`{}` cannot be read: {error}", path.display())),
                    ),
                },
                None => (
                    Vec::new(),
                    Some(format!(
                        "`{written}` is not found, nor `{}` next to the assembly",
                        file.name
                    )),
                ),
            };
            files.push(Source {
                debug: index,
                file: number,
                pieces: syntax::pieces(&file.name, &lines),
                name: file.name.clone(),
                path,
                lines,
                note,
                fallback: false,
            });
        }
        infos.push(LoadedDebugInfo {
            written: format!("{} (.zap)", loaded.written),
            path: loaded.path.clone(),
            info,
        });
    }
    (infos, Sources { files }, calls)
}

/// The parts of `range` whose addresses are not `covered`.
fn uncovered(range: AddressRange, covered: &[bool]) -> Vec<AddressRange> {
    let mut parts = Vec::new();
    let mut start = None;
    for address in range.start()..=range.end() {
        match (covered[usize::from(address)], start) {
            (false, None) => start = Some(address),
            (true, Some(first)) => {
                parts.extend(AddressRange::new(first, address - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(first) = start {
        parts.extend(AddressRange::new(first, range.end()));
    }
    parts
}

/// The `.zap` level with the assembly of the code without `.zap` lines
/// (plan step 50): the debug files `zap_infos` followed by `debug_infos`
/// keeping only the code that no `.zap` line covers (a block `asm`, a
/// routine in assembly), and the sources `zap_sources` followed by the
/// assembly files, marked [`Source::fallback`] (all of them: F11 goes
/// through the instructions of `.zap` lines there too, plan step 51).
pub fn with_assembly(
    (zap_infos, zap_sources): (&[LoadedDebugInfo], &Sources),
    (debug_infos, assembly): (&[LoadedDebugInfo], &Sources),
) -> (Vec<LoadedDebugInfo>, Sources) {
    let mut covered = vec![false; 0x1_0000];
    for range in zap_infos
        .iter()
        .flat_map(|debug| &debug.info.lines)
        .flat_map(|line| &line.ranges)
    {
        for address in range.start()..=range.end() {
            covered[usize::from(address)] = true;
        }
    }
    let mut infos = zap_infos.to_vec();
    let mut sources = zap_sources.clone();
    for (debug, loaded) in debug_infos.iter().enumerate() {
        let mut info = loaded.info.clone();
        for line in &mut info.lines {
            line.ranges = line
                .ranges
                .iter()
                .flat_map(|range| uncovered(*range, &covered))
                .collect();
        }
        info.lines.retain(|line| !line.ranges.is_empty());
        let index = infos.len();
        sources.files.extend(
            assembly
                .files
                .iter()
                .filter(|source| source.debug == debug)
                .map(|source| Source {
                    debug: index,
                    fallback: true,
                    ..source.clone()
                }),
        );
        infos.push(LoadedDebugInfo {
            info,
            ..loaded.clone()
        });
    }
    (infos, sources)
}

impl Sources {
    /// Finds and reads the source files of `debug_infos` that made code.
    pub fn load(debug_infos: &[LoadedDebugInfo]) -> Self {
        let mut files = Vec::new();
        for (debug, loaded) in debug_infos.iter().enumerate() {
            for (number, file) in loaded.info.files.iter().enumerate() {
                if loaded.info.lines_of(number).next().is_none() {
                    continue;
                }
                let path = find_source(&loaded.path, &file.name);
                let (lines, note) = match &path {
                    Some(path) => match std::fs::read(path) {
                        Ok(bytes) => (
                            String::from_utf8_lossy(&bytes)
                                .lines()
                                .map(str::to_string)
                                .collect(),
                            changed(path, file),
                        ),
                        Err(error) => (
                            Vec::new(),
                            Some(format!("`{}` cannot be read: {error}", path.display())),
                        ),
                    },
                    None => (
                        Vec::new(),
                        Some(format!(
                            "`{}` is not found next to `{}` or above it",
                            file.name, loaded.written
                        )),
                    ),
                };
                files.push(Source {
                    debug,
                    file: number,
                    pieces: syntax::pieces(&file.name, &lines),
                    name: file.name.clone(),
                    path,
                    lines,
                    note,
                    fallback: false,
                });
            }
        }
        Self { files }
    }

    /// The source file of file `file` of the debug file `debug`.
    fn index(&self, debug: usize, file: usize) -> Option<usize> {
        self.files
            .iter()
            .position(|source| source.debug == debug && source.file == file)
    }

    /// The source line `line` of the debug files, as a [`SourceRef`].
    fn reference(&self, debug: usize, line: &SourceLine) -> Option<SourceRef> {
        Some(SourceRef {
            file: self.index(debug, line.file)?,
            line: line.line,
        })
    }

    /// The source line of the byte at `address`.
    pub fn line_at(&self, debug_infos: &[LoadedDebugInfo], address: u16) -> Option<SourceRef> {
        debug_infos
            .iter()
            .enumerate()
            .find_map(|(debug, loaded)| self.reference(debug, loaded.info.line_at(address)?))
    }

    /// The source line whose bytes start at `address`.
    pub fn line_starting_at(
        &self,
        debug_infos: &[LoadedDebugInfo],
        address: u16,
    ) -> Option<SourceRef> {
        debug_infos.iter().enumerate().find_map(|(debug, loaded)| {
            self.reference(debug, loaded.info.line_starting_at(address)?)
        })
    }

    /// The first address of the source line `line`, if it made code.
    pub fn address_of(&self, debug_infos: &[LoadedDebugInfo], line: SourceRef) -> Option<u16> {
        let source = self.files.get(line.file)?;
        let info = &debug_infos.get(source.debug)?.info;
        info.line(source.file, line.line)?
            .ranges
            .first()
            .map(|range| range.start())
    }

    /// The text of the source line `line` (empty if the file could not be
    /// read).
    pub fn text(&self, line: SourceRef) -> &str {
        self.files
            .get(line.file)
            .and_then(|source| source.lines.get(line.line as usize - 1))
            .map_or("", String::as_str)
    }

    /// The name of the file of `line` and its number, e.g. `bios.s:42`.
    pub fn place(&self, line: SourceRef) -> String {
        let name = self.files.get(line.file).map_or("?", |source| {
            Path::new(&source.name)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&source.name)
        });
        format!("{name}:{}", line.line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use sbc_core::formats::parse_debug_info;

    /// The debug file of the test ROM of the G3, with its source.
    fn g3test() -> (PathBuf, LoadedDebugInfo) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sbc-core/tests/data/g3");
        let path = dir.join("g3test.dbg");
        let info = parse_debug_info(&std::fs::read_to_string(&path).unwrap()).unwrap();
        (
            dir,
            LoadedDebugInfo {
                written: "g3test.dbg".to_string(),
                path,
                info,
            },
        )
    }

    #[test]
    fn a_source_is_found_next_to_the_debug_file_or_above_it() {
        let temp = TempDir::new("find-source");
        let out = temp.path().join("bios/out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::create_dir_all(temp.path().join("bios/src")).unwrap();
        std::fs::write(temp.path().join("bios/src/bios.s"), "nop\n").unwrap();
        std::fs::write(out.join("near.s"), "nop\n").unwrap();
        let debug = out.join("bios.dbg");
        assert_eq!(
            find_source(&debug, "./src/bios.s"),
            Some(temp.path().join("bios/./src/bios.s"))
        );
        assert_eq!(find_source(&debug, "near.s"), Some(out.join("near.s")));
        assert_eq!(find_source(&debug, "missing.s"), None);
    }

    #[test]
    fn the_lines_of_the_test_rom() {
        let (dir, loaded) = g3test();
        let reset = loaded.info.labels.address_of("reset").unwrap();
        let debug_infos = [loaded];
        let sources = Sources::load(&debug_infos);
        assert_eq!(sources.files.len(), 1, "g3test.s");
        assert_eq!(
            sources.files[0].path.as_deref(),
            Some(dir.join("g3test.s").as_path())
        );
        let line = sources.line_starting_at(&debug_infos, reset).unwrap();
        assert_eq!(sources.address_of(&debug_infos, line), Some(reset));
        assert!(sources.place(line).starts_with("g3test.s:"));
        let text = sources.text(line).trim();
        assert!(!text.is_empty() && !text.starts_with(';'), "{text}");
        assert_eq!(
            sources.line_at(&debug_infos, reset + 1).map(|at| at.file),
            Some(0)
        );
    }

    #[test]
    fn the_zap_level_of_the_test_program() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/zap");
        let path = dir.join("prog.dbg");
        let info = parse_debug_info(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let debug_infos = [LoadedDebugInfo {
            written: "prog.dbg".to_string(),
            path,
            info,
        }];
        let assembly = Sources::load(&debug_infos);
        assert_eq!(assembly.files[0].name, "prog.s");
        let (infos, zap, calls) = zap_level(&debug_infos, &assembly);
        let call = |address, jump| ZapCall { address, jump };
        assert_eq!(
            calls,
            [
                call(0xF006, None),
                call(0xF00B, None),
                call(0xF016, Some(0xF019))
            ],
            "Init(), Twice(), and Store(counter) made as `JMP _STORE`"
        );
        assert_eq!(infos.len(), 1);
        assert_eq!(zap.files.len(), 1);
        let file = &zap.files[0];
        assert_eq!(file.name, "prog.zap");
        assert_eq!(
            file.path.as_deref(),
            Some(dir.join("prog.zap").as_path()),
            "found by its name next to the assembly"
        );
        assert_eq!(
            zap.text(SourceRef { file: 0, line: 11 }).trim(),
            "counter += 1"
        );
        // `_MAIN` starts with its prologue: it belongs to line 9.
        let main = debug_infos[0].info.labels.address_of("_MAIN").unwrap();
        let call = zap
            .address_of(&infos, SourceRef { file: 0, line: 9 })
            .unwrap();
        assert_eq!(call, main, "LDX #$FF and TXS before the JSR");
        assert_eq!(
            zap.line_at(&infos, call + 4).map(|line| line.line),
            Some(9),
            "inside the JSR"
        );
        assert_eq!(
            zap.address_of(&infos, SourceRef { file: 0, line: 10 }),
            None,
            "while 1"
        );
        assert_eq!(
            SourceLevel::from_key("assembly"),
            Some(SourceLevel::Assembly)
        );
        assert_eq!(SourceLevel::default(), SourceLevel::Zap);

        // With the assembly of the code without `.zap` lines: the block
        // `asm` of `Store` and the `RTS` after it, in `prog.s`.
        let (level, sources) = with_assembly((&infos, &zap), (&debug_infos, &assembly));
        let names: Vec<&str> = sources
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, ["prog.zap", "prog.s"]);
        assert!(!sources.files[0].fallback && sources.files[1].fallback);
        let store = debug_infos[0].info.labels.address_of("_STORE").unwrap();
        let line = |address| {
            sources
                .line_at(&level, address)
                .map(|line| sources.place(line))
        };
        assert_eq!(line(store).as_deref(), Some("prog.zap:23"), "its start");
        assert_eq!(line(store + 6).as_deref(), Some("prog.s:57"), "lda #$55");
        assert_eq!(line(store + 8).as_deref(), Some("prog.s:58"), "jsr $E000");
        assert_eq!(line(store + 11).as_deref(), Some("prog.s:61"), "RTS");
        assert_eq!(line(0xE000), None, "no source");
        assert_eq!(
            sources.line_starting_at(&level, store + 2),
            None,
            "inside a `.zap` line, not an assembly line of its own"
        );
    }

    #[test]
    fn the_parts_of_a_range_not_covered() {
        let range = |start, end| AddressRange::new(start, end).unwrap();
        let mut covered = vec![false; 0x1_0000];
        for address in [0x8002, 0x8003, 0x8006] {
            covered[address] = true;
        }
        assert_eq!(
            uncovered(range(0x8000, 0x8007), &covered),
            [
                range(0x8000, 0x8001),
                range(0x8004, 0x8005),
                range(0x8007, 0x8007)
            ]
        );
        assert_eq!(uncovered(range(0x8002, 0x8003), &covered), []);
        assert_eq!(
            uncovered(range(0xFFFF, 0xFFFF), &covered),
            [range(0xFFFF, 0xFFFF)]
        );
    }

    #[test]
    fn a_missing_or_changed_source_has_a_note() {
        let temp = TempDir::new("changed-source");
        let (dir, loaded) = g3test();
        let debug = temp.path().join("g3test.dbg");
        std::fs::copy(dir.join("g3test.dbg"), &debug).unwrap();
        let moved = LoadedDebugInfo {
            path: debug.clone(),
            ..loaded
        };
        let sources = Sources::load(std::slice::from_ref(&moved));
        assert!(
            sources.files[0]
                .note
                .as_deref()
                .unwrap()
                .contains("is not found")
        );
        // A copy of another size is changed.
        std::fs::write(temp.path().join("g3test.s"), "; another file\n").unwrap();
        let sources = Sources::load(&[moved]);
        assert!(
            sources.files[0]
                .note
                .as_deref()
                .unwrap()
                .contains("changed since")
        );
    }
}
