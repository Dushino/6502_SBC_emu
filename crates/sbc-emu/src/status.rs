//! Texts of the status bar (specification, section 11): state, PC,
//! cycles, effective speed.

use std::time::Duration;

use sbc_core::bus::AccessKind;
use sbc_core::debugger::{Command, Debugger, Stop};
use sbc_core::formats::Labels;
use sbc_core::machine::Origin;

use crate::controls::Speed;
use crate::session::StatusLine;

/// The CPU's own halt, as the status bar shows it when it is exact.
pub const WAITING: &str = "waiting (WAI)";
/// The CPU stopped by `STP`.
pub const STOPPED: &str = "stopped (STP)";

/// How often the status bar shows new values while the program runs.
pub const STATUS_REFRESH: Duration = Duration::from_millis(250);

/// The share of `cycles` the CPU spent waiting (`WAI`), e.g.
/// `waiting 85 %`; `None` if it did not wait.
pub fn waiting_share(cycles: u64, waiting: u64) -> Option<String> {
    if cycles == 0 || waiting == 0 {
        return None;
    }
    let percent = waiting.min(cycles) * 100 / cycles;
    Some(if percent == 0 {
        "waiting <1 %".to_string()
    } else {
        format!("waiting {percent} %")
    })
}

/// What the status bar shows. While the program runs, the values are
/// refreshed [`STATUS_REFRESH`] apart, so that they can be read (every
/// frame they would flicker); a new state (e.g. a pause) is shown at once.
/// While running, the CPU's `WAI` is shown as the share of the time since
/// the last refresh: the halt itself is there only in some frames.
#[derive(Debug, Clone, Default)]
pub struct StatusDisplay {
    shown: Option<StatusLine>,
    refreshed: Duration,
    /// Cycles and cycles spent waiting at the last refresh.
    cycles: u64,
    waiting: u64,
}

impl StatusDisplay {
    /// The line to show at `now`, given the exact `line` of this moment,
    /// whether the program runs, and the machine's cycles and cycles spent
    /// waiting since power-on.
    pub fn update(
        &mut self,
        mut line: StatusLine,
        running: bool,
        cycles: u64,
        waiting: u64,
        now: Duration,
    ) -> &StatusLine {
        let new_state = self
            .shown
            .as_ref()
            .is_none_or(|shown| shown.state != line.state);
        let due = now.saturating_sub(self.refreshed) >= STATUS_REFRESH;
        if !running || new_state || due {
            if running && line.cpu.as_deref() != Some(STOPPED) {
                line.cpu = waiting_share(
                    cycles.saturating_sub(self.cycles),
                    waiting.saturating_sub(self.waiting),
                );
            }
            self.shown = Some(line);
            self.refreshed = now;
            self.cycles = cycles;
            self.waiting = waiting;
        }
        self.shown.as_ref().expect("set above")
    }
}

/// A cycle count with spaces between groups of three digits, e.g.
/// `12 345 678`.
pub fn format_cycles(cycles: u64) -> String {
    let digits = cycles.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(' ');
        }
        text.push(digit);
    }
    text
}

/// The effective clock frequency, with the percentage of the configured
/// clock if there is one, with `decimals` decimals, e.g. `6.125 MHz
/// (100 %)` or `6.125 kHz (0.1 %)`.
pub fn format_speed(hz: f64, percent: Option<f64>, decimals: usize) -> String {
    // In a unit also what would be rounded up to 1000 of the one below.
    let (value, unit) = if hz >= 999_950.0 {
        (hz / 1e6, "MHz")
    } else if hz >= 999.95 {
        (hz / 1e3, "kHz")
    } else {
        (hz, "Hz")
    };
    // Four digits: 6.125, 61.25, 612.5; MHz always with three decimals.
    let frequency = match (unit, value) {
        ("MHz", _) => format!("{value:.3} {unit}"),
        (_, value) if value >= 99.95 => format!("{value:.1} {unit}"),
        (_, value) if value >= 9.995 => format!("{value:.2} {unit}"),
        _ => format!("{value:.3} {unit}"),
    };
    match percent {
        Some(percent) => format!("{frequency} ({percent:.decimals$} %)"),
        None => frequency,
    }
}

/// The decimals of the percentage of the clock at `speed`: as many as its
/// slowdown needs (1000× slower: 0.1 %).
pub fn percent_decimals(speed: Speed) -> usize {
    match speed {
        Speed::Maximum => 0,
        Speed::Slowed(slowdown) => (slowdown.max(1).ilog10() as usize).saturating_sub(2),
    }
}

