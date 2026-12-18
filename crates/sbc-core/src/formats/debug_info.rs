//! The debug file of ld65 (`ld65 --dbgfile`, the debug information of cc65,
//! version 2; plan step 47): the source files of the program, the address
//! ranges of each source line, and the labels.
//!
//! A line of the file is a record: its kind, a tab and its fields, e.g.
//!
//! ```text
//! file id=0,name="./src/bios.s",size=23655,mtime=0x6B2449A1,mod=0
//! line id=4,file=0,line=343,span=165
//! seg id=0,name="CODE",start=0x008400,size=0x029E,addrsize=absolute,type=ro
//! span id=165,seg=0,start=12,size=3
//! sym id=4,name="_INIT",addrsize=absolute,scope=0,def=276,val=0x8678,seg=0,type=lab
//! ```
//!
//! A source line covers the bytes of its spans (a span: a part of a
//! segment); a line may have several spans (`span=3+4`). Records not needed
//! here (`mod`, `scope`, `type`, `csym`, …) are skipped.

use std::collections::HashMap;

use crate::address::AddressRange;
use crate::formats::Labels;

/// A source file the program was assembled from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The name as ld65 wrote it (relative to the directory it ran in).
    pub name: String,
    /// Its size in bytes when the program was built.
    pub size: u64,
    /// Its modification time then (seconds since 1970).
    pub mtime: u64,
}

/// A line of a source file with the bytes it made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    /// The source file (an index into [`DebugInfo::files`]).
    pub file: usize,
    /// The line number, from 1.
    pub line: u32,
    /// The kind of line ld65 gives: 0 assembly, 1 an external source (e.g.
    /// C), 2 a macro.
    pub kind: u32,
    /// How deep in macros the line is (0: written in the file).
    pub count: u32,
    /// The addresses of its bytes.
    pub ranges: Vec<AddressRange>,
}

/// The debug information of a program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugInfo {
    /// The source files.
    pub files: Vec<SourceFile>,
    /// The source lines that made bytes, by file and line number.
    pub lines: Vec<SourceLine>,
    /// The labels (symbols of the type `lab`; generated names, starting
    /// with `__`, left out as in label files).
    pub labels: Labels,
}

impl DebugInfo {
    /// The source line of the byte at `address`: the line written in a file
    /// rather than one inside a macro, the shorter range when several
    /// cover it.
    pub fn line_at(&self, address: u16) -> Option<&SourceLine> {
        self.lines
            .iter()
            .filter_map(|line| {
                line.ranges
                    .iter()
                    .find(|range| range.contains(address))
                    .map(|range| (line, range.size()))
            })
            .min_by_key(|(line, size)| (line.count, *size))
            .map(|(line, _)| line)
    }

    /// The source line whose bytes start at `address` (the first byte of
    /// one of its ranges), as the disassembly shows it above an
    /// instruction.
    pub fn line_starting_at(&self, address: u16) -> Option<&SourceLine> {
        self.line_at(address)
            .filter(|line| line.ranges.iter().any(|range| range.start() == address))
    }

    /// The lines of `file` that made bytes, by line number.
    pub fn lines_of(&self, file: usize) -> impl Iterator<Item = &SourceLine> {
        self.lines.iter().filter(move |line| line.file == file)
    }

