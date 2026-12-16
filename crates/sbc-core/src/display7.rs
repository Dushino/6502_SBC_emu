//! A seven-segment LED display attached to the pins of other devices
//! (specification, section 7.11). The program lights the segments of the
//! selected digits: it selects digits by output pins (straight, or binary
//! through a decoder) and sets the segment pins, one digit after another
//! (multiplexing). The display only watches the levels of the pins.
//!
//! The machine lets a display look at its pins after an instruction that
//! wrote to the device of its segments or of its digits (the program
//! multiplexes by writing the output ports; a change the device makes by
//! itself is not followed). The display keeps what was lit since when, for
//! the last [`PERSISTENCE_MS`] of emulated time (the persistence of the
//! eye): the brightness of a segment is the share of that time it was lit,
//! times the number of digits, at most 1. Uneven scanning and the ghosts
//! of multiplexing (segments changed before the digit) show as on a real
//! display; while the machine stands, the picture stays.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use crate::bus::Bus;
use crate::config::{Display7Config, DisplayColor};
use crate::wiring::{Pins, SelectMode, Selection, bind_pins, bind_selection};

/// The persistence of the eye: the brightness is the share of this time,
/// in milliseconds of emulated time, a segment was lit.
pub const PERSISTENCE_MS: u64 = 20;

/// The names of the segments, bit 0 first.
pub const SEGMENT_NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "dp"];

/// Everything a display is made of, bound to the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display7Setup {
    /// The number of digits, 1 to 16.
    pub digits: usize,
    /// The segment pins: a, b, c, d, e, f, g and maybe dp.
    pub segment_pins: Pins,
    /// The level of a pin while its segment is lit (`true`: high).
    pub segment_high: bool,
    /// How the digits are selected; `None`: one digit, always selected.
    pub digit_select: Option<Selection>,
    /// The sizes of the groups of digits, left to right (empty: one).
    pub groups: Vec<usize>,
    /// The colour of the LEDs.
    pub color: DisplayColor,
    /// [`PERSISTENCE_MS`] in cycles of the clock.
    pub persistence_cycles: u64,
}

/// What was lit from a cycle on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    /// The first cycle.
    start: u64,
    /// The selected digits (bit d: digit d).
    digits: u16,
    /// The lit segments of the selected digits (bit 0: a).
    segments: u8,
}

/// A digit as it is seen now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DigitView {
    /// The brightness of the segments a, b, c, d, e, f, g, dp: 0 to 1.
    pub segments: [f32; 8],
    /// The share of the time the digit was selected: 0 to 1.
    pub selected: f32,
    /// The segments it showed longest while selected (bit 0: a, 1: lit);
    /// `None` if it was not selected.
    pub code: Option<u8>,
}

/// A seven-segment display of the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display7 {
    setup: Display7Setup,
    /// What was lit since when, oldest first: the last span goes on now;
    /// together they cover the persistence time (or all since power-on).
    spans: VecDeque<Span>,
    /// The writes to the device of the segments and of the digits at the
    /// last look.
    writes: (u64, u64),
    /// Whether it has looked at its pins yet.
    looked: bool,
}

impl Display7 {
    /// A display that has not looked at its pins yet.
    pub fn new(setup: Display7Setup) -> Self {
        Self {
            setup,
            spans: VecDeque::new(),
            writes: (0, 0),
            looked: false,
        }
    }

    /// What it is made of.
    pub fn setup(&self) -> &Display7Setup {
        &self.setup
    }

    fn device_writes(&self, bus: &Bus) -> (u64, u64) {
        (
            bus.device_writes(self.setup.segment_pins.item),
            self.setup
                .digit_select
                .as_ref()
                .map_or(0, |select| bus.device_writes(select.pins.item)),
        )
    }

    /// Whether [`Display7::update`] has work after an instruction: the
    /// program wrote to the device of the segments or of the digits.
    pub fn wants_update(&self, bus: &Bus) -> bool {
        !self.looked || self.device_writes(bus) != self.writes
    }

    /// The selected digits and the lit segments by the pins now.
    fn read(&self, bus: &Bus) -> (u16, u8) {
        let setup = &self.setup;
        let digits = match &setup.digit_select {
            Some(select) => select.selected(bus, setup.digits) as u16,
            None => 1,
        };
        let levels = setup.segment_pins.device_levels(bus);
        let segments = setup
            .segment_pins
            .pins
            .iter()
            .enumerate()
            .filter(|(_, pin)| (levels & 1 << **pin != 0) == setup.segment_high)
            .fold(0u8, |segments, (segment, _)| segments | 1 << segment);
        (digits, segments)
    }

    /// Looks at the pins at cycle `now`: what is lit from now on.
    pub fn update(&mut self, now: u64, bus: &Bus) {
        self.writes = self.device_writes(bus);
        self.looked = true;
        let (digits, segments) = self.read(bus);
        let span = Span {
            start: now,
            digits,
            segments,
        };
        let same = |other: &Span| other.digits == digits && other.segments == segments;
        match self.spans.back_mut() {
            Some(last) if same(last) => {}
            Some(last) if last.start == now => {
                // Changed again at the same cycle.
                *last = span;
                let length = self.spans.len();
                if length >= 2 && same(&self.spans[length - 2]) {
                    self.spans.pop_back();
                }
            }
            _ => self.spans.push_back(span),
        }
        let from = now.saturating_sub(self.setup.persistence_cycles);
        while self.spans.len() >= 2 && self.spans[1].start <= from {
            self.spans.pop_front();
        }
    }

