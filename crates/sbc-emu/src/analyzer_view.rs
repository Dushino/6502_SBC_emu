//! What the logic analyser's window shows, without drawing (specification,
//! section 9.6): the lanes, the visible time span, the time axis, and the
//! waveforms reduced to what fits into the pixels.

use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::debugger::analyzer::{DevicePin, Entry, Recording, RegisterDevice, What};

/// A pin of a lane: the device and the pin's name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PinKey {
    /// The configuration item of the device.
    pub item: ItemId,
    /// The name of the pin, e.g. `PA3`.
    pub pin: String,
}

impl PinKey {
    /// Whether this is the pin of `channel`.
    pub fn is(&self, channel: &DevicePin) -> bool {
        self.item == channel.item && self.pin == channel.pin
    }
}

/// A row of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lane {
    /// One channel.
    Pin(PinKey),
    /// Channels shown together as a value in hexadecimal (a port), bit 0
    /// first.
    Bus {
        /// The name, e.g. `PA`.
        name: String,
        /// Its pins, bit 0 first.
        pins: Vec<PinKey>,
    },
    /// The register accesses of a device.
    Registers(ItemId),
}

impl Lane {
    /// The pins of the lane, bit 0 first.
    pub fn pins(&self) -> &[PinKey] {
        match self {
            Lane::Pin(pin) => std::slice::from_ref(pin),
            Lane::Bus { pins, .. } => pins,
            Lane::Registers(_) => &[],
        }
    }
}

/// Makes the lanes follow the analyser's channels and devices: lanes of
/// channels removed (e.g. in a device's window) go, a bus keeps the pins
/// still recorded, and new channels and devices get a lane at the end.
pub fn sync_lanes(lanes: &mut Vec<Lane>, channels: &[DevicePin], registers: &[RegisterDevice]) {
    let recorded = |pin: &PinKey| channels.iter().any(|channel| pin.is(channel));
    lanes.retain_mut(|lane| match lane {
        Lane::Pin(pin) => recorded(pin),
        Lane::Bus { pins, .. } => {
            pins.retain(|pin| recorded(pin));
            !pins.is_empty()
        }
        Lane::Registers(item) => registers.iter().any(|device| device.item == *item),
    });
    for channel in channels {
        let shown = lanes
            .iter()
            .any(|lane| lane.pins().iter().any(|pin| pin.is(channel)));
        if !shown {
            lanes.push(Lane::Pin(PinKey {
                item: channel.item,
                pin: channel.pin.clone(),
            }));
        }
    }
    for device in registers {
        if !lanes.contains(&Lane::Registers(device.item)) {
            lanes.push(Lane::Registers(device.item));
        }
    }
}

/// The ports among the pins `names` of a device: the names `<prefix>0` to
/// `<prefix>7` all present (`PA0`-`PA7`, `D0`-`D7`), as the prefix and the
/// pins, bit 0 first.
pub fn ports(names: &[&str]) -> Vec<(String, Vec<String>)> {
    let mut ports: Vec<(String, Vec<String>)> = Vec::new();
    for name in names {
        let Some(prefix) = name.strip_suffix('0') else {
            continue;
        };
        if prefix.is_empty() || prefix.ends_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let pins: Vec<String> = (0..8).map(|bit| format!("{prefix}{bit}")).collect();
        if pins.iter().all(|pin| names.contains(&pin.as_str())) {
            ports.push((prefix.to_string(), pins));
        }
    }
    ports
}

/// The positions of the lane's pins among the recording's channels, bit 0
/// first; `None` for a pin not in the recording.
pub fn members(lane: &Lane, recording: &Recording) -> Vec<Option<u16>> {
    lane.pins()
        .iter()
        .map(|pin| {
            recording
                .channels()
                .iter()
                .position(|channel| pin.is(channel))
                .and_then(|position| u16::try_from(position).ok())
        })
        .collect()
}

/// The visible span of time: the cycle at the left edge and the cycles per
/// pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeView {
    /// The cycle at the left edge (fractions while zoomed in).
    pub start: f64,
    /// Cycles per pixel.
    pub per_pixel: f64,
}

