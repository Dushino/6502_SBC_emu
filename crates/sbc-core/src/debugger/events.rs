//! Automatic stops and warnings (specification, section 9.3) and the
//! messages list.
//!
//! Every [`Event`] can write a message and stop the program; both are
//! switched per event in [`EventSettings`]. An undocumented or reserved
//! opcode always stops. A message repeated by a loop does not fill the
//! list: it is counted in the earlier message, also when the loop goes on to
//! the next address.

use std::collections::VecDeque;
use std::fmt;

use crate::address::AddressRange;
use crate::bus::{AccessKind, ItemId};

/// Something the debugger reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Event {
    /// The CPU met an undocumented or reserved opcode.
    InvalidOpcode,
    /// `STP` was executed: the CPU is stopped until reset.
    Stp,
    /// `BRK` was executed.
    Brk,
    /// Read or write of an address where nothing is connected (or a read of
    /// a write-only register).
    UnmappedAccess,
    /// Write to ROM outside the VGA areas.
    RomWrite,
    /// The ACIA got the next byte while still transmitting one.
    AciaTransmitOverrun,
    /// The program chose line settings the serial device does not support.
    AciaUnsupportedSettings,
    /// The serial device failed, e.g. the USB adapter was unplugged.
    SerialDeviceError,
    /// A file could not be loaded by the user interface (*Load program*,
    /// power cycle); the program caused nothing, so it never stops.
    LoadFailed,
    /// The pattern generator met `$break`.
    GeneratorBreak,
    /// A file of the pattern generator cannot go on (e.g. a loop without a
    /// delay).
    GeneratorError,
    /// The pattern generator drove a pin the device drives itself, to the
    /// other level.
    GeneratorDrivesOutput,
    /// Something was left out while loading (e.g. a label that is not an
    /// address); the program caused nothing, so it never stops.
    LoadWarning,
    /// The program wrote a command the W65C51N does not allow.
    AciaCommandNotAllowed,
}

impl Event {
    /// All events, in the order of the specification.
    pub const ALL: [Event; 14] = [
        Event::InvalidOpcode,
        Event::Stp,
        Event::AciaTransmitOverrun,
        Event::AciaUnsupportedSettings,
        Event::AciaCommandNotAllowed,
        Event::SerialDeviceError,
        Event::UnmappedAccess,
        Event::RomWrite,
        Event::Brk,
        Event::LoadFailed,
        Event::LoadWarning,
        Event::GeneratorBreak,
        Event::GeneratorError,
        Event::GeneratorDrivesOutput,
    ];

    /// Description for the settings, e.g. `"BRK executed"`.
    pub fn description(self) -> &'static str {
        match self {
            Event::InvalidOpcode => "Undocumented or reserved opcode",
            Event::Stp => "STP executed",
            Event::Brk => "BRK executed",
            Event::UnmappedAccess => "Access to an unmapped address",
            Event::RomWrite => "Write to ROM (outside the VGA areas)",
            Event::AciaTransmitOverrun => "ACIA transmit overrun",
            Event::AciaUnsupportedSettings => {
                "ACIA line settings not supported by the serial device"
            }
            Event::SerialDeviceError => "Serial device error (e.g. disconnected)",
            Event::AciaCommandNotAllowed => {
                "ACIA command not allowed by the W65C51N (transmitter interrupt, echo, parity)"
            }
            Event::LoadFailed => "Loading failed (Load program, power cycle)",
            Event::LoadWarning => "Loading warning (e.g. a label that is not an address)",
            Event::GeneratorBreak => "Pattern generator: $break",
            Event::GeneratorError => "Pattern generator: error in a file",
            Event::GeneratorDrivesOutput => {
                "Pattern generator drives an output of a device to the other level, or a keypad column"
            }
        }
    }

    /// Whether the event stops the program whatever the settings.
    pub fn always_stops(self) -> bool {
        self == Event::InvalidOpcode
    }

    /// Whether the event can stop the program: not when the program did
    /// not cause it.
    pub fn can_stop(self) -> bool {
        !matches!(self, Event::LoadFailed | Event::LoadWarning)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// What the debugger does when an event happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventSetting {
    /// Write a message.
    pub message: bool,
    /// Stop the program after the instruction.
    pub stop: bool,
}

/// The setting of every event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSettings {
    settings: [EventSetting; Event::ALL.len()],
}

