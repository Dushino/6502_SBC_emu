//! The stopwatch (specification, section 9.5): measures the time between
//! two points of the program in cycles and microseconds.

/// A stopwatch counting CPU cycles from the moment it was reset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stopwatch {
    start: u64,
}

impl Stopwatch {
    /// A stopwatch started at cycle 0 (power-on).
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts counting again from the cycle count `now`.
    pub fn reset(&mut self, now: u64) {
        self.start = now;
    }

    /// Cycles since the reset; 0 if `now` lies before it (e.g. after a
    /// power cycle).
    pub fn elapsed(&self, now: u64) -> u64 {
        now.saturating_sub(self.start)
    }

    /// Cycles converted to microseconds at the clock `clock_hz`.
    pub fn micros(cycles: u64, clock_hz: u64) -> f64 {
        cycles as f64 * 1e6 / clock_hz as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_the_reset() {
        let mut stopwatch = Stopwatch::new();
        assert_eq!(stopwatch.elapsed(500), 500, "from power-on");
        stopwatch.reset(1_000);
        assert_eq!(stopwatch.elapsed(1_000), 0);
        assert_eq!(stopwatch.elapsed(62_250), 61_250);
        assert_eq!(stopwatch.elapsed(10), 0, "the cycle count started again");
    }

    #[test]
    fn microseconds() {
        // The 100 Hz timer of the BIOS: 61,250 cycles at 6.125 MHz.
        assert_eq!(Stopwatch::micros(61_250, 6_125_000), 10_000.0);
        assert_eq!(Stopwatch::micros(3, 1_000_000), 3.0);
    }
}
