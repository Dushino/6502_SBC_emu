//! The table of the pattern generator's window, without drawing
//! (specification, section 9.7; the format: `docs/stimuli.md`): one row per
//! line of a stimuli file. A row keeps the text of its line as it was read
//! until it is changed; a changed row is written as the format writes its
//! command, indented by the repeats around it, with its comment.

use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::formats::stimuli::{
    AssignOp, Delay, StimCommand, StimLine, StimValue, TimeUnit, WaitFor, parse_line,
};

/// A device with pins as the table offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinDevice {
    /// Its configuration item.
    pub item: ItemId,
    /// For people, e.g. `6522 VIA ($8000-$80FF)`.
    pub name: String,
    /// Its addresses.
    pub range: AddressRange,
    /// Its pins (`Device::pin_names`).
    pub pins: &'static [&'static str],
    /// The pins that can be driven (`Device::input_pins`).
    pub inputs: u64,
}

impl PinDevice {
    /// The pins and ports that can be driven, ports first (`PA`, `PB`,
    /// then `PA0` …).
    pub fn targets(&self) -> Vec<String> {
        let drivable = |index: usize| self.inputs & 1 << index != 0;
        let mut targets = Vec::new();
        for (index, name) in self.pins.iter().enumerate() {
            let Some(prefix) = name.strip_suffix('0') else {
                continue;
            };
            let port: Option<Vec<usize>> = (0..8)
                .map(|bit| {
                    self.pins
                        .iter()
                        .position(|pin| *pin == format!("{prefix}{bit}"))
                })
                .collect();
            if !prefix.is_empty()
                && !prefix.ends_with(|c: char| c.is_ascii_digit())
                && port.is_some_and(|port| port.into_iter().all(drivable))
                && drivable(index)
            {
                targets.push(prefix.to_string());
            }
        }
        targets.extend(
            self.pins
                .iter()
                .enumerate()
                .filter(|(index, _)| drivable(*index))
                .map(|(_, name)| name.to_string()),
        );
        targets
    }
}

/// What a row holds, for the list of its first column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing but a comment (or an empty line).
    Comment,
    /// `#…`
    Delay,
    /// `PA = …`
    Assign,
    /// `$wait`
    Wait,
    /// `$device`
    Device,
    /// `$repeat`
    Repeat,
    /// `$endrep`
    EndRepeat,
    /// `$break`
    Break,
    /// `$quit`
    Quit,
    /// `$stimulate`
    Stimulate,
}

impl Kind {
    /// All kinds, in the order of the list.
    pub const ALL: [Kind; 10] = [
        Kind::Comment,
        Kind::Delay,
        Kind::Assign,
        Kind::Wait,
        Kind::Device,
        Kind::Repeat,
        Kind::EndRepeat,
        Kind::Break,
        Kind::Quit,
        Kind::Stimulate,
    ];

    /// Its name in the list.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Comment => "comment",
            Kind::Delay => "# delay",
            Kind::Assign => "set",
            Kind::Wait => "$wait",
            Kind::Device => "$device",
            Kind::Repeat => "$repeat",
            Kind::EndRepeat => "$endrep",
            Kind::Break => "$break",
            Kind::Quit => "$quit",
            Kind::Stimulate => "$stimulate",
        }
    }

    /// The kind of `command`.
    pub fn of(command: Option<&StimCommand>) -> Kind {
        match command {
            None => Kind::Comment,
            Some(StimCommand::Delay(_)) => Kind::Delay,
            Some(StimCommand::Assign { .. }) => Kind::Assign,
            Some(StimCommand::Wait { .. }) => Kind::Wait,
            Some(StimCommand::Device(_)) => Kind::Device,
            Some(StimCommand::Repeat(_)) => Kind::Repeat,
            Some(StimCommand::EndRepeat) => Kind::EndRepeat,
            Some(StimCommand::Break) => Kind::Break,
            Some(StimCommand::Quit) => Kind::Quit,
            Some(StimCommand::Stimulate(_)) => Kind::Stimulate,
        }
    }

    /// A new command of this kind for a row whose device is `device` (and
    /// with `devices` to choose from for `$device`).
    pub fn new_command(
        self,
        device: Option<&PinDevice>,
        devices: &[PinDevice],
    ) -> Option<StimCommand> {
        Some(match self {
            Kind::Comment => return None,
            Kind::Delay => StimCommand::Delay(Delay::Cycles(10)),
            Kind::Assign => StimCommand::Assign {
                target: device
                    .and_then(|device| device.targets().into_iter().next())
                    .unwrap_or_else(|| "PA".to_string()),
                op: AssignOp::Set,
                value: StimValue::Number(0),
            },
            Kind::Wait => StimCommand::Wait {
                pin: device
                    .and_then(|device| device.pins.first())
                    .map_or_else(|| "PA0".to_string(), |pin| pin.to_string()),
                until: WaitFor::Fall,
            },
            Kind::Device => StimCommand::Device(
                device
                    .or(devices.first())
                    .map_or(0x8000, |device| device.range.start()),
            ),
            Kind::Repeat => StimCommand::Repeat(Some(2)),
            Kind::EndRepeat => StimCommand::EndRepeat,
            Kind::Break => StimCommand::Break,
            Kind::Quit => StimCommand::Quit,
            Kind::Stimulate => StimCommand::Stimulate("other.stim".to_string()),
        })
    }
}

