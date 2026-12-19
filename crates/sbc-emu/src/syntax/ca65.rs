//! The syntax of the assembler ca65 (plan step 53), a line at a time. What
//! a word is depends on its place: the first word of a statement is a
//! label, an instruction or a macro, a word in an operand is a name, even
//! if it looks like an instruction.

use std::collections::HashSet;
use std::sync::LazyLock;

use sbc_core::cpu::CpuKind;

use super::{Kind, Piece};

/// The instructions of the 65C02 (those of the 6502 among them), in
/// capitals, with the other names ca65 has for `INC A` and `DEC A`.
static INSTRUCTIONS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    CpuKind::Wdc65c02
        .opcodes()
        .iter()
        .flatten()
        .map(|info| info.mnemonic.as_str())
        .chain(["INA", "DEA"])
        .collect()
});

/// How many bytes from the start of `text` satisfy `wanted`.
fn count(text: &str, wanted: impl Fn(u8) -> bool) -> usize {
    text.bytes().take_while(|&byte| wanted(byte)).count()
}

/// The length of the name at the start of `text`, 0 if there is none. A
/// name may have `$` in it (`.feature dollar_in_identifiers`, as `zapc`
/// writes `_MAIN$OLDTMR`).
fn name_length(text: &str) -> usize {
    let first = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'@');
    if text.bytes().next().is_some_and(first) {
        count(text, |byte| {
            first(byte) || byte.is_ascii_digit() || byte == b'$'
        })
    } else {
        0
    }
}

/// The length of the number at the start of `text`, 0 if there is none:
/// `$FF`, `%1010`, `10`, `0FFh`.
fn number_length(text: &str) -> usize {
    let digits = |prefix: usize, wanted: fn(u8) -> bool| match count(&text[prefix..], wanted) {
        0 => 0,
        digits => prefix + digits,
    };
    match text.as_bytes().first() {
        Some(b'$') => digits(1, |byte| byte.is_ascii_hexdigit()),
        Some(b'%') => digits(1, |byte| matches!(byte, b'0' | b'1')),
        Some(b'0'..=b'9') => {
            let hex = digits(0, |byte| byte.is_ascii_hexdigit());
            let rest = &text[hex..];
            if rest.starts_with(['h', 'H']) && name_length(rest) <= 1 {
                hex + 1
            } else {
                digits(0, |byte| byte.is_ascii_digit())
            }
        }
        _ => 0,
    }
}

/// The length of the string or the character at the start of `text`, 0 if
/// there is none. A string without its end goes to the end of the line.
fn string_length(text: &str) -> usize {
    let mut chars = text.char_indices();
    match chars.next() {
        Some((_, '"')) => text[1..].find('"').map_or(text.len(), |end| end + 2),
        Some((_, '\'')) => match (chars.next(), chars.next()) {
            (Some(_), Some((end, '\''))) => end + 1,
            _ => 0,
        },
        _ => 0,
    }
}