    /// The file named `name`: as the debug file names it, or else the only
    /// file whose last part is `name` (`bios.s` for `./src/bios.s`).
    pub fn file_named(&self, name: &str) -> Option<usize> {
        if let Some(index) = self.files.iter().position(|file| file.name == name) {
            return Some(index);
        }
        let last = |name: &str| {
            std::path::Path::new(name)
                .file_name()
                .map(|last| last.to_string_lossy().into_owned())
        };
        let wanted = last(name)?;
        let mut found = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| last(&file.name).as_deref() == Some(wanted.as_str()));
        let (index, _) = found.next()?;
        found.next().is_none().then_some(index)
    }

    /// The start of every place of the code of `line` of `file` (also its
    /// expansions in macros), in address order.
    pub fn starts_of(&self, file: usize, line: u32) -> Vec<u16> {
        let mut starts: Vec<u16> = self
            .lines_of(file)
            .filter(|source| source.line == line)
            .flat_map(|source| source.ranges.iter().map(|range| range.start()))
            .collect();
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    /// The first line of `file` from `line` on that made bytes.
    pub fn line_with_code(&self, file: usize, line: u32) -> Option<u32> {
        self.lines_of(file)
            .map(|source| source.line)
            .filter(|&number| number >= line)
            .min()
    }

    /// The start of every place of the code of every line (for stepping
    /// by lines).
    pub fn all_starts(&self) -> impl Iterator<Item = u16> + '_ {
        self.lines
            .iter()
            .flat_map(|line| line.ranges.iter().map(|range| range.start()))
    }

    /// The line `line` of `file`, if it made bytes (written in the file,
    /// not in a macro).
    pub fn line(&self, file: usize, line: u32) -> Option<&SourceLine> {
        self.lines_of(file)
            .filter(|source| source.line == line)
            .min_by_key(|source| source.count)
    }
}

/// The value of `key` in a record, as written (quotes removed).
fn value<'a>(fields: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

