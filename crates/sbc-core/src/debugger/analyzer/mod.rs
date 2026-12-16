//! The logic analyser (specification, section 9.6): records the changes of
//! chosen pins of the devices (the channels) and the CPU's accesses to the
//! registers of chosen devices, with the cycle and the instruction, while
//! the program runs.
//!
//! The analyser is part of the [`Debugger`](super::Debugger): the debugger
//! asks the machine to watch the pins of the channels (with those of the
//! pin points), gives every change and every register access to the
//! analyser after each step, and stops the program when a capture is
//! complete, if the trigger says so. Changes made from outside (a click in
//! a device's window, the RES line) are found by comparing the pins with
//! the levels seen last ([`Analyzer::poll`]).
//!
//! # Trigger
//!
//! Without a trigger the analyser records all the time; the
//! [`Recording`] keeps the newest changes. An armed trigger waits for its
//! condition ([`Condition`]); then the analyser records for
//! [`Trigger::after`] more cycles and the capture is complete: nothing is
//! recorded any more until the analyser is armed again or restarted.

mod recording;
mod vcd;

#[cfg(test)]
mod tests;

pub use recording::{Cause, Entry, Recording, What};
pub use vcd::write_vcd;

use super::pins::{self, Edge, PinPointError};
use super::watchpoints::WatchKind;
use crate::address::AddressRange;
use crate::bus::{Access, Bus, ItemId};
use crate::machine::{Machine, Origin, PinEdge};

/// Changes kept by default: 1 M, 16 MB.
pub const DEFAULT_CAPACITY: usize = 1 << 20;

/// A pin of a device chosen by the user: a channel or a pin of the
/// trigger. It is found again by its names after a power cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePin {
    /// The configuration item of the device.
    pub item: ItemId,
    /// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
    pub device: String,
    /// The name of the pin, e.g. `PA3`.
    pub pin: String,
    /// The position of the pin in `Device::pin_names`; `None` while the
    /// device has no such pin (after a power cycle with another
    /// configuration).
    pub index: Option<usize>,
}

impl DevicePin {
    /// The pin named `pin` of the device added as `item`.
    pub fn find(bus: &Bus, item: ItemId, pin: &str) -> Result<Self, PinPointError> {
        let (device, index) = pins::find(bus, item, pin)?;
        Ok(Self {
            item,
            device,
            pin: pin.to_string(),
            index: Some(index),
        })
    }

    /// Finds the pin again after a power cycle; false if the device or the
    /// pin is gone.
    fn resolve(&mut self, bus: &Bus) -> bool {
        self.index = match pins::find(bus, self.item, &self.pin) {
            Ok((device, index)) if device == self.device => Some(index),
            _ => None,
        };
        self.index.is_some()
    }

    /// Whether this is pin `index` of the device added as `item`.
    fn is(&self, item: ItemId, index: usize) -> bool {
        self.item == item && self.index == Some(index)
    }
}

/// A device whose register accesses are recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterDevice {
    /// The configuration item of the device.
    pub item: ItemId,
    /// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
    pub device: String,
    /// Its addresses; `None` while the device is gone (after a power cycle
    /// with another configuration).
    pub range: Option<AddressRange>,
}

impl RegisterDevice {
    /// Finds the device again after a power cycle.
    fn resolve(&mut self, bus: &Bus) {
        self.range = match find_device(bus, self.item) {
            Some((device, range)) if device == self.device => Some(range),
            _ => None,
        };
    }
}

/// The device added as `item` for people, and its addresses.
fn find_device(bus: &Bus, item: ItemId) -> Option<(String, AddressRange)> {
    bus.devices().find(|entry| entry.item == item).map(|entry| {
        (
            format!("{} ({})", entry.device.name(), entry.range),
            entry.range,
        )
    })
}

