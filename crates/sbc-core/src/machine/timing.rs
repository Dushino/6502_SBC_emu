//! Real-time pacing and speed measurement (specification, section 8).
//!
//! Both work with "now" passed in as a [`Duration`] since any fixed origin
//! (e.g. the start of the program), so they can be tested with simulated
//! time.

use std::collections::VecDeque;
use std::time::Duration;

/// Nanoseconds per second.
const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// Number of cycles of a `clock_hz` clock in `time`, the clock slowed down
/// `slowdown` times.
fn cycles_in(time: Duration, clock_hz: u64, slowdown: u64) -> u64 {
    (time.as_nanos() * u128::from(clock_hz) / (NANOS_PER_SECOND * u128::from(slowdown))) as u64
}

/// Time `cycles` cycles of a `clock_hz` clock slowed down `slowdown` times
/// take, rounded up.
fn time_of(cycles: u64, clock_hz: u64, slowdown: u64) -> Duration {
    let nanos = (u128::from(cycles) * NANOS_PER_SECOND * u128::from(slowdown))
        .div_ceil(u128::from(clock_hz));
    Duration::from_nanos(nanos as u64)
}

/// Keeps the machine in step with real time: tells how many cycles it may
/// run so that it never runs faster than the real computer.
///
/// The pacer remembers a starting point (time and cycle count of the
/// machine). The machine should have run `elapsed time × clock` cycles
/// since then; the difference to its actual cycle count is owed. Running a
/// little more (the last instruction of a run) is fine: the next call owes
/// that much less.
///
/// If the machine falls behind by more than the allowed lag (a slow
/// computer, or the program was paused), the pacer forgets the backlog
/// instead of racing to catch up: the emulation then runs slower than real
/// time, which the speed meter shows.
///
/// A slowdown makes the clock run that many times slower than real time
/// (e.g. 1000: a 1 MHz machine runs 1000 cycles a second).
#[derive(Debug, Clone)]
pub struct Pacer {
    clock_hz: u64,
    slowdown: u64,
    max_lag: Duration,
    origin_time: Duration,
    origin_cycles: u64,
}

impl Pacer {
    /// Default limit of the backlog: 100 ms of emulated time.
    pub const DEFAULT_MAX_LAG: Duration = Duration::from_millis(100);

    /// A pacer for a `clock_hz` clock, starting at `now` with the machine at
    /// `machine_cycles`.
    ///
    /// # Panics
    ///
    /// Panics if `clock_hz` is zero.
    pub fn new(clock_hz: u64, now: Duration, machine_cycles: u64) -> Self {
        assert!(clock_hz > 0, "the clock frequency must not be zero");
        Self {
            clock_hz,
            slowdown: 1,
            max_lag: Self::DEFAULT_MAX_LAG,
            origin_time: now,
            origin_cycles: machine_cycles,
        }
    }

    /// Changes the largest backlog the pacer keeps.
    pub fn with_max_lag(mut self, max_lag: Duration) -> Self {
        self.max_lag = max_lag;
        self
    }

    /// The clock frequency in hertz.
    pub fn clock_hz(&self) -> u64 {
        self.clock_hz
    }

    /// How many times slower than real time the clock runs (1: real time).
    pub fn slowdown(&self) -> u64 {
        self.slowdown
    }

    /// Makes the clock run `slowdown` times slower than real time (1: real
    /// time), from `now` with the machine at `machine_cycles`.
    ///
    /// # Panics
    ///
    /// Panics if `slowdown` is zero.
    pub fn set_slowdown(&mut self, slowdown: u64, now: Duration, machine_cycles: u64) {
        assert!(slowdown > 0, "the slowdown must not be zero");
        self.slowdown = slowdown;
        self.restart(now, machine_cycles);
    }

    /// Starts again from `now`, forgetting the past: use it after a pause,
    /// after running at maximum speed, or after a change of the clock.
    pub fn restart(&mut self, now: Duration, machine_cycles: u64) {
        self.origin_time = now;
        self.origin_cycles = machine_cycles;
    }

    /// Cycle count the machine should have reached at `now`.
    fn target(&self, now: Duration) -> u64 {
        let elapsed = now.saturating_sub(self.origin_time);
        self.origin_cycles + cycles_in(elapsed, self.clock_hz, self.slowdown)
    }