impl Default for EventSettings {
    /// The defaults of the specification: every event writes a message
    /// except `BRK`; an invalid opcode, the generator's `$break` and its
    /// errors stop.
    fn default() -> Self {
        let mut settings = Self {
            settings: [EventSetting {
                message: true,
                stop: false,
            }; Event::ALL.len()],
        };
        settings.set(
            Event::Brk,
            EventSetting {
                message: false,
                stop: false,
            },
        );
        for event in [
            Event::InvalidOpcode,
            Event::GeneratorBreak,
            Event::GeneratorError,
        ] {
            settings.set(
                event,
                EventSetting {
                    message: true,
                    stop: true,
                },
            );
        }
        settings
    }
}

impl EventSettings {
    /// The setting of `event`.
    pub fn get(&self, event: Event) -> EventSetting {
        self.settings[event.index()]
    }

    /// Changes the setting of `event`. An event that always stops keeps
    /// its message and its stop; one that cannot stop never stops.
    pub fn set(&mut self, event: Event, setting: EventSetting) {
        self.settings[event.index()] = if event.always_stops() {
            EventSetting {
                message: true,
                stop: true,
            }
        } else {
            EventSetting {
                stop: setting.stop && event.can_stop(),
                ..setting
            }
        };
    }
}

/// The details of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    /// Nothing more (`STP`, `BRK`).
    None,
    /// The opcode that is not known.
    Opcode(u8),
    /// Data accesses of one instruction to one address or to adjacent ones.
    Access {
        /// Read or write.
        kind: AccessKind,
        /// The addresses, all of them accessed.
        addresses: AddressRange,
    },
    /// A text, e.g. why a file could not be loaded.
    Text(String),
    /// A warning of a device.
    Device {
        /// The configuration item of the device.
        item: ItemId,
        /// The device and its warning, e.g. `6551 ACIA $8100-$81FF: ...`.
        text: String,
    },
}

impl Detail {
    /// One data access.
    pub fn access(kind: AccessKind, address: u16) -> Self {
        Self::Access {
            kind,
            addresses: AddressRange::single(address),
        }
    }

    /// These details with those of a new message of the same event and PC
    /// counted in, if they belong together: equal ones, or accesses of the
    /// same kind where the new one is within or next to the addresses so far.
    fn including(&self, new: &Self) -> Option<Self> {
        match (self, new) {
            (
                Self::Access { kind, addresses },
                Self::Access {
                    kind: new_kind,
                    addresses: new_addresses,
                },
            ) if kind == new_kind => addresses
                .including(new_addresses.start())?
                .including(new_addresses.end())
                .map(|addresses| Self::Access {
                    kind: *kind,
                    addresses,
                }),
            _ => (self == new).then(|| self.clone()),
        }
    }
}

/// `$F800`, or `$F800-$F8FF` for more addresses.
fn address_text(addresses: AddressRange) -> String {
    if addresses.size() == 1 {
        format!("${:04X}", addresses.start())
    } else {
        addresses.to_string()
    }
}

/// An entry of the messages list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// What happened.
    pub event: Event,
    /// Address of the instruction that caused it.
    pub pc: u16,
    /// Cycle count when it first happened.
    pub cycle: u64,
    /// Cycle count when it last happened.
    pub last_cycle: u64,
    /// How many times it happened.
    pub count: u64,
    /// The details.
    pub detail: Detail,
}

impl Message {
    /// The addresses accessed, if the message is about accesses.
    pub fn addresses(&self) -> Option<AddressRange> {
        match self.detail {
            Detail::Access { addresses, .. } => Some(addresses),
            _ => None,
        }
    }

    /// The message without PC and cycle count, e.g.
    /// `write to ROM at $F800`, or `write to ROM at $F800-$F8FF` when one
    /// instruction wrote to all of them.
    pub fn text(&self) -> String {
        match (&self.detail, self.event) {
            (Detail::Opcode(opcode), _) => {
                format!("undocumented or reserved opcode ${opcode:02X}")
            }
            (
                Detail::Access {
                    kind: AccessKind::Read,
                    addresses,
                },
                _,
            ) => format!(
                "read of {}, where nothing can be read",
                address_text(*addresses)
            ),
            (
                Detail::Access {
                    kind: AccessKind::Write,
                    addresses,
                },
                Event::RomWrite,
            ) => format!("write to ROM at {}", address_text(*addresses)),
            (
                Detail::Access {
                    kind: AccessKind::Write,
                    addresses,
                },
                _,
            ) => format!(
                "write to {}, where nothing is connected",
                address_text(*addresses)
            ),
            (Detail::Device { text, .. } | Detail::Text(text), _) => text.clone(),
            (Detail::None, Event::Stp) => "STP: the CPU is stopped until reset".to_string(),
            (Detail::None, _) => self.event.description().to_string(),
        }
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cycle {} PC ${:04X}: {}",
            self.cycle,
            self.pc,
            self.text()
        )?;
        if self.count > 1 {
            write!(
                f,
                " ({} times, last at cycle {})",
                self.count, self.last_cycle
            )?;
        }
        Ok(())
    }
}

