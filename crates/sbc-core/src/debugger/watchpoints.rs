//! Watchpoints (specification, section 9.2).
//!
//! A watchpoint stops the program after an instruction that reads, writes
//! or accesses (reads or writes) an address or a range of addresses, e.g.
//! a write to `$8100`. Only data accesses count, not the fetching of
//! instructions. Like a breakpoint, it is set at addresses or labels, may be
//! limited to one bank of the `MBANK` window and finds its addresses again
//! when the labels change.

use crate::address::AddressRange;
use crate::bus::{Access, AccessKind, Bus};

use super::breakpoints::{PointError, check_bank, resolve};
use super::location::{Location, Resolve};

/// Identifies a watchpoint; stays the same while the watchpoint exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WatchpointId(u32);

/// Which accesses a watchpoint stops at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WatchKind {
    /// Reads.
    Read,
    /// Writes.
    Write,
    /// Reads and writes.
    Access,
}

impl WatchKind {
    /// Whether an access of `kind` counts.
    pub fn matches(self, kind: AccessKind) -> bool {
        match self {
            WatchKind::Read => kind == AccessKind::Read,
            WatchKind::Write => kind == AccessKind::Write,
            WatchKind::Access => true,
        }
    }
}

/// A watchpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watchpoint {
    /// Its identity.
    pub id: WatchpointId,
    /// The first address, as entered.
    pub start: Location,
    /// The last address, as entered; `None` for a single address.
    pub end: Option<Location>,
    /// Which accesses count.
    pub kind: WatchKind,
    /// Stop only for accesses while this bank is selected; applies only in
    /// the `MBANK` window.
    pub bank: Option<u8>,
    /// A disabled watchpoint does not stop the program.
    pub enabled: bool,
    /// The addresses; `None` while a label is not known or the end lies
    /// before the start.
    pub range: Option<AddressRange>,
}

/// Resolves the range of a watchpoint.
fn resolve_range(
    start: &Location,
    end: Option<&Location>,
    labels: &dyn Resolve,
) -> Result<AddressRange, PointError> {
    let first = resolve(start, labels)?;
    let last = match end {
        Some(end) => resolve(end, labels)?,
        None => first,
    };
    AddressRange::new(first, last).ok_or(PointError::EndBeforeStart {
        start: first,
        end: last,
    })
}

/// All watchpoints, in the order they were added.
#[derive(Debug, Clone, Default)]
pub struct Watchpoints {
    list: Vec<Watchpoint>,
    next_id: u32,
}

impl Watchpoints {
    /// No watchpoints.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an enabled watchpoint for the addresses `start` to `end`
    /// (inclusive; only `start` without an end). Labels must be known, the
    /// end must not lie before the start; a bank needs a machine with
    /// `MBANK`, must exist and the whole range must lie in the window.
    pub fn add(
        &mut self,
        start: Location,
        end: Option<Location>,
        kind: WatchKind,
        bank: Option<u8>,
        labels: &dyn Resolve,
        bus: &Bus,
    ) -> Result<WatchpointId, PointError> {
        let range = resolve_range(&start, end.as_ref(), labels)?;
        check_bank(bank, range, bus)?;
        if self.list.iter().any(|watchpoint| {
            watchpoint.start == start
                && watchpoint.end == end
                && watchpoint.kind == kind
                && watchpoint.bank == bank
        }) {
            return Err(PointError::Duplicate);
        }
        let id = WatchpointId(self.next_id);
        self.next_id += 1;
        self.list.push(Watchpoint {
            id,
            start,
            end,
            kind,
            bank,
            enabled: true,
            range: Some(range),
        });
        Ok(id)
    }

    /// Deletes a watchpoint; false if there is no such watchpoint.
    pub fn remove(&mut self, id: WatchpointId) -> bool {
        let count = self.list.len();
        self.list.retain(|watchpoint| watchpoint.id != id);
        self.list.len() != count
    }