/// What fires the trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// Pins: an edge of one pin, a pattern of levels of pins (each high or
    /// low; the pins not listed do not matter), or both: the edge while the
    /// pattern holds. A pattern alone fires when it becomes true, not while
    /// it stays true. The pins of one cycle change together: `PA = $41`
    /// written at once is one change, not two.
    Pins {
        /// The pin and its edge.
        edge: Option<(DevicePin, Edge)>,
        /// The pins and their levels (`true`: high).
        pattern: Vec<(DevicePin, bool)>,
    },
    /// An access of the CPU to an address, e.g. a write to a register of a
    /// device.
    Access {
        /// The address.
        address: u16,
        /// Reads, writes or both.
        kind: WatchKind,
        /// Only this value; `None`: any.
        value: Option<u8>,
    },
}

/// The trigger of a capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    /// What fires it.
    pub condition: Condition,
    /// Cycles recorded after the trigger.
    pub after: u64,
    /// The program stops when the capture is complete.
    pub stop: bool,
}

/// Why a trigger cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerError {
    /// A pin condition without an edge and without a pattern.
    NoCondition,
}

impl std::fmt::Display for TriggerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TriggerError::NoCondition => write!(f, "the trigger needs an edge or a pattern"),
        }
    }
}

/// A complete capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capture {
    /// The cycle of the trigger.
    pub trigger: u64,
    /// The buffer filled up before the time after the trigger passed: the
    /// recording ends early.
    pub full: bool,
}

/// What the analyser does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It records without a trigger; the buffer keeps the newest changes.
    Recording,
    /// It records and waits for the trigger.
    Armed,
    /// The trigger came at cycle `at`; it records until cycle `end`.
    Triggered {
        /// The cycle of the trigger.
        at: u64,
        /// The last cycle recorded.
        end: u64,
    },
    /// The capture is complete; nothing is recorded.
    Complete(Capture),
}

/// The logic analyser.
#[derive(Debug, Clone)]
pub struct Analyzer {
    channels: Vec<DevicePin>,
    registers: Vec<RegisterDevice>,
    capacity: usize,
    trigger: Option<Trigger>,
    state: State,
    recording: Recording,
    /// The levels of all pins of the devices with a channel or a pin of
    /// the armed trigger, as seen last (bit n = pin n).
    levels: Vec<(ItemId, u64)>,
    /// Whether the pattern of the armed trigger held at the last change.
    pattern_held: bool,
    /// A capture completed and not taken by the debugger yet.
    completed: Option<Capture>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    /// An analyser without channels and without a trigger.
    pub fn new() -> Self {
        Self {
            channels: Vec::new(),
            registers: Vec::new(),
            capacity: DEFAULT_CAPACITY,
            trigger: None,
            state: State::Recording,
            recording: Recording::new(Vec::new(), Vec::new(), DEFAULT_CAPACITY, 0, Vec::new()),
            levels: Vec::new(),
            pattern_held: false,
            completed: None,
        }
    }

    /// The channels, in the order they were added.
    pub fn channels(&self) -> &[DevicePin] {
        &self.channels
    }

    /// Adds the pin `pin` of the device added as `item` as a channel and
    /// starts a new recording (see [`Analyzer::restart`]). A channel there
    /// already stays as it is.
    pub fn add_channel(
        &mut self,
        machine: &Machine,
        item: ItemId,
        pin: &str,
    ) -> Result<(), PinPointError> {
        if self
            .channels
            .iter()
            .any(|channel| channel.item == item && channel.pin == pin)
        {
            return Ok(());
        }
        self.channels
            .push(DevicePin::find(machine.bus(), item, pin)?);
        self.restart(machine);
        Ok(())
    }

    /// Removes a channel and starts a new recording; false if there is no
    /// such channel.
    pub fn remove_channel(&mut self, machine: &Machine, item: ItemId, pin: &str) -> bool {
        let count = self.channels.len();
        self.channels
            .retain(|channel| !(channel.item == item && channel.pin == pin));
        let removed = self.channels.len() != count;
        if removed {
            self.restart(machine);
        }
        removed
    }

