//! Address ranges of the 16-bit address space.

use std::fmt;

/// An inclusive range of addresses, e.g. `$8000-$80FF`.
///
/// A range is never empty: it always contains at least its start address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AddressRange {
    start: u16,
    end: u16,
}

impl AddressRange {
    /// Creates the range `start..=end`; `None` if `start` is greater than `end`.
    pub fn new(start: u16, end: u16) -> Option<Self> {
        (start <= end).then_some(Self { start, end })
    }

    /// The range of the one address `address`.
    pub fn single(address: u16) -> Self {
        Self {
            start: address,
            end: address,
        }
    }

    /// The whole address space `$0000-$FFFF`.
    pub fn full() -> Self {
        Self {
            start: 0x0000,
            end: 0xFFFF,
        }
    }

    /// First address of the range.
    pub fn start(self) -> u16 {
        self.start
    }

    /// Last address of the range.
    pub fn end(self) -> u16 {
        self.end
    }

    /// Number of addresses in the range (1 to 65536).
    pub fn size(self) -> u32 {
        u32::from(self.end) - u32::from(self.start) + 1
    }

    /// Whether `address` lies in the range.
    pub fn contains(self, address: u16) -> bool {
        (self.start..=self.end).contains(&address)
    }

    /// The range with `address` added: itself if it contains it, longer by
    /// one if `address` is next to its start or end, otherwise `None`.
    /// `$FFFF` and `$0000` are not next to each other.
    pub fn including(self, address: u16) -> Option<Self> {
        if self.contains(address) {
            Some(self)
        } else if address.checked_add(1) == Some(self.start) {
            Self::new(address, self.end)
        } else if self.end.checked_add(1) == Some(address) {
            Self::new(self.start, address)
        } else {
            None
        }
    }

    /// Whether the two ranges share at least one address.
    pub fn overlaps(self, other: Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }

    /// All addresses of the range in ascending order.
    pub fn addresses(self) -> impl Iterator<Item = u16> {
        self.start..=self.end
    }
}

impl fmt::Display for AddressRange {
    /// Formats the range as `$8000-$80FF`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${:04X}-${:04X}", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: u16, end: u16) -> AddressRange {
        AddressRange::new(start, end).unwrap()
    }

    #[test]
    fn start_must_not_be_after_end() {
        assert!(AddressRange::new(0x8001, 0x8000).is_none());
        assert!(AddressRange::new(0x8000, 0x8000).is_some());
    }

    #[test]
    fn size_counts_both_ends() {
        assert_eq!(range(0x8000, 0x8000).size(), 1);
        assert_eq!(range(0x8000, 0x80FF).size(), 0x100);
        assert_eq!(AddressRange::full().size(), 0x10000);
    }

    #[test]
    fn contains_is_inclusive() {
        let r = range(0x6800, 0x6FFF);
        assert!(!r.contains(0x67FF));
        assert!(r.contains(0x6800));
        assert!(r.contains(0x6FFF));
        assert!(!r.contains(0x7000));
    }

    #[test]
    fn including_extends_by_a_neighbour_only() {
        let r = range(0x8000, 0x80FF);
        assert_eq!(r.including(0x8000), Some(r));
        assert_eq!(r.including(0x80FF), Some(r));
        assert_eq!(r.including(0x7FFF), Some(range(0x7FFF, 0x80FF)));
        assert_eq!(r.including(0x8100), Some(range(0x8000, 0x8100)));
        assert_eq!(r.including(0x7FFE), None);
        assert_eq!(r.including(0x8101), None);
        // The ends of the address space are not neighbours.
        let last = AddressRange::single(0xFFFF);
        assert_eq!(last.including(0x0000), None);
        assert_eq!(last.including(0xFFFE), Some(range(0xFFFE, 0xFFFF)));
        assert_eq!(AddressRange::single(0x0000).including(0xFFFF), None);
        assert_eq!(
            AddressRange::full().including(0),
            Some(AddressRange::full())
        );
    }

    #[test]
    fn overlaps_detects_shared_addresses() {
        let a = range(0x1000, 0x1FFF);
        assert!(a.overlaps(range(0x1FFF, 0x2000)));
        assert!(a.overlaps(range(0x0000, 0x1000)));
        assert!(a.overlaps(range(0x1800, 0x1900)));
        assert!(a.overlaps(AddressRange::full()));
        assert!(!a.overlaps(range(0x2000, 0x2FFF)));
        assert!(!a.overlaps(range(0x0000, 0x0FFF)));
    }

    #[test]
    fn addresses_iterates_the_whole_range() {
        let all: Vec<u16> = range(0xFFFD, 0xFFFF).addresses().collect();
        assert_eq!(all, vec![0xFFFD, 0xFFFE, 0xFFFF]);
        assert_eq!(AddressRange::full().addresses().count(), 0x10000);
    }

    #[test]
    fn display_uses_dollar_hex() {
        assert_eq!(range(0x8000, 0x80FF).to_string(), "$8000-$80FF");
        assert_eq!(range(0x0A, 0xFF).to_string(), "$000A-$00FF");
    }
}
