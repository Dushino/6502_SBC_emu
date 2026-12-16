//! Pin points (specification, section 9.2): stop the program when a pin of
//! a device changes, e.g. an input of the VIA switched in its window or an
//! output the program or a timer drives. A pin is named as the device names
//! it (`PA3`, `CA2`, `IRQ`, `D0`, see `Device::pin_names`). The machine
//! checks the watched pins after every cycle of their device, so a pulse of
//! one cycle is caught too.

use crate::bus::{Bus, ItemId};
use crate::machine::PinEdge;

/// Identifies a pin point; stays the same while the point exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PinPointId(u32);

/// Which changes of a pin stop the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    /// From low to high (an `IRQ` pin, active low: the device stops
    /// requesting).
    Rising,
    /// From high to low (an `IRQ` pin: the device starts requesting).
    Falling,
    /// Both.
    Any,
}

impl Edge {
    /// All edges, in the order of the user interface.
    pub const ALL: [Edge; 3] = [Edge::Rising, Edge::Falling, Edge::Any];

    /// Whether a change to `high` counts.
    pub fn matches(self, high: bool) -> bool {
        match self {
            Edge::Rising => high,
            Edge::Falling => !high,
            Edge::Any => true,
        }
    }

    /// Its name for people, e.g. `rising`.
    pub fn name(self) -> &'static str {
        match self {
            Edge::Rising => "rising",
            Edge::Falling => "falling",
            Edge::Any => "any change",
        }
    }
}

/// A pin point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinPoint {
    /// Its identity.
    pub id: PinPointId,
    /// The configuration item of the device.
    pub item: ItemId,
    /// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
    pub device: String,
    /// The name of the pin, e.g. `PA3`.
    pub pin: String,
    /// The changes that stop the program.
    pub edge: Edge,
    /// A disabled point does not stop the program.
    pub enabled: bool,
    /// The position of the pin in `Device::pin_names`; `None` while the
    /// device has no such pin (after a power cycle with another
    /// configuration).
    pub index: Option<usize>,
}

/// Why a pin point could not be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinPointError {
    /// There is no device of this item.
    NoDevice,
    /// The device has no pin of this name.
    NoPin(String),
}

impl std::fmt::Display for PinPointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PinPointError::NoDevice => write!(f, "there is no such device"),
            PinPointError::NoPin(pin) => write!(f, "the device has no pin `{pin}`"),
        }
    }
}

/// The device of `item` for people, and the position of `pin` among its
/// pins.
pub(super) fn find(bus: &Bus, item: ItemId, pin: &str) -> Result<(String, usize), PinPointError> {
    let entry = bus
        .devices()
        .find(|entry| entry.item == item)
        .ok_or(PinPointError::NoDevice)?;
    let index = entry
        .device
        .pin_names()
        .iter()
        .position(|name| *name == pin)
        .ok_or_else(|| PinPointError::NoPin(pin.to_string()))?;
    Ok((format!("{} ({})", entry.device.name(), entry.range), index))
}

/// All pin points.
#[derive(Debug, Clone, Default)]
pub struct PinPoints {
    list: Vec<PinPoint>,
    next_id: u32,
}

impl PinPoints {
    /// No pin points.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a point at `pin` of the device added as `item`, or changes the
    /// edge of the point there already.
    pub fn add(
        &mut self,
        bus: &Bus,
        item: ItemId,
        pin: &str,
        edge: Edge,
    ) -> Result<PinPointId, PinPointError> {
        let (device, index) = find(bus, item, pin)?;
        if let Some(point) = self
            .list
            .iter_mut()
            .find(|point| point.item == item && point.pin == pin)
        {
            point.edge = edge;
            point.enabled = true;
            return Ok(point.id);
        }
        let id = PinPointId(self.next_id);
        self.next_id += 1;
        self.list.push(PinPoint {
            id,
            item,
            device,
            pin: pin.to_string(),
            edge,
            enabled: true,
            index: Some(index),
        });
        Ok(id)
    }

    /// Deletes a point; false if there is no such point.
    pub fn remove(&mut self, id: PinPointId) -> bool {
        let count = self.list.len();
        self.list.retain(|point| point.id != id);
        self.list.len() != count
    }

    /// Enables or disables a point; false if there is no such point.
    pub fn set_enabled(&mut self, id: PinPointId, enabled: bool) -> bool {
        match self.list.iter_mut().find(|point| point.id == id) {
            Some(point) => {
                point.enabled = enabled;
                true
            }
            None => false,
        }
    }

    /// The point at `pin` of the device added as `item`, if any.
    pub fn at(&self, item: ItemId, pin: &str) -> Option<&PinPoint> {
        self.list
            .iter()
            .find(|point| point.item == item && point.pin == pin)
    }

    /// The point with this identity.
    pub fn get(&self, id: PinPointId) -> Option<&PinPoint> {
        self.list.iter().find(|point| point.id == id)
    }

    /// All points, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &PinPoint> {
        self.list.iter()
    }

    /// Number of points.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are no points.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The pins the machine has to watch: per device the mask of the pins
    /// of its enabled points.
    pub fn watches(&self) -> Vec<(ItemId, u64)> {
        let mut watches: Vec<(ItemId, u64)> = Vec::new();
        for point in self.list.iter().filter(|point| point.enabled) {
            let Some(index) = point.index else {
                continue;
            };
            match watches.iter_mut().find(|(item, _)| *item == point.item) {
                Some((_, mask)) => *mask |= 1 << index,
                None => watches.push((point.item, 1 << index)),
            }
        }
        watches
    }

    /// The first enabled point that `edge` triggers.
    pub fn hit(&self, edge: &PinEdge) -> Option<PinPointId> {
        self.list
            .iter()
            .find(|point| {
                point.enabled
                    && point.item == edge.item
                    && point.index == Some(edge.pin)
                    && point.edge.matches(edge.high)
            })
            .map(|point| point.id)
    }

    /// Finds the devices and pins again after a power cycle: a point whose
    /// device or pin is gone stays in the list but does not stop. Returns
    /// those.
    pub fn resolve(&mut self, bus: &Bus) -> Vec<PinPointId> {
        let mut lost = Vec::new();
        for point in &mut self.list {
            match find(bus, point.item, &point.pin) {
                Ok((device, index)) if device == point.device => point.index = Some(index),
                _ => {
                    point.index = None;
                    lost.push(point.id);
                }
            }
        }
        lost
    }
}
