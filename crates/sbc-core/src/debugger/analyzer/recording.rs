//! What the logic analyser recorded: a ring buffer of changes of the
//! channels and of register accesses, with the levels before the oldest
//! change kept.

use std::collections::VecDeque;

use super::{DevicePin, RegisterDevice};
use crate::bus::ItemId;

/// Why a recorded pin changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    /// The instruction at the entry's PC changed it by an access to the
    /// device (e.g. a write to the output register). The change has the
    /// cycle at which the instruction began.
    Program,
    /// The device changed it itself (a timer, a handshake pulse, the shift
    /// register) while the instruction at the entry's PC was executed.
    Device,
    /// It was changed from outside between two instructions: in a device's
    /// window or by the RES line. The entry's PC is that of the next
    /// instruction.
    Outside,
    /// The pattern generator changed it, during the instruction at the
    /// entry's PC (or before the next one).
    Generator,
    /// A keypad drove it (a column), after the instruction at the entry's
    /// PC.
    Keypad,
}

/// What a recorded entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    /// A channel changed.
    Pin {
        /// The channel: its position in [`Recording::channels`].
        channel: u16,
        /// The new level.
        high: bool,
        /// Why it changed.
        cause: Cause,
    },
    /// The CPU read a register of a recorded device.
    Read {
        /// The address.
        address: u16,
        /// The value read.
        value: u8,
    },
    /// The CPU wrote a register of a recorded device.
    Write {
        /// The address.
        address: u16,
        /// The value written.
        value: u8,
    },
}

/// A recorded change or register access (16 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Entry {
    /// The cycle it happened in. A register access, and a change made by
    /// it, has the cycle at which the instruction began.
    pub cycle: u64,
    /// The address of the instruction executed then (or of the next one,
    /// for a change from outside).
    pub pc: u16,
    /// What happened.
    pub what: What,
}

/// A recording: the channels and devices recorded, the levels of the
/// channels at its start, and the changes and register accesses since,
/// oldest first. When the buffer is full, the oldest entry is dropped and
/// the start moves to it: the levels at the start are always known.
#[derive(Debug, Clone)]
pub struct Recording {
    channels: Vec<DevicePin>,
    registers: Vec<RegisterDevice>,
    capacity: usize,
    start: u64,
    end: u64,
    initial: Vec<bool>,
    entries: VecDeque<Entry>,
    trigger: Option<u64>,
}

impl Recording {
    /// An empty recording from cycle `start` of the `channels` (all found)
    /// with their levels then, and of the register accesses of `registers`
    /// (all found), keeping at most `capacity` entries.
    pub(super) fn new(
        channels: Vec<DevicePin>,
        registers: Vec<RegisterDevice>,
        capacity: usize,
        start: u64,
        initial: Vec<bool>,
    ) -> Self {
        Self {
            channels,
            registers,
            capacity,
            start,
            end: start,
            initial,
            entries: VecDeque::new(),
            trigger: None,
        }
    }

    /// The channels recorded.
    pub fn channels(&self) -> &[DevicePin] {
        &self.channels
    }

    /// The devices whose register accesses are recorded.
    pub fn registers(&self) -> &[RegisterDevice] {
        &self.registers
    }

    /// How many entries the buffer keeps.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The first cycle of the recording: when it started, or the cycle of
    /// the newest entry dropped because the buffer was full.
    pub fn start(&self) -> u64 {
        self.start
    }

    /// The last cycle of the recording: the cycle of the machine when the
    /// analyser looked last, or when the capture became complete.
    pub fn end(&self) -> u64 {
        self.end
    }

    /// The levels of the channels at [`Recording::start`] (`true`: high).
    pub fn initial_levels(&self) -> &[bool] {
        &self.initial
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &VecDeque<Entry> {
        &self.entries
    }

    /// The cycle of the trigger, if it came.
    pub fn trigger(&self) -> Option<u64> {
        self.trigger
    }

    /// The channel of pin `pin` of the device added as `item`, if
    /// recorded.
    pub(super) fn channel_of(&self, item: ItemId, pin: usize) -> Option<u16> {
        self.channels
            .iter()
            .position(|channel| channel.is(item, pin))
            .and_then(|position| u16::try_from(position).ok())
    }

    /// Adds an entry. A full buffer drops its oldest entry, except that the
    /// trigger and what came after it are never dropped: then nothing is
    /// added and the result is false.
    pub(super) fn push(&mut self, entry: Entry) -> bool {
        if self.entries.len() >= self.capacity {
            let Some(oldest) = self.entries.front().copied() else {
                return false;
            };
            if self.trigger.is_some_and(|trigger| oldest.cycle >= trigger) {
                return false;
            }
            self.entries.pop_front();
            if let What::Pin { channel, high, .. } = oldest.what {
                self.initial[usize::from(channel)] = high;
            }
            self.start = oldest.cycle;
        }
        self.end = self.end.max(entry.cycle);
        self.entries.push_back(entry);
        true
    }

    /// The machine is at cycle `now`.
    pub(super) fn set_end(&mut self, now: u64) {
        self.end = self.end.max(now);
    }

    /// Marks the trigger.
    pub(super) fn set_trigger(&mut self, cycle: u64) {
        self.trigger = Some(cycle);
    }

    /// Forgets the trigger.
    pub(super) fn clear_trigger(&mut self) {
        self.trigger = None;
    }
}
