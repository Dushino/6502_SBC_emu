//! The words of the items for peripherals on the pins of other devices
//! (`KEYPAD`, `DISPLAY7`): quoted texts, numbers, pins with ranges, levels
//! and the selection of lines straight or through a decoder.

use super::{LineSelect, PinList};

/// The most pins of a decoder's binary input.
pub(super) const MAX_DECODER_PINS: usize = 8;

/// A word of the line: a run of non-space characters, or a quoted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Word<'a> {
    pub text: &'a str,
    pub quoted: bool,
}

impl Word<'_> {
    /// Whether it is `keyword` (any case, not quoted).
    pub fn is(&self, keyword: &str) -> bool {
        !self.quoted && self.text.eq_ignore_ascii_case(keyword)
    }

    /// Whether it is one of the keywords `parts`.
    pub fn is_any(&self, parts: &[&str]) -> bool {
        parts.iter().any(|part| self.is(part))
    }
}

/// The words of an item.
pub(super) type Words<'a> = std::iter::Peekable<std::vec::IntoIter<Word<'a>>>;

/// The words of `text`.
pub(super) fn words(text: &str) -> Result<Words<'_>, String> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted
                .find('"')
                .ok_or_else(|| "missing closing `\"`".to_string())?;
            words.push(Word {
                text: &quoted[..end],
                quoted: true,
            });
            rest = quoted[end + 1..].trim_start();
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            words.push(Word {
                text: &rest[..end],
                quoted: false,
            });
            rest = rest[end..].trim_start();
        }
    }
    Ok(words.into_iter().peekable())
}

/// A number as in the rest of the configuration: `$` hexadecimal, `%`
/// binary or decimal.
pub(super) fn number(text: &str) -> Result<u64, String> {
    let (digits, radix) = if let Some(hex) = text.strip_prefix('$') {
        (hex, 16)
    } else if let Some(binary) = text.strip_prefix('%') {
        (binary, 2)
    } else {
        (text, 10)
    };
    u64::from_str_radix(digits, radix).map_err(|_| format!("`{text}` is not a number"))
}

/// Pin names, a range such as `PB0-PB3` expanded (also downwards).
pub(super) fn pin_names(text: &str) -> Result<Vec<String>, String> {
    let text = text.to_ascii_uppercase();
    let Some((from, to)) = text.split_once('-') else {
        return Ok(vec![text]);
    };
    let split = |pin: &str| -> Option<(String, u32)> {
        let digits = pin.len() - pin.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (prefix, number) = pin.split_at(pin.len() - digits);
        Some((prefix.to_string(), number.parse().ok()?))
    };
    let bad = || format!("`{text}` is not a range of pins such as `PB0-PB3`");
    let (prefix, first) = split(from).ok_or_else(bad)?;
    let (other, last) = split(to).ok_or_else(bad)?;
    if prefix != other || prefix.is_empty() {
        return Err(bad());
    }
    let numbers: Vec<u32> = if first <= last {
        (first..=last).collect()
    } else {
        (last..=first).rev().collect()
    };
    Ok(numbers
        .into_iter()
        .map(|number| format!("{prefix}{number}"))
        .collect())
}

/// `<address> <pins>…` of `part`, up to a level, `DECODER` or one of the
/// keywords `parts`.
pub(super) fn pin_list(words: &mut Words, part: &str, parts: &[&str]) -> Result<PinList, String> {
    let address = words
        .next()
        .ok_or_else(|| format!("`{part}` needs the address of a device and pins"))?;
    let address = number(address.text)
        .ok()
        .and_then(|address| u16::try_from(address).ok())
        .ok_or_else(|| {
            format!(
                "`{part}` needs the address of a device, e.g. `$8000`, found `{}`",
                address.text
            )
        })?;
    let mut pins = Vec::new();
    while let Some(word) = words.peek() {
        if word.quoted || word.is_any(&["HIGH", "LOW", "DECODER"]) || word.is_any(parts) {
            break;
        }
        pins.extend(pin_names(word.text)?);
        words.next();
    }
    if pins.is_empty() {
        return Err(format!("`{part}` needs pins after the address"));
    }
    Ok(PinList { address, pins })
}

/// `HIGH` or `LOW` after the pins of `part`.
pub(super) fn level(words: &mut Words, part: &str) -> Result<bool, String> {
    match words.next() {
        Some(word) if word.is("HIGH") => Ok(true),
        Some(word) if word.is("LOW") => Ok(false),
        _ => Err(format!("`{part}` needs `HIGH` or `LOW` after the pins")),
    }
}

