//! The debug setup (`docs/manual.md`, section 3.11): breakpoints,
//! watchpoints, pin points, the switches of the input ports and the locked
//! keys of the keypads, saved into a file of its own by *File → Save debug
//! setup* and loaded back by *File → Open debug setup*, so that different
//! parts of a program can be debugged with their own setups (the author's
//! choice: they are not kept with the layout).
//!
//! A text file of lines `<kind>=<what>`:
//!
//! ```text
//! breakpoint=_RESET
//! breakpoint=$8524 bank 2 off
//! watchpoint=$0200 to $02FF write
//! pin=IRQ falling @ 6522 VIA ($8000-$80FF)
//! switches=$5A @ PORT_IN ($8300-$8300)
//! locked=keypad 1: GO ST
//! ```
//!
//! Addresses are kept as they were entered (a label stays a label, so the
//! setup fits a program built again); devices by the names people see.

use sbc_core::debugger::{Edge, WatchKind, parse_location};

use crate::peripherals::Peripherals;
use crate::session::Session;

/// The extension of a debug setup file.
pub const SETUP_EXTENSION: &str = "debug";

/// A breakpoint as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedBreakpoint {
    /// The address or label as entered.
    pub location: String,
    /// The bank it is limited to.
    pub bank: Option<u8>,
    /// Whether it is enabled.
    pub enabled: bool,
}

/// A watchpoint as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedWatchpoint {
    /// The first address or label as entered.
    pub start: String,
    /// The last one, if a range.
    pub end: Option<String>,
    /// Which accesses.
    pub kind: WatchKind,
    /// The bank it is limited to.
    pub bank: Option<u8>,
    /// Whether it is enabled.
    pub enabled: bool,
}

/// A pin point as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPinPoint {
    /// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
    pub device: String,
    /// The pin, e.g. `IRQ`.
    pub pin: String,
    /// Which changes stop the program.
    pub edge: Edge,
    /// Whether it is enabled.
    pub enabled: bool,
}

/// What a debug setup file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DebugSetup {
    /// The breakpoints.
    pub breakpoints: Vec<SavedBreakpoint>,
    /// The watchpoints.
    pub watchpoints: Vec<SavedWatchpoint>,
    /// The pin points.
    pub pin_points: Vec<SavedPinPoint>,
    /// The switches of the input ports, by device.
    pub switches: Vec<(String, u8)>,
    /// The locked keys of the keypads (by the number of the keypad, from
    /// 1), by label.
    pub locked: Vec<(usize, Vec<String>)>,
}

fn kind_name(kind: WatchKind) -> &'static str {
    match kind {
        WatchKind::Read => "read",
        WatchKind::Write => "write",
        WatchKind::Access => "access",
    }
}

fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::Rising => "rising",
        Edge::Falling => "falling",
        Edge::Any => "any",
    }
}

/// ` bank <n>` and ` off` after a point.
fn suffix(bank: Option<u8>, enabled: bool) -> String {
    let bank = bank.map_or(String::new(), |bank| format!(" bank {bank}"));
    let off = if enabled { "" } else { " off" };
    format!("{bank}{off}")
}

/// Reads the words after a point: `bank <n>` and `off`, in any order.
fn read_suffix<'a>(words: impl Iterator<Item = &'a str>) -> Result<(Option<u8>, bool), String> {
    let mut words = words.peekable();
    let (mut bank, mut enabled) = (None, true);
    while let Some(word) = words.next() {
        match word {
            "off" => enabled = false,
            "bank" => {
                let value = words.next().unwrap_or_default();
                bank = Some(
                    value
                        .parse()
                        .map_err(|_| format!("`{value}` is not a bank"))?,
                );
            }
            other => return Err(format!("unexpected `{other}`")),
        }
    }
    Ok((bank, enabled))
}