/// How many of the latest messages a new message is compared with, to
/// count repeats instead of adding them.
const REPEAT_WINDOW: usize = 8;

/// The messages list: the newest messages, oldest first.
#[derive(Debug, Clone)]
pub struct Messages {
    list: VecDeque<Message>,
    capacity: usize,
    dropped: u64,
}

impl Default for Messages {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl Messages {
    /// Number of messages kept by default.
    pub const DEFAULT_CAPACITY: usize = 1000;

    /// An empty list keeping at most `capacity` messages (at least one).
    pub fn new(capacity: usize) -> Self {
        Self {
            list: VecDeque::new(),
            capacity: capacity.max(1),
            dropped: 0,
        }
    }

    /// Adds a message. If one of the latest messages has the same event,
    /// PC and details, that message is counted again instead; so is an access
    /// next to its addresses (a loop copying to ROM), which it then covers
    /// too.
    pub fn push(&mut self, event: Event, pc: u16, cycle: u64, detail: Detail) {
        let repeated = self
            .list
            .iter_mut()
            .rev()
            .take(REPEAT_WINDOW)
            .filter(|earlier| earlier.event == event && earlier.pc == pc)
            .filter_map(|earlier| {
                let together = earlier.detail.including(&detail)?;
                Some((earlier, together))
            })
            // One that need not grow first: the addresses of two messages
            // then never overlap.
            .min_by_key(|(earlier, together)| earlier.detail != *together);
        if let Some((earlier, together)) = repeated {
            earlier.detail = together;
            earlier.count += 1;
            earlier.last_cycle = cycle;
            return;
        }
        if self.list.len() == self.capacity {
            self.list.pop_front();
            self.dropped += 1;
        }
        self.list.push_back(Message {
            event,
            pc,
            cycle,
            last_cycle: cycle,
            count: 1,
            detail,
        });
    }

    /// The messages, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &Message> {
        self.list.iter()
    }

    /// The newest message.
    pub fn last(&self) -> Option<&Message> {
        self.list.back()
    }

