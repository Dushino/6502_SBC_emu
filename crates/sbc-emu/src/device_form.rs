//! The forms of the keypads and seven-segment displays of the configuration
//! window (plan step 44): the fields of a `KEYPAD` and a `DISPLAY7`, as
//! typed and chosen, and the text of the configuration file they give in the
//! normal form (`docs/manual.md`, section 2.2). Nothing here draws;
//! `config_window.rs` shows the forms.

use sbc_core::config::{
    Display7Config, DisplayColor, ExtraKey, KeyLabel, KeyLine, KeypadConfig, LineSelect, PinList,
};

use crate::config_form::address_text;

/// The most rows, columns or digits the form offers (as the parser
/// takes).
pub const MAX_KEYPAD_LINES: usize = 64;
/// The most digits of a display.
pub const MAX_DIGITS: usize = 16;
/// The most pins of a decoder.
pub const MAX_DECODER_PINS: usize = 8;
/// How a continuation line of a `KEYPAD` is indented (under its size).
const INDENT: &str = "       ";

/// The pins of a device: an address in it and one pin per line (empty: not
/// chosen yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsForm {
    /// An address of the device.
    pub address: u16,
    /// The pins, line 0 first.
    pub pins: Vec<String>,
}

impl PinsForm {
    /// The pins of `list`.
    pub fn of(list: &PinList) -> Self {
        Self {
            address: list.address,
            pins: list.pins.clone(),
        }
    }

    /// `count` pins, the new ones not chosen.
    pub fn resize(&mut self, count: usize) {
        self.pins.resize(count, String::new());
    }

    /// The address and the pins as the configuration writes them.
    pub fn text(&self) -> String {
        let pins = pin_ranges(&self.pins);
        if pins.is_empty() {
            address_text(self.address)
        } else {
            format!("{} {pins}", address_text(self.address))
        }
    }

    /// Sets the pins after `first`: the pins of its name with the next
    /// numbers (`PA0`, `PA1`, …), or the ones before with `down` (`PA6`,
    /// `PA5`, …), as far as they are among `names`.
    pub fn fill(&mut self, first: &str, down: bool, names: &[&str]) {
        let Some((prefix, number)) = split_pin(first) else {
            return;
        };
        for (index, pin) in self.pins.iter_mut().enumerate() {
            let number = if down {
                number.checked_sub(index as u32)
            } else {
                number.checked_add(index as u32)
            };
            let name = number.map(|number| format!("{prefix}{number}"));
            *pin = name
                .filter(|name| names.contains(&name.as_str()))
                .unwrap_or_default();
        }
    }
}

/// A pin name as its letters and number (`PB3` → `PB`, 3).
fn split_pin(pin: &str) -> Option<(&str, u32)> {
    let digits = pin.len() - pin.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, number) = pin.split_at(pin.len() - digits);
    (!prefix.is_empty()).then_some(())?;
    Some((prefix, number.parse().ok()?))
}

/// Pins as the configuration writes them: pins that follow one another (by
/// their number, up or down) as a range (`PB0-PB3`, `PA6-PA0`); pins not
/// chosen are left out.
pub fn pin_ranges(pins: &[String]) -> String {
    let pins: Vec<&str> = pins
        .iter()
        .map(|pin| pin.trim())
        .filter(|pin| !pin.is_empty())
        .collect();
    let mut parts = Vec::new();
    let mut start = 0;
    while start < pins.len() {
        let mut end = start;
        if let Some((prefix, first)) = split_pin(pins[start]) {
            let step = |index: usize| -> Option<i64> {
                let (other, number) = split_pin(pins[index])?;
                (other == prefix).then(|| i64::from(number) - i64::from(first))
            };
            if start + 1 < pins.len()
                && let Some(direction @ (1 | -1)) = step(start + 1)
            {
                end = start + 1;
                while end + 1 < pins.len()
                    && step(end + 1) == Some(direction * (end + 1 - start) as i64)
                {
                    end += 1;
                }
            }
        }
        parts.push(if end > start {
            format!("{}-{}", pins[start], pins[end])
        } else {
            pins[start].to_string()
        });
        start = end + 1;
    }
    parts.join(" ")
}