/// The most a cycle is spread over: 64 pixels.
pub const MIN_PER_PIXEL: f64 = 1.0 / 64.0;

impl Default for TimeView {
    fn default() -> Self {
        Self {
            start: 0.0,
            per_pixel: 1.0,
        }
    }
}

impl TimeView {
    /// The pixel (from the left edge) of `cycle`.
    pub fn x(&self, cycle: f64) -> f64 {
        (cycle - self.start) / self.per_pixel
    }

    /// The cycle at pixel `x` (from the left edge).
    pub fn cycle_at(&self, x: f64) -> f64 {
        self.start + x * self.per_pixel
    }

    /// Zooms in (`factor` > 1) or out around pixel `anchor`: the cycle
    /// there stays there.
    pub fn zoom(&mut self, factor: f64, anchor: f64) {
        let cycle = self.cycle_at(anchor);
        self.per_pixel = (self.per_pixel / factor).max(MIN_PER_PIXEL);
        self.start = cycle - anchor * self.per_pixel;
    }

    /// Moves the view by `pixels` (positive: to later times).
    pub fn pan(&mut self, pixels: f64) {
        self.start += pixels * self.per_pixel;
    }

    /// The span `first`-`last` in `width` pixels, with a little room on
    /// both sides.
    pub fn fit(first: u64, last: u64, width: f64) -> Self {
        let span = (last.saturating_sub(first)).max(1) as f64;
        let per_pixel = (span / (width * 0.96).max(1.0)).max(MIN_PER_PIXEL);
        Self {
            start: first as f64 - width * 0.02 * per_pixel,
            per_pixel,
        }
    }

    /// The view with `cycle` at the right edge of `width` pixels, less a
    /// little room: following the recording while it grows.
    pub fn ending_at(self, cycle: u64, width: f64) -> Self {
        Self {
            start: cycle as f64 - width * 0.98 * self.per_pixel,
            ..self
        }
    }
}

/// What the time axis counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Units {
    /// Cycles.
    #[default]
    Cycles,
    /// Time at the clock of the machine.
    Time,
}

/// A step of the axis of at least `min`: 1, 2 or 5 times a power of ten.
pub fn nice_step(min: f64) -> f64 {
    let min = min.max(1e-12);
    let power = 10f64.powf(min.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= min * (1.0 - 1e-9))
        .unwrap_or(10.0 * power)
}

/// Nanoseconds per cycle at `clock_hz`.
pub fn ns_per_cycle(clock_hz: u64) -> f64 {
    1e9 / clock_hz.max(1) as f64
}

/// A tick of the time axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// Its pixel from the left edge.
    pub x: f64,
    /// Its label: the time from the reference.
    pub label: String,
}

/// The ticks of the axis of `width` pixels, at least `min_spacing` pixels
/// apart, labelled with the time from cycle `reference` (e.g. the
/// trigger) in `units`.
pub fn ticks(
    view: &TimeView,
    width: f64,
    reference: u64,
    units: Units,
    clock_hz: u64,
    min_spacing: f64,
) -> Vec<Tick> {
    // Values of the axis per cycle: 1 (cycles) or nanoseconds.
    let per_cycle = match units {
        Units::Cycles => 1.0,
        Units::Time => ns_per_cycle(clock_hz),
    };
    let step = match units {
        Units::Cycles => nice_step(view.per_pixel * min_spacing).max(1.0),
        Units::Time => nice_step(view.per_pixel * min_spacing * per_cycle),
    };
    let value_at = |x: f64| (view.cycle_at(x) - reference as f64) * per_cycle;
    let first = (value_at(0.0) / step).ceil() as i64;
    let last = (value_at(width) / step).floor() as i64;
    (first..=last)
        .take(1000)
        .map(|index| {
            let value = index as f64 * step;
            let cycle = reference as f64 + value / per_cycle;
            Tick {
                x: view.x(cycle),
                label: match units {
                    Units::Cycles => format_cycles(value.round() as i64),
                    Units::Time => format_time(value, step),
                },
            }
        })
        .collect()
}

/// Cycles from a reference, with a sign: `+120`, `-5`, `0`.
pub fn format_cycles(cycles: i64) -> String {
    if cycles > 0 {
        format!("+{cycles}")
    } else {
        cycles.to_string()
    }
}