/// The units of a delay in the table: cycles, then the time units.
pub const DELAY_UNITS: [&str; 5] = ["cycles", "ns", "us", "ms", "s"];

/// A delay as the table shows it: the amount and the unit (a position in
/// [`DELAY_UNITS`]).
pub fn delay_fields(delay: Delay) -> (String, usize) {
    match delay {
        Delay::Cycles(cycles) => (cycles.to_string(), 0),
        Delay::Time { amount, unit } => {
            let position = TimeUnit::ALL
                .iter()
                .position(|known| *known == unit)
                .unwrap_or(0);
            (amount.to_string(), position + 1)
        }
    }
}

/// The delay of an amount typed and a unit (a position in
/// [`DELAY_UNITS`]).
pub fn delay_of(amount: &str, unit: usize) -> Result<Delay, String> {
    let unit = if unit == 0 {
        ""
    } else {
        TimeUnit::ALL.get(unit - 1).map_or("", |unit| unit.name())
    };
    match parse_line(&format!("#{}{unit}", amount.trim()))?.command {
        Some(StimCommand::Delay(delay)) => Ok(delay),
        _ => Err(format!("`{amount}` is not a delay")),
    }
}

/// The value of an assignment as the table shows it: `$41` for a port,
/// `0` or `1` for a pin, `*PB` for a copy.
pub fn value_text(value: &StimValue, port: bool) -> String {
    match value {
        StimValue::Number(number) if port => format!("${number:02X}"),
        StimValue::Number(number) => number.to_string(),
        StimValue::Copy(source) => format!("*{source}"),
    }
}

/// The value typed for an assignment to `target`.
pub fn value_of(target: &str, text: &str) -> Result<StimValue, String> {
    match parse_line(&format!("{target} = {}", text.trim()))?.command {
        Some(StimCommand::Assign { value, .. }) => Ok(value),
        _ => Err(format!("`{text}` is not a value")),
    }
}

/// The count of a repeat as the table shows it (empty: for ever).
pub fn count_text(count: Option<u32>) -> String {
    count.map_or_else(String::new, |count| count.to_string())
}

/// The count typed for a repeat (empty: for ever).
pub fn count_of(text: &str) -> Result<Option<u32>, String> {
    match parse_line(&format!("$repeat {}", text.trim()))?.command {
        Some(StimCommand::Repeat(count)) => Ok(count),
        _ => Err(format!("`{text}` is not a count")),
    }
}

/// A row of the table: a line, and why it cannot be read (then its command
/// is `None` and the text is kept as it is).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The line.
    pub line: StimLine,
    /// The error of the line, if any.
    pub error: Option<String>,
}

impl Row {
    fn of_text(text: &str) -> Self {
        match parse_line(text) {
            Ok(line) => Self { line, error: None },
            Err(error) => Self {
                line: StimLine {
                    text: text.to_string(),
                    command: None,
                    comment: None,
                },
                error: Some(error),
            },
        }
    }
}

/// The rows of a stimuli file and whether they changed since it was read
/// or saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    rows: Vec<Row>,
    changed: bool,
}

impl Table {
    /// The table of the text of a file; lines that cannot be read stay as
    /// they are, with their error.
    pub fn from_text(text: &str) -> Self {
        Self {
            rows: text
                .lines()
                .map(|line| Row::of_text(line.trim_end_matches('\r')))
                .collect(),
            changed: false,
        }
    }

    /// The text of the file: every row's line and a line feed.
    pub fn to_text(&self) -> String {
        self.rows
            .iter()
            .map(|row| format!("{}\n", row.line.text))
            .collect()
    }