    /// The devices whose register accesses are recorded.
    pub fn register_devices(&self) -> &[RegisterDevice] {
        &self.registers
    }

    /// Records the register accesses of the device added as `item` too and
    /// starts a new recording. A device recorded already stays as it is.
    pub fn add_register_device(
        &mut self,
        machine: &Machine,
        item: ItemId,
    ) -> Result<(), PinPointError> {
        if self.registers.iter().any(|device| device.item == item) {
            return Ok(());
        }
        let (device, range) = find_device(machine.bus(), item).ok_or(PinPointError::NoDevice)?;
        self.registers.push(RegisterDevice {
            item,
            device,
            range: Some(range),
        });
        self.restart(machine);
        Ok(())
    }

    /// Stops recording the register accesses of the device added as `item`
    /// and starts a new recording; false if they were not recorded.
    pub fn remove_register_device(&mut self, machine: &Machine, item: ItemId) -> bool {
        let count = self.registers.len();
        self.registers.retain(|device| device.item != item);
        let removed = self.registers.len() != count;
        if removed {
            self.restart(machine);
        }
        removed
    }

    /// How many changes and register accesses the buffer keeps.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Sets how many changes and register accesses the buffer keeps (at
    /// least 1) and starts a new recording.
    pub fn set_capacity(&mut self, machine: &Machine, capacity: usize) {
        self.capacity = capacity.max(1);
        self.restart(machine);
    }

    /// The trigger.
    pub fn trigger(&self) -> Option<&Trigger> {
        self.trigger.as_ref()
    }

    /// Sets or removes the trigger. An armed analyser is no longer armed:
    /// it records on without a trigger until [`Analyzer::arm`]; a capture
    /// triggered or complete stays.
    pub fn set_trigger(&mut self, trigger: Option<Trigger>) -> Result<(), TriggerError> {
        if let Some(Trigger {
            condition:
                Condition::Pins {
                    edge: None,
                    pattern,
                },
            ..
        }) = &trigger
            && pattern.is_empty()
        {
            return Err(TriggerError::NoCondition);
        }
        self.trigger = trigger;
        if self.state == State::Armed {
            self.state = State::Recording;
        }
        Ok(())
    }

    /// What the analyser does.
    pub fn state(&self) -> State {
        self.state
    }

    /// The recording.
    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// Arms the trigger: the analyser waits for its condition. A capture
    /// triggered or complete is replaced by a new recording; otherwise the
    /// recording goes on, and what it holds is the history before the
    /// trigger. False without a trigger.
    pub fn arm(&mut self, machine: &Machine) -> bool {
        if self.trigger.is_none() {
            return false;
        }
        match self.state {
            State::Triggered { .. } | State::Complete(_) => self.new_recording(machine),
            State::Recording | State::Armed => self.poll(machine),
        }
        self.state = State::Armed;
        self.track(machine.bus());
        self.pattern_held = self.pattern_holds();
        true
    }

    /// Stops waiting for the trigger (or for the end of a triggered
    /// capture): the analyser records on without a trigger. A complete
    /// capture stays.
    pub fn disarm(&mut self) {
        if matches!(self.state, State::Armed | State::Triggered { .. }) {
            self.state = State::Recording;
            self.recording.clear_trigger();
        }
    }

    /// Drops the recording and starts a new one from now, with the levels
    /// of now. An armed analyser stays armed; a capture triggered or
    /// complete is dropped, and the analyser records without a trigger.
    pub fn restart(&mut self, machine: &Machine) {
        let armed = self.state == State::Armed;
        self.state = State::Recording;
        self.new_recording(machine);
        if armed {
            self.arm(machine);
        }
    }