    /// Enables or disables a watchpoint; false if there is no such
    /// watchpoint.
    pub fn set_enabled(&mut self, id: WatchpointId, enabled: bool) -> bool {
        match self.list.iter_mut().find(|watchpoint| watchpoint.id == id) {
            Some(watchpoint) => {
                watchpoint.enabled = enabled;
                true
            }
            None => false,
        }
    }

    /// Finds the addresses of all watchpoints again, after the labels
    /// changed. Returns the watchpoints that lost their range (a label is
    /// gone or the end now lies before the start); they stay in the list but
    /// do not stop the program.
    pub fn resolve(&mut self, labels: &dyn Resolve) -> Vec<WatchpointId> {
        let mut lost = Vec::new();
        for watchpoint in &mut self.list {
            watchpoint.range =
                resolve_range(&watchpoint.start, watchpoint.end.as_ref(), labels).ok();
            if watchpoint.range.is_none() {
                lost.push(watchpoint.id);
            }
        }
        lost
    }

    /// The watchpoint with this identity.
    pub fn get(&self, id: WatchpointId) -> Option<&Watchpoint> {
        self.list.iter().find(|watchpoint| watchpoint.id == id)
    }

    /// All watchpoints, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &Watchpoint> {
        self.list.iter()
    }

    /// Number of watchpoints.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are no watchpoints.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether any watchpoint can stop the program (then the bus must log
    /// the data accesses).
    pub fn any_active(&self) -> bool {
        self.list
            .iter()
            .any(|watchpoint| watchpoint.enabled && watchpoint.range.is_some())
    }

    /// The first enabled watchpoint that `access` triggers; `window` is the
    /// `MBANK` window of the machine.
    pub fn hit(&self, access: &Access, window: Option<AddressRange>) -> Option<WatchpointId> {
        self.list
            .iter()
            .find(|watchpoint| {
                watchpoint.enabled
                    && watchpoint.kind.matches(access.kind)
                    && watchpoint
                        .range
                        .is_some_and(|range| range.contains(access.address))
                    && match (watchpoint.bank, window) {
                        (Some(bank), Some(window)) if window.contains(access.address) => {
                            access.bank == Some(bank)
                        }
                        _ => true,
                    }
            })
            .map(|watchpoint| watchpoint.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::BusBuilder;
    use crate::formats::Labels;
    use crate::test_support::range;

    fn banked_bus() -> Bus {
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x3FFF));
        builder.add_ram(range(0x4000, 0x7FFF));
        builder.build().unwrap()
    }

    fn labels() -> Labels {
        let mut labels = Labels::new();
        labels.add("_ACIA_BUF", 0x4301);
        labels.add("_CH_PTR", 0x0011);
        labels
    }

    fn label(name: &str, offset: i32) -> Location {
        Location::Label {
            name: name.to_string(),
            offset,
        }
    }

    fn access(kind: AccessKind, address: u16, bank: Option<u8>) -> Access {
        Access {
            kind,
            address,
            value: 0,
            bank,
        }
    }

    #[test]
    fn kinds_match_accesses() {
        assert!(WatchKind::Read.matches(AccessKind::Read));
        assert!(!WatchKind::Read.matches(AccessKind::Write));
        assert!(WatchKind::Write.matches(AccessKind::Write));
        assert!(!WatchKind::Write.matches(AccessKind::Read));
        assert!(WatchKind::Access.matches(AccessKind::Read));
        assert!(WatchKind::Access.matches(AccessKind::Write));
    }

    #[test]
    fn single_address_and_range() {
        let bus = banked_bus();
        let mut list = Watchpoints::new();
        assert!(!list.any_active());
        let acia = list
            .add(
                Location::Address(0x8100),
                None,
                WatchKind::Write,
                None,
                &labels(),
                &bus,
            )
            .unwrap();
        let buffer = list
            .add(
                label("_ACIA_BUF", 0),
                Some(label("_ACIA_BUF", 255)),
                WatchKind::Access,
                None,
                &labels(),
                &bus,
            )
            .unwrap();
        assert!(list.any_active());
        assert_eq!(list.get(buffer).unwrap().range, Some(range(0x4301, 0x4400)));
        let window = bus.bank_window();
        assert_eq!(
            list.hit(&access(AccessKind::Write, 0x8100, Some(0)), window),
            Some(acia)
        );
        assert_eq!(
            list.hit(&access(AccessKind::Read, 0x8100, Some(0)), window),
            None,
            "a read does not trigger a write watchpoint"
        );
        assert_eq!(
            list.hit(&access(AccessKind::Read, 0x4400, Some(0)), window),
            Some(buffer)
        );
        assert_eq!(
            list.hit(&access(AccessKind::Read, 0x4401, Some(0)), window),
            None
        );

        list.set_enabled(acia, false);
        assert_eq!(
            list.hit(&access(AccessKind::Write, 0x8100, Some(0)), window),
            None
        );
        assert!(list.remove(buffer));
        assert!(!list.any_active(), "only a disabled one is left");
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn bank_condition_uses_the_bank_of_the_access() {
        let bus = banked_bus();
        let mut list = Watchpoints::new();
        let in_bank_2 = list
            .add(
                label("_CH_PTR", 0),
                Some(label("_CH_PTR", 1)),
                WatchKind::Write,
                Some(2),
                &labels(),
                &bus,
            )
            .unwrap();
        let window = bus.bank_window();
        assert_eq!(
            list.hit(&access(AccessKind::Write, 0x0012, Some(1)), window),
            None
        );
        assert_eq!(
            list.hit(&access(AccessKind::Write, 0x0012, Some(2)), window),
            Some(in_bank_2)
        );
    }

    #[test]
    fn errors_when_adding() {
        let bus = banked_bus();
        let mut list = Watchpoints::new();
        let add = |list: &mut Watchpoints, start, end, bank| {
            list.add(start, end, WatchKind::Access, bank, &labels(), &bus)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            add(
                &mut list,
                Location::Address(0x2000),
                Some(Location::Address(0x1FFF)),
                None
            ),
            "the end $1FFF lies before the start $2000"
        );
        assert_eq!(
            add(&mut list, label("NONE", 0), None, None),
            "unknown label `NONE`"
        );
        assert_eq!(
            add(
                &mut list,
                Location::Address(0x3F00),
                Some(Location::Address(0x40FF)),
                Some(1)
            ),
            "$3F00-$40FF is not entirely inside the MBANK window $0000-$3FFF; a bank applies only there"
        );
        assert!(list.is_empty());
    }

    #[test]
    fn duplicates_are_rejected() {
        let bus = banked_bus();
        let mut list = Watchpoints::new();
        let add = |list: &mut Watchpoints, kind| {
            list.add(Location::Address(0x0010), None, kind, None, &labels(), &bus)
        };
        add(&mut list, WatchKind::Read).unwrap();
        assert_eq!(add(&mut list, WatchKind::Read), Err(PointError::Duplicate));
        add(&mut list, WatchKind::Write).unwrap();
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn ranges_are_found_again_after_a_power_cycle() {
        let bus = banked_bus();
        let mut list = Watchpoints::new();
        let buffer = list
            .add(
                label("_ACIA_BUF", 0),
                Some(label("_ACIA_BUF", 15)),
                WatchKind::Write,
                None,
                &labels(),
                &bus,
            )
            .unwrap();
        let pointer = list
            .add(
                label("_CH_PTR", 0),
                None,
                WatchKind::Write,
                None,
                &labels(),
                &bus,
            )
            .unwrap();
        let mut rebuilt = Labels::new();
        rebuilt.add("_ACIA_BUF", 0x4400);
        assert_eq!(list.resolve(&rebuilt), [pointer]);
        assert_eq!(list.get(buffer).unwrap().range, Some(range(0x4400, 0x440F)));
        assert_eq!(list.get(pointer).unwrap().range, None);
        assert!(list.any_active(), "the buffer watchpoint still works");
        let ids: Vec<WatchpointId> = list.iter().map(|watchpoint| watchpoint.id).collect();
        assert_eq!(ids, [buffer, pointer]);
        assert!(!list.is_empty());
    }
}
