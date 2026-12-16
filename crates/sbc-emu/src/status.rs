//! Texts of the status bar (specification, section 11): state, PC,
//! cycles, effective speed.

use sbc_core::bus::AccessKind;
use sbc_core::debugger::{Command, Debugger, Stop};
use sbc_core::formats::Labels;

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
/// clock if there is one, e.g. `6.125 MHz (100 %)`.
pub fn format_speed(hz: f64, percent: Option<f64>) -> String {
    let frequency = if hz >= 1e6 {
        format!("{:.3} MHz", hz / 1e6)
    } else {
        format!("{:.1} kHz", hz / 1e3)
    };
    match percent {
        Some(percent) => format!("{frequency} ({percent:.0} %)"),
        None => frequency,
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
pub fn describe_command(command: Command, max_speed: bool, labels: &Labels) -> String {
    let doing = match command {
        Command::Run => "Running".to_string(),
        Command::StepInto => "Stepping into".to_string(),
        Command::StepOver => "Stepping over".to_string(),
        Command::StepOut => "Stepping out".to_string(),
        Command::RunTo { address, .. } => {
            format!("Running to {}", format_address(address, labels))
        }
    };
    if max_speed {
        format!("{doing} at maximum speed")
    } else {
        doing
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
        assert_eq!(format_speed(6_125_000.0, Some(100.0)), "6.125 MHz (100 %)");
        assert_eq!(format_speed(3_062_500.0, Some(50.0)), "3.062 MHz (50 %)");
        assert_eq!(format_speed(48_300_000.0, None), "48.300 MHz");
        assert_eq!(format_speed(500_000.0, None), "500.0 kHz");
    }

    #[test]
    fn addresses_with_labels() {
        assert_eq!(format_address(0x8524, &labels()), "$8524 _RESET_HANDLER");
        assert_eq!(format_address(0x0010, &labels()), "$0010");
    }

    #[test]
    fn commands() {
        let labels = labels();
        assert_eq!(describe_command(Command::Run, false, &labels), "Running");
        assert_eq!(
            describe_command(Command::Run, true, &labels),
            "Running at maximum speed"
        );
        assert_eq!(
            describe_command(Command::StepOver, false, &labels),
            "Stepping over"
        );
        let to = Command::RunTo {
            address: 0x8524,
            bank: None,
        };
        assert_eq!(
            describe_command(to, false, &labels),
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
}