/// The coloured pieces of `line`, in order.
pub fn pieces(line: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = 0;
    // At the start of a statement, after its labels.
    let mut start = true;
    while let Some(char) = line[at..].chars().next() {
        let rest = &line[at..];
        if char.is_whitespace() {
            at += char.len_utf8();
            continue;
        }
        let (length, kind) = if char == ';' {
            (rest.len(), Some(Kind::Comment))
        } else if let length @ 1.. = string_length(rest) {
            (length, Some(Kind::String))
        } else if let length @ 1.. = number_length(rest) {
            (length, Some(Kind::Number))
        } else if char == '.' && name_length(&rest[1..]) > 0 {
            (1 + name_length(&rest[1..]), Some(Kind::Directive))
        } else if let length @ 1.. = name_length(rest) {
            let word = &rest[..length];
            let space = count(&rest[length..], |byte| byte == b' ');
            let after = &rest[length + space..];
            // `bne :-` goes to a label without a name; it is not the label
            // `bne`.
            let target = space > 0 && (after.starts_with(":+") || after.starts_with(":-"));
            let colon = after.starts_with(':')
                && !after.starts_with("::")
                && !after.starts_with(":=")
                && !target;
            if !start {
                (length, None)
            } else if colon {
                // A label; a statement may follow.
                pieces.push(Piece {
                    kind: Kind::Label,
                    start: at,
                    end: at + length + space + 1,
                });
                at += length + space + 1;
                continue;
            } else if after.starts_with(['=', '.']) || after.starts_with(":=") {
                // A constant, or a member of a `.struct` (`count .byte`).
                (length, Some(Kind::Label))
            } else if INSTRUCTIONS.contains(word.to_ascii_uppercase().as_str()) {
                (length, Some(Kind::Instruction))
            } else {
                (length, Some(Kind::Function))
            }
        } else if char == ':' && start {
            // A label without a name.
            pieces.push(Piece {
                kind: Kind::Label,
                start: at,
                end: at + 1,
            });
            at += 1;
            continue;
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
        start = false;
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::runs;
    use Kind::{Comment, Directive, Function, Instruction, Label, Number, String};

    /// The coloured pieces of `line` with their texts.
    fn found(line: &str) -> Vec<(&str, Kind)> {
        runs(line, &pieces(line))
            .into_iter()
            .filter_map(|(text, kind)| Some((text, kind?)))
            .collect()
    }

    #[test]
    fn instructions_in_both_cases_and_of_both_processors() {
        for word in [
            "lda", "LDA", "Sei", "stz", "bra", "phx", "wai", "rmb0", "BBS7", "ina",
        ] {
            assert_eq!(found(&format!("  {word} x")), [(word, Instruction)]);
        }
        // In an operand it is a name; an unknown first word is a macro.
        assert_eq!(found(" jsr inc"), [("jsr", Instruction)]);
        assert_eq!(found(" .word lda"), [(".word", Directive)]);
        assert_eq!(
            found("  ADD_JMPT RESB_VECT, \"Reset; entry point.\" ; x"),
            [
                ("ADD_JMPT", Function),
                ("\"Reset; entry point.\"", String),
                ("; x", Comment),
            ]
        );
    }

    #[test]
    fn labels_and_constants() {
        assert_eq!(
            found("CNTL:  .res 1"),
            [("CNTL:", Label), (".res", Directive), ("1", Number)]
        );
        assert_eq!(found("@1: bne @1"), [("@1:", Label), ("bne", Instruction)]);
        assert_eq!(found(": dex"), [(":", Label), ("dex", Instruction)]);
        assert_eq!(found(" bne :-"), [("bne", Instruction)]);
        assert_eq!(found(" jeq :++ ; x"), [("jeq", Function), ("; x", Comment)]);
        assert_eq!(
            found("last : rts"),
            [("last :", Label), ("rts", Instruction)]
        );
        assert_eq!(found("_A$VAL = __SLOT_2"), [("_A$VAL", Label)]);
        assert_eq!(found("SIZE := B - A"), [("SIZE", Label)]);
        assert_eq!(
            found("_INC_   .set 1"),
            [("_INC_", Label), (".set", Directive), ("1", Number)]
        );
        assert_eq!(
            found("count .byte"),
            [("count", Label), (".byte", Directive)]
        );
        // A scope is no label.
        assert_eq!(found(" lda screen::x"), [("lda", Instruction)]);
    }

    #[test]
    fn numbers_strings_and_characters() {
        assert_eq!(
            found(" .byte $fF,%0110,10,0FFh,'A',';',\"a\""),
            [
                (".byte", Directive),
                ("$fF", Number),
                ("%0110", Number),
                ("10", Number),
                ("0FFh", Number),
                ("'A'", String),
                ("';'", String),
                ("\"a\"", String),
            ]
        );
        assert_eq!(found(" lda #<$12"), [("lda", Instruction), ("$12", Number)]);
        // The part of a name after `$` is no number, nor are its digits.
        assert_eq!(found(" sta _F$AB1"), [("sta", Instruction)]);
        assert_eq!(found(" lda x1+2"), [("lda", Instruction), ("2", Number)]);
        // A string without its end.
        assert_eq!(
            found(" .byte \"ab ; c"),
            [(".byte", Directive), ("\"ab ; c", String)]
        );
    }

    #[test]
    fn every_line_keeps_its_text() {
        // Other letters, an apostrophe, signs alone: nothing is lost, the
        // pieces follow one another.
        for line in [
            "; příliš žluťoučký kůň",
            " .byte \"ěš\", 'ř' ; č",
            "ž = $",
            " lda '",
            " % $ ' . : ::",
            "\\",
            "",
            "   ",
        ] {
            let all = pieces(line);
            let texts: Vec<&str> = runs(line, &all).iter().map(|(text, _)| *text).collect();
            assert_eq!(texts.concat(), line);
            assert!(all.iter().all(|piece| piece.start < piece.end), "{line}");
            assert!(
                all.windows(2).all(|two| two[0].end <= two[1].start),
                "{line}"
            );
        }
    }
}
