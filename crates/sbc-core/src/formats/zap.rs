//! The `.zap` source of an assembly written by `zapc`, the compiler of the
//! author's language Zap (plan step 49). `zapc` writes a comment before the
//! code of each line of the `.zap` source:
//!
//! ```text
//! ; -- Procedure MAIN --
//! _MAIN:
//! ; /home/…/src/bios.zap 26:     byte oldtmr = low(SYS_TMR)
//!     LDA _SYS_TMR
//!     STA _MAIN$OLDTMR
//! ```
//!
//! The code of the assembly belongs to the last such comment above it, up
//! to the next one, the header of the next procedure or function, or a
//! block of assembly (plan step 50). The start of a procedure before its
//! first comment (storing the parameters) belongs to that first line, so a
//! call stops on it. A block `asm ... end` of the `.zap` source, which
//! `zapc` copies between `; ASM_BLOCK_BEGIN` and `; ASM_BLOCK_END` without
//! comments, and the code after it up to the next comment belong to no
//! `.zap` line: they are shown and stepped in the assembly. With the lines
//! of the assembly in a debug file of ld65 this gives the address ranges of
//! each `.zap` line, as a [`DebugInfo`] of its own.

use std::collections::BTreeMap;
use std::path::Path;

use crate::address::AddressRange;
use crate::formats::{DebugInfo, Labels, SourceFile, SourceLine};

/// The file and line of a comment of `zapc` (`; <file>.zap <line>: …`);
/// `None` for any other line.
pub fn zap_comment(line: &str) -> Option<(&str, u32)> {
    let rest = line.trim_start().strip_prefix(';')?.trim_start();
    let end = rest.find(".zap ")? + ".zap".len();
    let file = &rest[..end];
    let after = &rest[end..].trim_start();
    let (number, _) = after.split_once(':')?;
    let number = number.parse::<u32>().ok().filter(|&number| number > 0)?;
    Some((file, number))
}

/// Whether the line is the header of a procedure or function of `zapc`
/// (`; -- Procedure MAIN --`, `; -- Function ACIA_WR --`).
pub fn procedure_header(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("; -- Procedure ") || line.starts_with("; -- Function ")
}

/// Whether the line starts a block of assembly copied by `zapc` from a
/// block `asm ... end` (`; ASM_BLOCK_BEGIN`).
pub fn asm_block(line: &str) -> bool {
    line.trim_start().starts_with("; ASM_BLOCK_BEGIN")
}

/// A line of a `.zap` source with the address ranges of its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZapLine {
    /// The file, as the comment names it.
    pub file: String,
    /// The line number, from 1.
    pub line: u32,
    /// The addresses of its code.
    pub ranges: Vec<AddressRange>,
}

/// The `.zap` lines of the assembly file `file` of `info` whose text is
/// `text`: the comments of `zapc` with the ranges of the assembly lines
/// below them (and of the start of the procedure above the first one). A
/// `.zap` line whose comment comes more than once collects the ranges of
/// every place.
pub fn zap_lines(info: &DebugInfo, file: usize, text: &str) -> Vec<ZapLine> {
    // The ranges of each line of the assembly.
    let mut assembly: BTreeMap<u32, Vec<AddressRange>> = BTreeMap::new();
    for line in info.lines_of(file) {
        assembly
            .entry(line.line)
            .or_default()
            .extend(line.ranges.iter().copied());
    }
    let mut lines: BTreeMap<(String, u32), Vec<AddressRange>> = BTreeMap::new();
    let mut current: Option<(String, u32)> = None;
    // The start of the procedure, for its first line; `None` outside it.
    let mut start: Option<Vec<AddressRange>> = None;
    for (index, line) in text.lines().enumerate() {
        if let Some((zap, number)) = zap_comment(line) {
            let key = (zap.to_string(), number);
            if let Some(ranges) = start.take() {
                lines.entry(key.clone()).or_default().extend(ranges);
            }
            current = Some(key);
            continue;
        }
        if procedure_header(line) {
            current = None;
            start = Some(Vec::new());
            continue;
        }
        if asm_block(line) {
            current = None;
            start = None;
            continue;
        }
        let Some(ranges) = assembly.get(&(index as u32 + 1)) else {
            continue;
        };
        if let Some(key) = &current {
            lines.entry(key.clone()).or_default().extend(ranges);
        } else if let Some(start) = &mut start {
            start.extend(ranges);
        }
    }
    lines
        .into_iter()
        .map(|((file, line), mut ranges)| {
            ranges.sort_by_key(|range| range.start());
            ZapLine {
                file,
                line,
                ranges: joined(&ranges),
            }
        })
        .collect()
}