/// `<address> <pins> HIGH|LOW` or `<address> <pins> DECODER <first>` or
/// `… DECODER <first>-<last>` of `part`, selecting `lines` lines (`noun`:
/// what a line is, e.g. `rows`).
pub(super) fn line_select(
    words: &mut Words,
    part: &str,
    parts: &[&str],
    lines: usize,
    noun: &str,
) -> Result<LineSelect, String> {
    let pins = pin_list(words, part, parts)?;
    if !words.peek().is_some_and(|word| word.is("DECODER")) {
        let high = match words.next() {
            Some(word) if word.is("HIGH") => true,
            Some(word) if word.is("LOW") => false,
            _ => {
                return Err(format!(
                    "`{part}` needs `HIGH`, `LOW` or `DECODER <first>` after the pins"
                ));
            }
        };
        if pins.pins.len() != lines {
            return Err(format!(
                "`{part}` has {} pins for {lines} {noun}",
                pins.pins.len()
            ));
        }
        return Ok(LineSelect::Pins { pins, high });
    }
    words.next();
    let bad = || {
        format!(
            "`DECODER` needs the output of the first of the {noun}, e.g. `DECODER 0` or `DECODER 7-0`"
        )
    };
    let outputs = words.next().ok_or_else(bad)?;
    let output = |text: &str| {
        number(text)
            .ok()
            .and_then(|output| u32::try_from(output).ok())
    };
    let (first, down) = match outputs.text.split_once('-') {
        Some((from, to)) => {
            let (from, to) = output(from).zip(output(to)).ok_or_else(bad)?;
            let count = from.abs_diff(to) as usize + 1;
            if count != lines {
                return Err(format!(
                    "`DECODER {}` names {count} outputs for {lines} {noun}",
                    outputs.text
                ));
            }
            (from, from > to)
        }
        None => (output(outputs.text).ok_or_else(bad)?, false),
    };
    if pins.pins.len() > MAX_DECODER_PINS {
        return Err(format!("a decoder takes at most {MAX_DECODER_PINS} pins"));
    }
    let count = 1u64 << pins.pins.len();
    let fits = if down {
        u64::from(first) < count
    } else {
        u64::from(first) + lines as u64 <= count
    };
    if !fits {
        return Err(format!(
            "a decoder of {} pins has {count} outputs: not enough for {lines} {noun} from output {first}",
            pins.pins.len()
        ));
    }
    Ok(LineSelect::Decoder { pins, first, down })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn select(text: &str, lines: usize) -> Result<LineSelect, String> {
        line_select(
            &mut words(text).unwrap(),
            "DIGITS",
            &["GROUPS"],
            lines,
            "digits",
        )
    }

    #[test]
    fn pin_ranges_go_both_ways() {
        assert_eq!(pin_names("pa2-pa0").unwrap(), ["PA2", "PA1", "PA0"]);
        assert_eq!(pin_names("CA2").unwrap(), ["CA2"]);
        assert!(pin_names("PA0-PB3").is_err());
        assert!(pin_names("PA-PB").is_err());
    }

    #[test]
    fn lines_straight_or_through_a_decoder_up_or_down() {
        let pins = |names: &[&str]| PinList {
            address: 0x1740,
            pins: names.iter().map(|name| name.to_string()).collect(),
        };
        assert_eq!(
            select("$1740 PB0-PB1 high", 2),
            Ok(LineSelect::Pins {
                pins: pins(&["PB0", "PB1"]),
                high: true
            })
        );
        assert_eq!(
            select("$1740 PB1-PB4 DECODER 4 GROUPS", 6),
            Ok(LineSelect::Decoder {
                pins: pins(&["PB1", "PB2", "PB3", "PB4"]),
                first: 4,
                down: false
            })
        );
        assert_eq!(
            select("$1740 PB0-PB2 decoder 7-2", 6),
            Ok(LineSelect::Decoder {
                pins: pins(&["PB0", "PB1", "PB2"]),
                first: 7,
                down: true
            })
        );
        assert_eq!(
            select("$1740 PB0-PB2 DECODER 2-7", 6).map(|select| match select {
                LineSelect::Decoder { first, down, .. } => (first, down),
                LineSelect::Pins { .. } => (0, true),
            }),
            Ok((2, false))
        );
    }

    #[test]
    fn mistakes_in_a_selection() {
        assert_eq!(
            select("$1740 PB0-PB1 LOW", 3).unwrap_err(),
            "`DIGITS` has 2 pins for 3 digits"
        );
        assert_eq!(
            select("$1740 PB0-PB1", 2).unwrap_err(),
            "`DIGITS` needs `HIGH`, `LOW` or `DECODER <first>` after the pins"
        );
        assert_eq!(
            select("$1740 PB0-PB2 DECODER 7-0", 6).unwrap_err(),
            "`DECODER 7-0` names 8 outputs for 6 digits"
        );
        assert_eq!(
            select("$1740 PB0-PB2 DECODER 3", 6).unwrap_err(),
            "a decoder of 3 pins has 8 outputs: not enough for 6 digits from output 3"
        );
        assert_eq!(
            select("$1740 PB0-PB2 DECODER 9-4", 6).unwrap_err(),
            "a decoder of 3 pins has 8 outputs: not enough for 6 digits from output 9"
        );
        assert!(
            select("$1740 PB0-PB2 DECODER x", 6)
                .unwrap_err()
                .starts_with("`DECODER` needs the output of the first of the digits")
        );
        assert_eq!(
            select("$1740 PB0-PB8 DECODER 0", 6).unwrap_err(),
            "a decoder takes at most 8 pins"
        );
        assert_eq!(
            select("x PB0", 1).unwrap_err(),
            "`DIGITS` needs the address of a device, e.g. `$8000`, found `x`"
        );
        assert_eq!(
            select("$1740 LOW", 1).unwrap_err(),
            "`DIGITS` needs pins after the address"
        );
    }
}
