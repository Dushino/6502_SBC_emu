//! Addresses entered by the user: a number or a label (specification,
//! section 9.4).
//!
//! Numbers are written as in the configuration file: `$8400`
//! (hexadecimal), `%1000` (binary) or `33792` (decimal). A label may be
//! followed by an offset: `_CH_PTR+1`, `TABLE-2`.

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
}

impl Location {
    /// The address, using `labels` for a label; `None` if the label is not
    /// known. The result wraps at `$FFFF`.
    pub fn resolve(&self, labels: &Labels) -> Option<u16> {
        match self {
            Location::Address(address) => Some(*address),
            Location::Label { name, offset } => labels
                .address_of(name)
                .map(|address| (i32::from(address) + offset) as u16),
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::Address(address) => write!(f, "${address:04X}"),
            Location::Label { name, offset: 0 } => write!(f, "{name}"),
            Location::Label { name, offset } if *offset > 0 => write!(f, "{name}+{offset}"),
            Location::Label { name, offset } => write!(f, "{name}{offset}"),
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

/// Reads an address or a label as the user typed it, e.g. `$8400`,
/// `_VGA_INIT` or `_CH_PTR+1`. Whether the label exists is checked later,
/// by [`Location::resolve`].
pub fn parse_location(text: &str) -> Result<Location, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("enter an address or a label".to_string());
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
