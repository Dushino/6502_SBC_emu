//! The syntax of the source files in colours (plan step 53): the coloured
//! pieces of each line, found once when the sources are read. The colours
//! are in [`crate::theme`]; `disassembly_panel::code_line` draws them.

mod ca65;

use std::path::Path;

use crate::source_panel::expand_tabs;

/// What a coloured piece of a line is. The rest of a line (names,
/// operators) has the usual colour of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A comment.
    Comment,
    /// An instruction of the 6502 or 65C02.
    Instruction,
    /// A directive of the assembler (`.segment`).
    Directive,
    /// A macro called.
    Function,
    /// A label or a constant where it is defined.
    Label,
    /// A number.
    Number,
    /// A string or a character.
    String,
}

/// A coloured piece of a line: the bytes from `start` to `end` (not
/// included) of the line with its tabs expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// What it is.
    pub kind: Kind,
    /// Its first byte.
    pub start: usize,
    /// The byte behind it.
    pub end: usize,
}

/// The extensions of assembly files of ca65.
const ASSEMBLY: [&str; 5] = ["s", "asm", "inc", "a65", "mac"];

/// The pieces of each of the `lines` of the file `name`, whose extension
/// tells its language; nothing for a file in another language (a `.c` in
/// the debug file of a program of cc65).
pub fn pieces(name: &str, lines: &[String]) -> Vec<Vec<Piece>> {
    let extension = Path::new(name).extension().unwrap_or_default();
    let assembly = ASSEMBLY
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known));
    if !assembly {
        return Vec::new();
    }
    lines
        .iter()
        .map(|line| ca65::pieces(&expand_tabs(line)))
        .collect()
}

/// `text` cut into its `pieces` and what lies between them, in order.
pub fn runs<'a>(text: &'a str, pieces: &[Piece]) -> Vec<(&'a str, Option<Kind>)> {
    let mut runs = Vec::new();
    let mut done = 0;
    for piece in pieces {
        let (Some(between), Some(run)) = (
            text.get(done..piece.start),
            text.get(piece.start..piece.end),
        ) else {
            break;
        };
        if !between.is_empty() {
            runs.push((between, None));
        }
        runs.push((run, Some(piece.kind)));
        done = piece.end;
    }
    if done < text.len() {
        runs.push((&text[done..], None));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_tells_the_language() {
        let lines = ["\tlda #1".to_string()];
        for name in ["./src/bios.s", "a.INC", "lib/x.asm"] {
            let found = pieces(name, &lines);
            assert_eq!(found[0][0].kind, Kind::Instruction, "{name}");
            assert_eq!(found[0][0].start, 8, "the tab expanded");
        }
        for name in ["main.c", "noextension", ""] {
            assert!(pieces(name, &lines).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_line_is_cut_into_runs() {
        let piece = |kind, start, end| Piece { kind, start, end };
        let text = "  lda #1 ; x";
        let pieces = [
            piece(Kind::Instruction, 2, 5),
            piece(Kind::Number, 7, 8),
            piece(Kind::Comment, 9, 12),
        ];
        assert_eq!(
            runs(text, &pieces),
            [
                ("  ", None),
                ("lda", Some(Kind::Instruction)),
                (" #", None),
                ("1", Some(Kind::Number)),
                (" ", None),
                ("; x", Some(Kind::Comment)),
            ]
        );
        assert_eq!(runs("abc", &[]), [("abc", None)]);
        assert!(runs("", &[]).is_empty());
        // Pieces of another text do not break anything.
        assert_eq!(runs("ab", &pieces), [("ab", None)]);
    }
}