/// How the lines (rows, digits) are selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectKind {
    /// One pin per line.
    Pins,
    /// The pins are a binary number into a decoder.
    Decoder,
}

/// The selection of the rows of a keypad or the digits of a display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectForm {
    /// One pin per line or a decoder.
    pub kind: SelectKind,
    /// The pins: one per line, or the inputs of the decoder (bit 0 first).
    pub pins: PinsForm,
    /// With one pin per line: a line is selected while its pin is high.
    pub high: bool,
    /// The output of the decoder that selects line 0.
    pub first: u32,
    /// The outputs go down from `first`.
    pub down: bool,
}

impl SelectForm {
    /// One pin per line at `address`, active low.
    pub fn new(address: u16, lines: usize) -> Self {
        Self {
            kind: SelectKind::Pins,
            pins: PinsForm {
                address,
                pins: vec![String::new(); lines],
            },
            high: false,
            first: 0,
            down: false,
        }
    }

    /// The form of `select`.
    pub fn of(select: &LineSelect) -> Self {
        match select {
            LineSelect::Pins { pins, high } => Self {
                kind: SelectKind::Pins,
                pins: PinsForm::of(pins),
                high: *high,
                first: 0,
                down: false,
            },
            LineSelect::Decoder { pins, first, down } => Self {
                kind: SelectKind::Decoder,
                pins: PinsForm::of(pins),
                high: false,
                first: *first,
                down: *down,
            },
        }
    }

    /// The number of lines changed to `lines`: one pin per line follows.
    pub fn set_lines(&mut self, lines: usize) {
        if self.kind == SelectKind::Pins {
            self.pins.resize(lines);
        }
    }

    /// Switches to one pin per line (`lines` of them) or to a decoder
    /// (with as many pins as `lines` needs).
    pub fn set_kind(&mut self, kind: SelectKind, lines: usize) {
        self.kind = kind;
        match kind {
            SelectKind::Pins => self.pins.resize(lines),
            SelectKind::Decoder => {
                let bits = (usize::BITS - lines.saturating_sub(1).leading_zeros()).max(1);
                self.pins.resize((bits as usize).min(MAX_DECODER_PINS));
            }
        }
    }

    /// The selection of `lines` lines as the configuration writes it, after
    /// `ROWS` or `DIGITS`.
    pub fn text(&self, lines: usize) -> String {
        match self.kind {
            SelectKind::Pins => format!("{} {}", self.pins.text(), level_text(self.high)),
            SelectKind::Decoder if self.down => format!(
                "{} DECODER {}-{}",
                self.pins.text(),
                self.first,
                i64::from(self.first) - lines as i64 + 1
            ),
            SelectKind::Decoder => format!("{} DECODER {}", self.pins.text(), self.first),
        }
    }
}

/// `HIGH` or `LOW`.
fn level_text(high: bool) -> &'static str {
    if high { "HIGH" } else { "LOW" }
}

/// A key of the matrix: its label (empty: no key) and the key of the
/// computer (empty: none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyForm {
    /// The label.
    pub label: String,
    /// The key of the computer.
    pub key: String,
}

impl KeyForm {
    fn of(key: Option<&KeyLabel>) -> Self {
        key.map_or_else(Self::default, |key| Self {
            label: key.label.clone(),
            key: key.key.clone().unwrap_or_default(),
        })
    }

    /// The key as `KEYS` writes it: `-`, `label` or `label:key`.
    fn text(&self) -> String {
        let label = self.label.trim();
        match (label.is_empty(), self.key.trim()) {
            (true, _) => "-".to_string(),
            (false, "") => label.to_string(),
            (false, key) => format!("{label}:{key}"),
        }
    }
}

