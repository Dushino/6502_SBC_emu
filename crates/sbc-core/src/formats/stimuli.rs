//! Stimuli files of the pattern generator (specification, section 9.7;
//! the format: `docs/stimuli.md`): the stimuli files of the AVR simulator
//! of Microchip Studio (`.stim`), one command per line, with a few
//! extensions for the emulator.
//!
//! ```text
//! // kbd.stim: answers the VIA handshake like a keyboard
//! $device $8000          // the VIA at $8000 (extension)
//! PA = 0xFF
//! CA1 = 1
//! $repeat                // without a count: forever (extension)
//!   $wait CA2 fall       // the program asks for a key (extension)
//!   #20us                // a delay with a time unit (extension)
//!   PA = 0x41
//!   CA1 = 0
//!   #2us
//!   CA1 = 1
//! $endrep
//! ```
//!
//! This module reads and writes the text; it knows nothing of the machine.
//! The names of pins and ports are checked when the generator binds the
//! file to a machine (`crate::generator`).

use std::fmt;

/// A unit of time of a delay (an extension of the format).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeUnit {
    /// Nanoseconds, `ns`.
    Nanos,
    /// Microseconds, `us` (or `µs`).
    Micros,
    /// Milliseconds, `ms`.
    Millis,
    /// Seconds, `s`.
    Seconds,
}

impl TimeUnit {
    /// All units.
    pub const ALL: [TimeUnit; 4] = [
        TimeUnit::Nanos,
        TimeUnit::Micros,
        TimeUnit::Millis,
        TimeUnit::Seconds,
    ];

    /// Its name in a file, e.g. `us`.
    pub fn name(self) -> &'static str {
        match self {
            TimeUnit::Nanos => "ns",
            TimeUnit::Micros => "us",
            TimeUnit::Millis => "ms",
            TimeUnit::Seconds => "s",
        }
    }

    /// Nanoseconds in one unit.
    pub fn nanos(self) -> f64 {
        match self {
            TimeUnit::Nanos => 1.0,
            TimeUnit::Micros => 1e3,
            TimeUnit::Millis => 1e6,
            TimeUnit::Seconds => 1e9,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "ns" => Some(TimeUnit::Nanos),
            "us" | "µs" => Some(TimeUnit::Micros),
            "ms" => Some(TimeUnit::Millis),
            "s" => Some(TimeUnit::Seconds),
            _ => None,
        }
    }
}

/// A delay: `#20` (cycles) or `#1.5us` (a time, an extension).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Delay {
    /// Cycles of the machine.
    Cycles(u64),
    /// A time, converted to cycles at the clock of the machine.
    Time {
        /// How many units.
        amount: f64,
        /// The unit.
        unit: TimeUnit,
    },
}

impl Delay {
    /// The delay in cycles at `clock_hz`: a time is rounded to whole
    /// cycles, but a time above zero is at least one cycle.
    pub fn cycles(self, clock_hz: u64) -> u64 {
        match self {
            Delay::Cycles(cycles) => cycles,
            Delay::Time { amount, unit } => {
                let cycles = (amount * unit.nanos() * clock_hz as f64 / 1e9).round();
                if amount > 0.0 && cycles < 1.0 {
                    1
                } else {
                    cycles as u64
                }
            }
        }
    }
}

/// How an assignment changes its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssignOp {
    /// `=`: the value.
    Set,
    /// `|=`: the bits that are 1 in the value become 1.
    Or,
    /// `&=`: the bits that are 0 in the value become 0.
    And,
    /// `^=`: the bits that are 1 in the value are inverted.
    Xor,
}

impl AssignOp {
    /// All operators.
    pub const ALL: [AssignOp; 4] = [AssignOp::Set, AssignOp::Or, AssignOp::And, AssignOp::Xor];

    /// The operator in a file, e.g. `|=`.
    pub fn symbol(self) -> &'static str {
        match self {
            AssignOp::Set => "=",
            AssignOp::Or => "|=",
            AssignOp::And => "&=",
            AssignOp::Xor => "^=",
        }
    }

    /// `value` changed by `operand`.
    pub fn apply(self, value: u32, operand: u32) -> u32 {
        match self {
            AssignOp::Set => operand,
            AssignOp::Or => value | operand,
            AssignOp::And => value & operand,
            AssignOp::Xor => value ^ operand,
        }
    }
}