    /// Cycles the machine, now at `machine_cycles`, should run at `now`.
    /// Zero when it is ahead of real time.
    pub fn cycles_owed(&mut self, now: Duration, machine_cycles: u64) -> u64 {
        let target = self.target(now);
        if target <= machine_cycles {
            return 0;
        }
        let owed = target - machine_cycles;
        // The backlog is counted in the time of the machine.
        let max = cycles_in(self.max_lag, self.clock_hz, 1);
        if owed > max {
            // Too far behind: keep only the allowed backlog.
            self.origin_time = now;
            self.origin_cycles = machine_cycles + max;
            return max;
        }
        owed
    }

    /// How long to wait at `now` until real time catches up with a machine
    /// that is ahead at `machine_cycles`; zero when it is not ahead.
    pub fn time_ahead(&self, now: Duration, machine_cycles: u64) -> Duration {
        let target = self.target(now);
        if machine_cycles <= target {
            return Duration::ZERO;
        }
        time_of(machine_cycles - target, self.clock_hz, self.slowdown)
    }
}

/// Measures the effective clock frequency over a sliding time window, for
/// the status bar.
#[derive(Debug, Clone)]
pub struct SpeedMeter {
    window: Duration,
    samples: VecDeque<(Duration, u64)>,
}

impl SpeedMeter {
    /// Default length of the window.
    pub const DEFAULT_WINDOW: Duration = Duration::from_secs(1);

    /// A meter averaging over `window`.
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
        }
    }

    /// Averages over `window` from now on.
    pub fn set_window(&mut self, window: Duration) {
        self.window = window;
    }

    /// Records the machine's cycle count at `now`.
    pub fn record(&mut self, now: Duration, machine_cycles: u64) {
        self.samples.push_back((now, machine_cycles));
        // Keep one sample at or before the start of the window.
        while self.samples.len() > 2 && now.saturating_sub(self.samples[1].0) >= self.window {
            self.samples.pop_front();
        }
    }

    /// Forgets all samples, e.g. after a pause.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Effective clock frequency in hertz; `None` until two samples at
    /// different times exist.
    pub fn hz(&self) -> Option<f64> {
        let (first_time, first_cycles) = *self.samples.front()?;
        let (last_time, last_cycles) = *self.samples.back()?;
        let time = last_time.checked_sub(first_time)?;
        if time.is_zero() {
            return None;
        }
        Some((last_cycles - first_cycles) as f64 / time.as_secs_f64())
    }

    /// Effective speed in percent of `clock_hz`.
    pub fn percent_of(&self, clock_hz: u64) -> Option<f64> {
        Some(self.hz()? * 100.0 / clock_hz as f64)
    }
}

impl Default for SpeedMeter {
    fn default() -> Self {
        Self::new(Self::DEFAULT_WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G3_CLOCK: u64 = 6_125_000;

    fn ms(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn owes_the_cycles_of_the_elapsed_time() {
        let mut pacer = Pacer::new(G3_CLOCK, ms(1000), 0);
        assert_eq!(pacer.cycles_owed(ms(1000), 0), 0);
        // One frame of 1/60 s at 6.125 MHz.
        let frame = Duration::from_nanos(16_666_667);
        assert_eq!(pacer.cycles_owed(ms(1000) + frame, 0), 102_083);
        assert_eq!(pacer.cycles_owed(ms(1010), 0), 61_250);
    }

    #[test]
    fn running_owed_cycles_settles_the_debt() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        let mut machine = 0;
        for frame in 1..=100 {
            machine += pacer.cycles_owed(ms(10 * frame), machine);
        }
        assert_eq!(machine, 1_000_000, "one second of a 1 MHz machine");
    }

    #[test]
    fn overshoot_is_paid_back() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        // The machine ran 7 cycles more than the 10,000 owed.
        let owed = pacer.cycles_owed(ms(10), 0);
        assert_eq!(owed, 10_000);
        let machine = owed + 7;
        assert_eq!(pacer.cycles_owed(ms(20), machine), 10_000 - 7);
    }

    #[test]
    fn machine_ahead_owes_nothing_and_knows_how_long_to_wait() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        assert_eq!(pacer.cycles_owed(ms(5), 8_000), 0);
        assert_eq!(pacer.time_ahead(ms(5), 8_000), ms(3));
        assert_eq!(pacer.time_ahead(ms(5), 5_000), Duration::ZERO);
        assert_eq!(pacer.time_ahead(ms(5), 4_000), Duration::ZERO);
    }

