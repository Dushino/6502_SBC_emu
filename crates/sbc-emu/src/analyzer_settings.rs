//! The settings of the logic analyser's window (specification, section
//! 9.6): its lanes, the buffer size, the units and the trigger as entered,
//! saved per configuration next to the layout (`….analyzer`). Devices are
//! named as people see them (`6522 VIA ($8000-$800F)`), so the settings
//! still fit when the items of the configuration are reordered; what no
//! longer fits is left out.

use sbc_core::bus::ItemId;
use sbc_core::debugger::analyzer::{Condition, DEFAULT_CAPACITY, DevicePin, Trigger};
use sbc_core::debugger::{Edge, WatchKind, parse_location};
use sbc_core::formats::Labels;
use sbc_core::machine::Machine;

use crate::analyzer_view::{Lane, PinKey, Units};
use crate::panel::parse_hex;

/// A device with pins as the user interface lists it: its item, the device
/// for people and its pin names.
pub type DeviceWithPins = (ItemId, String, &'static [&'static str]);

/// A pin as saved: the device for people and the pin name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPin {
    /// The device, e.g. `6522 VIA ($8000-$800F)`.
    pub device: String,
    /// The pin, e.g. `PA0`.
    pub pin: String,
}

impl SavedPin {
    /// The pin `key` of the machine's devices `devices`, if found.
    pub fn of(key: &PinKey, devices: &[DeviceWithPins]) -> Option<Self> {
        devices
            .iter()
            .find(|(item, _, _)| *item == key.item)
            .map(|(_, device, _)| Self {
                device: device.clone(),
                pin: key.pin.clone(),
            })
    }

    /// The pin among `devices`, if the device is there and has the pin.
    pub fn find(&self, devices: &[DeviceWithPins]) -> Option<PinKey> {
        devices
            .iter()
            .find(|(_, device, pins)| *device == self.device && pins.contains(&self.pin.as_str()))
            .map(|(item, _, _)| PinKey {
                item: *item,
                pin: self.pin.clone(),
            })
    }

    /// `PA0 @ 6522 VIA ($8000-$800F)`.
    fn to_text(&self) -> String {
        format!("{} @ {}", self.pin, self.device)
    }

    /// Reads [`SavedPin::to_text`].
    fn parse(text: &str) -> Option<Self> {
        let (pin, device) = text.split_once(" @ ")?;
        Some(Self {
            device: device.trim().to_string(),
            pin: pin.trim().to_string(),
        })
    }
}

/// A lane as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedLane {
    /// One channel.
    Pin(SavedPin),
    /// A bus: its name, its device and its pins, bit 0 first.
    Bus {
        /// The name, e.g. `PA`.
        name: String,
        /// The device.
        device: String,
        /// The pins, bit 0 first.
        pins: Vec<String>,
    },
    /// The register accesses of a device.
    Registers(String),
}

/// What the trigger waits for, as chosen in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriggerKind {
    /// No trigger: the analyser records all the time.
    #[default]
    None,
    /// An edge and / or a pattern of pins.
    Pins,
    /// A register access.
    Access,
}

/// The unit of the time recorded after the trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AfterUnit {
    /// Cycles.
    #[default]
    Cycles,
    /// Microseconds.
    Micros,
    /// Milliseconds.
    Millis,
}

impl AfterUnit {
    /// All units, in the order of the window.
    pub const ALL: [AfterUnit; 3] = [AfterUnit::Cycles, AfterUnit::Micros, AfterUnit::Millis];

    /// The name in the window and in the file.
    pub fn name(self) -> &'static str {
        match self {
            AfterUnit::Cycles => "cycles",
            AfterUnit::Micros => "us",
            AfterUnit::Millis => "ms",
        }
    }
}