/// The value of an assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StimValue {
    /// A number.
    Number(u32),
    /// `*name`: the levels of a pin or port of the device as they are now.
    Copy(String),
}

/// What `$wait` waits for (an extension of the format).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitFor {
    /// The next rising edge.
    Rise,
    /// The next falling edge.
    Fall,
    /// The next change.
    Change,
    /// The high level (at once if the pin is high).
    High,
    /// The low level (at once if the pin is low).
    Low,
}

impl WaitFor {
    /// All conditions.
    pub const ALL: [WaitFor; 5] = [
        WaitFor::Rise,
        WaitFor::Fall,
        WaitFor::Change,
        WaitFor::High,
        WaitFor::Low,
    ];

    /// Its name in a file, e.g. `fall`.
    pub fn name(self) -> &'static str {
        match self {
            WaitFor::Rise => "rise",
            WaitFor::Fall => "fall",
            WaitFor::Change => "change",
            WaitFor::High => "high",
            WaitFor::Low => "low",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "rise" | "rising" => Some(WaitFor::Rise),
            "fall" | "falling" => Some(WaitFor::Fall),
            "change" | "any" => Some(WaitFor::Change),
            "high" => Some(WaitFor::High),
            "low" => Some(WaitFor::Low),
            _ => None,
        }
    }
}

/// A command of a stimuli file.
#[derive(Debug, Clone, PartialEq)]
pub enum StimCommand {
    /// `#n`: time passes before the next command.
    Delay(Delay),
    /// `target = value` (or `|=`, `&=`, `^=`): drives a pin or a port of
    /// the device. Names are upper case.
    Assign {
        /// A pin (`PA3`, `CA1`, `D0`) or a port (`PA`, `D`).
        target: String,
        /// How the value is applied.
        op: AssignOp,
        /// The value.
        value: StimValue,
    },
    /// `$device address`: the device of the lines below (an extension).
    Device(u16),
    /// `$wait pin condition`: waits for a level or an edge of a pin (an
    /// extension). The name is upper case.
    Wait {
        /// The pin.
        pin: String,
        /// What it waits for.
        until: WaitFor,
    },
    /// `$repeat n` (or `$repeat` for ever, an extension) up to `$endrep`.
    Repeat(Option<u32>),
    /// `$endrep`.
    EndRepeat,
    /// `$break`: stops the program.
    Break,
    /// `$quit`: ends the file.
    Quit,
    /// `$stimulate file`: starts another file at the same time.
    Stimulate(String),
}

/// A directive of Microchip Studio the emulator does not carry out, and
/// why.
const UNSUPPORTED: [(&str, &str); 8] = [
    ("log", "the logic analyser records the pins instead"),
    ("unlog", "the logic analyser records the pins instead"),
    ("startlog", "the logic analyser records the pins instead"),
    ("stoplog", "the logic analyser records the pins instead"),
    ("fuse", "the machine has no fuses"),
    ("reset", "use Reset or a power cycle of the emulator"),
    (
        "memload",
        "load programs with the configuration or File → Load program",
    ),
    ("memdump", "the memory panel shows the memory"),
];

impl StimCommand {
    /// The command as it is written in a file.
    pub fn to_text(&self) -> String {
        match self {
            StimCommand::Delay(Delay::Cycles(cycles)) => format!("#{cycles}"),
            StimCommand::Delay(Delay::Time { amount, unit }) => {
                format!("#{amount}{}", unit.name())
            }
            StimCommand::Assign { target, op, value } => {
                let value = match value {
                    StimValue::Number(number) if *number > 1 => format!("${number:02X}"),
                    StimValue::Number(number) => number.to_string(),
                    StimValue::Copy(source) => format!("*{source}"),
                };
                format!("{target} {} {value}", op.symbol())
            }
            StimCommand::Device(address) => format!("$device ${address:04X}"),
            StimCommand::Wait { pin, until } => format!("$wait {pin} {}", until.name()),
            StimCommand::Repeat(Some(count)) => format!("$repeat {count}"),
            StimCommand::Repeat(None) => "$repeat".to_string(),
            StimCommand::EndRepeat => "$endrep".to_string(),
            StimCommand::Break => "$break".to_string(),
            StimCommand::Quit => "$quit".to_string(),
            StimCommand::Stimulate(file) if file.contains(char::is_whitespace) => {
                format!("$stimulate \"{file}\"")
            }
            StimCommand::Stimulate(file) => format!("$stimulate {file}"),
        }
    }
}

