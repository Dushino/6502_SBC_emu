//! Breakpoints (specification, section 9.2).
//!
//! A breakpoint stops the program before the instruction at its address is
//! executed. It is set at an address or a label; a breakpoint set at a
//! label finds its address again when the labels change (power cycle after
//! rebuilding the BIOS). A breakpoint in the `MBANK` window may be limited
//! to one bank, i.e. to the process running in it.

use std::fmt;

use crate::address::AddressRange;
use crate::bus::Bus;

use super::location::{Location, Resolve};

/// Identifies a breakpoint; stays the same while the breakpoint exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BreakpointId(u32);

/// A breakpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakpoint {
    /// Its identity.
    pub id: BreakpointId,
    /// Where it was set, as entered.
    pub location: Location,
    /// Stop only while this bank is selected; applies only while the address
    /// lies in the `MBANK` window.
    pub bank: Option<u8>,
    /// A disabled breakpoint does not stop the program.
    pub enabled: bool,
    /// Its addresses: one, or one for each place of the code of a source
    /// line; none while the label is not known or the line has no code.
    pub addresses: Vec<u16>,
}

impl Breakpoint {
    /// Its first address; `None` while it has none.
    pub fn address(&self) -> Option<u16> {
        self.addresses.first().copied()
    }
}

/// Why a breakpoint or watchpoint could not be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointError {
    /// The label is not known.
    UnknownLabel(String),
    /// The end of a range lies before its start.
    EndBeforeStart {
        /// Start of the range.
        start: u16,
        /// End of the range.
        end: u16,
    },
    /// A bank was given, but the machine has no `MBANK`.
    NoBankSwitch,
    /// The bank does not exist.
    BankOutOfRange {
        /// The bank given.
        bank: u8,
        /// Number of banks.
        bank_count: usize,
    },
    /// A bank was given for addresses outside the `MBANK` window.
    OutsideWindow {
        /// The addresses.
        range: AddressRange,
        /// The window.
        window: AddressRange,
    },
    /// The same breakpoint or watchpoint exists already.
    Duplicate,
    /// The source line and the lines after it in its file have no code,
    /// or no debug file has the file.
    NoCode(String),
    /// A source line is no address of data (for a watchpoint).
    SourceLine(String),
}

impl fmt::Display for PointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PointError::UnknownLabel(name) => write!(f, "unknown label `{name}`"),
            PointError::EndBeforeStart { start, end } => {
                write!(f, "the end ${end:04X} lies before the start ${start:04X}")
            }
            PointError::NoBankSwitch => {
                write!(f, "a bank was given, but the machine has no MBANK")
            }
            PointError::BankOutOfRange { bank, bank_count } => write!(
                f,
                "bank {bank} does not exist; MBANK has {bank_count} banks (0-{})",
                bank_count - 1
            ),
            PointError::OutsideWindow { range, window } => {
                let what = if range.size() == 1 {
                    format!("${:04X} is outside", range.start())
                } else {
                    format!("{range} is not entirely inside")
                };
                write!(
                    f,
                    "{what} the MBANK window {window}; a bank applies only there"
                )
            }
            PointError::Duplicate => write!(f, "the same one exists already"),
            PointError::NoCode(line) => write!(
                f,
                "`{line}` has no code (nor any line after it), or no debug file has the file"
            ),
            PointError::SourceLine(line) => {
                write!(f, "`{line}` is a source line, not an address of data")
            }
        }
    }
}

impl std::error::Error for PointError {}

/// Resolves a location to an address; an unknown label is an error, and
/// so is a source line (watchpoints are on data).
pub(super) fn resolve(location: &Location, symbols: &dyn Resolve) -> Result<u16, PointError> {
    if location.is_source() {
        return Err(PointError::SourceLine(location.to_string()));
    }
    location.resolve(symbols).ok_or_else(|| match location {
        Location::Label { name, .. } => PointError::UnknownLabel(name.clone()),
        Location::Address(_) | Location::Source { .. } => {
            unreachable!("an address always resolves")
        }
    })
}

/// Checks a bank condition for `range`: the machine has `MBANK`, the bank
/// exists and the range lies in the window.
pub(super) fn check_bank(
    bank: Option<u8>,
    range: AddressRange,
    bus: &Bus,
) -> Result<(), PointError> {
    let Some(bank) = bank else {
        return Ok(());
    };
    let window = bus.bank_window().ok_or(PointError::NoBankSwitch)?;
    if usize::from(bank) >= bus.bank_count() {
        return Err(PointError::BankOutOfRange {
            bank,
            bank_count: bus.bank_count(),
        });
    }
    if !(window.contains(range.start()) && window.contains(range.end())) {
        return Err(PointError::OutsideWindow { range, window });
    }
    Ok(())
}

/// All breakpoints, in the order they were added.
#[derive(Debug, Clone, Default)]
pub struct Breakpoints {
    list: Vec<Breakpoint>,
    next_id: u32,
}