/// A key outside the matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraForm {
    /// The label.
    pub label: String,
    /// What it is wired to.
    pub line: KeyLine,
    /// The key of the computer (empty: none).
    pub key: String,
}

impl ExtraForm {
    /// The key as `EXTRA` writes it: `label:LINE[:key]`.
    fn text(&self) -> String {
        let line = match self.line {
            KeyLine::Reset => "RESET",
            KeyLine::Nmi => "NMI",
            KeyLine::Irq => "IRQ",
        };
        let mut text = format!("{}:{line}", self.label.trim());
        if !self.key.trim().is_empty() {
            text.push(':');
            text.push_str(self.key.trim());
        }
        text
    }
}

/// The fields of a `KEYPAD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeypadForm {
    /// Rows of the matrix.
    pub rows: usize,
    /// Columns of the matrix.
    pub columns: usize,
    /// How the rows are selected.
    pub row_select: SelectForm,
    /// The pins of the columns.
    pub column_pins: PinsForm,
    /// A pressed key of a selected row pulls its column high.
    pub column_high: bool,
    /// The keys, row by row.
    pub keys: Vec<Vec<KeyForm>>,
    /// The lines of the window, labels apart by spaces, one line of the
    /// window per line; empty: the matrix.
    pub layout: String,
    /// Keys outside the matrix.
    pub extras: Vec<ExtraForm>,
    /// A matrix without diodes.
    pub ghosting: bool,
    /// The bounce time in milliseconds, as typed; empty: none.
    pub bounce: String,
    /// The comment of the item.
    pub comment: String,
}