/// A line of a stimuli file: its text, its command (none for an empty or
/// comment line) and its comment.
#[derive(Debug, Clone, PartialEq)]
pub struct StimLine {
    /// The text as read (or as written for a new line), without the end of
    /// the line.
    pub text: String,
    /// The command.
    pub command: Option<StimCommand>,
    /// The comment after `//`, without it.
    pub comment: Option<String>,
}

impl StimLine {
    /// A line with `command` and `comment`, written as [`StimCommand::to_text`]
    /// gives it (indented by `indent` spaces).
    pub fn new(command: Option<StimCommand>, comment: Option<String>, indent: usize) -> Self {
        let mut text = " ".repeat(indent);
        if let Some(command) = &command {
            text.push_str(&command.to_text());
        }
        if let Some(comment) = &comment {
            if command.is_some() {
                text.push_str("  ");
            }
            text.push_str("// ");
            text.push_str(comment.trim_start());
        }
        Self {
            text,
            command,
            comment,
        }
    }
}

/// An error in a stimuli file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StimError {
    /// The line, counted from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for StimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// A stimuli file: its lines in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stimuli {
    /// The lines.
    pub lines: Vec<StimLine>,
}

impl Stimuli {
    /// The text of the file: the lines as they are, each ended by a line
    /// feed.
    pub fn to_text(&self) -> String {
        self.lines
            .iter()
            .map(|line| format!("{}\n", line.text))
            .collect()
    }
}

/// Reads a number: decimal (`65`), C hexadecimal (`0x41`), C octal (`0101`,
/// a leading zero), and as extensions 6502 hexadecimal (`$41`) and binary
/// (`%01000001`, `0b01000001`).
pub fn parse_number(text: &str) -> Result<u32, String> {
    let invalid = || format!("`{text}` is not a number");
    let (digits, radix) = if let Some(hex) = text.strip_prefix('$') {
        (hex, 16)
    } else if let Some(binary) = text.strip_prefix('%') {
        (binary, 2)
    } else if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        (hex, 16)
    } else if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        (binary, 2)
    } else if text.len() > 1 && text.starts_with('0') {
        (&text[1..], 8)
    } else {
        (text, 10)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Err(invalid());
    }
    u32::from_str_radix(digits, radix).map_err(|_| format!("`{text}` is too large"))
}

/// Whether `text` is a name of a pin or a port: a letter, then letters,
/// digits and `_`.
fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Reads a delay after `#`.
fn parse_delay(text: &str) -> Result<Delay, String> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = (&text[..split], text[split..].trim());
    if number.is_empty() {
        return Err(format!(
            "`#{text}` is not a delay: `#20` (cycles) or `#20us`"
        ));
    }
    if unit.is_empty() {
        return number
            .parse::<u64>()
            .map(Delay::Cycles)
            .map_err(|_| format!("`{number}` cycles: a delay in cycles is a whole number"));
    }
    let unit = TimeUnit::parse(unit)
        .ok_or_else(|| format!("unknown unit `{unit}`: ns, us, ms or s (or none for cycles)"))?;
    let amount: f64 = number
        .parse()
        .map_err(|_| format!("`{number}` is not a number"))?;
    Ok(Delay::Time { amount, unit })
}