    /// After a power cycle (a new machine): finds the channels, the devices
    /// and the pins of the trigger again and starts a new recording. An
    /// armed analyser stays armed, e.g. to capture the start of the
    /// program. Channels and devices that are gone stay in the lists but
    /// are not recorded.
    pub fn power_cycled(&mut self, machine: &Machine) {
        let bus = machine.bus();
        for channel in &mut self.channels {
            channel.resolve(bus);
        }
        for device in &mut self.registers {
            device.resolve(bus);
        }
        if let Some(Trigger {
            condition: Condition::Pins { edge, pattern },
            ..
        }) = &mut self.trigger
        {
            if let Some((pin, _)) = edge {
                pin.resolve(bus);
            }
            for (pin, _) in pattern {
                pin.resolve(bus);
            }
        }
        self.restart(machine);
    }

    /// The pins the machine has to watch: per device the mask of the
    /// channels and of the pins of the armed trigger. Nothing while a
    /// capture is complete.
    pub fn watches(&self) -> Vec<(ItemId, u64)> {
        let mut watches: Vec<(ItemId, u64)> = Vec::new();
        if matches!(self.state, State::Complete(_)) {
            return watches;
        }
        let mut add = |pin: &DevicePin| {
            if let Some(index) = pin.index {
                match watches.iter_mut().find(|(item, _)| *item == pin.item) {
                    Some((_, mask)) => *mask |= 1 << index,
                    None => watches.push((pin.item, 1 << index)),
                }
            }
        };
        for channel in self.recording.channels() {
            add(channel);
        }
        if self.state == State::Armed {
            for pin in self.trigger_pins() {
                add(pin);
            }
        }
        watches
    }

    /// Whether the analyser needs the CPU's data accesses: to record the
    /// registers of a device or for an armed access trigger.
    pub fn wants_accesses(&self) -> bool {
        match self.state {
            State::Complete(_) => false,
            State::Armed => {
                !self.recording.registers().is_empty()
                    || matches!(
                        self.trigger,
                        Some(Trigger {
                            condition: Condition::Access { .. },
                            ..
                        })
                    )
            }
            State::Recording | State::Triggered { .. } => !self.recording.registers().is_empty(),
        }
    }

    /// Finds the pins changed from outside since the last look (a click in
    /// a device's window, the RES line) and records them at the cycle of
    /// now, before the instruction at the PC.
    pub fn poll(&mut self, machine: &Machine) {
        if matches!(self.state, State::Complete(_)) {
            return;
        }
        let cycle = machine.cycles();
        let mut edges = Vec::new();
        for &(item, old) in &self.levels {
            let levels = pin_levels(machine.bus(), item);
            let mut changed = levels ^ old;
            while changed != 0 {
                let pin = changed.trailing_zeros() as usize;
                changed &= changed - 1;
                edges.push(PinEdge {
                    item,
                    pin,
                    high: levels & (1 << pin) != 0,
                    cycle,
                    origin: Origin::Outside,
                });
            }
        }
        self.record_pins(&edges, None, machine.cpu().registers().pc);
    }

    /// Records the CPU's data accesses of the step that began at `cycle`
    /// with the instruction at `pc`: those to the registers of the recorded
    /// devices; an access may fire the trigger.
    pub fn record_accesses(&mut self, accesses: &[Access], cycle: u64, pc: u16) {
        for access in accesses {
            if matches!(self.state, State::Complete(_)) {
                return;
            }
            let recorded = self.recording.registers().iter().any(|device| {
                device
                    .range
                    .is_some_and(|range| range.contains(access.address))
            });
            if recorded {
                let what = match access.kind {
                    crate::bus::AccessKind::Read => What::Read {
                        address: access.address,
                        value: access.value,
                    },
                    crate::bus::AccessKind::Write => What::Write {
                        address: access.address,
                        value: access.value,
                    },
                };
                if !self.push(Entry { cycle, pc, what }) {
                    return;
                }
            }
            if self.state == State::Armed
                && let Some(Trigger {
                    condition:
                        Condition::Access {
                            address,
                            kind,
                            value,
                        },
                    ..
                }) = self.trigger
                && address == access.address
                && kind.matches(access.kind)
                && value.is_none_or(|value| value == access.value)
            {
                self.fire(cycle);
            }
        }
    }