/// `value` with `decimals` decimals and a sign (`+` or `-`), but none when
/// it shows as zero.
fn signed(value: f64, decimals: usize) -> String {
    let digits = format!("{:.decimals$}", value.abs());
    let zero = digits.chars().all(|c| c == '0' || c == '.');
    match (zero, value < 0.0) {
        (true, _) => digits,
        (false, true) => format!("-{digits}"),
        (false, false) => format!("+{digits}"),
    }
}

/// `ns` nanoseconds from a reference, in the unit and with the decimals
/// that suit the step of the axis `step` (in nanoseconds; 1, 2 or 5 times a
/// power of ten), e.g. `+1.5 µs`, `-0.2 µs`, `+12.5 ms`.
pub fn format_time(ns: f64, step: f64) -> String {
    let (unit, name) = match step.abs() {
        step if step >= 1e8 => (1e9, "s"),
        step if step >= 1e5 => (1e6, "ms"),
        step if step >= 100.0 => (1e3, "µs"),
        _ => (1.0, "ns"),
    };
    let in_unit = step.abs() / unit;
    let decimals = if in_unit >= 1.0 {
        0
    } else {
        (-in_unit.log10() - 1e-9).ceil() as usize
    };
    format!("{} {name}", signed(ns / unit, decimals))
}

/// A duration of `ns` nanoseconds for people, with a sign, e.g.
/// `+8.00 µs`, `-163 ns`.
pub fn format_duration(ns: f64) -> String {
    let (unit, name, decimals) = match ns.abs() {
        ns if ns >= 1e9 => (1e9, "s", 3),
        ns if ns >= 1e6 => (1e6, "ms", 3),
        ns if ns >= 1e3 => (1e3, "µs", 2),
        _ => (1.0, "ns", 0),
    };
    format!("{} {name}", signed(ns / unit, decimals))
}

/// A duration of `cycles` for people: the cycles and the time, e.g.
/// `+49 cycles (+8.00 µs)`.
pub fn format_span(cycles: i64, clock_hz: u64) -> String {
    let ns = cycles as f64 * ns_per_cycle(clock_hz);
    let noun = if cycles.abs() == 1 { "cycle" } else { "cycles" };
    format!("{} {noun} ({})", format_cycles(cycles), format_duration(ns))
}

/// A change of a lane's value in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    /// The pixel column (from the left edge).
    pub column: i64,
    /// The value after it.
    pub value: u32,
    /// More than one change fell into the column.
    pub busy: bool,
}

/// How a lane looks in the view: its value at the left edge and its
/// changes, at most one per pixel column.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wave {
    /// The value at the left edge.
    pub first: u32,
    /// The changes, left to right.
    pub changes: Vec<Change>,
}

/// The value of a lane with the members `members` (bit 0 first) at the
/// channel levels `levels`.
fn value(members: &[Option<u16>], levels: &[bool]) -> u32 {
    members
        .iter()
        .enumerate()
        .filter(|(_, member)| member.is_some_and(|channel| levels[usize::from(channel)]))
        .fold(0, |value, (bit, _)| value | (1 << bit))
}

