//! A keypad matrix attached to the pins of other devices (specification,
//! section 7.10): the program selects rows by output pins (straight, or
//! binary through a decoder) and reads the columns on input pins, which
//! the keypad drives.
//!
//! A column is at its active level while a pressed key connects it to an
//! active row, otherwise at the opposite level (as with pull-ups). Several
//! rows may be active at once. With `ghosting` the matrix has no diodes:
//! inactive rows float, so a column also reaches an active row through
//! other pressed keys (phantom keys). With a bounce time the contact of a
//! key chatters for that long after it is pressed or released.
//!
//! The machine updates a keypad after an instruction that wrote to the
//! device of its rows (e.g. the output port that selects a row; a change
//! the device makes by itself is not followed) and while a contact
//! bounces; a key pressed in the window takes effect at once.

#[cfg(test)]
mod tests;

use crate::bus::{Bus, ItemId};
use crate::config::{KeyLine, KeypadConfig, PinList, RowSelect};

/// The keys of the computer that can be bound to keypad keys, by name.
pub const KEY_NAMES: [&str; 77] = [
    "Enter",
    "Space",
    "Tab",
    "Backspace",
    "Escape",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Up",
    "Down",
    "Left",
    "Right",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "Keypad0",
    "Keypad1",
    "Keypad2",
    "Keypad3",
    "Keypad4",
    "Keypad5",
    "Keypad6",
    "Keypad7",
    "Keypad8",
    "Keypad9",
    "KeypadAdd",
    "KeypadSubtract",
    "KeypadMultiply",
    "KeypadDivide",
];

/// More key names: punctuation and the rest of the numeric keypad.
pub const MORE_KEY_NAMES: [&str; 12] = [
    "KeypadDecimal",
    "KeypadEnter",
    "Minus",
    "Equal",
    "Period",
    "Comma",
    "Slash",
    "Semicolon",
    "Apostrophe",
    "LeftBracket",
    "RightBracket",
    "Backslash",
];

/// The name of a key of the computer as written in [`KEY_NAMES`], for a
/// name in any case; `None` if there is no such key.
pub fn canonical_key(name: &str) -> Option<&'static str> {
    KEY_NAMES
        .iter()
        .chain(MORE_KEY_NAMES.iter())
        .find(|known| known.eq_ignore_ascii_case(name))
        .copied()
}

/// The keys of the computer a one-character label is bound to by itself:
/// the letter or digit, and the key of the numeric keypad (which works with
/// every keyboard layout).
pub fn keys_of_label(label: &str) -> Vec<&'static str> {
    let mut chars = label.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Vec::new();
    };
    let c = c.to_ascii_uppercase();
    let mut keys: Vec<&'static str> = Vec::new();
    if c.is_ascii_alphanumeric()
        && let Some(key) = canonical_key(&c.to_string())
    {
        keys.push(key);
    }
    let keypad = match c {
        '0'..='9' => canonical_key(&format!("Keypad{c}")),
        '+' => Some("KeypadAdd"),
        '-' => Some("KeypadSubtract"),
        '*' => Some("KeypadMultiply"),
        '/' => Some("KeypadDivide"),
        '.' => Some("KeypadDecimal"),
        _ => None,
    };
    keys.extend(keypad);
    let other = match c {
        '-' => Some("Minus"),
        '=' => Some("Equal"),
        '.' => Some("Period"),
        ',' => Some("Comma"),
        '/' => Some("Slash"),
        _ => None,
    };
    keys.extend(other);
    keys
}

/// How the rows are selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMode {
    /// One pin per row, active at this level (`true`: high).
    Pins {
        /// The active level.
        high: bool,
    },
    /// Binary into a decoder; row r is active while the number is
    /// `first + r`.
    Decoder {
        /// The decoder output of row 0.
        first: u32,
    },
}

/// A key of the matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// Its label.
    pub label: String,
    /// The keys of the computer that press it.
    pub keys: Vec<&'static str>,
    /// Its row.
    pub row: usize,
    /// Its column.
    pub column: usize,
}

/// A key outside the matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Its label.
    pub label: String,
    /// The keys of the computer that press it.
    pub keys: Vec<&'static str>,
    /// What it is wired to.
    pub line: KeyLine,
}

/// A key in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRef {
    /// A key of the matrix (a position in [`Keypad::keys`]).
    Matrix(usize),
    /// A key outside it (a position in [`Keypad::extras`]).
    Extra(usize),
}