    /// The rows.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Whether it changed since it was read or saved.
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// It was saved.
    pub fn saved(&mut self) {
        self.changed = false;
    }

    /// The indentation of row `index` holding `command`: two spaces per
    /// repeat around it.
    fn indent(&self, index: usize, command: Option<&StimCommand>) -> usize {
        let mut depth: usize = 0;
        for row in &self.rows[..index.min(self.rows.len())] {
            match row.line.command {
                Some(StimCommand::Repeat(_)) => depth += 1,
                Some(StimCommand::EndRepeat) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if matches!(command, Some(StimCommand::EndRepeat)) {
            depth = depth.saturating_sub(1);
        }
        2 * depth
    }

    /// Gives row `index` the command `command` (`None`: only its comment).
    pub fn set_command(&mut self, index: usize, command: Option<StimCommand>) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let comment = row.line.comment.clone();
        let indent = self.indent(index, command.as_ref());
        self.rows[index] = Row {
            line: StimLine::new(command, comment, indent),
            error: None,
        };
        self.changed = true;
    }

    /// Gives row `index` the comment `comment` (empty: none).
    pub fn set_comment(&mut self, index: usize, comment: &str) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let command = row.line.command.clone();
        let comment = (!comment.trim().is_empty()).then(|| comment.trim().to_string());
        if row.error.is_some() {
            return;
        }
        let indent = self.indent(index, command.as_ref());
        self.rows[index].line = StimLine::new(command, comment, indent);
        self.changed = true;
    }

    /// Replaces row `index` by the line `text` as typed (to correct a line
    /// that cannot be read); returns its error, if any.
    pub fn set_text(&mut self, index: usize, text: &str) -> Option<String> {
        if index >= self.rows.len() {
            return None;
        }
        self.rows[index] = Row::of_text(text);
        self.changed = true;
        self.rows[index].error.clone()
    }

    /// Inserts an empty row at `index` (at the end if past it).
    pub fn insert(&mut self, index: usize) {
        let index = index.min(self.rows.len());
        self.rows.insert(index, Row::of_text(""));
        self.changed = true;
    }

    /// Inserts a copy of row `index` after it.
    pub fn duplicate(&mut self, index: usize) {
        if let Some(row) = self.rows.get(index).cloned() {
            self.rows.insert(index + 1, row);
            self.changed = true;
        }
    }

    /// Deletes row `index`.
    pub fn remove(&mut self, index: usize) {
        if index < self.rows.len() {
            self.rows.remove(index);
            self.changed = true;
        }
    }

    /// Swaps rows `index` and `index + 1`.
    pub fn swap_down(&mut self, index: usize) {
        if index + 1 < self.rows.len() {
            self.rows.swap(index, index + 1);
            self.changed = true;
        }
    }