/// The trigger as entered in the window (also when it cannot be used yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerForm {
    /// What it waits for.
    pub kind: TriggerKind,
    /// The pin and its edge.
    pub edge: Option<(SavedPin, Edge)>,
    /// Pins and their levels (`true`: high).
    pub pattern: Vec<(SavedPin, bool)>,
    /// The address of the access, as typed (an address or a label).
    pub address: String,
    /// Reads, writes or both.
    pub access: WatchKind,
    /// The value of the access, as typed; empty: any.
    pub value: String,
    /// The time recorded after the trigger, as typed.
    pub after: String,
    /// Its unit.
    pub unit: AfterUnit,
    /// Stop the program when the capture is complete.
    pub stop: bool,
}

impl Default for TriggerForm {
    fn default() -> Self {
        Self {
            kind: TriggerKind::None,
            edge: None,
            pattern: Vec::new(),
            address: String::new(),
            access: WatchKind::Write,
            value: String::new(),
            after: "1000".to_string(),
            unit: AfterUnit::Cycles,
            stop: true,
        }
    }
}

/// The name of an edge in the file.
fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::Rising => "rising",
        Edge::Falling => "falling",
        Edge::Any => "any",
    }
}

/// The name of a kind of access in the file and the window.
pub fn access_name(kind: WatchKind) -> &'static str {
    match kind {
        WatchKind::Read => "read",
        WatchKind::Write => "write",
        WatchKind::Access => "read or write",
    }
}

impl TriggerForm {
    /// The time after the trigger in cycles at `clock_hz`.
    pub fn after_cycles(&self, clock_hz: u64) -> Result<u64, String> {
        let text = self.after.trim();
        let value: f64 = text
            .parse()
            .ok()
            .filter(|value: &f64| value.is_finite() && *value >= 0.0)
            .ok_or_else(|| format!("`{text}` is not a time after the trigger"))?;
        let cycles = match self.unit {
            AfterUnit::Cycles => value,
            AfterUnit::Micros => value * clock_hz as f64 / 1e6,
            AfterUnit::Millis => value * clock_hz as f64 / 1e3,
        };
        Ok(cycles.round() as u64)
    }

    /// The trigger for the analyser, with the devices of the machine, the
    /// labels and the clock; `None` for no trigger.
    pub fn trigger(
        &self,
        devices: &[DeviceWithPins],
        machine: &Machine,
        labels: &Labels,
        clock_hz: u64,
    ) -> Result<Option<Trigger>, String> {
        let find = |saved: &SavedPin| -> Result<DevicePin, String> {
            let key = saved
                .find(devices)
                .ok_or_else(|| format!("pin {} of {} not found", saved.pin, saved.device))?;
            DevicePin::find(machine.bus(), key.item, &key.pin).map_err(|error| error.to_string())
        };
        let condition = match self.kind {
            TriggerKind::None => return Ok(None),
            TriggerKind::Pins => {
                let edge = match &self.edge {
                    Some((pin, edge)) => Some((find(pin)?, *edge)),
                    None => None,
                };
                let pattern = self
                    .pattern
                    .iter()
                    .map(|(pin, high)| Ok((find(pin)?, *high)))
                    .collect::<Result<Vec<_>, String>>()?;
                if edge.is_none() && pattern.is_empty() {
                    return Err("choose an edge or a pattern for the trigger".to_string());
                }
                Condition::Pins { edge, pattern }
            }
            TriggerKind::Access => {
                let location = parse_location(&self.address)?;
                let address = location
                    .resolve(labels)
                    .ok_or_else(|| format!("label `{}` not found", self.address.trim()))?;
                let value = match self.value.trim() {
                    "" => None,
                    text => Some(parse_hex(text, 0xFF)? as u8),
                };
                Condition::Access {
                    address,
                    kind: self.access,
                    value,
                }
            }
        };
        Ok(Some(Trigger {
            condition,
            after: self.after_cycles(clock_hz)?,
            stop: self.stop,
        }))
    }
}

/// Everything the window saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyzerSettings {
    /// The size of the buffer.
    pub capacity: usize,
    /// The units of the time axis.
    pub units: Units,
    /// The lanes, top to bottom.
    pub lanes: Vec<SavedLane>,
    /// The trigger.
    pub trigger: TriggerForm,
}