/// Pins of a device, bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    /// The configuration item of the device.
    pub item: ItemId,
    /// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
    pub device: String,
    /// The pins (positions in `Device::pin_names`), in order.
    pub pins: Vec<usize>,
    /// Their names.
    pub names: Vec<String>,
}

/// The contact bounce of a key: it chatters until `until`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bounce {
    until: u64,
    next: u64,
    seed: u32,
}

/// Everything a keypad is made of, bound to the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeypadSetup {
    /// Rows of the matrix.
    pub rows: usize,
    /// Columns of the matrix.
    pub columns: usize,
    /// The row pins.
    pub row_pins: Pins,
    /// How they select the rows.
    pub row_mode: RowMode,
    /// The column pins (driven by the keypad).
    pub column_pins: Pins,
    /// The level of a column while a key of an active row is pressed.
    pub column_high: bool,
    /// The keys of the matrix.
    pub keys: Vec<Key>,
    /// The keys outside it.
    pub extras: Vec<Extra>,
    /// The lines of the window.
    pub layout: Vec<Vec<KeyRef>>,
    /// Phantom keys of a matrix without diodes.
    pub ghosting: bool,
    /// Cycles of contact bounce (0: none).
    pub bounce_cycles: u64,
}

/// A keypad of the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keypad {
    setup: KeypadSetup,
    /// The keys held (in the window, by the keyboard).
    pressed: Vec<bool>,
    /// The contacts as they are (bouncing for a while after a change).
    contact: Vec<bool>,
    bounce: Vec<Option<Bounce>>,
    /// The extra keys held.
    extras_held: Vec<bool>,
    /// The column levels driven last (bit c: column c high); `None` before
    /// the first update.
    driven: Option<u64>,
    /// The writes to the device of the rows at the last update.
    row_writes: u64,
}

impl Keypad {
    /// A keypad with no key pressed.
    pub fn new(setup: KeypadSetup) -> Self {
        let keys = setup.keys.len();
        let extras = setup.extras.len();
        Self {
            setup,
            pressed: vec![false; keys],
            contact: vec![false; keys],
            bounce: vec![None; keys],
            extras_held: vec![false; extras],
            driven: None,
            row_writes: 0,
        }
    }

    /// Whether [`Keypad::update`] has work after an instruction: the
    /// program wrote to the device of the rows, or a contact bounces.
    pub fn wants_update(&self, bus: &Bus) -> bool {
        self.driven.is_none()
            || bus.device_writes(self.setup.row_pins.item) != self.row_writes
            || self.bounce.iter().any(Option::is_some)
    }

    /// What it is made of.
    pub fn setup(&self) -> &KeypadSetup {
        &self.setup
    }

    /// Whether key `key` of the matrix is held.
    pub fn pressed(&self, key: usize) -> bool {
        self.pressed.get(key).copied().unwrap_or(false)
    }

    /// Whether extra key `key` is held.
    pub fn extra_held(&self, key: usize) -> bool {
        self.extras_held.get(key).copied().unwrap_or(false)
    }

    /// Whether the contact of key `key` is closed now (bouncing too).
    pub fn contact(&self, key: usize) -> bool {
        self.contact.get(key).copied().unwrap_or(false)
    }

    /// The column pins (the device and the mask), which the keypad owns.
    pub fn column_mask(&self) -> (ItemId, u64) {
        let pins = &self.setup.column_pins;
        (
            pins.item,
            pins.pins.iter().fold(0, |mask, pin| mask | 1 << pin),
        )
    }

    /// Holds (`true`) or releases key `key` of the matrix at cycle `now`.
    /// Returns whether it changed.
    pub fn set_pressed(&mut self, key: usize, pressed: bool, now: u64) -> bool {
        if key >= self.pressed.len() || self.pressed[key] == pressed {
            return false;
        }
        self.pressed[key] = pressed;
        let cycles = self.setup.bounce_cycles;
        if cycles == 0 {
            self.contact[key] = pressed;
        } else {
            // The contact closes (or opens) at once, then chatters.
            self.contact[key] = pressed;
            let seed = (key as u32).wrapping_mul(2_654_435_761) ^ (now as u32) | 1;
            let mut bounce = Bounce {
                until: now + cycles,
                next: now,
                seed,
            };
            bounce.next = now + chatter(&mut bounce.seed, cycles);
            self.bounce[key] = Some(bounce);
        }
        true
    }

    /// Holds or releases extra key `key`; returns whether it changed.
    pub fn set_extra(&mut self, key: usize, held: bool) -> bool {
        match self.extras_held.get_mut(key) {
            Some(slot) if *slot != held => {
                *slot = held;
                true
            }
            _ => false,
        }
    }