    /// For every row, the device its pins belong to (a position in
    /// `devices`): chosen by the nearest `$device` line above, or the only
    /// device with pins.
    pub fn devices(&self, devices: &[PinDevice]) -> Vec<Option<usize>> {
        let mut device = (devices.len() == 1).then_some(0);
        self.rows
            .iter()
            .map(|row| {
                if let Some(StimCommand::Device(address)) = row.line.command {
                    device = devices
                        .iter()
                        .position(|found| found.range.contains(address));
                }
                device
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::BusBuilder;
    use sbc_core::devices::{Cia, PortIn, Via};

    use super::*;

    fn range(start: u16, end: u16) -> AddressRange {
        AddressRange::new(start, end).unwrap()
    }

    /// A VIA at `$8000`, a CIA at `$8100`, `PORT_IN` at `$8300`.
    fn devices() -> Vec<PinDevice> {
        let mut builder = BusBuilder::new();
        builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
        builder.add_device(range(0x8100, 0x810F), Box::new(Cia::new(1_000_000)));
        builder.add_device(range(0x8300, 0x8300), Box::new(PortIn::new()));
        let bus = builder.build().unwrap();
        bus.devices()
            .map(|entry| PinDevice {
                item: entry.item,
                name: format!("{} ({})", entry.device.name(), entry.range),
                range: entry.range,
                pins: entry.device.pin_names(),
                inputs: entry.device.input_pins(),
            })
            .collect()
    }

    #[test]
    fn the_targets_of_the_devices() {
        let devices = devices();
        let via = devices[0].targets();
        assert_eq!(&via[..3], ["PA", "PB", "PA0"]);
        assert!(via.contains(&"CB2".to_string()) && !via.contains(&"IRQ".to_string()));
        let cia = devices[1].targets();
        assert!(cia.contains(&"FLAG".to_string()) && !cia.contains(&"PC".to_string()));
        assert_eq!(devices[2].targets()[0], "D");
    }

    #[test]
    fn rows_keep_their_text_until_changed() {
        let text = "// kbd\n$device $8000\n$REPEAT 2\n   PA=0x41 // A\n$endrep\nbad line\n";
        let mut table = Table::from_text(text);
        assert_eq!(table.to_text(), text);
        assert!(!table.changed());
        assert_eq!(
            table.rows()[5]
                .error
                .as_deref()
                .map(|e| e.contains("is not a command")),
            Some(true)
        );
        assert_eq!(
            Kind::of(table.rows()[3].line.command.as_ref()),
            Kind::Assign
        );

        // A changed row is written canonically, indented, with its comment.
        table.set_command(
            3,
            Some(StimCommand::Assign {
                target: "PB".to_string(),
                op: AssignOp::Or,
                value: StimValue::Number(0x80),
            }),
        );
        assert_eq!(table.rows()[3].line.text, "  PB |= $80  // A");
        table.set_comment(3, "");
        assert_eq!(table.rows()[3].line.text, "  PB |= $80");
        table.set_command(4, Some(StimCommand::EndRepeat));
        assert_eq!(table.rows()[4].line.text, "$endrep");
        assert!(table.changed());
        assert_eq!(table.set_text(5, "#20us"), None);
        assert_eq!(Kind::of(table.rows()[5].line.command.as_ref()), Kind::Delay);
        table.saved();
        assert!(!table.changed());
    }

    #[test]
    fn rows_are_inserted_moved_and_deleted() {
        let mut table = Table::from_text("#1\n#2\n");
        table.insert(1);
        assert_eq!(table.to_text(), "#1\n\n#2\n");
        table.duplicate(0);
        table.swap_down(0);
        table.remove(3);
        assert_eq!(table.to_text(), "#1\n#1\n\n");
        table.insert(99);
        assert_eq!(table.rows().len(), 4);
    }

    #[test]
    fn the_device_of_every_row() {
        let devices = devices();
        let table = Table::from_text(
            "PA = 1\n$device $8100\nPA = 1\n$device $8300\nD = 1\n$device $9000\n",
        );
        assert_eq!(
            table.devices(&devices),
            [None, Some(1), Some(1), Some(2), Some(2), None]
        );
        let only_via = &devices[..1];
        assert_eq!(Table::from_text("PA = 1\n").devices(only_via), [Some(0)]);
    }

    #[test]
    fn new_commands_and_the_fields_of_a_row() {
        let devices = devices();
        let via = Some(&devices[0]);
        let command = |kind: Kind| {
            kind.new_command(via, &devices)
                .map(|command| command.to_text())
        };
        assert_eq!(command(Kind::Comment), None);
        assert_eq!(command(Kind::Delay).as_deref(), Some("#10"));
        assert_eq!(command(Kind::Assign).as_deref(), Some("PA = 0"));
        assert_eq!(command(Kind::Wait).as_deref(), Some("$wait PA0 fall"));
        assert_eq!(command(Kind::Device).as_deref(), Some("$device $8000"));
        assert_eq!(command(Kind::Repeat).as_deref(), Some("$repeat 2"));
        for kind in Kind::ALL {
            let made = kind.new_command(via, &devices);
            assert_eq!(Kind::of(made.as_ref()), kind, "{kind:?}");
        }

        assert_eq!(delay_fields(Delay::Cycles(20)), ("20".to_string(), 0));
        let delay = delay_of("1.5", 3).unwrap();
        assert_eq!(delay_fields(delay), ("1.5".to_string(), 3));
        assert_eq!(DELAY_UNITS[3], "ms");
        assert!(delay_of("1.5", 0).is_err(), "cycles are whole");
        assert_eq!(value_of("PA", "0x41"), Ok(StimValue::Number(0x41)));
        assert_eq!(value_of("PA", "*pb"), Ok(StimValue::Copy("PB".to_string())));
        assert!(value_of("PA", "x").is_err());
        assert_eq!(value_text(&StimValue::Number(0x41), true), "$41");
        assert_eq!(value_text(&StimValue::Number(1), false), "1");
        assert_eq!(count_of(""), Ok(None));
        assert_eq!(count_of("5"), Ok(Some(5)));
        assert!(count_of("-1").is_err());
        assert_eq!(count_text(Some(5)), "5");
    }
}