impl Default for AnalyzerSettings {
    fn default() -> Self {
        Self {
            capacity: DEFAULT_CAPACITY,
            units: Units::Cycles,
            lanes: Vec::new(),
            trigger: TriggerForm::default(),
        }
    }
}

impl AnalyzerSettings {
    /// The lanes `lanes` as saved, with the devices of the machine.
    pub fn saved_lanes(
        lanes: &[Lane],
        devices: &[DeviceWithPins],
        registers: &[(ItemId, String)],
    ) -> Vec<SavedLane> {
        let device_of = |item: ItemId| {
            devices
                .iter()
                .find(|(found, _, _)| *found == item)
                .map(|(_, device, _)| device.clone())
        };
        lanes
            .iter()
            .filter_map(|lane| match lane {
                Lane::Pin(key) => SavedPin::of(key, devices).map(SavedLane::Pin),
                Lane::Bus { name, pins } => Some(SavedLane::Bus {
                    name: name.clone(),
                    device: device_of(pins.first()?.item)?,
                    pins: pins.iter().map(|pin| pin.pin.clone()).collect(),
                }),
                Lane::Registers(item) => registers
                    .iter()
                    .find(|(found, _)| found == item)
                    .map(|(_, device)| SavedLane::Registers(device.clone())),
            })
            .collect()
    }

    /// Reads the text of a settings file; what is not valid is left out.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let trigger = &mut settings.trigger;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "capacity" => {
                    if let Ok(capacity) = value.parse::<usize>() {
                        settings.capacity = capacity.clamp(1, MAX_CAPACITY);
                    }
                }
                "units" => {
                    settings.units = if value == "time" {
                        Units::Time
                    } else {
                        Units::Cycles
                    }
                }
                "lane" => {
                    if let Some(lane) = parse_lane(value) {
                        settings.lanes.push(lane);
                    }
                }
                "trigger" => {
                    trigger.kind = match value {
                        "pins" => TriggerKind::Pins,
                        "access" => TriggerKind::Access,
                        _ => TriggerKind::None,
                    }
                }
                "trigger_edge" => {
                    trigger.edge = value.split_once(' ').and_then(|(edge, pin)| {
                        let edge = Edge::ALL.into_iter().find(|e| edge_name(*e) == edge)?;
                        Some((SavedPin::parse(pin)?, edge))
                    });
                }
                "trigger_pattern" => {
                    if let Some((level, pin)) = value.split_once(' ')
                        && let Some(pin) = SavedPin::parse(pin)
                        && (level == "high" || level == "low")
                    {
                        trigger.pattern.push((pin, level == "high"));
                    }
                }
                "trigger_address" => trigger.address = value.to_string(),
                "trigger_access" => {
                    if let Some(kind) = [WatchKind::Read, WatchKind::Write, WatchKind::Access]
                        .into_iter()
                        .find(|kind| access_name(*kind) == value)
                    {
                        trigger.access = kind;
                    }
                }
                "trigger_value" => trigger.value = value.to_string(),
                "trigger_after" => trigger.after = value.to_string(),
                "trigger_unit" => {
                    if let Some(unit) = AfterUnit::ALL.into_iter().find(|unit| unit.name() == value)
                    {
                        trigger.unit = unit;
                    }
                }
                "trigger_stop" => trigger.stop = value == "1",
                _ => {}
            }
        }
        settings
    }

    /// The text of a settings file.
    pub fn to_text(&self) -> String {
        let mut text = format!("capacity={}\n", self.capacity);
        let units = match self.units {
            Units::Cycles => "cycles",
            Units::Time => "time",
        };
        text.push_str(&format!("units={units}\n"));
        for lane in &self.lanes {
            let line = match lane {
                SavedLane::Pin(pin) => format!("pin {}", pin.to_text()),
                SavedLane::Bus { name, device, pins } => {
                    format!("bus {name} {} @ {device}", pins.join(","))
                }
                SavedLane::Registers(device) => format!("registers @ {device}"),
            };
            text.push_str(&format!("lane={line}\n"));
        }
        let trigger = &self.trigger;
        let kind = match trigger.kind {
            TriggerKind::None => "none",
            TriggerKind::Pins => "pins",
            TriggerKind::Access => "access",
        };
        text.push_str(&format!("trigger={kind}\n"));
        if let Some((pin, edge)) = &trigger.edge {
            text.push_str(&format!(
                "trigger_edge={} {}\n",
                edge_name(*edge),
                pin.to_text()
            ));
        }
        for (pin, high) in &trigger.pattern {
            let level = if *high { "high" } else { "low" };
            text.push_str(&format!("trigger_pattern={level} {}\n", pin.to_text()));
        }
        text.push_str(&format!(
            "trigger_address={}\ntrigger_access={}\ntrigger_value={}\ntrigger_after={}\ntrigger_unit={}\ntrigger_stop={}\n",
            trigger.address.trim(),
            access_name(trigger.access),
            trigger.value.trim(),
            trigger.after.trim(),
            trigger.unit.name(),
            u8::from(trigger.stop)
        ));
        text
    }
}