    /// Number of messages in the list.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Number of old messages dropped because the list was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Empties the list.
    pub fn clear(&mut self) {
        self.list.clear();
        self.dropped = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(kind: AccessKind, address: u16) -> Detail {
        Detail::access(kind, address)
    }

    #[test]
    fn defaults_follow_the_specification() {
        let settings = EventSettings::default();
        let on = |message, stop| EventSetting { message, stop };
        assert_eq!(settings.get(Event::InvalidOpcode), on(true, true));
        assert_eq!(settings.get(Event::Stp), on(true, false));
        assert_eq!(settings.get(Event::AciaTransmitOverrun), on(true, false));
        assert_eq!(
            settings.get(Event::AciaUnsupportedSettings),
            on(true, false)
        );
        assert_eq!(settings.get(Event::SerialDeviceError), on(true, false));
        assert_eq!(settings.get(Event::UnmappedAccess), on(true, false));
        assert_eq!(settings.get(Event::RomWrite), on(true, false));
        assert_eq!(settings.get(Event::Brk), on(false, false));
    }

    #[test]
    fn settings_change_except_for_invalid_opcodes() {
        let mut settings = EventSettings::default();
        let off = EventSetting {
            message: false,
            stop: false,
        };
        let stop = EventSetting {
            message: false,
            stop: true,
        };
        settings.set(Event::RomWrite, stop);
        assert_eq!(settings.get(Event::RomWrite), stop);
        settings.set(Event::InvalidOpcode, off);
        assert!(settings.get(Event::InvalidOpcode).stop, "always stops");
        assert!(settings.get(Event::InvalidOpcode).message);
        assert!(Event::InvalidOpcode.always_stops());
        assert!(!Event::Brk.always_stops());
    }

    #[test]
    fn a_failed_load_never_stops() {
        let mut settings = EventSettings::default();
        assert_eq!(
            settings.get(Event::LoadFailed),
            EventSetting {
                message: true,
                stop: false
            },
            "a message by default"
        );
        settings.set(
            Event::LoadFailed,
            EventSetting {
                message: false,
                stop: true,
            },
        );
        assert_eq!(
            settings.get(Event::LoadFailed),
            EventSetting {
                message: false,
                stop: false
            }
        );
        assert!(!Event::LoadFailed.can_stop());
        assert!(!Event::LoadWarning.can_stop());
        assert!(
            settings.get(Event::LoadWarning).message,
            "a message by default"
        );
        assert!(Event::Brk.can_stop() && Event::InvalidOpcode.can_stop());
    }

    #[test]
    fn every_event_is_listed_once_with_a_description() {
        for event in Event::ALL {
            assert_eq!(Event::ALL.iter().filter(|&&e| e == event).count(), 1);
            assert!(!event.description().is_empty());
        }
    }

    #[test]
    fn message_texts() {
        let message = |event, detail| Message {
            event,
            pc: 0x8524,
            cycle: 100,
            last_cycle: 100,
            count: 1,
            detail,
        };
        let cases = [
            (
                message(Event::InvalidOpcode, Detail::Opcode(0x02)),
                "undocumented or reserved opcode $02",
            ),
            (
                message(Event::UnmappedAccess, access(AccessKind::Read, 0x8300)),
                "read of $8300, where nothing can be read",
            ),
            (
                message(Event::UnmappedAccess, access(AccessKind::Write, 0x8304)),
                "write to $8304, where nothing is connected",
            ),
            (
                message(Event::RomWrite, access(AccessKind::Write, 0xF800)),
                "write to ROM at $F800",
            ),
            (
                message(Event::Stp, Detail::None),
                "STP: the CPU is stopped until reset",
            ),
            (message(Event::Brk, Detail::None), "BRK executed"),
            (
                message(
                    Event::AciaTransmitOverrun,
                    Detail::Device {
                        item: ItemId(3),
                        text: "6551 ACIA $8100-$81FF: overrun".to_string(),
                    },
                ),
                "6551 ACIA $8100-$81FF: overrun",
            ),
            (
                message(
                    Event::LoadFailed,
                    Detail::Text("program `a.com`: not found".to_string()),
                ),
                "program `a.com`: not found",
            ),
        ];
        for (message, text) in cases {
            assert_eq!(message.text(), text);
        }
        let mut repeated = message(Event::RomWrite, access(AccessKind::Write, 0xF800));
        assert_eq!(repeated.addresses(), Some(AddressRange::single(0xF800)));
        assert_eq!(
            repeated.to_string(),
            "cycle 100 PC $8524: write to ROM at $F800"
        );
        repeated.count = 3;
        repeated.last_cycle = 250;
        assert_eq!(
            repeated.to_string(),
            "cycle 100 PC $8524: write to ROM at $F800 (3 times, last at cycle 250)"
        );
        assert_eq!(message(Event::Brk, Detail::None).addresses(), None);
        repeated.count = 256;
        let addresses = AddressRange::new(0xF800, 0xF8FF).unwrap();
        for (event, kind, text) in [
            (
                Event::RomWrite,
                AccessKind::Write,
                "write to ROM at $F800-$F8FF",
            ),
            (
                Event::UnmappedAccess,
                AccessKind::Read,
                "read of $F800-$F8FF, where nothing can be read",
            ),
            (
                Event::UnmappedAccess,
                AccessKind::Write,
                "write to $F800-$F8FF, where nothing is connected",
            ),
        ] {
            let several = message(event, Detail::Access { kind, addresses });
            assert_eq!(several.text(), text);
            assert_eq!(several.addresses(), Some(addresses));
        }
    }

    #[test]
    fn repeats_are_counted() {
        let mut messages = Messages::default();
        // INC $8300 in a loop: a read and a write each time.
        for round in 0..5 {
            let cycle = round * 10;
            messages.push(
                Event::UnmappedAccess,
                0x0200,
                cycle,
                access(AccessKind::Read, 0x8300),
            );
            messages.push(
                Event::UnmappedAccess,
                0x0200,
                cycle,
                access(AccessKind::Write, 0x8300),
            );
        }
        assert_eq!(messages.len(), 2);
        let first = messages.iter().next().unwrap();
        assert_eq!((first.count, first.cycle, first.last_cycle), (5, 0, 40));
        // Another PC is another message.
        messages.push(
            Event::UnmappedAccess,
            0x0203,
            50,
            access(AccessKind::Read, 0x8300),
        );
        assert_eq!(messages.len(), 3);
        assert_eq!(messages.last().unwrap().pc, 0x0203);
    }

    /// The texts and counts of the messages about writes to ROM at `pc`
    /// `$0200`, one after another to `addresses`.
    fn rom_writes(addresses: impl IntoIterator<Item = u16>) -> Vec<(String, u64)> {
        let mut messages = Messages::default();
        for (cycle, address) in (0..).zip(addresses) {
            messages.push(
                Event::RomWrite,
                0x0200,
                cycle,
                access(AccessKind::Write, address),
            );
        }
        messages
            .iter()
            .map(|message| (message.text(), message.count))
            .collect()
    }

    #[test]
    fn accesses_to_adjacent_addresses_are_one_message() {
        let page = |count| vec![("write to ROM at $F800-$F8FF".to_string(), count)];
        assert_eq!(rom_writes(0xF800..=0xF8FF), page(256), "upwards");
        assert_eq!(rom_writes((0xF800..=0xF8FF).rev()), page(256), "downwards");
        let twice = (0xF800..=0xF8FF).chain(0xF800..=0xF8FF);
        assert_eq!(rom_writes(twice), page(512), "the same page again");
        assert_eq!(
            rom_writes([0xFFFE, 0xFFFF, 0x0000]),
            [
                ("write to ROM at $FFFE-$FFFF".to_string(), 2),
                ("write to ROM at $0000".to_string(), 1),
            ],
            "the end of the address space"
        );
    }

    #[test]
    fn accesses_that_do_not_belong_together_stay_apart() {
        assert_eq!(
            rom_writes([0xF800, 0xF802, 0xF804, 0xF800]),
            [
                ("write to ROM at $F800".to_string(), 2),
                ("write to ROM at $F802".to_string(), 1),
                ("write to ROM at $F804".to_string(), 1),
            ],
            "not adjacent"
        );
        // $F801 joins the newer message; $F800 is still counted in the one
        // that has it.
        assert_eq!(
            rom_writes([0xF800, 0xF802, 0xF801, 0xF800]),
            [
                ("write to ROM at $F800".to_string(), 2),
                ("write to ROM at $F801-$F802".to_string(), 2),
            ]
        );
        let mut messages = Messages::default();
        for (event, pc, kind, address) in [
            (Event::UnmappedAccess, 0x0200, AccessKind::Read, 0x8300),
            (Event::UnmappedAccess, 0x0200, AccessKind::Write, 0x8301),
            (Event::UnmappedAccess, 0x0203, AccessKind::Read, 0x8301),
            (Event::RomWrite, 0x0200, AccessKind::Write, 0x8302),
        ] {
            messages.push(event, pc, 0, access(kind, address));
        }
        assert_eq!(messages.len(), 4, "another kind, PC or event");
    }

    #[test]
    fn the_first_and_the_last_cycle_of_adjacent_accesses_are_kept() {
        let mut messages = Messages::default();
        for (cycle, address) in [(100, 0xF800), (116, 0xF801), (132, 0xF802)] {
            messages.push(
                Event::RomWrite,
                0x0200,
                cycle,
                access(AccessKind::Write, address),
            );
        }
        assert_eq!(
            messages.last().unwrap().to_string(),
            "cycle 100 PC $0200: write to ROM at $F800-$F802 (3 times, last at cycle 132)"
        );
    }

    #[test]
    fn the_oldest_messages_are_dropped() {
        let mut messages = Messages::new(3);
        for pc in 0..20u16 {
            messages.push(Event::Brk, pc, u64::from(pc), Detail::None);
        }
        assert_eq!(messages.len(), 3);
        assert_eq!(messages.dropped(), 17);
        let pcs: Vec<u16> = messages.iter().map(|message| message.pc).collect();
        assert_eq!(pcs, [17, 18, 19]);
        messages.clear();
        assert!(messages.is_empty());
        assert_eq!(messages.dropped(), 0);
    }
}
