//! Addresses entered by the user: a number, a label or a source line
//! (specification, section 9.4).
//!
//! Numbers are written as in the configuration file: `$8400`
//! (hexadecimal), `%1000` (binary) or `33792` (decimal). A label may be
//! followed by an offset: `_CH_PTR+1`, `TABLE-2`. A source line of a debug
//! file of ld65 is its file and number: `bios.s:42`, `./src/bios.s:42`.

use std::fmt;

use crate::formats::Labels;

/// An address as the user entered it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    /// A plain address.
    Address(u16),
    /// A label with an offset; the address comes from the labels loaded.
    Label {
        /// Name of the label.
        name: String,
        /// Added to the label's address.
        offset: i32,
    },
    /// A line of a source file of a debug file of ld65; its addresses come
    /// from the debug files loaded (a line may have code in several
    /// places).
    Source {
        /// The file, as the debug file names it (or its last part, until a
        /// debug file tells the whole name).
        file: String,
        /// The line number, from 1.
        line: u32,
    },
}

/// What gives the addresses of labels and source lines: the labels alone,
/// or with the debug files of a machine.
pub trait Resolve {
    /// The address of the label `name`.
    fn label(&self, name: &str) -> Option<u16>;

    /// The addresses of the line `line` of `file` (the start of each place
    /// with its code); none for a line without code or an unknown file.
    fn line(&self, file: &str, line: u32) -> Vec<u16> {
        let _ = (file, line);
        Vec::new()
    }

    /// The source line a breakpoint on `line` of `file` goes to: the file
    /// as the debug file names it, and the line itself or the next line
    /// with code; `None` for an unknown file or no code from there on.
    fn line_with_code(&self, file: &str, line: u32) -> Option<(String, u32)> {
        let _ = (file, line);
        None
    }
}

impl Resolve for Labels {
    fn label(&self, name: &str) -> Option<u16> {
        self.address_of(name)
    }
}

impl Location {
    /// The address, using `symbols` for a label or a source line (its
    /// first place); `None` if the label is not known or the line has no
    /// code. The result wraps at `$FFFF`.
    pub fn resolve(&self, symbols: &dyn Resolve) -> Option<u16> {
        self.addresses(symbols).first().copied()
    }

    /// All its addresses: one for an address or a label, one per place of
    /// the code of a source line; none if not known.
    pub fn addresses(&self, symbols: &dyn Resolve) -> Vec<u16> {
        match self {
            Location::Address(address) => vec![*address],
            Location::Label { name, offset } => symbols
                .label(name)
                .map(|address| (i32::from(address) + offset) as u16)
                .into_iter()
                .collect(),
            Location::Source { file, line } => symbols.line(file, *line),
        }
    }

    /// Whether it is a source line.
    pub fn is_source(&self) -> bool {
        matches!(self, Location::Source { .. })
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::Address(address) => write!(f, "${address:04X}"),
            Location::Label { name, offset: 0 } => write!(f, "{name}"),
            Location::Label { name, offset } if *offset > 0 => write!(f, "{name}+{offset}"),
            Location::Label { name, offset } => write!(f, "{name}{offset}"),
            Location::Source { file, line } => write!(f, "{file}:{line}"),
        }
    }
}

/// Reads a number: `$` hexadecimal, `%` binary or decimal.
fn parse_number(text: &str) -> Result<u32, String> {
    let (digits, radix) = if let Some(hex) = text.strip_prefix('$') {
        (hex, 16)
    } else if let Some(binary) = text.strip_prefix('%') {
        (binary, 2)
    } else {
        (text, 10)
    };
    if digits.is_empty() || digits.starts_with('+') {
        return Err(format!("invalid number `{text}`"));
    }
    u32::from_str_radix(digits, radix).map_err(|_| format!("invalid number `{text}`"))
}