/// The largest buffer offered: 16 M entries, 256 MB.
pub const MAX_CAPACITY: usize = 1 << 24;

/// Reads a lane line: `pin PA0 @ …`, `bus PA PA0,…,PA7 @ …`,
/// `registers @ …`.
fn parse_lane(text: &str) -> Option<SavedLane> {
    let (kind, rest) = text.split_once(' ')?;
    match kind {
        "pin" => SavedPin::parse(rest).map(SavedLane::Pin),
        "bus" => {
            let (name, rest) = rest.split_once(' ')?;
            let (pins, device) = rest.split_once(" @ ")?;
            let pins: Vec<String> = pins.split(',').map(|pin| pin.trim().to_string()).collect();
            (!pins.is_empty()).then(|| SavedLane::Bus {
                name: name.to_string(),
                device: device.trim().to_string(),
                pins,
            })
        }
        "registers" => rest
            .strip_prefix("@ ")
            .map(|device| SavedLane::Registers(device.trim().to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::address::AddressRange;
    use sbc_core::bus::BusBuilder;
    use sbc_core::cpu::CpuKind;
    use sbc_core::devices::Via;

    use super::*;

    /// A machine with a VIA at `$8000`, and its devices with pins.
    fn machine() -> (Machine, Vec<DeviceWithPins>) {
        let mut builder = BusBuilder::new();
        builder.add_ram(AddressRange::new(0x0000, 0x7FFF).unwrap());
        builder.add_device(
            AddressRange::new(0x8000, 0x800F).unwrap(),
            Box::new(Via::new()),
        );
        builder.add_ram(AddressRange::new(0x8010, 0xFFFF).unwrap());
        let machine = Machine::new(CpuKind::Wdc65c02, builder.build().unwrap());
        let devices = machine
            .bus()
            .devices()
            .map(|entry| {
                (
                    entry.item,
                    format!("{} ({})", entry.device.name(), entry.range),
                    entry.device.pin_names(),
                )
            })
            .collect();
        (machine, devices)
    }

    fn pin(name: &str) -> SavedPin {
        SavedPin {
            device: "6522 VIA ($8000-$800F)".to_string(),
            pin: name.to_string(),
        }
    }

    #[test]
    fn settings_are_read_as_written() {
        let settings = AnalyzerSettings {
            capacity: 4096,
            units: Units::Time,
            lanes: vec![
                SavedLane::Bus {
                    name: "PA".to_string(),
                    device: "6522 VIA ($8000-$800F)".to_string(),
                    pins: (0..8).map(|bit| format!("PA{bit}")).collect(),
                },
                SavedLane::Pin(pin("CA2")),
                SavedLane::Registers("6522 VIA ($8000-$800F)".to_string()),
            ],
            trigger: TriggerForm {
                kind: TriggerKind::Pins,
                edge: Some((pin("CA2"), Edge::Falling)),
                pattern: vec![(pin("PA0"), true), (pin("PB1"), false)],
                address: "_KBD+1".to_string(),
                access: WatchKind::Access,
                value: "$41".to_string(),
                after: "2.5".to_string(),
                unit: AfterUnit::Millis,
                stop: false,
            },
        };
        let text = settings.to_text();
        assert!(
            text.contains("lane=bus PA PA0,PA1,PA2,PA3,PA4,PA5,PA6,PA7 @ 6522 VIA ($8000-$800F)\n")
        );
        assert!(text.contains("trigger_edge=falling CA2 @ 6522 VIA ($8000-$800F)\n"));
        assert_eq!(AnalyzerSettings::parse(&text), settings);
        assert_eq!(AnalyzerSettings::parse(""), AnalyzerSettings::default());
        let odd = AnalyzerSettings::parse("capacity=0\nlane=nonsense\nlane=pin PA0\nunits=x\n");
        assert_eq!(odd.capacity, 1);
        assert!(odd.lanes.is_empty());
    }

    #[test]
    fn saved_pins_are_found_by_the_device() {
        let (_, devices) = machine();
        let key = pin("PB7").find(&devices).unwrap();
        assert_eq!(key.pin, "PB7");
        assert_eq!(SavedPin::of(&key, &devices), Some(pin("PB7")));
        assert_eq!(pin("PZ9").find(&devices), None);
        let elsewhere = SavedPin {
            device: "6522 VIA ($9000-$900F)".to_string(),
            pin: "PA0".to_string(),
        };
        assert_eq!(elsewhere.find(&devices), None);
    }

    #[test]
    fn the_form_gives_the_trigger() {
        let (machine, devices) = machine();
        let mut labels = Labels::new();
        labels.add("_ORB", 0x8000);
        let mut form = TriggerForm::default();
        assert_eq!(
            form.trigger(&devices, &machine, &labels, 1_000_000),
            Ok(None)
        );

        form.kind = TriggerKind::Pins;
        assert_eq!(
            form.trigger(&devices, &machine, &labels, 1_000_000),
            Err("choose an edge or a pattern for the trigger".to_string())
        );
        form.edge = Some((pin("CA2"), Edge::Falling));
        form.pattern = vec![(pin("PA0"), true)];
        form.after = "20".to_string();
        form.unit = AfterUnit::Micros;
        let trigger = form
            .trigger(&devices, &machine, &labels, 2_000_000)
            .unwrap()
            .unwrap();
        assert_eq!(trigger.after, 40, "20 µs at 2 MHz");
        assert!(trigger.stop);
        let Condition::Pins { edge, pattern } = trigger.condition else {
            panic!();
        };
        assert_eq!(edge.unwrap().0.index, Some(17), "CA2");
        assert_eq!(pattern[0].0.pin, "PA0");

        form.pattern = vec![(pin("PZ9"), true)];
        assert_eq!(
            form.trigger(&devices, &machine, &labels, 1_000_000),
            Err("pin PZ9 of 6522 VIA ($8000-$800F) not found".to_string())
        );

        form.kind = TriggerKind::Access;
        form.address = "_ORB+1".to_string();
        form.value = "41".to_string();
        form.after = "x".to_string();
        assert_eq!(
            form.trigger(&devices, &machine, &labels, 1_000_000),
            Err("`x` is not a time after the trigger".to_string())
        );
        form.after = "3".to_string();
        form.unit = AfterUnit::Cycles;
        let trigger = form
            .trigger(&devices, &machine, &labels, 1_000_000)
            .unwrap()
            .unwrap();
        assert_eq!(
            trigger.condition,
            Condition::Access {
                address: 0x8001,
                kind: WatchKind::Write,
                value: Some(0x41)
            }
        );
        form.address = "_NONE".to_string();
        assert!(
            form.trigger(&devices, &machine, &labels, 1_000_000)
                .is_err()
        );
    }
}
