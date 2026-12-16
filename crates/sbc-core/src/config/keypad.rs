//! Parsing the `KEYPAD` item of the configuration (specification, sections
//! 4.2 and 7.10):
//!
//! ```text
//! KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW
//!        KEYS "1 2 3 A" "4 5 6 B" "7 8 9 C" "E 0 F D"
//!        [LAYOUT "…" …] [EXTRA RS:RESET ST:NMI …] [GHOSTING] [BOUNCE 5]
//! ```
//!
//! Only the text is checked here; the devices and their pins are found
//! when the machine is built.

use super::words::{Words, level, line_select, pin_list, words};
use super::{ExtraKey, KeyLabel, KeyLine, KeypadConfig};
use crate::keypad::canonical_key;

/// The most rows or columns of a keypad.
const MAX_LINES: usize = 64;

/// The keywords that start a part of the item.
const PARTS: [&str; 7] = [
    "ROWS", "COLUMNS", "KEYS", "LAYOUT", "EXTRA", "GHOSTING", "BOUNCE",
];

/// `label` or `label:key`; the key is checked.
fn key_label(text: &str) -> Result<KeyLabel, String> {
    let (label, key) = match text.split_once(':') {
        Some((label, key)) => (label, Some(key)),
        None => (text, None),
    };
    if label.is_empty() {
        return Err(format!("`{text}` has no label"));
    }
    let key = match key {
        Some(key) => Some(
            canonical_key(key)
                .ok_or_else(|| {
                    format!("`{key}` is not a key of the computer (e.g. Enter, F1, Space)")
                })?
                .to_string(),
        ),
        None => None,
    };
    Ok(KeyLabel {
        label: label.to_string(),
        key,
    })
}

/// `label:RESET|NMI|IRQ[:key]`.
fn extra_key(text: &str) -> Result<ExtraKey, String> {
    let mut parts = text.splitn(3, ':');
    let label = parts.next().unwrap_or_default();
    let line = parts.next().unwrap_or_default();
    let line = match line.to_ascii_uppercase().as_str() {
        "RESET" => KeyLine::Reset,
        "NMI" => KeyLine::Nmi,
        "IRQ" => KeyLine::Irq,
        _ => {
            return Err(format!(
                "`{text}`: an extra key is `<label>:RESET`, `:NMI` or `:IRQ` (and `:<key>`)"
            ));
        }
    };
    let key = match parts.next() {
        Some(key) => format!("{label}:{key}"),
        None => label.to_string(),
    };
    Ok(ExtraKey {
        key: key_label(&key)?,
        line,
    })
}