    /// The active rows now (bit r: row r).
    pub fn active_rows(&self, bus: &Bus) -> u64 {
        let pins = &self.setup.row_pins;
        let levels = bus
            .device(pins.item)
            .map_or(0, |device| device.pin_levels());
        let level = |pin: usize| levels & 1 << pin != 0;
        match self.setup.row_mode {
            RowMode::Pins { high } => pins
                .pins
                .iter()
                .enumerate()
                .filter(|(_, pin)| level(**pin) == high)
                .fold(0, |rows, (row, _)| rows | 1 << row),
            RowMode::Decoder { first } => {
                let value = pins
                    .pins
                    .iter()
                    .enumerate()
                    .filter(|(_, pin)| level(**pin))
                    .fold(0u64, |value, (bit, _)| value | 1 << bit);
                let row = value.checked_sub(u64::from(first));
                match row {
                    Some(row) if (row as usize) < self.setup.rows => 1 << row,
                    _ => 0,
                }
            }
        }
    }

    /// The active columns (bit c: column c) for the active rows `rows`.
    fn active_columns(&self, rows: u64) -> u64 {
        let closed = || {
            self.setup
                .keys
                .iter()
                .enumerate()
                .filter(|(index, _)| self.contact[*index])
                .map(|(_, key)| key)
        };
        if !self.setup.ghosting {
            return closed()
                .filter(|key| rows & 1 << key.row != 0)
                .fold(0, |columns, key| columns | 1 << key.column);
        }
        // Without diodes: what is connected to an active row through closed
        // keys and floating rows.
        let mut reached_rows = rows;
        let mut reached_columns = 0u64;
        loop {
            let (mut new_rows, mut new_columns) = (reached_rows, reached_columns);
            for key in closed() {
                if new_rows & 1 << key.row != 0 {
                    new_columns |= 1 << key.column;
                }
                if new_columns & 1 << key.column != 0 {
                    new_rows |= 1 << key.row;
                }
            }
            if (new_rows, new_columns) == (reached_rows, reached_columns) {
                return reached_columns;
            }
            (reached_rows, reached_columns) = (new_rows, new_columns);
        }
    }

    /// The machine is at cycle `now`: the contacts bounce on, the columns
    /// follow the rows. Drives the column pins that change (all of them the
    /// first time). Returns whether a column pin changed.
    pub fn update(&mut self, now: u64, bus: &mut Bus) -> bool {
        let cycles = self.setup.bounce_cycles;
        for (key, slot) in self.bounce.iter_mut().enumerate() {
            let Some(bounce) = slot else {
                continue;
            };
            if now >= bounce.until {
                self.contact[key] = self.pressed[key];
                *slot = None;
                continue;
            }
            while bounce.next <= now {
                self.contact[key] = !self.contact[key];
                bounce.next += chatter(&mut bounce.seed, cycles);
            }
        }
        self.row_writes = bus.device_writes(self.setup.row_pins.item);
        let rows = self.active_rows(bus);
        let active = self.active_columns(rows);
        let high = self.setup.column_high;
        let columns = self.setup.columns;
        let all = if columns >= 64 {
            u64::MAX
        } else {
            (1 << columns) - 1
        };
        let levels = if high { active } else { !active & all };
        if self.driven == Some(levels) {
            return false;
        }
        let changed = self.driven.map_or(all, |driven| driven ^ levels);
        self.driven = Some(levels);
        let pins = &self.setup.column_pins;
        if let Some(device) = bus.device_mut(pins.item) {
            for (column, pin) in pins.pins.iter().enumerate() {
                if changed & 1 << column != 0 {
                    device.drive_pin(*pin, levels & 1 << column != 0);
                }
            }
        }
        true
    }

    /// The rule of the keypad for people, e.g. `row r is active while
    /// PB0-PB3 of 6522 VIA ($8000-$80FF) … is low; a column reads low …`.
    pub fn rule(&self) -> String {
        let setup = &self.setup;
        let level = |high: bool| if high { "high" } else { "low" };
        let rows = &setup.row_pins;
        let row_rule = match setup.row_mode {
            RowMode::Pins { high } => format!(
                "a row is active while its pin ({}) of {} is {}",
                rows.names.join(", "),
                rows.device,
                level(high)
            ),
            RowMode::Decoder { first } => format!(
                "row r is active while {} of {} (bit 0 first) hold {first} + r",
                rows.names.join(", "),
                rows.device
            ),
        };
        format!(
            "{row_rule}; a column ({} of {}) is {} while a pressed key connects it to an active row, otherwise {}",
            setup.column_pins.names.join(", "),
            setup.column_pins.device,
            level(setup.column_high),
            level(!setup.column_high)
        )
    }
}