impl DebugSetup {
    /// The text of the file; `name` is the configuration it was made with.
    pub fn to_text(&self, name: &str) -> String {
        let mut text = format!("; sbc-emu debug setup, made with {name}\n");
        for point in &self.breakpoints {
            text.push_str(&format!(
                "breakpoint={}{}\n",
                point.location,
                suffix(point.bank, point.enabled)
            ));
        }
        for point in &self.watchpoints {
            let end = point
                .end
                .as_ref()
                .map_or(String::new(), |end| format!(" to {end}"));
            text.push_str(&format!(
                "watchpoint={}{end} {}{}\n",
                point.start,
                kind_name(point.kind),
                suffix(point.bank, point.enabled)
            ));
        }
        for point in &self.pin_points {
            let off = if point.enabled { "" } else { " off" };
            text.push_str(&format!(
                "pin={} {}{off} @ {}\n",
                point.pin,
                edge_name(point.edge),
                point.device
            ));
        }
        for (device, switches) in &self.switches {
            text.push_str(&format!("switches=${switches:02X} @ {device}\n"));
        }
        for (keypad, labels) in &self.locked {
            text.push_str(&format!("locked=keypad {keypad}: {}\n", labels.join(" ")));
        }
        text
    }

    /// Reads the text of a file; returns the setup and what could not be
    /// read, by line.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut setup = Self::default();
        let mut problems = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Err(message) = setup.parse_line(line) {
                problems.push(format!("line {}: {message}", number + 1));
            }
        }
        (setup, problems)
    }

    fn parse_line(&mut self, line: &str) -> Result<(), String> {
        let (kind, rest) = line
            .split_once('=')
            .ok_or_else(|| "expected `<kind>=…`".to_string())?;
        let at_device = |rest: &str| -> Result<(String, String), String> {
            rest.split_once(" @ ")
                .map(|(before, device)| (before.trim().to_string(), device.trim().to_string()))
                .ok_or_else(|| "expected `… @ <device>`".to_string())
        };
        match kind {
            "breakpoint" => {
                let mut words = rest.split_whitespace();
                let location = words.next().ok_or("expected an address")?.to_string();
                let (bank, enabled) = read_suffix(words)?;
                self.breakpoints.push(SavedBreakpoint {
                    location,
                    bank,
                    enabled,
                });
            }
            "watchpoint" => {
                let mut words = rest.split_whitespace().peekable();
                let start = words.next().ok_or("expected an address")?.to_string();
                let end = if words.peek() == Some(&"to") {
                    words.next();
                    Some(words.next().ok_or("expected the last address")?.to_string())
                } else {
                    None
                };
                let kind = match words.next() {
                    Some("read") => WatchKind::Read,
                    Some("write") => WatchKind::Write,
                    Some("access") => WatchKind::Access,
                    _ => return Err("expected `read`, `write` or `access`".to_string()),
                };
                let (bank, enabled) = read_suffix(words)?;
                self.watchpoints.push(SavedWatchpoint {
                    start,
                    end,
                    kind,
                    bank,
                    enabled,
                });
            }
            "pin" => {
                let (before, device) = at_device(rest)?;
                let mut words = before.split_whitespace();
                let pin = words.next().ok_or("expected a pin")?.to_string();
                let edge = match words.next() {
                    Some("rising") => Edge::Rising,
                    Some("falling") => Edge::Falling,
                    Some("any") => Edge::Any,
                    _ => return Err("expected `rising`, `falling` or `any`".to_string()),
                };
                let enabled = match words.next() {
                    None => true,
                    Some("off") => false,
                    Some(other) => return Err(format!("unexpected `{other}`")),
                };
                self.pin_points.push(SavedPinPoint {
                    device,
                    pin,
                    edge,
                    enabled,
                });
            }
            "switches" => {
                let (value, device) = at_device(rest)?;
                let switches = value
                    .strip_prefix('$')
                    .and_then(|digits| u8::from_str_radix(digits, 16).ok())
                    .ok_or_else(|| format!("`{value}` is not a value such as `$5A`"))?;
                self.switches.push((device, switches));
            }
            "locked" => {
                let (keypad, labels) = rest
                    .split_once(':')
                    .ok_or("expected `keypad <n>: <labels>`")?;
                let number = keypad
                    .trim()
                    .strip_prefix("keypad ")
                    .and_then(|number| number.trim().parse::<usize>().ok())
                    .filter(|number| *number >= 1)
                    .ok_or_else(|| format!("`{keypad}` is not `keypad <n>`"))?;
                self.locked.push((
                    number,
                    labels.split_whitespace().map(str::to_string).collect(),
                ));
            }
            other => return Err(format!("unknown kind `{other}`")),
        }
        Ok(())
    }

    /// What the debugger and the windows hold now.
    pub fn collect(session: &Session, peripherals: &Peripherals) -> Self {
        let debugger = session.debugger();
        let devices = session.devices();
        let device_name = |item| {
            devices
                .iter()
                .find(|(found, _)| *found == item)
                .map(|(_, name)| name.clone())
        };
        let breakpoints = debugger
            .breakpoints()
            .iter()
            .map(|point| SavedBreakpoint {
                location: point.location.to_string(),
                bank: point.bank,
                enabled: point.enabled,
            })
            .collect();
        let watchpoints = debugger
            .watchpoints()
            .iter()
            .map(|point| SavedWatchpoint {
                start: point.start.to_string(),
                end: point.end.as_ref().map(ToString::to_string),
                kind: point.kind,
                bank: point.bank,
                enabled: point.enabled,
            })
            .collect();
        let pin_points = debugger
            .pin_points()
            .iter()
            .filter_map(|point| {
                Some(SavedPinPoint {
                    device: device_name(point.item)?,
                    pin: point.pin.clone(),
                    edge: point.edge,
                    enabled: point.enabled,
                })
            })
            .collect();
        let switches = peripherals
            .ports_in()
            .iter()
            .filter_map(|window| Some((device_name(window.item())?, window.switches())))
            .collect();
        let locked = peripherals
            .keypads()
            .iter()
            .enumerate()
            .filter_map(|(index, window)| {
                let labels = window.locked_labels(session.machine().keypads().get(index)?);
                (!labels.is_empty()).then_some((index + 1, labels))
            })
            .collect();
        Self {
            breakpoints,
            watchpoints,
            pin_points,
            switches,
            locked,
        }
    }

    /// Replaces the points of the debugger and sets the switches and the
    /// locked keys; returns what could not be set.
    pub fn apply(&self, session: &mut Session, peripherals: &mut Peripherals) -> Vec<String> {
        let mut problems = Vec::new();
        session.clear_points();
        for point in &self.breakpoints {
            let added = parse_location(&point.location).and_then(|location| {
                session
                    .add_breakpoint(location, point.bank)
                    .map_err(|error| error.to_string())
            });
            match added {
                Ok(id) => {
                    if !point.enabled {
                        session
                            .debugger_mut()
                            .breakpoints_mut()
                            .set_enabled(id, false);
                    }
                }
                Err(message) => problems.push(format!("breakpoint {}: {message}", point.location)),
            }
        }
        for point in &self.watchpoints {
            let added = parse_location(&point.start).and_then(|start| {
                let end = point.end.as_deref().map(parse_location).transpose()?;
                session
                    .add_watchpoint(start, end, point.kind, point.bank)
                    .map_err(|error| error.to_string())
            });
            match added {
                Ok(id) => {
                    if !point.enabled {
                        session
                            .debugger_mut()
                            .watchpoints_mut()
                            .set_enabled(id, false);
                    }
                }
                Err(message) => problems.push(format!("watchpoint {}: {message}", point.start)),
            }
        }
        let devices = session.devices();
        let item_of = |name: &str| {
            devices
                .iter()
                .find(|(_, device)| device == name)
                .map(|(item, _)| *item)
        };
        for point in &self.pin_points {
            let Some(item) = item_of(&point.device) else {
                problems.push(format!("pin point: there is no {}", point.device));
                continue;
            };
            match session.set_pin_point(item, &point.pin, Some(point.edge)) {
                Ok(Some(id)) => {
                    if !point.enabled {
                        session
                            .debugger_mut()
                            .pin_points_mut()
                            .set_enabled(id, false);
                    }
                }
                Ok(None) => {}
                Err(error) => problems.push(format!(
                    "pin point {} of {}: {error}",
                    point.pin, point.device
                )),
            }
        }
        for (device, switches) in &self.switches {
            match peripherals
                .ports_in_mut()
                .iter_mut()
                .find(|window| item_of(device) == Some(window.item()))
            {
                Some(window) => window.set_switches(*switches),
                None => problems.push(format!("switches: there is no {device}")),
            }
        }
        for window in peripherals.keypads_mut() {
            window.unlock_all();
        }
        for (number, labels) in &self.locked {
            let keypad = session.machine().keypads().get(number - 1);
            match (keypad, peripherals.keypads_mut().get_mut(number - 1)) {
                (Some(keypad), Some(window)) => {
                    for label in window.lock_labels(keypad, labels) {
                        problems.push(format!("keypad {number}: there is no key {label}"));
                    }
                }
                _ => problems.push(format!("there is no keypad {number}")),
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_round_trip() {
        let setup = DebugSetup {
            breakpoints: vec![
                SavedBreakpoint {
                    location: "_RESET".to_string(),
                    bank: None,
                    enabled: true,
                },
                SavedBreakpoint {
                    location: "$8524".to_string(),
                    bank: Some(2),
                    enabled: false,
                },
            ],
            watchpoints: vec![SavedWatchpoint {
                start: "$0200".to_string(),
                end: Some("_BUF+15".to_string()),
                kind: WatchKind::Write,
                bank: None,
                enabled: true,
            }],
            pin_points: vec![SavedPinPoint {
                device: "6522 VIA ($8000-$80FF)".to_string(),
                pin: "IRQ".to_string(),
                edge: Edge::Falling,
                enabled: false,
            }],
            switches: vec![("PORT_IN ($8300-$8300)".to_string(), 0x5A)],
            locked: vec![(1, vec!["GO".to_string(), "ST".to_string()])],
        };
        let text = setup.to_text("g3.cfg");
        assert_eq!(
            text,
            "; sbc-emu debug setup, made with g3.cfg\n\
             breakpoint=_RESET\n\
             breakpoint=$8524 bank 2 off\n\
             watchpoint=$0200 to _BUF+15 write\n\
             pin=IRQ falling off @ 6522 VIA ($8000-$80FF)\n\
             switches=$5A @ PORT_IN ($8300-$8300)\n\
             locked=keypad 1: GO ST\n"
        );
        assert_eq!(DebugSetup::parse(&text), (setup, Vec::new()));
    }

    #[test]
    fn mistakes_are_told_by_line() {
        let (setup, problems) = DebugSetup::parse(
            "breakpoint=$8000 bank x\nwatchpoint=$0200 peek\npin=IRQ falling\n\
             switches=5A @ PORT_IN ($8300-$8300)\nlocked=pad 1: GO\nfoo=1\nbreakpoint=$9000\n",
        );
        assert_eq!(
            problems,
            [
                "line 1: `x` is not a bank",
                "line 2: expected `read`, `write` or `access`",
                "line 3: expected `… @ <device>`",
                "line 4: `5A` is not a value such as `$5A`",
                "line 5: `pad 1` is not `keypad <n>`",
                "line 6: unknown kind `foo`"
            ]
        );
        assert_eq!(setup.breakpoints.len(), 1, "the good line is read");
    }

    mod with_a_machine {
        use std::path::{Path, PathBuf};
        use std::time::Duration;

        use sbc_core::config::{FileSource, StartupOptions, power_on};
        use sbc_core::debugger::Location;
        use sbc_core::serial::NoSerialPorts;

        use super::*;

        /// A machine with a VIA, an input port, a keypad and labels.
        struct Files;

        impl FileSource for Files {
            fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
                match path.to_str() {
                    Some("/m/machine.cfg") => Ok(b"CPU 65C02\nCLOCK 1MHz\n\
                        $0000-$7FFF RAM\n$8000-$800F VIA\n$8300-$8300 PORT_IN\n\
                        $F000-$FFFF ROM rom.bin\nLABELS m.lbl\n\
                        KEYPAD 1x2 ROWS $8000 PB0 LOW COLUMNS $8000 PB4-PB5 LOW \
                        KEYS \"1 GO\" EXTRA ST:NMI\n"
                        .to_vec()),
                    Some("/m/rom.bin") => {
                        let mut rom = vec![0xEA; 0x1000];
                        rom[..2].copy_from_slice(&[0x80, 0xFE]);
                        rom[0xFFA..].copy_from_slice(&[0x00, 0xF0, 0x00, 0xF0, 0x00, 0xF0]);
                        Ok(rom)
                    }
                    Some("/m/m.lbl") => Ok(b"al 00F000 .START\nal 000200 .BUF\n".to_vec()),
                    _ => Err(std::io::ErrorKind::NotFound.into()),
                }
            }
        }

        fn machine() -> (Session, Peripherals) {
            let options = StartupOptions {
                config: PathBuf::from("/m/machine.cfg"),
                loads: Vec::new(),
                labels: Vec::new(),
                debug_infos: Vec::new(),
            };
            let setup = power_on(&options, &Files, &NoSerialPorts).unwrap();
            let session = Session::new(setup, Duration::ZERO);
            let peripherals = Peripherals::new(&session);
            (session, peripherals)
        }

        #[test]
        fn a_setup_is_saved_and_set_again_in_another_session() {
            let (mut session, mut peripherals) = machine();
            let label = |name: &str, offset| Location::Label {
                name: name.to_string(),
                offset,
            };
            session.add_breakpoint(label("START", 0), None).unwrap();
            let off = session
                .add_breakpoint(Location::Address(0xF010), None)
                .unwrap();
            session
                .debugger_mut()
                .breakpoints_mut()
                .set_enabled(off, false);
            session
                .add_watchpoint(
                    label("BUF", 0),
                    Some(label("BUF", 15)),
                    WatchKind::Write,
                    None,
                )
                .unwrap();
            let via = session.devices()[0].0;
            session
                .set_pin_point(via, "IRQ", Some(Edge::Falling))
                .unwrap();
            peripherals.ports_in_mut()[0].set_switches(0x5A);
            let keypad = session.machine().keypads()[0].clone();
            assert!(
                peripherals.keypads_mut()[0]
                    .lock_labels(&keypad, &["GO".to_string(), "ST".to_string()])
                    .is_empty()
            );

            let text = DebugSetup::collect(&session, &peripherals).to_text("machine.cfg");
            assert_eq!(
                text,
                "; sbc-emu debug setup, made with machine.cfg\n\
                 breakpoint=START\n\
                 breakpoint=$F010 off\n\
                 watchpoint=BUF to BUF+15 write\n\
                 pin=IRQ falling @ 6522 VIA ($8000-$800F)\n\
                 switches=$5A @ PORT_IN ($8300-$8300)\n\
                 locked=keypad 1: GO ST\n"
            );

            // Another session with points of its own: replaced.
            let (mut other, mut other_windows) = machine();
            other
                .add_breakpoint(Location::Address(0xF020), None)
                .unwrap();
            let (setup, problems) = DebugSetup::parse(&text);
            assert!(problems.is_empty());
            assert_eq!(
                setup.apply(&mut other, &mut other_windows),
                Vec::<String>::new()
            );
            assert_eq!(
                DebugSetup::collect(&other, &other_windows).to_text("machine.cfg"),
                text
            );

            // What does not fit this machine is told.
            let (setup, _) = DebugSetup::parse(
                "breakpoint=NOWHERE\npin=IRQ any @ 6520 PIA ($9000-$9003)\n\
                 switches=$01 @ PORT_IN ($9100-$9100)\nlocked=keypad 1: Q\nlocked=keypad 2: A\n",
            );
            assert_eq!(
                setup.apply(&mut other, &mut other_windows),
                [
                    "breakpoint NOWHERE: unknown label `NOWHERE`",
                    "pin point: there is no 6520 PIA ($9000-$9003)",
                    "switches: there is no PORT_IN ($9100-$9100)",
                    "keypad 1: there is no key Q",
                    "there is no keypad 2"
                ]
            );
            assert!(other.debugger().breakpoints().is_empty(), "replaced");
        }
    }
}