/// The waves of the lanes with the members `lanes` (see [`members`]) in the
/// view of `width` pixels: one pass over the recording.
pub fn waves(
    recording: &Recording,
    lanes: &[Vec<Option<u16>>],
    view: &TimeView,
    width: f64,
) -> Vec<Wave> {
    let mut levels = recording.initial_levels().to_vec();
    // Per channel, the lanes it belongs to.
    let mut lanes_of: Vec<Vec<usize>> = vec![Vec::new(); levels.len()];
    for (lane, members) in lanes.iter().enumerate() {
        for channel in members.iter().flatten() {
            lanes_of[usize::from(*channel)].push(lane);
        }
    }
    let end = view.cycle_at(width);
    let mut waves: Vec<Wave> = vec![Wave::default(); lanes.len()];
    let mut last_cycle: Vec<Option<u64>> = vec![None; lanes.len()];
    let mut started = false;
    for entry in recording.entries() {
        let What::Pin { channel, high, .. } = entry.what else {
            continue;
        };
        let cycle = entry.cycle as f64;
        if cycle > end {
            break;
        }
        if !started && cycle >= view.start {
            for (wave, members) in waves.iter_mut().zip(lanes) {
                wave.first = value(members, &levels);
            }
            started = true;
        }
        levels[usize::from(channel)] = high;
        if !started {
            continue;
        }
        let column = view.x(cycle).floor() as i64;
        for &lane in &lanes_of[usize::from(channel)] {
            let value = value(&lanes[lane], &levels);
            let wave = &mut waves[lane];
            match wave.changes.last_mut() {
                // Pins changed together (a port written at once).
                Some(last) if last_cycle[lane] == Some(entry.cycle) => last.value = value,
                Some(last) if last.column == column => {
                    last.value = value;
                    last.busy = true;
                }
                _ => wave.changes.push(Change {
                    column,
                    value,
                    busy: false,
                }),
            }
            last_cycle[lane] = Some(entry.cycle);
        }
    }
    if !started {
        for (wave, members) in waves.iter_mut().zip(lanes) {
            wave.first = value(members, &levels);
        }
    }
    waves
}

/// Register accesses in a pixel column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// The pixel column (from the left edge).
    pub column: i64,
    /// The first access in the column.
    pub entry: Entry,
    /// How many accesses fell into the column.
    pub count: u32,
}

/// The accesses to `range` in the view of `width` pixels, at most one mark
/// per pixel column.
pub fn accesses(
    recording: &Recording,
    range: AddressRange,
    view: &TimeView,
    width: f64,
) -> Vec<Mark> {
    let entries = recording.entries();
    let first = entries.partition_point(|entry| (entry.cycle as f64) < view.start);
    let end = view.cycle_at(width);
    let mut marks: Vec<Mark> = Vec::new();
    for entry in entries.range(first..) {
        if entry.cycle as f64 > end {
            break;
        }
        if !is_access_to(entry, range) {
            continue;
        }
        let column = view.x(entry.cycle as f64).floor() as i64;
        match marks.last_mut() {
            Some(mark) if mark.column == column => mark.count += 1,
            _ => marks.push(Mark {
                column,
                entry: *entry,
                count: 1,
            }),
        }
    }
    marks
}

/// Whether `entry` is an access to `range`.
pub fn is_access_to(entry: &Entry, range: AddressRange) -> bool {
    match entry.what {
        What::Read { address, .. } | What::Write { address, .. } => range.contains(address),
        What::Pin { .. } => false,
    }
}

/// Whether `entry` is a change of one of `members`.
fn is_change_of(entry: &Entry, members: &[Option<u16>]) -> bool {
    matches!(entry.what, What::Pin { channel, .. } if members.contains(&Some(channel)))
}

/// What a lane is made of, to look for its changes.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// Channels (see [`members`]).
    Pins(&'a [Option<u16>]),
    /// Accesses to a device's addresses.
    Accesses(AddressRange),
}

impl Source<'_> {
    fn matches(&self, entry: &Entry) -> bool {
        match self {
            Source::Pins(members) => is_change_of(entry, members),
            Source::Accesses(range) => is_access_to(entry, *range),
        }
    }
}

/// The first change (or access) of `source` after cycle `after`.
pub fn next_change(recording: &Recording, source: Source, after: u64) -> Option<u64> {
    let entries = recording.entries();
    let first = entries.partition_point(|entry| entry.cycle <= after);
    entries
        .range(first..)
        .find(|entry| source.matches(entry))
        .map(|entry| entry.cycle)
}

/// The last change (or access) of `source` before cycle `before`.
pub fn previous_change(recording: &Recording, source: Source, before: u64) -> Option<u64> {
    let entries = recording.entries();
    let end = entries.partition_point(|entry| entry.cycle < before);
    entries
        .range(..end)
        .rev()
        .find(|entry| source.matches(entry))
        .map(|entry| entry.cycle)
}