impl Breakpoints {
    /// No breakpoints.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an enabled breakpoint. A label must be known; a bank needs a
    /// machine with `MBANK`, must exist and the address must lie in the
    /// window.
    pub fn add(
        &mut self,
        location: Location,
        bank: Option<u8>,
        symbols: &dyn Resolve,
        bus: &Bus,
    ) -> Result<BreakpointId, PointError> {
        // A source line: the file as the debug file names it, and the line
        // itself or the next one with code.
        let location = match location {
            Location::Source { file, line } => {
                let (file, line) = symbols
                    .line_with_code(&file, line)
                    .ok_or_else(|| PointError::NoCode(format!("{file}:{line}")))?;
                Location::Source { file, line }
            }
            other => other,
        };
        let addresses = match &location {
            Location::Source { .. } => location.addresses(symbols),
            _ => {
                let address = location.resolve(symbols).ok_or_else(|| match &location {
                    Location::Label { name, .. } => PointError::UnknownLabel(name.clone()),
                    _ => unreachable!("an address always resolves"),
                })?;
                vec![address]
            }
        };
        for &address in &addresses {
            let single = AddressRange::new(address, address).expect("one address");
            check_bank(bank, single, bus)?;
        }
        if self
            .list
            .iter()
            .any(|breakpoint| breakpoint.location == location && breakpoint.bank == bank)
        {
            return Err(PointError::Duplicate);
        }
        let id = BreakpointId(self.next_id);
        self.next_id += 1;
        self.list.push(Breakpoint {
            id,
            location,
            bank,
            enabled: true,
            addresses,
        });
        Ok(id)
    }

    /// Deletes a breakpoint; false if there is no such breakpoint.
    pub fn remove(&mut self, id: BreakpointId) -> bool {
        let count = self.list.len();
        self.list.retain(|breakpoint| breakpoint.id != id);
        self.list.len() != count
    }

    /// Enables or disables a breakpoint; false if there is no such
    /// breakpoint.
    pub fn set_enabled(&mut self, id: BreakpointId, enabled: bool) -> bool {
        match self.list.iter_mut().find(|breakpoint| breakpoint.id == id) {
            Some(breakpoint) => {
                breakpoint.enabled = enabled;
                true
            }
            None => false,
        }
    }

    /// Finds the addresses of all breakpoints again, after the labels
    /// changed. Returns the breakpoints whose label is no longer known;
    /// they stay in the list but do not stop the program until their label
    /// comes back.
    pub fn resolve(&mut self, symbols: &dyn Resolve) -> Vec<BreakpointId> {
        let mut lost = Vec::new();
        for breakpoint in &mut self.list {
            breakpoint.addresses = breakpoint.location.addresses(symbols);
            if breakpoint.addresses.is_empty() {
                lost.push(breakpoint.id);
            }
        }
        lost
    }

    /// The breakpoint with this identity.
    pub fn get(&self, id: BreakpointId) -> Option<&Breakpoint> {
        self.list.iter().find(|breakpoint| breakpoint.id == id)
    }

    /// All breakpoints, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &Breakpoint> {
        self.list.iter()
    }

    /// Number of breakpoints.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are no breakpoints.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The breakpoints at `address` (for the markers in the disassembly).
    pub fn at(&self, address: u16) -> impl Iterator<Item = &Breakpoint> {
        self.list
            .iter()
            .filter(move |breakpoint| breakpoint.addresses.contains(&address))
    }

    /// The first enabled breakpoint that stops the program before the
    /// instruction at `address`, with the bank switch in its current state.
    pub fn hit(&self, address: u16, bus: &Bus) -> Option<BreakpointId> {
        self.list
            .iter()
            .find(|breakpoint| {
                breakpoint.enabled
                    && breakpoint.addresses.contains(&address)
                    && bank_matches(breakpoint.bank, address, bus)
            })
            .map(|breakpoint| breakpoint.id)
    }
}