    /// The selected digits (bit d: digit d) and their lit segments (bit 0:
    /// a) since the last look.
    pub fn lit_now(&self) -> (u16, u8) {
        self.spans
            .back()
            .map_or((0, 0), |span| (span.digits, span.segments))
    }

    /// The digits as seen at cycle `now`: over the last persistence time
    /// (or since power-on, if that is shorter).
    pub fn picture(&self, now: u64) -> Vec<DigitView> {
        let digits = self.setup.digits;
        let mut views = vec![DigitView::default(); digits];
        let from = now.saturating_sub(self.setup.persistence_cycles);
        let begin = self.spans.front().map_or(now, |span| span.start.max(from));
        let covered = now.saturating_sub(begin);
        if covered == 0 {
            // No time has passed: what is lit now, at full brightness.
            let (selected, segments) = self.lit_now();
            for (digit, view) in views.iter_mut().enumerate() {
                if selected & 1 << digit != 0 {
                    view.selected = 1.0;
                    view.code = Some(segments);
                    for (segment, brightness) in view.segments.iter_mut().enumerate() {
                        *brightness = f32::from(u8::from(segments & 1 << segment != 0));
                    }
                }
            }
            return views;
        }
        let mut lit = vec![[0u64; 8]; digits];
        let mut selected = vec![0u64; digits];
        let mut codes: Vec<Vec<(u8, u64)>> = vec![Vec::new(); digits];
        for (index, span) in self.spans.iter().enumerate() {
            let start = span.start.max(from);
            let end = self
                .spans
                .get(index + 1)
                .map_or(now, |next| next.start)
                .min(now);
            if end <= start {
                continue;
            }
            let cycles = end - start;
            for digit in (0..digits).filter(|digit| span.digits & 1 << digit != 0) {
                selected[digit] += cycles;
                for (segment, time) in lit[digit].iter_mut().enumerate() {
                    if span.segments & 1 << segment != 0 {
                        *time += cycles;
                    }
                }
                match codes[digit]
                    .iter_mut()
                    .find(|(code, _)| *code == span.segments)
                {
                    Some((_, time)) => *time += cycles,
                    None => codes[digit].push((span.segments, cycles)),
                }
            }
        }
        let covered = covered as f64;
        for (digit, view) in views.iter_mut().enumerate() {
            for (segment, brightness) in view.segments.iter_mut().enumerate() {
                let share = lit[digit][segment] as f64 * digits as f64 / covered;
                *brightness = share.min(1.0) as f32;
            }
            view.selected = (selected[digit] as f64 / covered) as f32;
            // The longest; of equal ones the first.
            view.code = codes[digit]
                .iter()
                .fold(None, |best: Option<(u8, u64)>, &(code, time)| match best {
                    Some((_, longest)) if longest >= time => best,
                    _ => Some((code, time)),
                })
                .map(|(code, _)| code);
        }
        views
    }

    /// When digit `digit` is selected, e.g. `selected while pin PB1 is
    /// low`, `selected by decoder output 6 of PB1, PB2, PB3, PB4` or
    /// `always selected`.
    pub fn digit_rule(&self, digit: usize) -> String {
        match &self.setup.digit_select {
            Some(select) => match select.mode {
                SelectMode::Pins { high } => format!(
                    "selected while {} is {}",
                    select.line_rule(digit),
                    if high { "high" } else { "low" }
                ),
                SelectMode::Decoder { .. } => format!("selected by {}", select.line_rule(digit)),
            },
            None => "always selected".to_string(),
        }
    }

    /// The rule of the display for people, e.g. `digit d is selected while
    /// PB1, … of … (bit 0 first) hold 4 + d; a segment (PA0 a, …) is lit
    /// while its pin is high`.
    pub fn rule(&self) -> String {
        let setup = &self.setup;
        let digits = match &setup.digit_select {
            Some(select) => select.rule("digit", "selected", "d"),
            None => "the one digit is always selected".to_string(),
        };
        let segments: Vec<String> = setup
            .segment_pins
            .names
            .iter()
            .zip(SEGMENT_NAMES)
            .map(|(pin, segment)| format!("{pin} {segment}"))
            .collect();
        format!(
            "{digits}; a segment ({} of {}) is lit while its pin is {}",
            segments.join(", "),
            setup.segment_pins.device,
            if setup.segment_high { "high" } else { "low" }
        )
    }
}

/// Binds a `DISPLAY7` item to the machine of `bus`: the devices and pins
/// are found, the persistence time counted in cycles at `clock_hz`.
pub fn bind(config: &Display7Config, bus: &Bus, clock_hz: u64) -> Result<Display7Setup, String> {
    let segment_pins = bind_pins(&config.segments, bus, false)?;
    let digit_select = config
        .digit_select
        .as_ref()
        .map(|select| bind_selection(select, bus))
        .transpose()?;
    Ok(Display7Setup {
        digits: config.digits,
        segment_pins,
        segment_high: config.segment_high,
        digit_select,
        groups: config.groups.clone(),
        color: config.color,
        persistence_cycles: (clock_hz * PERSISTENCE_MS / 1000).max(1),
    })
}
