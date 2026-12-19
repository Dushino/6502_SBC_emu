//! The syntax of the language Zap (plan step 54), as the tokenizer of its
//! compiler `zapc` reads it: words in any case, comments `/* ... */` over
//! several lines, blocks `asm ... end` and bodies of procedures with `#asm`
//! in the assembly of ca65.

use super::{Kind, Piece, ca65, count};

/// The keywords.
const KEYWORDS: [&str; 22] = [
    "proc", "func", "struct", "union", "enum", "if", "else", "elseif", "end", "for", "to", "step",
    "while", "repeat", "until", "switch", "case", "default", "return", "break", "continue", "asm",
];

/// The functions the compiler has built in; keywords only before `(`, as
/// the tokenizer knows them as names.
const BUILT_IN: [&str; 7] = ["low", "high", "loww", "highw", "sizeof", "peek", "poke"];

/// The types and what stands before them.
const TYPES: [&str; 7] = [
    "byte", "word", "long", "const", "static", "volatile", "port",
];

/// The directives; any other word after a dot is a member (`FLAGS.ON`).
const DIRECTIVES: [&str; 11] = [
    ".module", ".include", ".define", ".undef", ".ifdef", ".ifndef", ".else", ".endif", ".error",
    ".warning", ".info",
];

/// Whether `word` is one of `words`, in any case.
fn is_one_of(word: &str, words: &[&str]) -> bool {
    words.iter().any(|known| word.eq_ignore_ascii_case(known))
}

/// What the text at the start of a line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The program.
    Code,
    /// A comment `/* ... */`.
    Comment,
    /// A block of assembly, up to a line with `end` alone.
    Assembly,
}

/// The length of the name at the start of `text`, 0 if there is none.
fn name_length(text: &str) -> usize {
    let first = |byte: u8| byte.is_ascii_alphabetic() || byte == b'_';
    if text.bytes().next().is_some_and(first) {
        count(text, |byte| first(byte) || byte.is_ascii_digit())
    } else {
        0
    }
}

/// The length of the number at the start of `text`, 0 if there is none:
/// `$FF`, `%1010`, `0xFF`, `0b1010`, `10`.
fn number_length(text: &str) -> usize {
    let binary = |byte: u8| matches!(byte, b'0' | b'1');
    let prefixed = |prefix: usize, digits: usize| if digits > 0 { prefix + digits } else { 0 };
    let hex = |prefix: usize| {
        let digits = count(&text[prefix..], |byte| byte.is_ascii_hexdigit());
        prefixed(prefix, digits)
    };
    let length = match text.as_bytes() {
        [b'$', ..] => hex(1),
        [b'%', ..] => prefixed(1, count(&text[1..], binary)),
        [b'0', b'x' | b'X', ..] => hex(2),
        [b'0', b'b' | b'B', ..] => prefixed(2, count(&text[2..], binary)),
        _ => 0,
    };
    if length > 0 {
        length
    } else {
        count(text, |byte| byte.is_ascii_digit())
    }
}