/// Whether a bank condition holds at `address`: always without a bank or
/// outside the `MBANK` window, otherwise when the bank is selected.
pub(super) fn bank_matches(bank: Option<u8>, address: u16, bus: &Bus) -> bool {
    let Some(bank) = bank else {
        return true;
    };
    match bus.bank_window() {
        Some(window) if window.contains(address) => bus.selected_bank() == Some(bank),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::BusBuilder;
    use crate::formats::Labels;
    use crate::test_support::range;

    /// 4 banks of 16 KiB at `$0000-$3FFF`, RAM above.
    fn banked_bus() -> Bus {
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x3FFF));
        builder.add_ram(range(0x4000, 0x7FFF));
        builder.build().unwrap()
    }

    fn plain_bus() -> Bus {
        let mut builder = BusBuilder::new();
        builder.add_ram(range(0x0000, 0xFFFF));
        builder.build().unwrap()
    }

    fn labels() -> Labels {
        let mut labels = Labels::new();
        labels.add("_VGA_INIT", 0x84A5);
        labels.add("TASK", 0x0400);
        labels
    }

    fn label(name: &str) -> Location {
        Location::Label {
            name: name.to_string(),
            offset: 0,
        }
    }

    #[test]
    fn add_remove_enable() {
        let bus = plain_bus();
        let mut list = Breakpoints::new();
        assert!(list.is_empty());
        let first = list
            .add(Location::Address(0x8400), None, &labels(), &bus)
            .unwrap();
        let second = list.add(label("_VGA_INIT"), None, &labels(), &bus).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list.get(second).unwrap().address(), Some(0x84A5));
        assert!(list.get(second).unwrap().enabled);
        assert_eq!(list.hit(0x84A5, &bus), Some(second));
        assert_eq!(list.hit(0x84A6, &bus), None);

        assert!(list.set_enabled(second, false));
        assert_eq!(list.hit(0x84A5, &bus), None, "disabled");
        assert_eq!(list.at(0x84A5).count(), 1, "still shown");

        assert!(list.remove(first));
        assert!(!list.remove(first), "already removed");
        assert!(!list.set_enabled(first, true));
        let ids: Vec<BreakpointId> = list.iter().map(|breakpoint| breakpoint.id).collect();
        assert_eq!(ids, [second]);
    }

    #[test]
    fn errors_when_adding() {
        let banked = banked_bus();
        let plain = plain_bus();
        let mut list = Breakpoints::new();
        let cases = [
            (label("NONE"), None, &plain, "unknown label `NONE`"),
            (
                Location::Address(0x0400),
                Some(1),
                &plain,
                "a bank was given, but the machine has no MBANK",
            ),
            (
                Location::Address(0x0400),
                Some(4),
                &banked,
                "bank 4 does not exist; MBANK has 4 banks (0-3)",
            ),
            (
                label("_VGA_INIT"),
                Some(1),
                &banked,
                "$84A5 is outside the MBANK window $0000-$3FFF; a bank applies only there",
            ),
        ];
        for (location, bank, bus, message) in cases {
            let error = list.add(location, bank, &labels(), bus).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
        assert!(list.is_empty());
    }

    #[test]
    fn the_same_breakpoint_is_added_once() {
        let bus = banked_bus();
        let mut list = Breakpoints::new();
        list.add(label("TASK"), Some(1), &labels(), &bus).unwrap();
        assert_eq!(
            list.add(label("TASK"), Some(1), &labels(), &bus),
            Err(PointError::Duplicate)
        );
        // Another bank, or the address instead of the label, is another one.
        list.add(label("TASK"), Some(2), &labels(), &bus).unwrap();
        list.add(Location::Address(0x0400), Some(1), &labels(), &bus)
            .unwrap();
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn bank_limits_the_breakpoint_inside_the_window_only() {
        let mut bus = banked_bus();
        let mut list = Breakpoints::new();
        let in_bank_2 = list
            .add(Location::Address(0x0400), Some(2), &labels(), &bus)
            .unwrap();
        assert_eq!(list.hit(0x0400, &bus), None, "bank 0 is selected");
        bus.write(0x8200, 2);
        assert_eq!(list.hit(0x0400, &bus), Some(in_bank_2));

        let any_bank = list
            .add(Location::Address(0x0500), None, &labels(), &bus)
            .unwrap();
        bus.write(0x8200, 3);
        assert_eq!(list.hit(0x0500, &bus), Some(any_bank));
        assert!(bank_matches(Some(1), 0x4000, &bus), "outside the window");
        assert!(bank_matches(Some(1), 0x0400, &plain_bus()), "no MBANK");
    }

    #[test]
    fn labels_are_found_again_after_a_power_cycle() {
        let bus = plain_bus();
        let mut list = Breakpoints::new();
        let moved = list.add(label("_VGA_INIT"), None, &labels(), &bus).unwrap();
        let lost = list.add(label("TASK"), None, &labels(), &bus).unwrap();
        let fixed = list
            .add(Location::Address(0x8400), None, &labels(), &bus)
            .unwrap();

        // The rebuilt BIOS: _VGA_INIT moved, TASK is gone.
        let mut rebuilt = Labels::new();
        rebuilt.add("_VGA_INIT", 0x84B0);
        assert_eq!(list.resolve(&rebuilt), [lost]);
        assert_eq!(list.get(moved).unwrap().address(), Some(0x84B0));
        assert_eq!(list.get(lost).unwrap().address(), None);
        assert_eq!(list.get(fixed).unwrap().address(), Some(0x8400));
        assert_eq!(list.hit(0x0400, &bus), None, "a lost label never stops");
        assert_eq!(list.hit(0x84B0, &bus), Some(moved));

        assert_eq!(list.resolve(&labels()), []);
        assert_eq!(
            list.get(lost).unwrap().address(),
            Some(0x0400),
            "back again"
        );
    }
}