/// The change (or access) of `source` nearest to cycle `at`, within
/// `from`-`to`.
pub fn entry_near(
    recording: &Recording,
    source: Source,
    at: f64,
    from: f64,
    to: f64,
) -> Option<Entry> {
    let entries = recording.entries();
    let first = entries.partition_point(|entry| (entry.cycle as f64) < from);
    entries
        .range(first..)
        .take_while(|entry| entry.cycle as f64 <= to)
        .filter(|entry| source.matches(entry))
        .min_by(|a, b| {
            let distance = |entry: &Entry| (entry.cycle as f64 - at).abs();
            distance(a).total_cmp(&distance(b))
        })
        .copied()
}

/// The value of the lane with `members` at the end of cycle `cycle`.
pub fn value_at(recording: &Recording, members: &[Option<u16>], cycle: u64) -> u32 {
    let mut levels = recording.initial_levels().to_vec();
    for entry in recording.entries() {
        if entry.cycle > cycle {
            break;
        }
        if let What::Pin { channel, high, .. } = entry.what {
            levels[usize::from(channel)] = high;
        }
    }
    value(members, &levels)
}

/// The value of a bus of `bits` bits in hexadecimal, e.g. `$41`.
pub fn bus_text(value: u32, bits: usize) -> String {
    let digits = bits.div_ceil(4).max(1);
    format!("${value:0digits$X}")
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::BusBuilder;
    use sbc_core::cpu::CpuKind;
    use sbc_core::debugger::analyzer::Analyzer;
    use sbc_core::debugger::{Command, Debugger};
    use sbc_core::devices::Via;
    use sbc_core::formats::Segment;
    use sbc_core::machine::Machine;

    use super::*;

    fn range(start: u16, end: u16) -> AddressRange {
        AddressRange::new(start, end).unwrap()
    }

    /// A machine with a VIA at `$8000` running `program` at `$0200`.
    fn machine(program: &[u8]) -> (Machine, ItemId) {
        let mut builder = BusBuilder::new();
        builder.add_ram(range(0x0000, 0x7FFF));
        let via = builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
        builder.add_ram(range(0x8010, 0xFFFF));
        let mut bus = builder.build().unwrap();
        bus.load(
            &[
                Segment {
                    start: 0x0200,
                    data: program.to_vec(),
                },
                Segment {
                    start: 0xFFFA,
                    data: vec![0x00, 0x03, 0x00, 0x02, 0x00, 0x03],
                },
            ],
            None,
        )
        .unwrap();
        (Machine::new(CpuKind::Wdc65c02, bus), via)
    }

    /// `LDA #$FF; STA $8003` (PA all low outputs); `LDA #$41; STA $8001`;
    /// `LDA #$00; STA $8001`; `LDA #$01; STA $8001`; `BRA *`. PA changes at
    /// cycles +2, +8, +14, +20 from the start.
    const PROGRAM: [u8; 22] = [
        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0xA9, 0x41, 0x8D, 0x01, 0x80, 0xA9, 0x00, 0x8D, 0x01, 0x80,
        0xA9, 0x01, 0x8D, 0x01, 0x80, 0x80, 0xFE,
    ];

    /// The debugger after running [`PROGRAM`] with channels PA0-PA7 and
    /// the VIA's registers recorded; the cycle it started at.
    fn recorded() -> (Debugger, ItemId, u64) {
        let (mut machine, via) = machine(&PROGRAM);
        let start = machine.cycles();
        let mut debugger = Debugger::new();
        let analyzer: &mut Analyzer = debugger.analyzer_mut();
        for bit in 0..8 {
            analyzer
                .add_channel(&machine, via, &format!("PA{bit}"))
                .unwrap();
        }
        analyzer.add_register_device(&machine, via).unwrap();
        debugger.start(Command::Run, &machine);
        debugger.run(&mut machine, 100);
        (debugger, via, start)
    }

    fn key(item: ItemId, pin: &str) -> PinKey {
        PinKey {
            item,
            pin: pin.to_string(),
        }
    }

    #[test]
    fn lanes_follow_the_channels() {
        let (debugger, via, _) = recorded();
        let analyzer = debugger.analyzer();
        let mut lanes = vec![
            Lane::Bus {
                name: "PA".to_string(),
                pins: vec![key(via, "PA0"), key(via, "PA1"), key(via, "PB5")],
            },
            Lane::Pin(key(via, "CA1")),
        ];
        sync_lanes(&mut lanes, analyzer.channels(), analyzer.register_devices());
        let mut expected = vec![Lane::Bus {
            name: "PA".to_string(),
            pins: vec![key(via, "PA0"), key(via, "PA1")],
        }];
        expected.extend((2..8).map(|bit| Lane::Pin(key(via, &format!("PA{bit}")))));
        expected.push(Lane::Registers(via));
        assert_eq!(lanes, expected);
    }

    #[test]
    fn ports_among_the_pins() {
        let via = [
            "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3",
            "PB4", "PB5", "PB6", "PB7", "CA1", "CA2", "CB1", "CB2", "IRQ",
        ];
        let found = ports(&via);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "PA");
        assert_eq!(found[1].1[7], "PB7");
        let port = ["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"];
        assert_eq!(ports(&port)[0].0, "D");
        assert!(ports(&["IRQ"]).is_empty());
        assert!(ports(&["CA1", "CA2", "PA0"]).is_empty());
    }

    #[test]
    fn zoom_keeps_the_cycle_under_the_mouse() {
        let mut view = TimeView {
            start: 1000.0,
            per_pixel: 2.0,
        };
        assert_eq!(view.cycle_at(100.0), 1200.0);
        view.zoom(4.0, 100.0);
        assert_eq!(view.per_pixel, 0.5);
        assert_eq!(view.cycle_at(100.0), 1200.0);
        view.zoom(1e9, 0.0);
        assert_eq!(view.per_pixel, MIN_PER_PIXEL);
        view.pan(64.0);
        assert_eq!(view.start, 1151.0);

        let fitted = TimeView::fit(1000, 2000, 500.0);
        assert!(fitted.x(1000.0) > 0.0 && fitted.x(2000.0) < 500.0);
        let following = fitted.ending_at(5000, 500.0);
        assert!((490.0..500.0).contains(&following.x(5000.0)));
    }

    #[test]
    fn nice_steps() {
        assert_eq!(nice_step(0.7), 1.0);
        assert_eq!(nice_step(1.0), 1.0);
        assert_eq!(nice_step(1.3), 2.0);
        assert_eq!(nice_step(3.0), 5.0);
        assert_eq!(nice_step(7.0), 10.0);
        assert_eq!(nice_step(420.0), 500.0);
        assert_eq!(nice_step(0.03), 0.05);
    }

    #[test]
    fn ticks_from_the_reference() {
        // 1 cycle per pixel, ticks at least 50 pixels apart: every 50
        // cycles from the reference.
        let view = TimeView {
            start: 990.0,
            per_pixel: 1.0,
        };
        let ticks = ticks(&view, 200.0, 1000, Units::Cycles, 1_000_000, 50.0);
        let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
        assert_eq!(labels, ["0", "+50", "+100", "+150"]);
        assert_eq!(ticks[0].x, 10.0);
        // At 1 MHz a cycle is 1 µs.
        let ticks = super::ticks(&view, 200.0, 1000, Units::Time, 1_000_000, 50.0);
        let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
        assert_eq!(labels, ["0 µs", "+50 µs", "+100 µs", "+150 µs"]);
    }

    #[test]
    fn times_for_people() {
        assert_eq!(format_time(1500.0, 500.0), "+1.5 µs");
        assert_eq!(format_time(-200.0, 100.0), "-0.2 µs");
        assert_eq!(format_time(-200.0, 5.0), "-200 ns");
        assert_eq!(format_time(12_500_000.0, 500_000.0), "+12.5 ms");
        assert_eq!(format_time(12_500_000.0, 50_000.0), "+12500 µs");
        assert_eq!(format_time(0.0, 1000.0), "0 µs");
        assert_eq!(format_time(-0.0001, 0.5), "0.0 ns");
        assert_eq!(format_time(3e9, 1e9), "+3 s");
        assert_eq!(format_cycles(-5), "-5");
        assert_eq!(format_span(49, 6_125_000), "+49 cycles (+8.00 µs)");
        assert_eq!(format_span(1, 1_000_000), "+1 cycle (+1.00 µs)");
        assert_eq!(format_span(-1, 6_125_000), "-1 cycle (-163 ns)");
        assert_eq!(format_duration(2.5e6), "+2.500 ms");
        assert_eq!(bus_text(0x41, 8), "$41");
        assert_eq!(bus_text(0x3, 2), "$3");
    }

    #[test]
    fn waves_of_a_pin_and_a_bus() {
        let (debugger, via, start) = recorded();
        let recording = debugger.analyzer().recording();
        let bus = Lane::Bus {
            name: "PA".to_string(),
            pins: (0..8).map(|bit| key(via, &format!("PA{bit}"))).collect(),
        };
        let lanes = [
            members(&Lane::Pin(key(via, "PA0")), recording),
            members(&bus, recording),
        ];
        // One pixel per cycle from the start.
        let view = TimeView {
            start: start as f64,
            per_pixel: 1.0,
        };
        let waves = waves(recording, &lanes, &view, 100.0);
        let change = |column, value| Change {
            column,
            value,
            busy: false,
        };
        assert_eq!(
            waves[0],
            Wave {
                first: 1,
                changes: vec![change(2, 0), change(8, 1), change(14, 0), change(20, 1)]
            }
        );
        // PA0 and PA6 change in the same cycle: one change of the bus.
        assert_eq!(
            waves[1],
            Wave {
                first: 0xFF,
                changes: vec![change(2, 0), change(8, 0x41), change(14, 0), change(20, 1)]
            }
        );

        // Zoomed out: 10 cycles per pixel; the changes at +2 and +8 fall
        // into one column.
        let view = TimeView {
            start: start as f64,
            per_pixel: 10.0,
        };
        let waves = super::waves(recording, &lanes[..1], &view, 100.0);
        assert_eq!(
            waves[0].changes,
            [
                Change {
                    column: 0,
                    value: 1,
                    busy: true
                },
                change(1, 0),
                change(2, 1)
            ]
        );

        // A view after all changes: the last values.
        let view = TimeView {
            start: (start + 50) as f64,
            per_pixel: 1.0,
        };
        let waves = super::waves(recording, &lanes, &view, 10.0);
        assert_eq!(
            waves[1],
            Wave {
                first: 1,
                changes: vec![]
            }
        );
        assert_eq!(value_at(recording, &lanes[1], start + 9), 0x41);
        assert_eq!(value_at(recording, &lanes[1], start), 0xFF);
    }

    #[test]
    fn register_marks_and_finding_changes() {
        let (debugger, via, start) = recorded();
        let recording = debugger.analyzer().recording();
        let view = TimeView {
            start: start as f64,
            per_pixel: 1.0,
        };
        let marks = accesses(recording, range(0x8000, 0x800F), &view, 100.0);
        let columns: Vec<i64> = marks.iter().map(|mark| mark.column).collect();
        assert_eq!(columns, [2, 8, 14, 20]);
        assert!(matches!(
            marks[1].entry.what,
            What::Write {
                address: 0x8001,
                value: 0x41
            }
        ));
        let zoomed_out = TimeView {
            start: start as f64,
            per_pixel: 10.0,
        };
        let marks = accesses(recording, range(0x8000, 0x800F), &zoomed_out, 100.0);
        assert_eq!(marks[0].count, 2);

        let pa6 = members(&Lane::Pin(key(via, "PA6")), recording);
        let pins = Source::Pins(&pa6);
        assert_eq!(next_change(recording, pins, start), Some(start + 2));
        assert_eq!(next_change(recording, pins, start + 2), Some(start + 8));
        assert_eq!(next_change(recording, pins, start + 14), None);
        assert_eq!(
            previous_change(recording, pins, start + 14),
            Some(start + 8)
        );
        assert_eq!(previous_change(recording, pins, start + 2), None);
        let registers = Source::Accesses(range(0x8000, 0x800F));
        assert_eq!(
            next_change(recording, registers, start + 8),
            Some(start + 14)
        );

        let near = entry_near(
            recording,
            pins,
            (start + 9) as f64,
            (start + 5) as f64,
            (start + 12) as f64,
        )
        .unwrap();
        assert_eq!(near.cycle, start + 8);
        assert_eq!(near.pc, 0x0207);
        assert!(entry_near(recording, pins, 0.0, 0.0, (start + 1) as f64).is_none());
    }
}
