//! What the peripherals on the pins of other devices (keypads, displays;
//! specification, sections 7.10 and 7.11) share: pins of the configuration
//! bound to a device of the machine, and lines (the rows of a keypad, the
//! digits of a display) selected by pins, straight or through a decoder.

use crate::bus::{Bus, ItemId};
use crate::config::{LineSelect, PinList};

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

impl Pins {
    /// The levels of the pins of the device now (bit p: pin p high).
    pub fn device_levels(&self, bus: &Bus) -> u64 {
        bus.device(self.item)
            .map_or(0, |device| device.pin_levels())
    }

    /// The pins as a mask of the device's pins.
    pub fn mask(&self) -> u64 {
        self.pins.iter().fold(0, |mask, pin| mask | 1 << pin)
    }
}

/// How the pins select the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    /// One pin per line, active at this level (`true`: high).
    Pins {
        /// The active level.
        high: bool,
    },
    /// Binary into a decoder; line l is selected while the number is
    /// `first + l` (`first - l` with `down`).
    Decoder {
        /// The decoder output of line 0.
        first: u32,
        /// The outputs go down from `first`.
        down: bool,
    },
}

/// Lines selected by pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The pins: one per line, or the decoder's input, bit 0 first.
    pub pins: Pins,
    /// How they select the lines.
    pub mode: SelectMode,
}

impl Selection {
    /// The lines of `lines` selected now (bit l: line l).
    pub fn selected(&self, bus: &Bus, lines: usize) -> u64 {
        let levels = self.pins.device_levels(bus);
        let level = |pin: usize| levels & 1 << pin != 0;
        match self.mode {
            SelectMode::Pins { high } => self
                .pins
                .pins
                .iter()
                .enumerate()
                .filter(|(_, pin)| level(**pin) == high)
                .fold(0, |selected, (line, _)| selected | 1 << line),
            SelectMode::Decoder { first, down } => {
                let value = self
                    .pins
                    .pins
                    .iter()
                    .enumerate()
                    .filter(|(_, pin)| level(**pin))
                    .fold(0u64, |value, (bit, _)| value | 1 << bit);
                let first = u64::from(first);
                let line = if down {
                    first.checked_sub(value)
                } else {
                    value.checked_sub(first)
                };
                match line {
                    Some(line) if (line as usize) < lines => 1 << line,
                    _ => 0,
                }
            }
        }
    }

    /// The decoder output of line `line`.
    fn output(first: u32, down: bool, line: usize) -> u64 {
        if down {
            u64::from(first) - line as u64
        } else {
            u64::from(first) + line as u64
        }
    }

    /// What selects line `line`, e.g. `pin PB1` or `decoder output 6 of
    /// PB1, PB2, PB3, PB4`.
    pub fn line_rule(&self, line: usize) -> String {
        match self.mode {
            SelectMode::Pins { .. } => format!("pin {}", self.pins.names[line]),
            SelectMode::Decoder { first, down } => format!(
                "decoder output {} of {}",
                Self::output(first, down, line),
                self.pins.names.join(", ")
            ),
        }
    }

    /// The rule for people, e.g. `a row is active while its pin (PB0, …)
    /// of 6522 VIA ($8000-$80FF) is low` or `digit d is selected while
    /// PB1, … of … (bit 0 first) hold 4 + d`: `noun` names a line, `state`
    /// what it is when selected, `letter` its number.
    pub fn rule(&self, noun: &str, state: &str, letter: &str) -> String {
        let level = |high: bool| if high { "high" } else { "low" };
        let names = self.pins.names.join(", ");
        let device = &self.pins.device;
        match self.mode {
            SelectMode::Pins { high } => format!(
                "a {noun} is {state} while its pin ({names}) of {device} is {}",
                level(high)
            ),
            SelectMode::Decoder { first, down } => format!(
                "{noun} {letter} is {state} while {names} of {device} (bit 0 first) hold {first} {} {letter}",
                if down { "-" } else { "+" }
            ),
        }
    }
}

/// The pins `list` of the device with pins at its address; `drivable`:
/// they must be inputs that can be driven.
pub fn bind_pins(list: &PinList, bus: &Bus, drivable: bool) -> Result<Pins, String> {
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

/// Binds the selection of lines of the configuration to the machine of
/// `bus`.
pub fn bind_selection(select: &LineSelect, bus: &Bus) -> Result<Selection, String> {
    Ok(match select {
        LineSelect::Pins { pins, high } => Selection {
            pins: bind_pins(pins, bus, false)?,
            mode: SelectMode::Pins { high: *high },
        },
        LineSelect::Decoder { pins, first, down } => Selection {
            pins: bind_pins(pins, bus, false)?,
            mode: SelectMode::Decoder {
                first: *first,
                down: *down,
            },
        },
    })
}