/// The pins `list` of the device with pins at its address; `drivable`:
/// they must be inputs that can be driven.
fn bind_pins(list: &PinList, bus: &Bus, drivable: bool) -> Result<Pins, String> {
    let entry = bus
        .devices()
        .find(|entry| entry.range.contains(list.address) && !entry.device.pin_names().is_empty())
        .ok_or_else(|| format!("no device with pins at ${:04X}", list.address))?;
    let device = format!("{} ({})", entry.device.name(), entry.range);
    let names = entry.device.pin_names();
    let inputs = entry.device.input_pins();
    let pins = list
        .pins
        .iter()
        .map(|pin| {
            let index = names
                .iter()
                .position(|name| name.eq_ignore_ascii_case(pin))
                .ok_or_else(|| format!("{device} has no pin `{pin}`"))?;
            if drivable && inputs & 1 << index == 0 {
                return Err(format!(
                    "`{pin}` of {device} cannot be driven: the device drives it itself"
                ));
            }
            Ok(index)
        })
        .collect::<Result<Vec<usize>, String>>()?;
    Ok(Pins {
        item: entry.item,
        device,
        pins,
        names: list.pins.clone(),
    })
}

/// Binds a `KEYPAD` item to the machine of `bus`: the devices and pins are
/// found, the bounce time counted in cycles at `clock_hz`.
pub fn bind(config: &KeypadConfig, bus: &Bus, clock_hz: u64) -> Result<KeypadSetup, String> {
    let (row_pins, row_mode) = match &config.row_select {
        RowSelect::Pins { pins, high } => {
            (bind_pins(pins, bus, false)?, RowMode::Pins { high: *high })
        }
        RowSelect::Decoder { pins, first } => (
            bind_pins(pins, bus, false)?,
            RowMode::Decoder { first: *first },
        ),
    };
    let column_pins = bind_pins(&config.column_pins, bus, true)?;
    let keys_of = |label: &crate::config::KeyLabel| -> Vec<&'static str> {
        match &label.key {
            Some(key) => canonical_key(key).into_iter().collect(),
            None => keys_of_label(&label.label),
        }
    };
    let mut keys = Vec::new();
    for (row, line) in config.keys.iter().enumerate() {
        for (column, key) in line.iter().enumerate() {
            if let Some(key) = key {
                keys.push(Key {
                    label: key.label.clone(),
                    keys: keys_of(key),
                    row,
                    column,
                });
            }
        }
    }
    let extras: Vec<Extra> = config
        .extras
        .iter()
        .map(|extra| Extra {
            label: extra.key.label.clone(),
            keys: keys_of(&extra.key),
            line: extra.line,
        })
        .collect();
    let find = |label: &str| {
        keys.iter()
            .position(|key| key.label == label)
            .map(KeyRef::Matrix)
            .or_else(|| {
                extras
                    .iter()
                    .position(|extra| extra.label == label)
                    .map(KeyRef::Extra)
            })
    };
    let layout = match &config.layout {
        // Checked by the parser: every label is there.
        Some(lines) => lines
            .iter()
            .map(|line| line.iter().filter_map(|label| find(label)).collect())
            .collect(),
        None => {
            let mut lines: Vec<Vec<KeyRef>> = (0..config.rows)
                .map(|row| {
                    keys.iter()
                        .enumerate()
                        .filter(|(_, key)| key.row == row)
                        .map(|(index, _)| KeyRef::Matrix(index))
                        .collect()
                })
                .filter(|line: &Vec<KeyRef>| !line.is_empty())
                .collect();
            if !extras.is_empty() {
                lines.push((0..extras.len()).map(KeyRef::Extra).collect());
            }
            lines
        }
    };
    let bounce_cycles = config
        .bounce_us
        .map_or(0, |us| (u64::from(us) * clock_hz).div_ceil(1_000_000));
    Ok(KeypadSetup {
        rows: config.rows,
        columns: config.columns,
        row_pins,
        row_mode,
        column_pins,
        column_high: config.column_high,
        keys,
        extras,
        layout,
        ghosting: config.ghosting,
        bounce_cycles,
    })
}

/// The time to the next chatter of a bouncing contact: a pseudo-random
/// part of the bounce time (deterministic, so that a run repeats).
fn chatter(seed: &mut u32, cycles: u64) -> u64 {
    // xorshift32
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    let unit = (cycles / 16).max(1);
    unit * (1 + u64::from(*seed % 3))
}