/// Parses the text after `KEYPAD`.
pub(super) fn parse_keypad(text: &str) -> Result<KeypadConfig, String> {
    let mut words: Words = words(text)?;
    let size = words
        .next()
        .ok_or_else(|| "`KEYPAD` needs the size, e.g. `KEYPAD 4x4`".to_string())?;
    let (rows, columns) = size
        .text
        .to_ascii_lowercase()
        .split_once('x')
        .and_then(|(rows, columns)| {
            Some((rows.parse::<usize>().ok()?, columns.parse::<usize>().ok()?))
        })
        .filter(|&(rows, columns)| {
            (1..=MAX_LINES).contains(&rows) && (1..=MAX_LINES).contains(&columns)
        })
        .ok_or_else(|| {
            format!(
                "`{}` is not a size: <rows>x<columns>, 1 to {MAX_LINES} each",
                size.text
            )
        })?;

    let mut row_select = None;
    let mut column = None;
    let mut keys: Option<Vec<Vec<Option<KeyLabel>>>> = None;
    let mut layout = None;
    let mut extras = Vec::new();
    let mut ghosting = false;
    let mut bounce_us = None;
    while let Some(word) = words.next() {
        let part = word.text.to_ascii_uppercase();
        if !word.is_any(&PARTS) {
            return Err(format!(
                "unexpected `{}`; expected ROWS, COLUMNS, KEYS, LAYOUT, EXTRA, GHOSTING or BOUNCE",
                word.text
            ));
        }
        match part.as_str() {
            "ROWS" => {
                row_select = Some(line_select(&mut words, "ROWS", &PARTS, rows, "rows")?);
            }
            "COLUMNS" => {
                let pins = pin_list(&mut words, "COLUMNS", &PARTS)?;
                let high = level(&mut words, "COLUMNS")?;
                column = Some((pins, high));
            }
            "KEYS" | "LAYOUT" => {
                let mut lines = Vec::new();
                while let Some(word) = words.peek().filter(|word| word.quoted) {
                    lines.push(word.text.to_string());
                    words.next();
                }
                if lines.is_empty() {
                    return Err(format!("`{part}` needs quoted lines, e.g. `\"1 2 3 A\"`"));
                }
                if part == "KEYS" {
                    let parsed = lines
                        .iter()
                        .map(|line| {
                            line.split_whitespace()
                                .map(|key| {
                                    if key == "-" {
                                        Ok(None)
                                    } else {
                                        key_label(key).map(Some)
                                    }
                                })
                                .collect::<Result<Vec<_>, String>>()
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    keys = Some(parsed);
                } else {
                    layout = Some(
                        lines
                            .iter()
                            .map(|line| line.split_whitespace().map(str::to_string).collect())
                            .collect::<Vec<Vec<String>>>(),
                    );
                }
            }
            "EXTRA" => {
                while let Some(word) = words
                    .peek()
                    .filter(|word| !word.quoted && !word.is_any(&PARTS))
                {
                    extras.push(extra_key(word.text)?);
                    words.next();
                }
            }
            "GHOSTING" => ghosting = true,
            "BOUNCE" => {
                let value = words.next().ok_or_else(|| {
                    "`BOUNCE` needs a time in milliseconds, e.g. `BOUNCE 5`".to_string()
                })?;
                let ms: f64 = value
                    .text
                    .parse()
                    .ok()
                    .filter(|ms: &f64| ms.is_finite() && *ms >= 0.0 && *ms <= 1000.0)
                    .ok_or_else(|| {
                        format!(
                            "`{}` is not a bounce time: 0 to 1000 milliseconds",
                            value.text
                        )
                    })?;
                bounce_us = Some((ms * 1000.0).round() as u32);
            }
            _ => unreachable!("a part"),
        }
    }

    let row_select = row_select.ok_or_else(|| "`ROWS` is missing".to_string())?;
    let (column_pins, column_high) = column.ok_or_else(|| "`COLUMNS` is missing".to_string())?;
    let keys = keys.ok_or_else(|| "`KEYS` is missing".to_string())?;
    if column_pins.pins.len() != columns {
        return Err(format!(
            "`COLUMNS` has {} pins for {columns} columns",
            column_pins.pins.len()
        ));
    }
    if keys.len() != rows {
        return Err(format!("`KEYS` has {} lines for {rows} rows", keys.len()));
    }
    if let Some((row, line)) = keys
        .iter()
        .enumerate()
        .find(|(_, line)| line.len() != columns)
    {
        return Err(format!(
            "line {} of `KEYS` has {} keys for {columns} columns",
            row + 1,
            line.len()
        ));
    }

    // Labels are unique; the layout names each key once.
    let mut labels: Vec<&str> = keys
        .iter()
        .flatten()
        .flatten()
        .map(|key| key.label.as_str())
        .collect();
    labels.extend(extras.iter().map(|extra| extra.key.label.as_str()));
    for (index, label) in labels.iter().enumerate() {
        if labels[..index].contains(label) {
            return Err(format!("the label `{label}` is given twice"));
        }
    }
    if let Some(layout) = &layout {
        let mut seen: Vec<&str> = Vec::new();
        for label in layout.iter().flatten() {
            if !labels.contains(&label.as_str()) {
                return Err(format!("`LAYOUT` names `{label}`, which is no key"));
            }
            if seen.contains(&label.as_str()) {
                return Err(format!("`LAYOUT` names `{label}` twice"));
            }
            seen.push(label);
        }
        if let Some(missing) = labels.iter().find(|label| !seen.contains(label)) {
            return Err(format!("`LAYOUT` leaves out the key `{missing}`"));
        }
    }
    Ok(KeypadConfig {
        rows,
        columns,
        row_select,
        column_pins,
        column_high,
        keys,
        layout,
        extras,
        ghosting,
        bounce_us,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LineSelect, PinList};

    const HEX: &str = "4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \
                       KEYS \"1 2 3 A\" \"4 5 6 B\" \"7 8 9 C\" \"E 0 F D\"";

    #[test]
    fn a_hex_keypad_on_one_via() {
        let keypad = parse_keypad(HEX).unwrap();
        assert_eq!((keypad.rows, keypad.columns), (4, 4));
        assert_eq!(
            keypad.row_select,
            LineSelect::Pins {
                pins: PinList {
                    address: 0x8000,
                    pins: ["PB0", "PB1", "PB2", "PB3"].map(String::from).to_vec()
                },
                high: false
            }
        );
        assert_eq!(keypad.column_pins.pins[3], "PB7");
        assert!(!keypad.column_high);
        assert_eq!(keypad.keys[3][0].as_ref().unwrap().label, "E");
        assert_eq!(keypad.layout, None);
        assert!(!keypad.ghosting);
        assert_eq!(keypad.bounce_us, None);
    }

    #[test]
    fn a_decoder_layout_extras_ghosting_and_bounce() {
        let text = "3x7 ROWS $1740 pb1-pb4 DECODER 0 COLUMNS $1740 PA0-PA6 LOW \
                    KEYS \"0 1 2 3 4 5 6\" \"7 8 9 A B C D\" \"E F AD:F1 DA:f2 +:Space GO:Enter -\" \
                    LAYOUT \"GO ST RS\" \"AD DA +\" \"C D E F\" \"8 9 A B\" \"4 5 6 7\" \"0 1 2 3\" \
                    EXTRA ST:NMI RS:reset:F12 GHOSTING BOUNCE 2.5";
        let keypad = parse_keypad(text).unwrap();
        assert_eq!(
            keypad.row_select,
            LineSelect::Decoder {
                pins: PinList {
                    address: 0x1740,
                    pins: ["PB1", "PB2", "PB3", "PB4"].map(String::from).to_vec()
                },
                first: 0,
                down: false
            }
        );
        assert_eq!(
            keypad.keys[2][2],
            Some(KeyLabel {
                label: "AD".to_string(),
                key: Some("F1".to_string())
            })
        );
        assert_eq!(
            keypad.keys[2][3].as_ref().unwrap().key.as_deref(),
            Some("F2")
        );
        assert_eq!(keypad.keys[2][6], None);
        assert_eq!(keypad.layout.as_ref().unwrap()[0], ["GO", "ST", "RS"]);
        assert_eq!(
            keypad.extras,
            [
                ExtraKey {
                    key: KeyLabel {
                        label: "ST".to_string(),
                        key: None
                    },
                    line: KeyLine::Nmi
                },
                ExtraKey {
                    key: KeyLabel {
                        label: "RS".to_string(),
                        key: Some("F12".to_string())
                    },
                    line: KeyLine::Reset
                }
            ]
        );
        assert!(keypad.ghosting);
        assert_eq!(keypad.bounce_us, Some(2500));
    }

    #[test]
    fn mistakes() {
        let error = |text: &str| parse_keypad(text).unwrap_err();
        assert_eq!(error(""), "`KEYPAD` needs the size, e.g. `KEYPAD 4x4`");
        assert!(error("4 ROWS").starts_with("`4` is not a size"));
        assert_eq!(
            error("4x4 COLUMNS $8000 PB4-PB7 LOW KEYS \"1\""),
            "`ROWS` is missing"
        );
        assert_eq!(
            error(&HEX.replace("PB0-PB3", "PB0-PB2")),
            "`ROWS` has 3 pins for 4 rows"
        );
        assert_eq!(
            error(&HEX.replace("PB0-PB3 LOW", "PB0-PB3")),
            "`ROWS` needs `HIGH`, `LOW` or `DECODER <first>` after the pins"
        );
        assert_eq!(
            error(&HEX.replace("\"E 0 F D\"", "\"E 0 F\"")),
            "line 4 of `KEYS` has 3 keys for 4 columns"
        );
        assert_eq!(
            error(&HEX.replace("\"E 0 F D\"", "\"E 0 F 1\"")),
            "the label `1` is given twice"
        );
        assert_eq!(
            error(&format!("{HEX} LAYOUT \"1 2\"")),
            "`LAYOUT` leaves out the key `3`"
        );
        assert_eq!(
            error(&format!("{HEX} LAYOUT \"1 Z\"")),
            "`LAYOUT` names `Z`, which is no key"
        );
        assert!(error(&format!("{HEX} EXTRA ST:STOP")).contains("an extra key is"));
        assert!(
            error(&HEX.replace("\"1 2 3 A\"", "\"1:Hyper 2 3 A\""))
                .contains("is not a key of the computer")
        );
        assert!(error(&format!("{HEX} BOUNCE x")).contains("is not a bounce time"));
        assert_eq!(
            error(&HEX.replace("PB0-PB3 LOW", "PB0-PB1 DECODER 1")),
            "a decoder of 2 pins has 4 outputs: not enough for 4 rows from output 1"
        );
        assert!(error(&format!("{HEX} SPEED 3")).starts_with("unexpected `SPEED`"));
        assert_eq!(error("4x4 ROWS \"x"), "missing closing `\"`");
    }
}