/// Reads an address, a label or a source line as the user typed it, e.g.
/// `$8400`, `_VGA_INIT`, `_CH_PTR+1` or `bios.s:42`. Whether the label or
/// the line exists is checked later, by [`Location::resolve`].
pub fn parse_location(text: &str) -> Result<Location, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("enter an address or a label".to_string());
    }
    // A source line: a file name, `:` and the line number.
    if let Some((file, line)) = text.rsplit_once(':')
        && !line.is_empty()
        && line.chars().all(|c| c.is_ascii_digit())
        && !file.trim().is_empty()
        && !file.ends_with(':')
    {
        let line = line
            .parse::<u32>()
            .ok()
            .filter(|&line| line > 0)
            .ok_or_else(|| format!("`{line}` is no line number"))?;
        return Ok(Location::Source {
            file: file.trim().to_string(),
            line,
        });
    }
    if text.starts_with(['$', '%']) || text.starts_with(|c: char| c.is_ascii_digit()) {
        let value = parse_number(text)?;
        let address = u16::try_from(value)
            .map_err(|_| format!("address `{text}` is too large (at most $FFFF)"))?;
        return Ok(Location::Address(address));
    }

    let (name, offset) = match text.find(['+', '-']) {
        Some(at) => {
            let sign = &text[at..=at];
            let digits = text[at + 1..].trim();
            if digits.is_empty() {
                return Err(format!("expected a number after `{sign}` in `{text}`"));
            }
            let number = parse_number(digits)?;
            let number = i32::try_from(number)
                .ok()
                .filter(|&number| number <= 0xFFFF)
                .ok_or_else(|| format!("offset in `{text}` is too large (at most $FFFF)"))?;
            let sign = if sign == "-" { -1 } else { 1 };
            (text[..at].trim(), sign * number)
        }
        None => (text, 0),
    };
    let valid = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '@' | '$'));
    if name.is_empty() {
        return Err(format!(
            "`{text}` does not start with an address or a label"
        ));
    }
    if !valid {
        return Err(format!("`{name}` is not a label name"));
    }
    Ok(Location::Label {
        name: name.to_string(),
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(name: &str, offset: i32) -> Location {
        Location::Label {
            name: name.to_string(),
            offset,
        }
    }

    #[test]
    fn source_lines() {
        let source = |file: &str, line| Location::Source {
            file: file.to_string(),
            line,
        };
        assert_eq!(parse_location("bios.s:42"), Ok(source("bios.s", 42)));
        assert_eq!(
            parse_location(" ./src/bios.s:7 "),
            Ok(source("./src/bios.s", 7))
        );
        assert_eq!(parse_location("6530-002.s:1"), Ok(source("6530-002.s", 1)));
        assert_eq!(source("./src/bios.s", 42).to_string(), "./src/bios.s:42");
        assert_eq!(
            parse_location("a.s:0"),
            Err("`0` is no line number".to_string())
        );
        // A scoped label of ca65 is no source line.
        assert!(matches!(
            parse_location("scope::name"),
            Err(_) | Ok(Location::Label { .. })
        ));
        // Without debug files a source line has no address.
        let labels = Labels::new();
        assert_eq!(source("bios.s", 42).resolve(&labels), None);
        assert!(source("bios.s", 42).is_source());
    }

    #[test]
    fn numbers_in_every_notation() {
        assert_eq!(parse_location("$8400"), Ok(Location::Address(0x8400)));
        assert_eq!(parse_location(" $ffff "), Ok(Location::Address(0xFFFF)));
        assert_eq!(parse_location("%1000"), Ok(Location::Address(8)));
        assert_eq!(parse_location("33792"), Ok(Location::Address(0x8400)));
    }

    #[test]
    fn labels_with_offsets() {
        assert_eq!(parse_location("_VGA_INIT"), Ok(label("_VGA_INIT", 0)));
        assert_eq!(parse_location("_CH_PTR+1"), Ok(label("_CH_PTR", 1)));
        assert_eq!(parse_location("TABLE - $10"), Ok(label("TABLE", -16)));
        assert_eq!(
            parse_location("_SET_2K_MEM$TMP1"),
            Ok(label("_SET_2K_MEM$TMP1", 0)),
            "ca65 local symbols contain `$`"
        );
        assert_eq!(parse_location("@loop"), Ok(label("@loop", 0)));
    }

    #[test]
    fn errors() {
        for (text, message) in [
            ("", "enter an address or a label"),
            ("$10000", "address `$10000` is too large (at most $FFFF)"),
            ("$", "invalid number `$`"),
            ("$12G4", "invalid number `$12G4`"),
            ("12AB", "invalid number `12AB`"),
            ("+5", "`+5` does not start with an address or a label"),
            ("my label", "`my label` is not a label name"),
            ("LOOP+", "expected a number after `+` in `LOOP+`"),
            ("LOOP-x", "invalid number `x`"),
            (
                "LOOP+$10000",
                "offset in `LOOP+$10000` is too large (at most $FFFF)",
            ),
        ] {
            assert_eq!(parse_location(text), Err(message.to_string()), "{text:?}");
        }
    }

    #[test]
    fn display_shows_the_entry_again() {
        for text in ["$8400", "_VGA_INIT", "_CH_PTR+1", "TABLE-16"] {
            assert_eq!(parse_location(text).unwrap().to_string(), text);
        }
    }

    #[test]
    fn resolving_uses_the_labels_and_wraps() {
        let mut labels = Labels::new();
        labels.add("TOP", 0xFFFF);
        labels.add("ZERO", 0x0000);
        assert_eq!(Location::Address(0x1234).resolve(&labels), Some(0x1234));
        assert_eq!(label("TOP", 0).resolve(&labels), Some(0xFFFF));
        assert_eq!(label("TOP", 2).resolve(&labels), Some(0x0001));
        assert_eq!(label("ZERO", -1).resolve(&labels), Some(0xFFFF));
        assert_eq!(label("NONE", 0).resolve(&labels), None);
    }
}
