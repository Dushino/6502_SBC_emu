//! Parsing the `DISPLAY7` item of the configuration (specification,
//! sections 4.2 and 7.11):
//!
//! ```text
//! DISPLAY7 6 SEGMENTS $1740 PA0-PA6 HIGH DIGITS $1740 PB1-PB4 DECODER 4
//!          [GROUPS 4 2] [COLOR RED|GREEN|YELLOW|BLUE]
//! ```
//!
//! Only the text is checked here; the devices and their pins are found
//! when the machine is built.

use super::words::{Words, level, line_select, number, pin_list, words};
use super::{Display7Config, DisplayColor};

/// The most digits of a display.
pub const MAX_DIGITS: usize = 16;

/// The keywords that start a part of the item.
const PARTS: [&str; 4] = ["SEGMENTS", "DIGITS", "GROUPS", "COLOR"];

/// Parses the text after `DISPLAY7`.
pub(super) fn parse_display7(text: &str) -> Result<Display7Config, String> {
    let mut words: Words = words(text)?;
    let size = words
        .next()
        .ok_or_else(|| "`DISPLAY7` needs the number of digits, e.g. `DISPLAY7 6`".to_string())?;
    let digits = number(size.text)
        .ok()
        .and_then(|digits| usize::try_from(digits).ok())
        .filter(|digits| (1..=MAX_DIGITS).contains(digits))
        .ok_or_else(|| {
            format!(
                "`{}` is not a number of digits: 1 to {MAX_DIGITS}",
                size.text
            )
        })?;

    let mut segments = None;
    let mut digit_select = None;
    let mut groups = Vec::new();
    let mut color = DisplayColor::default();
    while let Some(word) = words.next() {
        if !word.is_any(&PARTS) {
            return Err(format!(
                "unexpected `{}`; expected SEGMENTS, DIGITS, GROUPS or COLOR",
                word.text
            ));
        }
        match word.text.to_ascii_uppercase().as_str() {
            "SEGMENTS" => {
                let pins = pin_list(&mut words, "SEGMENTS", &PARTS)?;
                let high = level(&mut words, "SEGMENTS")?;
                if !(7..=8).contains(&pins.pins.len()) {
                    return Err(format!(
                        "`SEGMENTS` has {} pins: 7 (a-g) or 8 (a-g, dp)",
                        pins.pins.len()
                    ));
                }
                segments = Some((pins, high));
            }
            "DIGITS" => {
                digit_select = Some(line_select(&mut words, "DIGITS", &PARTS, digits, "digits")?);
            }
            "GROUPS" => {
                groups.clear();
                while let Some(word) = words
                    .peek()
                    .filter(|word| !word.quoted && number(word.text).is_ok())
                {
                    let size = number(word.text)
                        .ok()
                        .and_then(|size| usize::try_from(size).ok())
                        .filter(|size| *size >= 1)
                        .ok_or_else(|| {
                            format!(
                                "`{}` is not the size of a group of digits, e.g. `GROUPS 4 2`",
                                word.text
                            )
                        })?;
                    groups.push(size);
                    words.next();
                }
                if groups.is_empty() {
                    return Err("`GROUPS` needs the sizes of the groups, e.g. `GROUPS 4 2`".into());
                }
            }
            "COLOR" => {
                let value = words.next();
                color = match value.map(|word| word.text.to_ascii_uppercase()).as_deref() {
                    Some("RED") => DisplayColor::Red,
                    Some("GREEN") => DisplayColor::Green,
                    Some("YELLOW") => DisplayColor::Yellow,
                    Some("BLUE") => DisplayColor::Blue,
                    _ => return Err("`COLOR` is RED, GREEN, YELLOW or BLUE".to_string()),
                };
            }
            _ => unreachable!("a part"),
        }
    }

    let (segments, segment_high) = segments.ok_or_else(|| "`SEGMENTS` is missing".to_string())?;
    if digit_select.is_none() && digits > 1 {
        return Err(format!(
            "a display of {digits} digits needs `DIGITS` (only one digit may go without)"
        ));
    }
    let total: usize = groups.iter().sum();
    if !groups.is_empty() && total != digits {
        return Err(format!(
            "the groups make {total} digits, the display has {digits}"
        ));
    }
    Ok(Display7Config {
        digits,
        segments,
        segment_high,
        digit_select,
        groups,
        color,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LineSelect, PinList};

    const KIM: &str = "6 SEGMENTS $1740 PA0-PA6 HIGH DIGITS $1740 PB1-PB4 DECODER 4 GROUPS 4 2";

    #[test]
    fn a_display_like_that_of_the_kim_1() {
        let display = parse_display7(KIM).unwrap();
        assert_eq!(display.digits, 6);
        assert_eq!(display.segments.address, 0x1740);
        assert_eq!(display.segments.pins.len(), 7);
        assert_eq!(display.segments.pins[6], "PA6");
        assert!(display.segment_high);
        assert_eq!(
            display.digit_select,
            Some(LineSelect::Decoder {
                pins: PinList {
                    address: 0x1740,
                    pins: ["PB1", "PB2", "PB3", "PB4"].map(String::from).to_vec()
                },
                first: 4,
                down: false
            })
        );
        assert_eq!(display.groups, [4, 2]);
        assert_eq!(display.color, DisplayColor::Red);
    }

    #[test]
    fn digits_by_pins_a_decimal_point_a_colour_and_one_static_digit() {
        let display =
            parse_display7("4 segments $8000 PA7-PA0 low digits $8000 PB0-PB3 HIGH color green")
                .unwrap();
        assert_eq!(display.segments.pins[0], "PA7");
        assert_eq!(display.segments.pins.len(), 8);
        assert!(!display.segment_high);
        assert!(matches!(
            display.digit_select,
            Some(LineSelect::Pins { high: true, .. })
        ));
        assert!(display.groups.is_empty());
        assert_eq!(display.color, DisplayColor::Green);

        let display = parse_display7("1 SEGMENTS $8301 D0-D7 HIGH COLOR Blue").unwrap();
        assert_eq!(display.digit_select, None);
        assert_eq!(display.color, DisplayColor::Blue);
    }

    #[test]
    fn mistakes() {
        let error = |text: &str| parse_display7(text).unwrap_err();
        assert_eq!(
            error(""),
            "`DISPLAY7` needs the number of digits, e.g. `DISPLAY7 6`"
        );
        assert_eq!(error("17"), "`17` is not a number of digits: 1 to 16");
        assert_eq!(
            error("6 DIGITS $1740 PB1-PB4 DECODER 4"),
            "`SEGMENTS` is missing"
        );
        assert_eq!(
            error(&KIM.replace("PA0-PA6", "PA0-PA5")),
            "`SEGMENTS` has 6 pins: 7 (a-g) or 8 (a-g, dp)"
        );
        assert_eq!(
            error(&KIM.replace("PA0-PA6 HIGH", "PA0-PA6")),
            "`SEGMENTS` needs `HIGH` or `LOW` after the pins"
        );
        assert_eq!(
            error("2 SEGMENTS $1740 PA0-PA6 HIGH"),
            "a display of 2 digits needs `DIGITS` (only one digit may go without)"
        );
        assert_eq!(
            error(&KIM.replace("GROUPS 4 2", "GROUPS 4 3")),
            "the groups make 7 digits, the display has 6"
        );
        assert_eq!(
            error(&KIM.replace("GROUPS 4 2", "GROUPS")),
            "`GROUPS` needs the sizes of the groups, e.g. `GROUPS 4 2`"
        );
        assert!(error(&KIM.replace("GROUPS 4 2", "GROUPS 4 0")).starts_with("`0` is not the size"));
        assert!(error(&KIM.replace("GROUPS 4 2", "GROUPS 4 x")).starts_with("unexpected `x`"));
        assert_eq!(
            error(&format!("{KIM} COLOR PINK")),
            "`COLOR` is RED, GREEN, YELLOW or BLUE"
        );
        assert_eq!(
            error(&KIM.replace("DECODER 4", "DECODER 4-8")),
            "`DECODER 4-8` names 5 outputs for 6 digits"
        );
        assert!(parse_display7(&KIM.replace("DECODER 4", "DECODER 9-4")).is_ok());
        assert!(error(&format!("{KIM} BRIGHT")).starts_with("unexpected `BRIGHT`"));
    }
}