/// Ranges that follow one another joined into one: a place of the code of
/// a `.zap` line is the code of several assembly lines in a row (stepping
/// and breakpoints stop at the start of each place, not of each assembly
/// line).
fn joined(ranges: &[AddressRange]) -> Vec<AddressRange> {
    let mut places: Vec<AddressRange> = Vec::new();
    for range in ranges {
        match places.last_mut() {
            Some(last)
                if u32::from(range.start()) <= u32::from(last.end()) + 1
                    && range.end() >= last.end() =>
            {
                *last = AddressRange::new(last.start(), range.end()).expect("a range");
            }
            Some(last) if range.end() <= last.end() => {}
            _ => places.push(*range),
        }
    }
    places
}

/// The `.zap` lines as a debug file of their own, and the path of each of
/// its files (as the comments name them). A file is named by the last part
/// of its path (`bios.zap`), or by the whole path when another file has the
/// same last part.
pub fn zap_debug_info(lines: &[ZapLine]) -> (DebugInfo, Vec<String>) {
    let mut paths: Vec<String> = lines.iter().map(|line| line.file.clone()).collect();
    paths.sort();
    paths.dedup();
    let last = |path: &str| {
        Path::new(path).file_name().map_or_else(
            || path.to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let names: Vec<String> = paths
        .iter()
        .map(|path| {
            let name = last(path);
            let shared = paths.iter().filter(|other| last(other) == name).count() > 1;
            if shared { path.clone() } else { name }
        })
        .collect();
    let files = names
        .iter()
        .map(|name| SourceFile {
            name: name.clone(),
            size: 0,
            mtime: 0,
        })
        .collect();
    let mut source_lines: Vec<SourceLine> = lines
        .iter()
        .filter(|line| !line.ranges.is_empty())
        .map(|line| SourceLine {
            file: paths
                .iter()
                .position(|path| *path == line.file)
                .unwrap_or(0),
            line: line.line,
            kind: 0,
            count: 0,
            ranges: line.ranges.clone(),
        })
        .collect();
    source_lines.sort_by_key(|line| (line.file, line.line));
    (
        DebugInfo {
            files,
            lines: source_lines,
            labels: Labels::new(),
        },
        paths,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::parse_debug_info;

    #[test]
    fn the_comments_of_zapc() {
        assert_eq!(
            zap_comment("; /home/u/src/bios.zap 15:     VGA_INIT()  "),
            Some(("/home/u/src/bios.zap", 15))
        );
        assert_eq!(
            zap_comment("; my files/a.zap 2: x"),
            Some(("my files/a.zap", 2))
        );
        assert_eq!(zap_comment("; a comment: 12 apples"), None);
        assert_eq!(zap_comment("\tJSR _INIT"), None);
        assert_eq!(zap_comment("; bios.zap x: y"), None);
        assert!(procedure_header("; -- Procedure MAIN --"));
        assert!(procedure_header("; -- Function ACIA_WR --"));
        assert!(!procedure_header(
            "; ---------------------------------------"
        ));
    }

    /// An assembly in the manner of `zapc` and its debug file: assembly
    /// lines 5, 6, 9, 11-12, 14-15 and 17 have code.
    const ASSEMBLY: &str = "\
; Generated
; -- Procedure MAIN --
_MAIN:
; /src/a.zap 3:     x = 1
\tLDA #1
\tSTA x
; -- Procedure SUB --
_SUB:
\tLDX #0
; /src/b.zap 7:     y = 2
\tLDY #2
\tRTS
; ASM_BLOCK_BEGIN
\tnop
\tnop
; ASM_BLOCK_END
\tRTS
; /src/a.zap 3:     x = 1
";

    fn debug() -> DebugInfo {
        let text = "\
version\tmajor=2,minor=0
file\tid=0,name=\"main.s\",size=1,mtime=0x1,mod=0
seg\tid=0,name=\"CODE\",start=0x008000,size=0x0010,addrsize=absolute,type=ro
span\tid=0,seg=0,start=0,size=2
span\tid=1,seg=0,start=2,size=2
span\tid=2,seg=0,start=4,size=2
span\tid=3,seg=0,start=6,size=2
span\tid=4,seg=0,start=8,size=1
span\tid=5,seg=0,start=9,size=1
span\tid=6,seg=0,start=10,size=1
span\tid=7,seg=0,start=11,size=1
line\tid=0,file=0,line=5,span=0
line\tid=1,file=0,line=6,span=1
line\tid=2,file=0,line=9,span=2
line\tid=3,file=0,line=11,span=3
line\tid=4,file=0,line=12,span=4
line\tid=5,file=0,line=14,span=5
line\tid=6,file=0,line=15,span=6
line\tid=7,file=0,line=17,span=7
";
        parse_debug_info(text).unwrap()
    }

    #[test]
    fn the_code_goes_to_the_last_comment_above_it() {
        let lines = zap_lines(&debug(), 0, ASSEMBLY);
        let range = |start, end| AddressRange::new(start, end).unwrap();
        assert_eq!(
            lines,
            [
                ZapLine {
                    file: "/src/a.zap".to_string(),
                    line: 3,
                    ranges: vec![range(0x8000, 0x8003)],
                },
                ZapLine {
                    file: "/src/b.zap".to_string(),
                    line: 7,
                    ranges: vec![range(0x8004, 0x8008)],
                },
            ],
            "the start `LDX #0` after the header belongs to the first line of the \
             procedure; the code of assembly lines in a row is one place; the block of \
             assembly and the `RTS` after it belong to no line"
        );
        let (info, paths) = zap_debug_info(&lines);
        assert_eq!(paths, ["/src/a.zap", "/src/b.zap"]);
        assert_eq!(info.files[0].name, "a.zap");
        assert_eq!(info.line_at(0x8002).map(|line| line.line), Some(3));
        assert_eq!(info.line_at(0x8004).map(|line| line.line), Some(7));
        assert_eq!(info.starts_of(1, 7), [0x8004], "a call stops on the line");
        for address in 0x8009..=0x800B {
            assert_eq!(info.line_at(address), None, "${address:04X}");
        }
    }

    #[test]
    fn a_procedure_without_lines_gives_its_start_to_none() {
        // The start of SUB is followed by the header of the next procedure:
        // it is not given to a line of another one.
        let text = "\
; -- Procedure SUB --
_SUB:
\tLDX #0
; -- Procedure MAIN --
; /src/a.zap 3:     x = 1
\tLDA #1
";
        let info = parse_debug_info(
            "\
version\tmajor=2,minor=0
file\tid=0,name=\"main.s\",size=1,mtime=0x1,mod=0
seg\tid=0,name=\"CODE\",start=0x008000,size=0x0004,addrsize=absolute,type=ro
span\tid=0,seg=0,start=0,size=2
span\tid=1,seg=0,start=2,size=2
line\tid=0,file=0,line=3,span=0
line\tid=1,file=0,line=6,span=1
",
        )
        .unwrap();
        let lines = zap_lines(&info, 0, text);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].ranges,
            [AddressRange::new(0x8002, 0x8003).unwrap()]
        );
        assert!(asm_block("; ASM_BLOCK_BEGIN"));
        assert!(!asm_block("; ASM_BLOCK_END"));
    }

    #[test]
    fn places_in_a_row_are_joined() {
        let range = |start, end| AddressRange::new(start, end).unwrap();
        assert_eq!(
            joined(&[
                range(0, 1),
                range(2, 3),
                range(6, 7),
                range(6, 6),
                range(8, 9)
            ]),
            [range(0, 3), range(6, 9)]
        );
    }

    #[test]
    fn files_of_the_same_name_keep_their_paths() {
        let line = |file: &str| ZapLine {
            file: file.to_string(),
            line: 1,
            ranges: vec![AddressRange::new(0x8000, 0x8000).unwrap()],
        };
        let (info, _) = zap_debug_info(&[line("/a/x.zap"), line("/b/x.zap"), line("/b/y.zap")]);
        let names: Vec<&str> = info.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["/a/x.zap", "/b/x.zap", "y.zap"]);
    }
}