    /// Records the changes of pins, oldest first: those of the step that
    /// began at cycle `step` with the instruction at `pc`, or, with `step`
    /// `None`, those found before the instruction at `pc`. A change may
    /// fire the trigger.
    pub fn record_pins(&mut self, edges: &[PinEdge], step: Option<u64>, pc: u16) {
        let mut next = 0;
        while next < edges.len() {
            if matches!(self.state, State::Complete(_)) {
                return;
            }
            // The changes of one cycle together.
            let cycle = edges[next].cycle;
            let mut edge_fired = false;
            while next < edges.len() && edges[next].cycle == cycle {
                let edge = edges[next];
                next += 1;
                let Some(slot) = self.levels.iter_mut().find(|(item, _)| *item == edge.item) else {
                    continue;
                };
                let bit = 1u64 << edge.pin;
                if (slot.1 & bit != 0) == edge.high {
                    continue;
                }
                slot.1 ^= bit;
                edge_fired |= self.edge_fires(&edge);
                if let Some(channel) = self.recording.channel_of(edge.item, edge.pin) {
                    let cause = match edge.origin {
                        Origin::Outside => Cause::Outside,
                        Origin::Generator => Cause::Generator,
                        Origin::Keypad => Cause::Keypad,
                        Origin::Machine if step == Some(edge.cycle) => Cause::Program,
                        Origin::Machine => Cause::Device,
                    };
                    let what = What::Pin {
                        channel,
                        high: edge.high,
                        cause,
                    };
                    if !self.push(Entry { cycle, pc, what }) {
                        return;
                    }
                }
            }
            self.check_pattern(cycle, edge_fired);
        }
    }

    /// Time passes: the machine is at cycle `now`. Completes a triggered
    /// capture whose time after the trigger has passed.
    pub fn advance(&mut self, now: u64) {
        match self.state {
            State::Complete(_) => {}
            State::Triggered { at, end } => {
                self.recording.set_end(now);
                if now >= end {
                    self.complete(Capture {
                        trigger: at,
                        full: false,
                    });
                }
            }
            State::Recording | State::Armed => self.recording.set_end(now),
        }
    }

    /// Whether [`Analyzer::advance`] must be called after every step: a
    /// triggered capture waits for its end, or a capture completed and was
    /// not taken yet. Otherwise once in a while is enough (it only moves
    /// the end of the recording).
    #[inline]
    pub fn awaits_time(&self) -> bool {
        matches!(self.state, State::Triggered { .. }) || self.completed.is_some()
    }

    /// The capture completed since the last call, if any.
    pub fn take_capture(&mut self) -> Option<Capture> {
        self.completed.take()
    }

    /// The pins of the trigger.
    fn trigger_pins(&self) -> impl Iterator<Item = &DevicePin> {
        let (edge, pattern) = match &self.trigger {
            Some(Trigger {
                condition: Condition::Pins { edge, pattern },
                ..
            }) => (edge.as_ref(), pattern.as_slice()),
            _ => (None, &[][..]),
        };
        edge.map(|(pin, _)| pin)
            .into_iter()
            .chain(pattern.iter().map(|(pin, _)| pin))
    }