/// An address with its label, e.g. `$8524 _RESET_HANDLER`.
pub fn format_address(address: u16, labels: &Labels) -> String {
    match labels.name_at(address) {
        Some(name) => format!("${address:04X} {name}"),
        None => format!("${address:04X}"),
    }
}

/// What a running command is doing, for the state field.
pub fn describe_command(command: Command, speed: Speed, labels: &Labels) -> String {
    let doing = match command {
        Command::Run => "Running".to_string(),
        Command::StepInto => "Stepping into".to_string(),
        Command::StepOver => "Stepping over".to_string(),
        Command::StepOut => "Stepping out".to_string(),
        Command::StepLine => "Stepping a source line".to_string(),
        Command::StepOverLine => "Stepping over a source line".to_string(),
        Command::RunTo { address, .. } => {
            format!("Running to {}", format_address(address, labels))
        }
    };
    match speed {
        Speed::Maximum => format!("{doing} at maximum speed"),
        Speed::Slowed(1) => doing,
        Speed::Slowed(_) => format!("{doing} {}", speed.label()),
    }
}

/// Why the program stopped; `None` when a step or run to cursor simply
/// reached its goal.
pub fn describe_stop(stop: &Stop, debugger: &Debugger, labels: &Labels) -> Option<String> {
    Some(match stop {
        Stop::Done => return None,
        Stop::Breakpoint { address, .. } => {
            format!("breakpoint at {}", format_address(*address, labels))
        }
        Stop::Watchpoint { access, .. } => {
            let (verb, preposition) = match access.kind {
                AccessKind::Read => ("read", "from"),
                AccessKind::Write => ("write", "to"),
            };
            format!(
                "watchpoint: {verb} ${:02X} {preposition} {}",
                access.value,
                format_address(access.address, labels)
            )
        }
        Stop::InvalidOpcode { address, opcode } => format!(
            "undocumented or reserved opcode ${opcode:02X} at {}",
            format_address(*address, labels)
        ),
        Stop::CpuStopped => "the CPU is stopped by STP; only Reset continues".to_string(),
        Stop::Pin { id, edge } => {
            let irq = debugger
                .pin_points()
                .get(*id)
                .is_some_and(|point| point.pin.starts_with("IRQ"));
            let level = match (edge.high, irq) {
                (true, false) => "high",
                (false, false) => "low",
                // Active low.
                (true, true) => "high (inactive)",
                (false, true) => "low (active)",
            };
            let source = match edge.origin {
                Origin::Machine => "",
                Origin::Outside => " (changed from outside)",
                Origin::Generator => " (changed by the pattern generator)",
                Origin::Keypad => " (changed by a keypad)",
            };
            match debugger.pin_points().get(*id) {
                Some(point) => {
                    format!("pin {} of {} went {level}{source}", point.pin, point.device)
                }
                None => format!("a watched pin went {level}{source}"),
            }
        }
        Stop::Capture(capture) => {
            if capture.full {
                format!(
                    "the logic analyser's buffer is full (trigger at cycle {})",
                    capture.trigger
                )
            } else {
                format!(
                    "the logic analyser's capture is complete (trigger at cycle {})",
                    capture.trigger
                )
            }
        }
        Stop::Event(event) => match debugger.messages().last() {
            Some(message) if message.event == *event => message.text(),
            _ => event.description().to_string(),
        },
    })
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::Access;
    use sbc_core::debugger::Event;

    use super::*;

    fn labels() -> Labels {
        let mut labels = Labels::new();
        labels.add("_RESET_HANDLER", 0x8524);
        labels
    }

    #[test]
    fn cycles_are_grouped_by_three() {
        assert_eq!(format_cycles(0), "0");
        assert_eq!(format_cycles(999), "999");
        assert_eq!(format_cycles(1000), "1 000");
        assert_eq!(format_cycles(12_345_678), "12 345 678");
        assert_eq!(format_cycles(123_456), "123 456");
    }

    #[test]
    fn speeds() {
        assert_eq!(
            format_speed(6_125_000.0, Some(100.0), 0),
            "6.125 MHz (100 %)"
        );
        assert_eq!(format_speed(3_062_500.0, Some(50.0), 0), "3.062 MHz (50 %)");
        assert_eq!(format_speed(48_300_000.0, None, 0), "48.300 MHz");
        assert_eq!(format_speed(500_000.0, None, 0), "500.0 kHz");
        assert_eq!(format_speed(999_949.0, None, 0), "999.9 kHz");
        assert_eq!(format_speed(999_990.0, Some(100.0), 0), "1.000 MHz (100 %)");
    }

    #[test]
    fn slow_speeds_down_to_hertz() {
        let speed = |slowdown: u64| {
            let hz = 6_125_000.0 / slowdown as f64;
            format_speed(
                hz,
                Some(100.0 / slowdown as f64),
                percent_decimals(Speed::Slowed(slowdown)),
            )
        };
        assert_eq!(speed(1), "6.125 MHz (100 %)");
        assert_eq!(speed(10), "612.5 kHz (10 %)");
        assert_eq!(speed(100), "61.25 kHz (1 %)");
        assert_eq!(speed(1_000), "6.125 kHz (0.1 %)");
        assert_eq!(speed(10_000), "612.5 Hz (0.01 %)");
        assert_eq!(speed(100_000), "61.25 Hz (0.001 %)");
        assert_eq!(speed(1_000_000), "6.125 Hz (0.0001 %)");
        assert_eq!(format_speed(999.96, None, 0), "1.000 kHz");
        assert_eq!(percent_decimals(Speed::Maximum), 0);
    }

    #[test]
    fn addresses_with_labels() {
        assert_eq!(format_address(0x8524, &labels()), "$8524 _RESET_HANDLER");
        assert_eq!(format_address(0x0010, &labels()), "$0010");
    }

    #[test]
    fn commands() {
        let labels = labels();
        let real_time = Speed::Slowed(1);
        assert_eq!(
            describe_command(Command::Run, real_time, &labels),
            "Running"
        );
        assert_eq!(
            describe_command(Command::Run, Speed::Maximum, &labels),
            "Running at maximum speed"
        );
        assert_eq!(
            describe_command(Command::Run, Speed::Slowed(1000), &labels),
            "Running 1000× slower"
        );
        assert_eq!(
            describe_command(Command::StepOver, real_time, &labels),
            "Stepping over"
        );
        let to = Command::RunTo {
            address: 0x8524,
            bank: None,
        };
        assert_eq!(
            describe_command(to, real_time, &labels),
            "Running to $8524 _RESET_HANDLER"
        );
    }

    #[test]
    fn stops() {
        let debugger = Debugger::new();
        let labels = labels();
        let describe = |stop: Stop| describe_stop(&stop, &debugger, &labels);
        assert_eq!(describe(Stop::Done), None);
        assert_eq!(
            describe(Stop::InvalidOpcode {
                address: 0x8524,
                opcode: 0x02
            })
            .unwrap(),
            "undocumented or reserved opcode $02 at $8524 _RESET_HANDLER"
        );
        assert_eq!(
            describe(Stop::CpuStopped).unwrap(),
            "the CPU is stopped by STP; only Reset continues"
        );
        assert_eq!(
            describe(Stop::Event(Event::RomWrite)).unwrap(),
            "Write to ROM (outside the VGA areas)",
            "without a message, the description of the event"
        );
    }

    #[test]
    fn breakpoint_and_watchpoint_stops() {
        use sbc_core::address::AddressRange;
        use sbc_core::bus::BusBuilder;
        use sbc_core::debugger::{Location, WatchKind};

        let mut builder = BusBuilder::new();
        builder.add_ram(AddressRange::new(0x0000, 0xFFFF).unwrap());
        let bus = builder.build().unwrap();
        let mut debugger = Debugger::new();
        let labels = labels();
        let id = debugger
            .breakpoints_mut()
            .add(Location::Address(0x8524), None, &labels, &bus)
            .unwrap();
        let stop = Stop::Breakpoint {
            id,
            address: 0x8524,
        };
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "breakpoint at $8524 _RESET_HANDLER"
        );

        let watch = debugger
            .watchpoints_mut()
            .add(
                Location::Address(0x8100),
                None,
                WatchKind::Write,
                None,
                &labels,
                &bus,
            )
            .unwrap();
        let stop = Stop::Watchpoint {
            id: watch,
            access: Access {
                kind: AccessKind::Write,
                address: 0x8100,
                value: 0x41,
                bank: None,
            },
        };
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "watchpoint: write $41 to $8100"
        );
    }

    #[test]
    fn pin_stops() {
        use sbc_core::address::AddressRange;
        use sbc_core::bus::BusBuilder;
        use sbc_core::debugger::Edge;
        use sbc_core::devices::Via;
        use sbc_core::machine::PinEdge;

        let mut builder = BusBuilder::new();
        let via = builder.add_device(
            AddressRange::new(0x8000, 0x800F).unwrap(),
            Box::new(Via::new()),
        );
        let bus = builder.build().unwrap();
        let mut debugger = Debugger::new();
        let id = debugger
            .pin_points_mut()
            .add(&bus, via, "PB7", Edge::Any)
            .unwrap();
        let edge = |high, outside: bool| PinEdge {
            item: via,
            pin: 15,
            high,
            cycle: 100,
            origin: if outside {
                Origin::Outside
            } else {
                Origin::Machine
            },
        };
        let labels = labels();
        let stop = Stop::Pin {
            id,
            edge: edge(true, false),
        };
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "pin PB7 of 6522 VIA ($8000-$800F) went high"
        );
        let stop = Stop::Pin {
            id,
            edge: edge(false, true),
        };
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "pin PB7 of 6522 VIA ($8000-$800F) went low (changed from outside)"
        );
        let irq = debugger
            .pin_points_mut()
            .add(&bus, via, "IRQ", Edge::Falling)
            .unwrap();
        let stop = Stop::Pin {
            id: irq,
            edge: PinEdge {
                pin: 20,
                ..edge(false, false)
            },
        };
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "pin IRQ of 6522 VIA ($8000-$800F) went low (active)"
        );
    }

    #[test]
    fn capture_stops() {
        use sbc_core::debugger::Capture;

        let debugger = Debugger::new();
        let labels = labels();
        let stop = Stop::Capture(Capture {
            trigger: 1234,
            full: false,
        });
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "the logic analyser's capture is complete (trigger at cycle 1234)"
        );
        let stop = Stop::Capture(Capture {
            trigger: 99,
            full: true,
        });
        assert_eq!(
            describe_stop(&stop, &debugger, &labels).unwrap(),
            "the logic analyser's buffer is full (trigger at cycle 99)"
        );
    }

    fn line(state: &str, pc: &str, cpu: Option<&str>) -> StatusLine {
        StatusLine {
            state: state.to_string(),
            pc: pc.to_string(),
            cycles: "0".to_string(),
            speed: None,
            cpu: cpu.map(str::to_string),
        }
    }

    fn ms(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn waiting_as_a_share_of_the_time() {
        assert_eq!(waiting_share(1000, 850).as_deref(), Some("waiting 85 %"));
        assert_eq!(waiting_share(1000, 1000).as_deref(), Some("waiting 100 %"));
        assert_eq!(waiting_share(100_000, 3).as_deref(), Some("waiting <1 %"));
        assert_eq!(waiting_share(1000, 0), None);
        assert_eq!(waiting_share(0, 0), None);
    }

    #[test]
    fn running_values_are_refreshed_a_few_times_per_second() {
        let mut display = StatusDisplay::default();
        let shown = display.update(line("Running", "$8000", None), true, 0, 0, ms(0));
        assert_eq!(shown.pc, "$8000");
        let shown = display.update(line("Running", "$8123", None), true, 1000, 0, ms(100));
        assert_eq!(shown.pc, "$8000", "kept between refreshes");
        let shown = display.update(line("Running", "$8456", None), true, 4000, 0, ms(250));
        assert_eq!(shown.pc, "$8456");
    }

    #[test]
    fn a_new_state_is_shown_at_once() {
        let mut display = StatusDisplay::default();
        display.update(line("Running", "$8000", None), true, 0, 0, ms(0));
        let shown = display.update(
            line("Paused", "$8010", Some(WAITING)),
            false,
            500,
            500,
            ms(10),
        );
        assert_eq!(
            (shown.state.as_str(), shown.pc.as_str()),
            ("Paused", "$8010")
        );
        assert_eq!(shown.cpu.as_deref(), Some(WAITING), "exact while paused");
        let shown = display.update(line("Paused", "$8011", None), false, 502, 500, ms(20));
        assert_eq!(shown.pc, "$8011", "paused: always the latest");
    }

    #[test]
    fn waiting_while_running_is_the_share_since_the_last_refresh() {
        let mut display = StatusDisplay::default();
        display.update(line("Running", "$8000", None), true, 0, 0, ms(0));
        // The halt is seen only in some frames; the share in all.
        let shown = display.update(line("Running", "$8000", None), true, 10_000, 9_000, ms(250));
        assert_eq!(shown.cpu.as_deref(), Some("waiting 90 %"));
        let shown = display.update(
            line("Running", "$8000", Some(WAITING)),
            true,
            20_000,
            9_000,
            ms(500),
        );
        assert_eq!(shown.cpu, None, "no waiting since the last refresh");
        let shown = display.update(
            line("Running", "$8000", Some(STOPPED)),
            true,
            30_000,
            9_000,
            ms(750),
        );
        assert_eq!(
            shown.cpu.as_deref(),
            Some(STOPPED),
            "STP is a state, not a share"
        );
    }
}