/// Reads a directive after `$`.
fn parse_directive(text: &str) -> Result<StimCommand, String> {
    let (name, rest) = text
        .split_once(char::is_whitespace)
        .map_or((text, ""), |(name, rest)| (name, rest.trim()));
    let lower = name.to_ascii_lowercase();
    let no_arguments = |command: StimCommand| {
        if rest.is_empty() {
            Ok(command)
        } else {
            Err(format!("`${lower}` takes no arguments"))
        }
    };
    match lower.as_str() {
        "repeat" => {
            if rest.is_empty() {
                Ok(StimCommand::Repeat(None))
            } else {
                parse_number(rest).map(|count| StimCommand::Repeat(Some(count)))
            }
        }
        "endrep" => no_arguments(StimCommand::EndRepeat),
        "break" => no_arguments(StimCommand::Break),
        "quit" => no_arguments(StimCommand::Quit),
        "stimulate" => {
            let file = rest
                .strip_prefix('"')
                .and_then(|quoted| quoted.strip_suffix('"'))
                .unwrap_or(rest);
            if file.is_empty() {
                Err("`$stimulate` needs a file".to_string())
            } else {
                Ok(StimCommand::Stimulate(file.to_string()))
            }
        }
        "device" => {
            let address = parse_number(rest)
                .map_err(|_| "`$device` needs an address, e.g. `$device $8000`".to_string())?;
            u16::try_from(address)
                .map(StimCommand::Device)
                .map_err(|_| format!("address `{rest}` exceeds $FFFF"))
        }
        "wait" => {
            let mut words = rest.split_whitespace();
            let (Some(pin), Some(until), None) = (words.next(), words.next(), words.next()) else {
                return Err("`$wait` needs a pin and rise, fall, change, high or low".to_string());
            };
            if !is_name(pin) {
                return Err(format!("`{pin}` is not the name of a pin"));
            }
            let until = WaitFor::parse(until).ok_or_else(|| {
                format!("`{until}`: `$wait` waits for rise, fall, change, high or low")
            })?;
            Ok(StimCommand::Wait {
                pin: pin.to_ascii_uppercase(),
                until,
            })
        }
        _ => match UNSUPPORTED.iter().find(|(known, _)| *known == lower) {
            Some((_, why)) => Err(format!(
                "`${lower}` of Microchip Studio is not supported: {why}"
            )),
            None => Err(format!("unknown directive `${name}`")),
        },
    }
}

/// Reads an assignment.
fn parse_assignment(text: &str) -> Result<StimCommand, String> {
    let Some(position) = text.find('=') else {
        return Err(format!(
            "`{text}` is not a command: a delay (`#20`), an assignment (`PA0 = 1`) or a directive (`$repeat 5`)"
        ));
    };
    let (left, value) = (&text[..position], text[position + 1..].trim());
    let left = left.trim_end();
    let (target, op) = match left.chars().last() {
        Some('|') => (&left[..left.len() - 1], AssignOp::Or),
        Some('&') => (&left[..left.len() - 1], AssignOp::And),
        Some('^') => (&left[..left.len() - 1], AssignOp::Xor),
        _ => (left, AssignOp::Set),
    };
    let target = target.trim();
    if !is_name(target) {
        return Err(format!("`{target}` is not the name of a pin or a port"));
    }
    let value = if let Some(source) = value.strip_prefix('*') {
        let source = source.trim();
        if !is_name(source) {
            return Err(format!("`*{source}`: a pin or a port to copy"));
        }
        StimValue::Copy(source.to_ascii_uppercase())
    } else if value.is_empty() {
        return Err(format!("`{target} {}` needs a value", op.symbol()));
    } else {
        StimValue::Number(parse_number(value)?)
    };
    Ok(StimCommand::Assign {
        target: target.to_ascii_uppercase(),
        op,
        value,
    })
}

/// Reads one line (without the end of line).
pub fn parse_line(text: &str) -> Result<StimLine, String> {
    let (code, comment) = match text.find("//") {
        Some(position) => (
            &text[..position],
            Some(text[position + 2..].trim().to_string()),
        ),
        None => (text, None),
    };
    let code = code.trim();
    let command = if code.is_empty() {
        None
    } else if let Some(delay) = code.strip_prefix('#') {
        Some(StimCommand::Delay(parse_delay(delay)?))
    } else if let Some(directive) = code.strip_prefix('$') {
        Some(parse_directive(directive)?)
    } else {
        Some(parse_assignment(code)?)
    };
    Ok(StimLine {
        text: text.to_string(),
        command,
        comment,
    })
}