    /// Starts a new recording from now: of the channels and devices found,
    /// with the levels of now.
    fn new_recording(&mut self, machine: &Machine) {
        let bus = machine.bus();
        let channels: Vec<DevicePin> = self
            .channels
            .iter()
            .filter(|channel| channel.index.is_some())
            .cloned()
            .collect();
        let registers: Vec<RegisterDevice> = self
            .registers
            .iter()
            .filter(|device| device.range.is_some())
            .cloned()
            .collect();
        let initial = channels
            .iter()
            .map(|channel| {
                let index = channel.index.unwrap_or_default();
                pin_levels(bus, channel.item) & (1 << index) != 0
            })
            .collect();
        self.recording = Recording::new(
            channels,
            registers,
            self.capacity,
            machine.cycles(),
            initial,
        );
        self.levels.clear();
        self.completed = None;
        self.track(bus);
    }

    /// Adds the devices of the channels and of the armed trigger's pins to
    /// the devices whose levels are followed; those followed already keep
    /// the levels seen last.
    fn track(&mut self, bus: &Bus) {
        let mut items: Vec<ItemId> = self
            .recording
            .channels()
            .iter()
            .map(|channel| channel.item)
            .collect();
        if self.state == State::Armed {
            items.extend(self.trigger_pins().map(|pin| pin.item));
        }
        for item in items {
            if !self.levels.iter().any(|(followed, _)| *followed == item) {
                self.levels.push((item, pin_levels(bus, item)));
            }
        }
    }

    /// Whether the change `edge` is the edge of the armed trigger.
    fn edge_fires(&self, edge: &PinEdge) -> bool {
        self.state == State::Armed
            && matches!(
                &self.trigger,
                Some(Trigger {
                    condition: Condition::Pins {
                        edge: Some((pin, wanted)),
                        ..
                    },
                    ..
                }) if pin.is(edge.item, edge.pin) && wanted.matches(edge.high)
            )
    }

    /// Whether the pattern of the trigger holds with the levels seen last
    /// (an empty pattern always holds, a pin that is gone never).
    fn pattern_holds(&self) -> bool {
        let Some(Trigger {
            condition: Condition::Pins { pattern, .. },
            ..
        }) = &self.trigger
        else {
            return false;
        };
        pattern.iter().all(|(pin, high)| {
            pin.index.is_some_and(|index| {
                self.levels
                    .iter()
                    .find(|(item, _)| *item == pin.item)
                    .is_some_and(|(_, levels)| (levels & (1 << index) != 0) == *high)
            })
        })
    }

    /// After the changes of `cycle`: fires the armed trigger if its edge
    /// came (`edge_fired`) while the pattern holds, or if its pattern alone
    /// became true.
    fn check_pattern(&mut self, cycle: u64, edge_fired: bool) {
        if self.state != State::Armed {
            return;
        }
        let Some(Trigger {
            condition: Condition::Pins { edge, .. },
            ..
        }) = &self.trigger
        else {
            return;
        };
        let has_edge = edge.is_some();
        let holds = self.pattern_holds();
        let fires = if has_edge {
            edge_fired && holds
        } else {
            holds && !self.pattern_held
        };
        self.pattern_held = holds;
        if fires {
            self.fire(cycle);
        }
    }

    /// The trigger came at `cycle`.
    fn fire(&mut self, cycle: u64) {
        let after = self.trigger.as_ref().map_or(0, |trigger| trigger.after);
        self.state = State::Triggered {
            at: cycle,
            end: cycle.saturating_add(after),
        };
        self.recording.set_trigger(cycle);
    }

    /// Adds an entry to the recording; false (and the capture complete) if
    /// the buffer is full and would have to drop the trigger.
    fn push(&mut self, entry: Entry) -> bool {
        if self.recording.push(entry) {
            return true;
        }
        let trigger = self.recording.trigger().unwrap_or(entry.cycle);
        self.complete(Capture {
            trigger,
            full: true,
        });
        false
    }

    /// The capture is complete.
    fn complete(&mut self, capture: Capture) {
        self.state = State::Complete(capture);
        self.completed = Some(capture);
    }
}

/// The pin levels of the device added as `item`.
fn pin_levels(bus: &Bus, item: ItemId) -> u64 {
    bus.device(item).map_or(0, |device| device.pin_levels())
}