impl KeypadForm {
    /// The fields of `keypad` with `comment`.
    pub fn of(keypad: &KeypadConfig, comment: &str) -> Self {
        Self {
            rows: keypad.rows,
            columns: keypad.columns,
            row_select: SelectForm::of(&keypad.row_select),
            column_pins: PinsForm::of(&keypad.column_pins),
            column_high: keypad.column_high,
            keys: keypad
                .keys
                .iter()
                .map(|row| row.iter().map(|key| KeyForm::of(key.as_ref())).collect())
                .collect(),
            layout: keypad.layout.as_ref().map_or_else(String::new, |lines| {
                lines
                    .iter()
                    .map(|line| line.join(" "))
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            extras: keypad
                .extras
                .iter()
                .map(|ExtraKey { key, line }| ExtraForm {
                    label: key.label.clone(),
                    line: *line,
                    key: key.key.clone().unwrap_or_default(),
                })
                .collect(),
            ghosting: keypad.ghosting,
            bounce: keypad
                .bounce_us
                .map_or_else(String::new, format_milliseconds),
            comment: comment.to_string(),
        }
    }

    /// Sets the size: the pins and keys follow (new ones empty).
    pub fn resize(&mut self, rows: usize, columns: usize) {
        self.rows = rows.clamp(1, MAX_KEYPAD_LINES);
        self.columns = columns.clamp(1, MAX_KEYPAD_LINES);
        self.row_select.set_lines(self.rows);
        self.column_pins.resize(self.columns);
        self.keys.resize(self.rows, Vec::new());
        for row in &mut self.keys {
            row.resize(self.columns, KeyForm::default());
        }
    }

    /// The layout after the matrix: a line per row (its keys), and a line
    /// of the extra keys.
    pub fn matrix_layout(&self) -> String {
        let mut lines: Vec<String> = self
            .keys
            .iter()
            .map(|row| {
                row.iter()
                    .map(|key| key.label.trim())
                    .filter(|label| !label.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|line| !line.is_empty())
            .collect();
        let extras: Vec<&str> = self
            .extras
            .iter()
            .map(|extra| extra.label.trim())
            .filter(|label| !label.is_empty())
            .collect();
        if !extras.is_empty() {
            lines.push(extras.join(" "));
        }
        lines.join("\n")
    }

    /// The item in the normal form: lines continued by `\` (the size,
    /// `ROWS` and `COLUMNS`; `KEYS`; `LAYOUT`; `EXTRA` and the options).
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "KEYPAD {}x{} ROWS {} COLUMNS {} {}",
            self.rows,
            self.columns,
            self.row_select.text(self.rows),
            self.column_pins.text(),
            level_text(self.column_high)
        )];
        let quoted = |line: String| format!("\"{line}\"");
        let keys: Vec<String> = self
            .keys
            .iter()
            .map(|row| quoted(row.iter().map(KeyForm::text).collect::<Vec<_>>().join(" ")))
            .collect();
        lines.push(format!("{INDENT}KEYS {}", keys.join(" ")));
        let layout: Vec<String> = self
            .layout
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .map(quoted)
            .collect();
        if !layout.is_empty() {
            lines.push(format!("{INDENT}LAYOUT {}", layout.join(" ")));
        }
        let mut options: Vec<String> = Vec::new();
        if !self.extras.is_empty() {
            let extras: Vec<String> = self.extras.iter().map(ExtraForm::text).collect();
            options.push(format!("EXTRA {}", extras.join(" ")));
        }
        if self.ghosting {
            options.push("GHOSTING".to_string());
        }
        if !self.bounce.trim().is_empty() {
            options.push(format!("BOUNCE {}", self.bounce.trim()));
        }
        if !options.is_empty() {
            lines.push(format!("{INDENT}{}", options.join(" ")));
        }
        let last = lines.len() - 1;
        for line in &mut lines[..last] {
            line.push_str(" \\");
        }
        lines
    }
}

/// Microseconds as milliseconds without trailing zeros (`5000` → `5`,
/// `2500` → `2.5`).
fn format_milliseconds(us: u32) -> String {
    let text = format!("{}.{:03}", us / 1000, us % 1000);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The colours of a display, in the order of the list, with their names in
/// the configuration.
pub const COLORS: [(DisplayColor, &str); 4] = [
    (DisplayColor::Red, "RED"),
    (DisplayColor::Green, "GREEN"),
    (DisplayColor::Yellow, "YELLOW"),
    (DisplayColor::Blue, "BLUE"),
];

/// The fields of a `DISPLAY7`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayForm {
    /// The number of digits.
    pub digits: usize,
    /// The pins of the segments a-g (and dp).
    pub segments: PinsForm,
    /// A segment is lit while its pin is high.
    pub segment_high: bool,
    /// How the digits are selected; `None`: one digit, always selected.
    pub digit_select: Option<SelectForm>,
    /// The sizes of the groups, as typed (`4 2`); empty: one group.
    pub groups: String,
    /// The colour of the LEDs.
    pub color: DisplayColor,
    /// The comment of the item.
    pub comment: String,
}

impl DisplayForm {
    /// The fields of `display` with `comment`.
    pub fn of(display: &Display7Config, comment: &str) -> Self {
        Self {
            digits: display.digits,
            segments: PinsForm::of(&display.segments),
            segment_high: display.segment_high,
            digit_select: display.digit_select.as_ref().map(SelectForm::of),
            groups: display
                .groups
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(" "),
            color: display.color,
            comment: comment.to_string(),
        }
    }

    /// Whether the decimal point has a pin (8 segment pins).
    pub fn has_point(&self) -> bool {
        self.segments.pins.len() > 7
    }

    /// Gives the decimal point a pin or takes it away.
    pub fn set_point(&mut self, point: bool) {
        self.segments.resize(if point { 8 } else { 7 });
    }

    /// Sets the number of digits; their pins follow.
    pub fn set_digits(&mut self, digits: usize) {
        self.digits = digits.clamp(1, MAX_DIGITS);
        if let Some(select) = &mut self.digit_select {
            select.set_lines(self.digits);
        }
    }