/// A number of a record: decimal or `0x` hexadecimal.
fn number(text: &str) -> Option<u64> {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// The fields `key=value` of a record, apart by commas outside quotes.
fn fields(text: &str) -> Vec<(&str, &str)> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, char) in text.char_indices().chain([(text.len(), ',')]) {
        match char {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                if let Some((key, value)) = text[start..index].split_once('=') {
                    fields.push((key.trim(), value.trim().trim_matches('"')));
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    fields
}

/// Reads the debug file of ld65. A record that is not understood is an
/// error with its line number; records of kinds not needed are skipped.
pub fn parse_debug_info(text: &str) -> Result<DebugInfo, String> {
    struct Span {
        seg: u64,
        start: u64,
        size: u64,
    }
    struct Line {
        file: u64,
        line: u32,
        kind: u32,
        count: u32,
        spans: Vec<u64>,
    }
    let mut version = None;
    let mut files: Vec<(u64, SourceFile)> = Vec::new();
    let mut segments: HashMap<u64, u64> = HashMap::new();
    let mut spans: HashMap<u64, Span> = HashMap::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut labels = Labels::new();
    for (index, record) in text.lines().enumerate() {
        let record = record.trim();
        if record.is_empty() {
            continue;
        }
        let bad = |what: &str| format!("line {}: {what}", index + 1);
        let (kind, rest) = record
            .split_once(char::is_whitespace)
            .ok_or_else(|| bad("a record without fields"))?;
        let fields = fields(rest);
        let get = |key: &str| value(&fields, key);
        let num = |key: &str| -> Result<u64, String> {
            get(key)
                .and_then(number)
                .ok_or_else(|| bad(&format!("`{kind}` without a number `{key}`")))
        };
        match kind {
            "version" => {
                version = Some((num("major")?, num("minor")?));
            }
            "file" => files.push((
                num("id")?,
                SourceFile {
                    name: get("name")
                        .ok_or_else(|| bad("`file` without a name"))?
                        .to_string(),
                    size: num("size").unwrap_or(0),
                    mtime: num("mtime").unwrap_or(0),
                },
            )),
            "seg" => {
                segments.insert(num("id")?, num("start")?);
            }
            "span" => {
                spans.insert(
                    num("id")?,
                    Span {
                        seg: num("seg")?,
                        start: num("start")?,
                        size: num("size")?,
                    },
                );
            }
            "line" => {
                let spans = match get("span") {
                    Some(list) => list
                        .split('+')
                        .map(|id| number(id).ok_or_else(|| bad("`line` with a bad span")))
                        .collect::<Result<Vec<u64>, String>>()?,
                    None => Vec::new(),
                };
                lines.push(Line {
                    file: num("file")?,
                    line: num("line")? as u32,
                    kind: get("type").and_then(number).unwrap_or(0) as u32,
                    count: get("count").and_then(number).unwrap_or(0) as u32,
                    spans,
                });
            }
            "sym" => {
                // As in label files, names of `__` are generated and left
                // out.
                if get("type") == Some("lab")
                    && let (Some(name), Some(value)) = (get("name"), get("val").and_then(number))
                    && !name.starts_with("__")
                    && let Ok(address) = u16::try_from(value)
                {
                    labels.add(name, address);
                }
            }
            _ => {}
        }
    }
    match version {
        Some((2, _)) => {}
        Some((major, minor)) => {
            return Err(format!(
                "version {major}.{minor} of the debug information; version 2 is read"
            ));
        }
        None => return Err("not a debug file of ld65 (no `version`)".to_string()),
    }

    // The ranges of each line, from its spans in their segments.
    files.sort_by_key(|(id, _)| *id);
    let file_index: HashMap<u64, usize> = files
        .iter()
        .enumerate()
        .map(|(index, (id, _))| (*id, index))
        .collect();
    let mut source_lines: Vec<SourceLine> = Vec::new();
    for line in lines {
        let Some(&file) = file_index.get(&line.file) else {
            return Err(format!(
                "a line of the file {}, which is not there",
                line.file
            ));
        };
        let mut ranges: Vec<AddressRange> = Vec::new();
        for id in &line.spans {
            let span = spans
                .get(id)
                .ok_or_else(|| format!("the span {id}, which is not there"))?;
            let segment = segments
                .get(&span.seg)
                .ok_or_else(|| format!("the segment {}, which is not there", span.seg))?;
            let start = segment + span.start;
            if span.size == 0 || start + span.size - 1 > 0xFFFF {
                continue;
            }
            if let Some(range) = AddressRange::new(start as u16, (start + span.size - 1) as u16) {
                ranges.push(range);
            }
        }
        if ranges.is_empty() {
            continue;
        }
        ranges.sort_by_key(|range| range.start());
        source_lines.push(SourceLine {
            file,
            line: line.line,
            kind: line.kind,
            count: line.count,
            ranges,
        });
    }
    source_lines.sort_by_key(|line| (line.file, line.line, line.count));
    Ok(DebugInfo {
        files: files.into_iter().map(|(_, file)| file).collect(),
        lines: source_lines,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEBUG: &str = "\
version\tmajor=2,minor=0
info\tcsym=0,file=2,lib=0,line=4,mod=1,scope=1,seg=2,span=4,sym=2,type=1
file\tid=0,name=\"./src/main.s\",size=120,mtime=0x6B2449A1,mod=0
file\tid=1,name=\"./src/a, b.inc\",size=10,mtime=0x10,mod=0
line\tid=0,file=0,line=3,span=0
line\tid=1,file=0,line=5,span=1+2
line\tid=2,file=0,line=7
line\tid=3,file=1,line=1,type=2,count=1,span=0
mod\tid=0,name=\"main.o\",file=0
seg\tid=0,name=\"CODE\",start=0x008400,size=0x0010,addrsize=absolute,type=ro
seg\tid=1,name=\"ZEROPAGE\",start=0x000000,size=0x0002,addrsize=zeropage,type=rw
span\tid=0,seg=0,start=0,size=3
span\tid=1,seg=0,start=3,size=2
span\tid=2,seg=0,start=8,size=1
span\tid=3,seg=1,start=0,size=0
sym\tid=0,name=\"main\",addrsize=absolute,scope=0,def=1,val=0x8400,seg=0,type=lab
sym\tid=1,name=\"TMP\",addrsize=zeropage,scope=0,def=2,val=0x0,seg=1,type=equ
sym\tid=2,name=\"__ZAP_else_1\",addrsize=absolute,scope=0,def=3,val=0x8403,seg=0,type=lab
";

    fn range(start: u16, end: u16) -> AddressRange {
        AddressRange::new(start, end).unwrap()
    }

    #[test]
    fn files_lines_and_labels_are_read() {
        let info = parse_debug_info(DEBUG).unwrap();
        assert_eq!(info.files.len(), 2);
        assert_eq!(info.files[0].name, "./src/main.s");
        assert_eq!(info.files[0].mtime, 0x6B24_49A1);
        assert_eq!(info.files[1].name, "./src/a, b.inc", "a comma in quotes");
        assert_eq!(
            info.lines_of(0).map(|line| line.line).collect::<Vec<_>>(),
            [3, 5],
            "line 7 made no bytes"
        );
        assert_eq!(
            info.line(0, 5).unwrap().ranges,
            [range(0x8403, 0x8404), range(0x8408, 0x8408)]
        );
        assert_eq!(info.labels.address_of("main"), Some(0x8400));
        assert_eq!(info.labels.address_of("TMP"), None, "an equate is no label");
        assert_eq!(info.labels.address_of("__ZAP_else_1"), None, "generated");
    }

    #[test]
    fn files_lines_with_code_and_their_starts() {
        let info = parse_debug_info(DEBUG).unwrap();
        assert_eq!(info.file_named("./src/main.s"), Some(0));
        assert_eq!(info.file_named("main.s"), Some(0), "the last part");
        assert_eq!(info.file_named("other.s"), None);
        assert_eq!(info.starts_of(0, 5), [0x8403, 0x8408], "two places");
        assert_eq!(info.starts_of(0, 4), Vec::<u16>::new());
        assert_eq!(
            info.line_with_code(0, 4),
            Some(5),
            "the next line with code"
        );
        assert_eq!(info.line_with_code(0, 6), None);
        let mut starts: Vec<u16> = info.all_starts().collect();
        starts.sort_unstable();
        starts.dedup();
        assert_eq!(starts, [0x8400, 0x8403, 0x8408]);
    }

    #[test]
    fn the_line_of_an_address() {
        let info = parse_debug_info(DEBUG).unwrap();
        // The line in the file wins over the macro line of the same bytes.
        assert_eq!(
            info.line_at(0x8401).map(|line| (line.file, line.line)),
            Some((0, 3))
        );
        assert_eq!(info.line_at(0x8408).map(|line| line.line), Some(5));
        assert_eq!(info.line_at(0x8405), None);
        assert_eq!(info.line_starting_at(0x8400).map(|line| line.line), Some(3));
        assert_eq!(info.line_starting_at(0x8401), None, "inside the line");
        assert_eq!(info.line_starting_at(0x8408).map(|line| line.line), Some(5));
    }

    #[test]
    fn what_is_not_a_debug_file_is_an_error() {
        assert_eq!(
            parse_debug_info("al 008000 .X\n").unwrap_err(),
            "not a debug file of ld65 (no `version`)",
            "a label file"
        );
        assert_eq!(
            parse_debug_info("version\tmajor=2,minor=0\nspan\tid=x,seg=0\n").unwrap_err(),
            "line 2: `span` without a number `id`"
        );
        assert_eq!(
            parse_debug_info("file\tid=0,name=\"a.s\"\n").unwrap_err(),
            "not a debug file of ld65 (no `version`)"
        );
        assert_eq!(
            parse_debug_info("version\tmajor=1,minor=0\n").unwrap_err(),
            "version 1.0 of the debug information; version 2 is read"
        );
        assert_eq!(
            parse_debug_info("version\tmajor=2,minor=0\nline\tid=0,file=4,line=1\n").unwrap_err(),
            "a line of the file 4, which is not there"
        );
    }

    #[test]
    fn the_debug_file_of_the_test_rom() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/g3");
        let text = std::fs::read_to_string(dir.join("g3test.dbg")).unwrap();
        let info = parse_debug_info(&text).unwrap();
        assert_eq!(info.files[0].name, "g3test.s");
        let labels = std::fs::read_to_string(dir.join("g3test.lbl")).unwrap();
        let labels = crate::formats::parse_labels(&labels).unwrap().labels;
        // Every label of the label file is a label of the debug file.
        for (address, name) in labels.iter() {
            assert_eq!(info.labels.address_of(name), Some(address), "{name}");
        }
        // The reset routine starts at its label, on a line of the source.
        let reset = labels.address_of("reset").unwrap();
        let line = info.line_starting_at(reset).unwrap();
        let source = std::fs::read_to_string(dir.join("g3test.s")).unwrap();
        let text = source.lines().nth(line.line as usize - 1).unwrap();
        assert!(
            !text.trim().is_empty() && !text.trim_start().starts_with(';'),
            "{text}"
        );
    }
}