    #[test]
    fn backlog_is_limited() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        // Two seconds without running: only 100 ms are owed.
        assert_eq!(pacer.cycles_owed(ms(2000), 0), 100_000);
        // Afterwards the pacing continues from there.
        assert_eq!(pacer.cycles_owed(ms(2010), 100_000), 10_000);
    }

    #[test]
    fn custom_backlog_limit() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0).with_max_lag(ms(20));
        assert_eq!(pacer.cycles_owed(ms(1000), 0), 20_000);
    }

    #[test]
    fn restart_forgets_the_past() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        pacer.restart(ms(5000), 123);
        assert_eq!(pacer.cycles_owed(ms(5000), 123), 0);
        assert_eq!(pacer.cycles_owed(ms(5001), 123), 1_000);
        assert_eq!(pacer.clock_hz(), 1_000_000);
    }

    #[test]
    fn a_slowed_clock_owes_fewer_cycles() {
        let mut pacer = Pacer::new(1_000_000, ms(0), 0);
        pacer.set_slowdown(1000, ms(100), 500);
        assert_eq!(pacer.slowdown(), 1000);
        // From then on 1000 cycles a second.
        assert_eq!(pacer.cycles_owed(ms(100), 500), 0);
        assert_eq!(pacer.cycles_owed(ms(110), 500), 10);
        assert_eq!(pacer.cycles_owed(ms(1100), 510), 990);
        // Ahead: the wait is 1000 times as long.
        assert_eq!(pacer.time_ahead(ms(1100), 1_502), ms(2));
        pacer.set_slowdown(1, ms(2000), 2000);
        assert_eq!(pacer.cycles_owed(ms(2001), 2000), 1000);
    }

    #[test]
    fn a_million_times_slower_runs_a_cycle_now_and_then() {
        // 6.125 Hz: a frame of 1/60 s owes less than a cycle; the fractions
        // add up, and a second owes 6 cycles.
        let mut pacer = Pacer::new(G3_CLOCK, ms(0), 0);
        pacer.set_slowdown(1_000_000, ms(0), 0);
        let frame = Duration::from_nanos(16_666_667);
        let mut machine = 0;
        let mut owed_frames = 0;
        for number in 1..=60 {
            let owed = pacer.cycles_owed(frame * number, machine);
            if owed > 0 {
                owed_frames += 1;
            }
            machine += owed;
        }
        assert_eq!(machine, 6);
        assert_eq!(owed_frames, 6);
        // The backlog limit (100 ms of the machine) is not reached.
        assert_eq!(pacer.cycles_owed(ms(60_000), 6), 361);
    }

    #[test]
    #[should_panic(expected = "must not be zero")]
    fn zero_slowdown_is_rejected() {
        Pacer::new(1_000_000, ms(0), 0).set_slowdown(0, ms(0), 0);
    }

    #[test]
    #[should_panic(expected = "must not be zero")]
    fn zero_clock_is_rejected() {
        Pacer::new(0, ms(0), 0);
    }

    #[test]
    fn speed_meter_needs_two_samples() {
        let mut meter = SpeedMeter::default();
        assert_eq!(meter.hz(), None);
        meter.record(ms(0), 0);
        assert_eq!(meter.hz(), None);
        meter.record(ms(0), 100);
        assert_eq!(meter.hz(), None, "no time has passed");
    }

    #[test]
    fn speed_meter_measures_the_rate() {
        let mut meter = SpeedMeter::default();
        meter.record(ms(0), 0);
        meter.record(ms(500), 3_062_500);
        assert_eq!(meter.hz(), Some(6_125_000.0));
        assert_eq!(meter.percent_of(G3_CLOCK), Some(100.0));
        assert_eq!(meter.percent_of(2 * G3_CLOCK), Some(50.0));
    }

    #[test]
    fn speed_meter_follows_changes_within_the_window() {
        let mut meter = SpeedMeter::new(ms(1000));
        // First second at 1 MHz, then at 2 MHz.
        let mut cycles = 0;
        for tenth in 0..=10 {
            meter.record(ms(100 * tenth), cycles);
            cycles += 100_000;
        }
        cycles -= 100_000;
        for tenth in 11..=20 {
            cycles += 200_000;
            meter.record(ms(100 * tenth), cycles);
        }
        assert_eq!(meter.hz(), Some(2_000_000.0));
        meter.clear();
        assert_eq!(meter.hz(), None);
    }

    #[test]
    fn a_longer_window_keeps_more() {
        let mut meter = SpeedMeter::new(ms(1000));
        meter.set_window(ms(10_000));
        // 6 cycles a second, one cycle now and then.
        for second in 0..=10 {
            meter.record(ms(1000 * second), 6 * second);
        }
        assert_eq!(meter.hz(), Some(6.0));
    }
}