    /// The item in the normal form, on one line.
    pub fn text(&self) -> String {
        let mut text = format!(
            "DISPLAY7 {} SEGMENTS {} {}",
            self.digits,
            self.segments.text(),
            level_text(self.segment_high)
        );
        if let Some(select) = &self.digit_select {
            text.push_str(&format!(" DIGITS {}", select.text(self.digits)));
        }
        let groups = self.groups.split_whitespace().collect::<Vec<_>>().join(" ");
        if !groups.is_empty() {
            text.push_str(&format!(" GROUPS {groups}"));
        }
        if self.color != DisplayColor::Red
            && let Some((_, name)) = COLORS.iter().find(|(color, _)| *color == self.color)
        {
            text.push_str(&format!(" COLOR {name}"));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbc_core::config::document::{ConfigDocument, ItemKind};
    use sbc_core::config::{ParsedItem, parse_item};
    use std::path::Path;

    fn strings(pins: &[&str]) -> Vec<String> {
        pins.iter().map(|pin| pin.to_string()).collect()
    }

    fn parse(text: &str) -> ParsedItem {
        parse_item(text, Path::new("/m/machine.cfg"))
            .unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    #[test]
    fn pins_that_follow_one_another_are_a_range() {
        assert_eq!(
            pin_ranges(&strings(&["PB0", "PB1", "PB2", "PB3"])),
            "PB0-PB3"
        );
        assert_eq!(pin_ranges(&strings(&["PA6", "PA5", "PA4"])), "PA6-PA4");
        assert_eq!(
            pin_ranges(&strings(&["PA0", "PA2", "PA3", "CA2"])),
            "PA0 PA2-PA3 CA2"
        );
        assert_eq!(pin_ranges(&strings(&["PB1", "PB0", "PB1"])), "PB1-PB0 PB1");
        assert_eq!(
            pin_ranges(&strings(&["D0", "", "D2"])),
            "D0 D2",
            "not chosen"
        );
        assert_eq!(pin_ranges(&strings(&["PA0", "PB1"])), "PA0 PB1");
    }

    #[test]
    fn fill_sets_the_pins_that_follow() {
        let names = [
            "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "CA1",
        ];
        let mut pins = PinsForm {
            address: 0x1740,
            pins: vec![String::new(); 4],
        };
        pins.fill("PA2", false, &names);
        assert_eq!(pins.pins, strings(&["PA2", "PA3", "PA4", "PA5"]));
        pins.fill("PA6", true, &names);
        assert_eq!(pins.pins, strings(&["PA6", "PA5", "PA4", "PA3"]));
        pins.fill("PA6", false, &names);
        assert_eq!(
            pins.pins,
            strings(&["PA6", "PA7", "", ""]),
            "as far as there are pins"
        );
        assert_eq!(pins.text(), "$1740 PA6-PA7");
    }

    #[test]
    fn the_selection_of_lines() {
        let mut select = SelectForm::new(0x8000, 3);
        select
            .pins
            .fill("PB0", false, &["PB0", "PB1", "PB2", "PB3"]);
        assert_eq!(select.text(3), "$8000 PB0-PB2 LOW");
        select.set_kind(SelectKind::Decoder, 6);
        assert_eq!(select.pins.pins.len(), 3, "3 bits for 6 lines");
        select.first = 7;
        select.down = true;
        assert_eq!(select.text(6), "$8000 PB0-PB2 DECODER 7-2");
        select.down = false;
        select.first = 1;
        assert_eq!(select.text(6), "$8000 PB0-PB2 DECODER 1");
        select.set_kind(SelectKind::Decoder, 1);
        assert_eq!(select.pins.pins.len(), 1, "one bit at least");
        select.set_kind(SelectKind::Pins, 4);
        assert_eq!(select.pins.pins.len(), 4);
    }

    /// The keypads and displays of the configurations of the repository.
    fn repository_items() -> Vec<String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut items = Vec::new();
        for file in [
            "machines/KIM-1/kim1.cfg",
            "crates/sbc-emu/tests/data/display/display.cfg",
            "crates/sbc-emu/tests/data/display/scan.cfg",
        ] {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            for entry in ConfigDocument::new(&text).entries() {
                if matches!(entry.kind, ItemKind::Keypad | ItemKind::Display7) {
                    items.push(entry.text);
                }
            }
        }
        items
    }

    #[test]
    fn every_keypad_and_display_is_written_back_equal() {
        let items = repository_items();
        assert!(items.len() >= 4, "{items:?}");
        for text in items {
            match parse(&text) {
                ParsedItem::Keypad(keypad) => {
                    let lines = KeypadForm::of(&keypad, "").lines();
                    let written = sbc_core::config::document::item_text(&lines);
                    assert_eq!(written, text, "the normal form");
                    assert_eq!(parse(&written), ParsedItem::Keypad(keypad));
                }
                ParsedItem::Display7(display) => {
                    let written = DisplayForm::of(&display, "").text();
                    assert_eq!(parse(&written), ParsedItem::Display7(display), "{text}");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_keypad_written_on_its_lines() {
        let text = "KEYPAD 2x2 ROWS $8000 PB0-PB1 LOW COLUMNS $8000 PB2-PB3 LOW \
                    KEYS \"1 2\" \"3 -\" EXTRA RS:RESET:F8 X:IRQ GHOSTING BOUNCE 2.5";
        let ParsedItem::Keypad(keypad) = parse(text) else {
            panic!("a keypad");
        };
        let mut form = KeypadForm::of(&keypad, "the keys");
        assert_eq!(form.bounce, "2.5");
        assert_eq!(
            form.lines(),
            [
                "KEYPAD 2x2 ROWS $8000 PB0-PB1 LOW COLUMNS $8000 PB2-PB3 LOW \\",
                "       KEYS \"1 2\" \"3 -\" \\",
                "       EXTRA RS:RESET:F8 X:IRQ GHOSTING BOUNCE 2.5",
            ]
        );
        assert_eq!(form.matrix_layout(), "1 2\n3\nRS X");
        form.layout = form.matrix_layout();
        form.extras.clear();
        form.ghosting = false;
        form.bounce.clear();
        form.layout = "1 2\n3".to_string();
        assert_eq!(
            form.lines(),
            [
                "KEYPAD 2x2 ROWS $8000 PB0-PB1 LOW COLUMNS $8000 PB2-PB3 LOW \\",
                "       KEYS \"1 2\" \"3 -\" \\",
                "       LAYOUT \"1 2\" \"3\"",
            ]
        );
        // A larger matrix: the new pins and keys are empty.
        form.resize(3, 2);
        assert_eq!(form.row_select.pins.pins, strings(&["PB0", "PB1", ""]));
        assert_eq!(form.keys[2], [KeyForm::default(), KeyForm::default()]);
        assert!(form.lines()[1].ends_with("KEYS \"1 2\" \"3 -\" \"- -\" \\"));
    }

    #[test]
    fn a_display_on_one_line() {
        let ParsedItem::Display7(display) = parse(
            "DISPLAY7 6 SEGMENTS $1740 PA0-PA6 HIGH DIGITS $1740 PB1-PB4 DECODER 4 GROUPS 4 2",
        ) else {
            panic!("a display");
        };
        let mut form = DisplayForm::of(&display, "");
        assert!(!form.has_point());
        form.set_point(true);
        form.segments.pins[7] = "PA7".to_string();
        form.color = DisplayColor::Green;
        assert_eq!(
            form.text(),
            "DISPLAY7 6 SEGMENTS $1740 PA0-PA7 HIGH DIGITS $1740 PB1-PB4 DECODER 4 \
             GROUPS 4 2 COLOR GREEN"
        );
        form.digit_select = None;
        form.set_digits(1);
        form.groups.clear();
        form.color = DisplayColor::Red;
        assert_eq!(form.text(), "DISPLAY7 1 SEGMENTS $1740 PA0-PA7 HIGH");
    }
}