/// Reads a stimuli file; all errors at once, by line. `$repeat` and
/// `$endrep` must pair up.
pub fn parse_stimuli(text: &str) -> Result<Stimuli, Vec<StimError>> {
    let mut lines = Vec::new();
    let mut errors = Vec::new();
    let mut open_repeats = Vec::new();
    for (index, text) in text.lines().enumerate() {
        let number = index + 1;
        match parse_line(text.trim_end_matches('\r')) {
            Ok(line) => {
                match line.command {
                    Some(StimCommand::Repeat(_)) => open_repeats.push(number),
                    Some(StimCommand::EndRepeat) if open_repeats.pop().is_none() => {
                        errors.push(StimError {
                            line: number,
                            message: "`$endrep` without `$repeat`".to_string(),
                        });
                    }
                    _ => {}
                }
                lines.push(line);
            }
            Err(message) => errors.push(StimError {
                line: number,
                message,
            }),
        }
    }
    for line in open_repeats {
        errors.push(StimError {
            line,
            message: "`$repeat` without `$endrep`".to_string(),
        });
    }
    errors.sort_by_key(|error| error.line);
    if errors.is_empty() {
        Ok(Stimuli { lines })
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(text: &str) -> StimCommand {
        parse_line(text).unwrap().command.unwrap()
    }

    fn error(text: &str) -> String {
        parse_line(text).unwrap_err()
    }

    #[test]
    fn numbers_as_in_c_and_as_in_6502_assemblers() {
        assert_eq!(parse_number("65"), Ok(65));
        assert_eq!(parse_number("0x41"), Ok(0x41));
        assert_eq!(parse_number("0XfF"), Ok(0xFF));
        assert_eq!(
            parse_number("0101"),
            Ok(0o101),
            "C: a leading zero is octal"
        );
        assert_eq!(parse_number("0"), Ok(0));
        assert_eq!(parse_number("$41"), Ok(0x41));
        assert_eq!(parse_number("%01000001"), Ok(0x41));
        assert_eq!(parse_number("0b11"), Ok(3));
        assert_eq!(parse_number("09"), Err("`09` is not a number".to_string()));
        assert_eq!(parse_number("$"), Err("`$` is not a number".to_string()));
        assert_eq!(parse_number("x"), Err("`x` is not a number".to_string()));
        assert_eq!(
            parse_number("$1FFFFFFFF"),
            Err("`$1FFFFFFFF` is too large".to_string())
        );
    }

    #[test]
    fn delays_in_cycles_and_in_time() {
        assert_eq!(command("#20"), StimCommand::Delay(Delay::Cycles(20)));
        assert_eq!(command("  #0"), StimCommand::Delay(Delay::Cycles(0)));
        assert_eq!(
            command("#1.5ms"),
            StimCommand::Delay(Delay::Time {
                amount: 1.5,
                unit: TimeUnit::Millis
            })
        );
        assert_eq!(
            command("#20 us"),
            StimCommand::Delay(Delay::Time {
                amount: 20.0,
                unit: TimeUnit::Micros
            })
        );
        assert_eq!(
            command("#200µs"),
            command("#200US"),
            "µs, and units in any case"
        );
        assert!(error("#1.5").contains("whole number"));
        assert!(error("#5 min").starts_with("unknown unit `min`"));
        assert!(error("#").contains("is not a delay"));

        // To cycles at the clock.
        let us = |amount| Delay::Time {
            amount,
            unit: TimeUnit::Micros,
        };
        assert_eq!(us(20.0).cycles(6_125_000), 123, "122.5 rounded");
        assert_eq!(us(1.5).cycles(2_000_000), 3);
        assert_eq!(
            Delay::Time {
                amount: 100.0,
                unit: TimeUnit::Nanos
            }
            .cycles(1_000_000),
            1,
            "at least one cycle"
        );
        assert_eq!(us(0.0).cycles(1_000_000), 0);
        assert_eq!(Delay::Cycles(7).cycles(1), 7);
    }

    #[test]
    fn assignments_with_numbers_and_copies() {
        assert_eq!(
            command("PINB = 0x02"),
            StimCommand::Assign {
                target: "PINB".to_string(),
                op: AssignOp::Set,
                value: StimValue::Number(2)
            }
        );
        assert_eq!(
            command("pa |= 0x01 // set PA0"),
            StimCommand::Assign {
                target: "PA".to_string(),
                op: AssignOp::Or,
                value: StimValue::Number(1)
            }
        );
        assert_eq!(
            command("PA&=0xFE"),
            StimCommand::Assign {
                target: "PA".to_string(),
                op: AssignOp::And,
                value: StimValue::Number(0xFE)
            }
        );
        assert_eq!(
            command("CB1 ^= 1"),
            StimCommand::Assign {
                target: "CB1".to_string(),
                op: AssignOp::Xor,
                value: StimValue::Number(1)
            }
        );
        assert_eq!(
            command("PB = *pa"),
            StimCommand::Assign {
                target: "PB".to_string(),
                op: AssignOp::Set,
                value: StimValue::Copy("PA".to_string())
            }
        );
        assert!(error("PA =").contains("needs a value"));
        assert!(error("1PA = 1").contains("is not the name"));
        assert!(error("PA = *").contains("a pin or a port to copy"));
        assert!(error("PA0 1").contains("is not a command"));
        assert!(error("PA = 1 + 2").contains("is not a number"));
    }

    #[test]
    fn directives_of_microchip_studio_and_the_extensions() {
        assert_eq!(command("$repeat 10"), StimCommand::Repeat(Some(10)));
        assert_eq!(command("$REPEAT"), StimCommand::Repeat(None));
        assert_eq!(command("$endrep"), StimCommand::EndRepeat);
        assert_eq!(command("$break"), StimCommand::Break);
        assert_eq!(command("$quit"), StimCommand::Quit);
        assert_eq!(
            command("$stimulate clock.stim"),
            StimCommand::Stimulate("clock.stim".to_string())
        );
        assert_eq!(
            command("$stimulate \"my clock.stim\""),
            StimCommand::Stimulate("my clock.stim".to_string())
        );
        assert_eq!(command("$device $8000"), StimCommand::Device(0x8000));
        assert_eq!(command("$device 0x8300"), StimCommand::Device(0x8300));
        assert_eq!(
            command("$wait ca2 falling"),
            StimCommand::Wait {
                pin: "CA2".to_string(),
                until: WaitFor::Fall
            }
        );
        assert!(error("$wait CA2").contains("needs a pin"));
        assert!(error("$wait CA2 up").contains("waits for rise"));
        assert!(error("$device").contains("needs an address"));
        assert!(error("$device $10000").contains("exceeds $FFFF"));
        assert_eq!(error("$break now"), "`$break` takes no arguments");
        assert_eq!(
            error("$log PORTB"),
            "`$log` of Microchip Studio is not supported: the logic analyser records the pins instead"
        );
        assert_eq!(error("$jump 3"), "unknown directive `$jump`");
    }

    #[test]
    fn comments_and_empty_lines() {
        let line = parse_line("  // only a comment").unwrap();
        assert_eq!(line.command, None);
        assert_eq!(line.comment.as_deref(), Some("only a comment"));
        let line = parse_line("#20 // wait").unwrap();
        assert_eq!(line.comment.as_deref(), Some("wait"));
        assert_eq!(parse_line("").unwrap().command, None);
    }

    #[test]
    fn a_file_with_errors_by_line() {
        let text = "$repeat 2\n  PA = 1\n$endrep\n$endrep\nPA = 09\n$repeat\n";
        let errors = parse_stimuli(text).unwrap_err();
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            lines,
            [
                "line 4: `$endrep` without `$repeat`",
                "line 5: `09` is not a number",
                "line 6: `$repeat` without `$endrep`"
            ]
        );
    }

    #[test]
    fn lines_are_written_back_as_read_and_new_lines_canonically() {
        let text = "// kbd.stim\n$device $8000\n  PA=0x41   // 'A'\n#1.5us\r\n\n$repeat\n$endrep\n";
        let file = parse_stimuli(text).unwrap();
        assert_eq!(file.lines.len(), 7);
        assert_eq!(file.to_text(), text.replace('\r', ""), "as read");
        for line in &file.lines {
            let Some(command) = &line.command else {
                continue;
            };
            let again = parse_line(&command.to_text()).unwrap();
            assert_eq!(again.command.as_ref(), Some(command), "{line:?}");
        }
        let written = [
            StimCommand::Delay(Delay::Cycles(20)),
            StimCommand::Delay(Delay::Time {
                amount: 1.5,
                unit: TimeUnit::Micros,
            }),
            StimCommand::Assign {
                target: "PA".to_string(),
                op: AssignOp::Xor,
                value: StimValue::Number(0x41),
            },
            StimCommand::Assign {
                target: "CA1".to_string(),
                op: AssignOp::Set,
                value: StimValue::Number(1),
            },
            StimCommand::Device(0x8000),
            StimCommand::Wait {
                pin: "CA2".to_string(),
                until: WaitFor::Change,
            },
            StimCommand::Repeat(Some(3)),
            StimCommand::Stimulate("a b.stim".to_string()),
        ]
        .map(|command| command.to_text());
        assert_eq!(
            written,
            [
                "#20",
                "#1.5us",
                "PA ^= $41",
                "CA1 = 1",
                "$device $8000",
                "$wait CA2 change",
                "$repeat 3",
                "$stimulate \"a b.stim\""
            ]
        );
        let line = StimLine::new(Some(StimCommand::Break), Some("look here".to_string()), 2);
        assert_eq!(line.text, "  $break  // look here");
        assert_eq!(StimLine::new(None, Some("x".to_string()), 0).text, "// x");
    }
}