/// The length of the string or the character at the start of `text`, 0 if
/// there is none; both with escapes (`\"`, `\n`, `\x41`). A string without
/// its end goes to the end of the line.
fn string_length(text: &str) -> usize {
    let mut chars = text.char_indices();
    match chars.next() {
        Some((_, '"')) => {
            while let Some((at, char)) = chars.next() {
                match char {
                    '\\' => {
                        chars.next();
                    }
                    '"' => return at + 1,
                    _ => {}
                }
            }
            text.len()
        }
        Some((_, '\'')) => {
            let escaped = matches!(chars.next(), Some((_, '\\')));
            if escaped {
                chars.next();
            }
            let at = chars.next().map_or(text.len(), |(at, _)| at);
            // The digits of `\x41`, `\101`, `\b01000001`.
            let digits = if escaped {
                count(&text[at..], |byte| byte.is_ascii_hexdigit())
            } else {
                0
            };
            let end = at + digits;
            if text[end..].starts_with('\'') {
                end + 1
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// The coloured pieces of a line of a block of assembly from the byte `at`
/// on, and whether the line ends the block: it has `end` alone, a comment
/// may follow.
fn assembly(line: &str, at: usize, pieces: &mut Vec<Piece>) -> bool {
    let text = &line[at..];
    let code = text.split(';').next().unwrap_or_default();
    let last = code.trim().eq_ignore_ascii_case("end");
    if last {
        let start = at + code.len() - code.trim_start().len();
        pieces.push(Piece {
            kind: Kind::Keyword,
            start,
            end: start + code.trim().len(),
        });
        if code.len() < text.len() {
            pieces.push(Piece {
                kind: Kind::Comment,
                start: at + code.len(),
                end: line.len(),
            });
        }
    } else {
        pieces.extend(ca65::pieces(text).into_iter().map(|piece| Piece {
            start: at + piece.start,
            end: at + piece.end,
            ..piece
        }));
    }
    last
}

/// The coloured pieces of `line`, in order; `state` is that at its start,
/// and then that at the start of the next line.
fn line_pieces(line: &str, state: &mut State) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = 0;
    // `#asm` in the header of a procedure: its body, from the next line on.
    let mut body = false;
    while let Some(char) = line[at..].chars().next() {
        let rest = &line[at..];
        if *state == State::Assembly {
            if assembly(line, at, &mut pieces) {
                *state = State::Code;
            }
            break;
        }
        let comment = *state == State::Comment;
        let (length, kind) = if comment || rest.starts_with("/*") {
            let inside = if comment { 0 } else { 2 };
            let end = rest[inside..].find("*/");
            *state = if end.is_some() {
                State::Code
            } else {
                State::Comment
            };
            let length = end.map_or(rest.len(), |end| inside + end + 2);
            (length, Some(Kind::Comment))
        } else if char == ';' {
            (rest.len(), Some(Kind::Comment))
        } else if let length @ 1.. = string_length(rest) {
            (length, Some(Kind::String))
        } else if let length @ 1.. = number_length(rest) {
            (length, Some(Kind::Number))
        } else if char == '#' && name_length(&rest[1..]) > 0 {
            let length = 1 + name_length(&rest[1..]);
            body |= rest[..length].eq_ignore_ascii_case("#asm");
            (length, Some(Kind::Attribute))
        } else if char == '.' {
            let length = 1 + name_length(&rest[1..]);
            if is_one_of(&rest[..length], &DIRECTIVES) {
                (length, Some(Kind::Directive))
            } else {
                (1, None)
            }
        } else if let length @ 1.. = name_length(rest) {
            let word = &rest[..length];
            let call = rest[length..].trim_start().starts_with('(');
            let kind = if is_one_of(word, &TYPES) {
                Some(Kind::Type)
            } else if is_one_of(word, &KEYWORDS) || (call && is_one_of(word, &BUILT_IN)) {
                Some(Kind::Keyword)
            } else {
                call.then_some(Kind::Function)
            };
            if word.eq_ignore_ascii_case("asm") {
                // The block starts behind the word.
                *state = State::Assembly;
            }
            (length, kind)
        } else {
            (char.len_utf8(), None)
        };
        if let Some(kind) = kind {
            pieces.push(Piece {
                kind,
                start: at,
                end: at + length,
            });
        }
        at += length;
    }
    if body {
        *state = State::Assembly;
    }
    pieces
}

/// The coloured pieces of each of the `lines` of a file.
pub fn pieces(lines: &[String]) -> Vec<Vec<Piece>> {
    let mut state = State::Code;
    lines
        .iter()
        .map(|line| line_pieces(line, &mut state))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::runs;
    use Kind::{
        Attribute, Comment, Directive, Function, Instruction, Keyword, Label, Number, String, Type,
    };

    /// The coloured pieces of each line of `text` with their texts.
    fn found(text: &str) -> Vec<Vec<(&str, Kind)>> {
        let lines: Vec<_> = text.lines().map(str::to_string).collect();
        text.lines()
            .zip(pieces(&lines))
            .map(|(line, pieces)| {
                runs(line, &pieces)
                    .into_iter()
                    .filter_map(|(text, kind)| Some((text, kind?)))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn words_in_any_case() {
        assert_eq!(
            found("PROC VGA_Init(Byte x, word y) #keep #NoExport ; x")[0],
            [
                ("PROC", Keyword),
                ("VGA_Init", Function),
                ("Byte", Type),
                ("word", Type),
                ("#keep", Attribute),
                ("#NoExport", Attribute),
                ("; x", Comment),
            ]
        );
        assert_eq!(
            found("if mode & FLAGS.ON")[0],
            [("if", Keyword)],
            "a member is a name"
        );
        assert_eq!(found("ends = endless + step_1")[0], []);
        // Built in only as a function.
        assert_eq!(
            found("low = low (x) + Sizeof(T)")[0],
            [("low", Keyword), ("Sizeof", Keyword)]
        );
        assert_eq!(
            found(".include \"a.zap\"")[0],
            [(".include", Directive), ("\"a.zap\"", String)]
        );
        assert_eq!(found("x = a .else")[0], [(".else", Directive)]);
        assert_eq!(found("ACIA.CONTROL = 1")[0], [("1", Number)]);
    }

    #[test]
    fn numbers_characters_and_strings() {
        assert_eq!(
            found("x = $fF+%01 + 0x1F+0b11 + 10 % y")[0],
            [
                ("$fF", Number),
                ("%01", Number),
                ("0x1F", Number),
                ("0b11", Number),
                ("10", Number),
            ]
        );
        assert_eq!(
            found(r#"x = 'A' ';' '\'' '\\' '\n' '\x41' '\101' '\b0101' "a\"; b" ; c"#)[0],
            [
                ("'A'", String),
                ("';'", String),
                (r"'\''", String),
                (r"'\\'", String),
                (r"'\n'", String),
                (r"'\x41'", String),
                (r"'\101'", String),
                (r"'\b0101'", String),
                (r#""a\"; b""#, String),
                ("; c", Comment),
            ]
        );
        assert_eq!(found("x1 = 0xg")[0], [("0", Number)]);
    }

    #[test]
    fn a_comment_goes_over_several_lines() {
        assert_eq!(
            found("a = 1 /* x\n  end ; \"\n\n y */ b = 2 /* z */ c = 3 /*/ d\n*/ end"),
            [
                vec![("1", Number), ("/* x", Comment)],
                vec![("  end ; \"", Comment)],
                vec![],
                vec![
                    (" y */", Comment),
                    ("2", Number),
                    ("/* z */", Comment),
                    ("3", Number),
                    ("/*/ d", Comment),
                ],
                vec![("*/", Comment), ("end", Keyword)],
            ]
        );
        // In a comment of one line it does not start.
        assert_eq!(found("; /*\nend")[1], [("end", Keyword)]);
    }

    #[test]
    fn a_block_of_assembly() {
        let text = "\
    asm ; sei
loop:   lda #$FF  ; end
        bne end
    END ; asm
    end";
        assert_eq!(
            found(text),
            [
                vec![("asm", Keyword), ("; sei", Comment)],
                vec![
                    ("loop:", Label),
                    ("lda", Instruction),
                    ("$FF", Number),
                    ("; end", Comment),
                ],
                vec![("bne", Instruction)],
                vec![("END", Keyword), ("; asm", Comment)],
                vec![("end", Keyword)],
            ]
        );
        // The body of a procedure with `#asm`.
        assert_eq!(
            found("proc f() #asm #keep ; x\n  .segment \"A\"\nend\nif x"),
            [
                vec![
                    ("proc", Keyword),
                    ("f", Function),
                    ("#asm", Attribute),
                    ("#keep", Attribute),
                    ("; x", Comment),
                ],
                vec![(".segment", Directive), ("\"A\"", String)],
                vec![("end", Keyword)],
                vec![("if", Keyword)],
            ]
        );
    }

    #[test]
    fn every_line_keeps_its_text() {
        let text = "; příliš\nx = \"ž\nž 'ř' ' '\\ ' # . $ % 0x _ /\n/* ě\nč */ asm ů\nž\n end";
        let lines: Vec<_> = text.lines().map(str::to_string).collect();
        for (line, pieces) in lines.iter().zip(pieces(&lines)) {
            let texts: Vec<&str> = runs(line, &pieces).iter().map(|(text, _)| *text).collect();
            assert_eq!(&texts.concat(), line);
            assert!(pieces.iter().all(|piece| piece.start < piece.end), "{line}");
            assert!(
                pieces.windows(2).all(|two| two[0].end <= two[1].start),
                "{line}"
            );
        }
    }
}
