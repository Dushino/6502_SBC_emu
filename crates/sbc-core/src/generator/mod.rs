//! The pattern generator (specification, section 9.7): drives the inputs
//! of the devices at exact cycles as stimuli files say (the format:
//! `crate::formats::stimuli`, `docs/stimuli.md`), and waits for the
//! program's outputs to imitate a simple peripheral.
//!
//! A file is first bound to the machine: devices, pins and ports are found
//! and the delays turned into cycles, so that a mistake is reported with
//! its line before anything runs. The [`Machine`](crate::machine::Machine)
//! owns the generator and calls [`Generator::run`] before every
//! instruction and after every cycle of the devices it drives or watches,
//! which the machine then advances one cycle at a time. Each running file
//! (the first one and those started by `$stimulate`) is a process with its
//! own place in its file.

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};

use crate::bus::{Bus, ItemId};
use crate::config::FileSource;
use crate::formats::stimuli::{
    AssignOp, StimCommand, StimError, StimValue, WaitFor, parse_stimuli,
};

/// The most files running at once.
pub const MAX_PROCESSES: usize = 16;
/// The most commands a file may carry out without time passing: more is a
/// loop without a delay.
pub const MAX_COMMANDS_AT_ONCE: usize = 100_000;

/// Why a stimuli file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    /// The file, as named for people.
    pub file: String,
    /// The line, counted from 1; `None` for the file as a whole.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}, line {line}: {}", self.file, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}

/// What happened in the generator, for the debugger's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratorEventKind {
    /// `$break`: the program stops.
    Break,
    /// The file cannot go on (e.g. a loop without a delay); it ends.
    Error(String),
    /// The file drove a pin the device drives itself, to the other level
    /// (on real hardware two outputs against each other).
    DrivesOutput {
        /// The device.
        item: ItemId,
        /// The pin, e.g. `PA0`.
        pin: String,
    },
    /// The file tried to drive a column pin of a keypad, which the keypad
    /// drives; the pin was left as it is.
    DrivesKeypad {
        /// The device.
        item: ItemId,
        /// The pin, e.g. `PB4`.
        pin: String,
    },
}

/// An event of the generator with the file and line that caused it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorEvent {
    /// The file, as named for people.
    pub file: String,
    /// The line, counted from 1.
    pub line: usize,
    /// What happened.
    pub kind: GeneratorEventKind,
}

/// A pin or a port of a device, bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Pin n of `Device::pin_names`.
    Pin(usize),
    /// The eight pins of a port, bit 0 first.
    Port([usize; 8]),
}

/// A value of an assignment, bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Number(u32),
    Copy(Target),
}

/// An assignment, bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Assignment {
    item: ItemId,
    target: Target,
    op: AssignOp,
    value: Value,
}

/// A command, bound to the machine.
#[derive(Debug, Clone, PartialEq)]
enum OpKind {
    /// Cycles to wait.
    Delay(u64),
    Assign(Assignment),
    Wait {
        item: ItemId,
        pin: usize,
        until: WaitFor,
    },
    /// `end`: the index of its `$endrep`.
    Repeat {
        count: Option<u32>,
        end: usize,
    },
    /// `start`: the index of its `$repeat`.
    EndRepeat {
        start: usize,
    },
    Break,
    Quit,
    /// A file of the generator.
    Stimulate(usize),
}

/// A command and its line.
#[derive(Debug, Clone, PartialEq)]
struct Op {
    line: usize,
    kind: OpKind,
}

/// A bound stimuli file.
#[derive(Debug, Clone, PartialEq)]
struct Program {
    /// Where it was read from.
    path: PathBuf,
    /// Its name for people (the file name).
    name: String,
    ops: Vec<Op>,
    /// For each line (from 1), the device chosen there.
    devices: Vec<Option<ItemId>>,
}

/// What a process does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProcessState {
    /// It carries out its next command now.
    Ready,
    /// It waits until the cycle.
    Sleeping(u64),
    /// It waits for a pin; `last` is the level seen last.
    Waiting {
        item: ItemId,
        pin: usize,
        until: WaitFor,
        last: bool,
    },
    /// It ended.
    Done,
}

/// A running file.
#[derive(Debug, Clone, PartialEq)]
struct Process {
    file: usize,
    next: usize,
    /// The open repeats: the index of the `$repeat` and the rounds left
    /// (`None`: for ever).
    loops: Vec<(usize, Option<u32>)>,
    state: ProcessState,
}

/// A running file as the user interface shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessView {
    /// The file, as named for people.
    pub file: String,
    /// The line of the next command (or of the command it waits at).
    pub line: Option<usize>,
    /// What it does, e.g. `waiting until cycle 1234` or `waiting for CA2
    /// fall`.
    pub doing: String,
    /// It runs the first file (the one started).
    pub first: bool,
}

/// The pattern generator: bound files and the running ones.
#[derive(Debug, Clone, PartialEq)]
pub struct Generator {
    files: Vec<Program>,
    processes: Vec<Process>,
    /// The devices the files drive or watch.
    items: Vec<ItemId>,
    /// Pins driven since the start, per device.
    driven: Vec<(ItemId, u64)>,
    events: Vec<GeneratorEvent>,
    /// The earliest cycle a sleeping process wakes up.
    wake: u64,
    /// A process waits for a pin.
    watching: bool,
}

/// The device with pins whose range contains `address`.
fn device_at(bus: &Bus, address: u16) -> Option<ItemId> {
    bus.devices()
        .find(|entry| entry.range.contains(address) && !entry.device.pin_names().is_empty())
        .map(|entry| entry.item)
}

/// The device for people, e.g. `6522 VIA ($8000-$80FF)`.
fn device_name(bus: &Bus, item: ItemId) -> String {
    bus.devices()
        .find(|entry| entry.item == item)
        .map_or_else(String::new, |entry| {
            format!("{} ({})", entry.device.name(), entry.range)
        })
}

/// The pin or port `name` (upper case) of the device added as `item`.
fn find_target(bus: &Bus, item: ItemId, name: &str) -> Option<Target> {
    let pins = bus.device(item)?.pin_names();
    let index = |name: &str| pins.iter().position(|pin| pin.eq_ignore_ascii_case(name));
    if let Some(pin) = index(name) {
        return Some(Target::Pin(pin));
    }
    let mut port = [0; 8];
    for (bit, slot) in port.iter_mut().enumerate() {
        *slot = index(&format!("{name}{bit}"))?;
    }
    Some(Target::Port(port))
}

/// The mask of the pins of `target`.
fn target_mask(target: Target) -> u64 {
    match target {
        Target::Pin(pin) => 1 << pin,
        Target::Port(pins) => pins.iter().fold(0, |mask, pin| mask | 1 << pin),
    }
}

/// A file bound: its commands, and the device chosen at each line.
type Bound = (Vec<Op>, Vec<Option<ItemId>>);

/// Binds one file to the machine: the devices of its lines, its pins and
/// ports, its delays in cycles, its repeats paired, its `$stimulate` files
/// numbered by `other_file`.
fn bind(
    text: &str,
    bus: &Bus,
    clock_hz: u64,
    mut other_file: impl FnMut(&str) -> usize,
) -> Result<Bound, Vec<StimError>> {
    let stimuli = parse_stimuli(text)?;
    let mut errors = Vec::new();
    let mut ops: Vec<Op> = Vec::new();
    let mut devices = Vec::new();
    let mut repeats = Vec::new();
    let with_pins: Vec<ItemId> = bus
        .devices()
        .filter(|entry| !entry.device.pin_names().is_empty())
        .map(|entry| entry.item)
        .collect();
    let mut device = (with_pins.len() == 1).then(|| with_pins[0]);
    for (index, line) in stimuli.lines.iter().enumerate() {
        let number = index + 1;
        let mut error = |message: String| {
            errors.push(StimError {
                line: number,
                message,
            })
        };
        if let Some(StimCommand::Device(address)) = &line.command {
            match device_at(bus, *address) {
                Some(found) => device = Some(found),
                None => error(format!("no device with pins at ${address:04X}")),
            }
        }
        devices.push(device);
        let Some(command) = &line.command else {
            continue;
        };
        let need_device = || {
            device.ok_or_else(|| {
                "no device chosen: write `$device <address>` above, e.g. `$device $8000`"
                    .to_string()
            })
        };
        let target_of = |item: ItemId, name: &str| {
            find_target(bus, item, name)
                .ok_or_else(|| format!("{} has no pin or port `{name}`", device_name(bus, item)))
        };
        let kind = match command {
            StimCommand::Device(_) => continue,
            StimCommand::Delay(delay) => Ok(OpKind::Delay(delay.cycles(clock_hz))),
            StimCommand::Assign { target, op, value } => (|| {
                let item = need_device()?;
                let bound = target_of(item, target)?;
                let inputs = bus.device(item).map_or(0, |device| device.input_pins());
                if target_mask(bound) & !inputs != 0 {
                    return Err(format!(
                        "`{target}` of {} cannot be driven: the device drives it itself",
                        device_name(bus, item)
                    ));
                }
                let value = match value {
                    StimValue::Number(number) => {
                        match bound {
                            Target::Pin(_) if *number > 1 => {
                                return Err(format!("`{target}` is a pin: 0 or 1"));
                            }
                            Target::Port(_) if *number > 0xFF => {
                                return Err(format!("`{target}` is a port of 8 pins: at most $FF"));
                            }
                            _ => {}
                        }
                        Value::Number(*number)
                    }
                    StimValue::Copy(source) => {
                        let source_bound = target_of(item, source)?;
                        if matches!(bound, Target::Pin(_)) != matches!(source_bound, Target::Pin(_))
                        {
                            return Err(format!(
                                "`{target}` and `{source}` are not both pins or both ports"
                            ));
                        }
                        Value::Copy(source_bound)
                    }
                };
                Ok(OpKind::Assign(Assignment {
                    item,
                    target: bound,
                    op: *op,
                    value,
                }))
            })(),
            StimCommand::Wait { pin, until } => (|| {
                let item = need_device()?;
                match target_of(item, pin)? {
                    Target::Pin(pin) => Ok(OpKind::Wait {
                        item,
                        pin,
                        until: *until,
                    }),
                    Target::Port(_) => Err(format!("`$wait` waits for a pin, `{pin}` is a port")),
                }
            })(),
            StimCommand::Repeat(count) => {
                repeats.push(ops.len());
                Ok(OpKind::Repeat {
                    count: *count,
                    end: 0,
                })
            }
            StimCommand::EndRepeat => {
                // Paired by parse_stimuli.
                let start = repeats.pop().unwrap_or_default();
                let end = ops.len();
                if let Some(Op {
                    kind: OpKind::Repeat { end: slot, .. },
                    ..
                }) = ops.get_mut(start)
                {
                    *slot = end;
                }
                Ok(OpKind::EndRepeat { start })
            }
            StimCommand::Break => Ok(OpKind::Break),
            StimCommand::Quit => Ok(OpKind::Quit),
            StimCommand::Stimulate(file) => Ok(OpKind::Stimulate(other_file(file))),
        };
        match kind {
            Ok(kind) => ops.push(Op { line: number, kind }),
            Err(message) => error(message),
        }
    }
    if errors.is_empty() {
        Ok((ops, devices))
    } else {
        Err(errors)
    }
}

/// The name of `path` for people: its file name.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Generator {
    /// Reads the stimuli file `path` and the files it starts with
    /// `$stimulate` (named relative to the directory of `path`, as in
    /// Microchip Studio), and binds them to the machine of `bus`; delays in
    /// time count at `clock_hz`. All errors are given, by file and line.
    pub fn load(
        path: &Path,
        files: &dyn FileSource,
        bus: &Bus,
        clock_hz: u64,
    ) -> Result<Self, Vec<LoadError>> {
        let read = |path: &Path| -> Result<String, LoadError> {
            let bytes = files.read(path).map_err(|error| LoadError {
                file: path.display().to_string(),
                line: None,
                message: error.to_string(),
            })?;
            String::from_utf8(bytes).map_err(|_| LoadError {
                file: path.display().to_string(),
                line: None,
                message: "not a text file".to_string(),
            })
        };
        let text = read(path).map_err(|error| vec![error])?;
        Self::from_text(path, &text, &read, bus, clock_hz)
    }

    /// [`Generator::load`] with the text of the first file given (e.g. from
    /// the table of the generator's window); `read` reads the others.
    pub fn from_text(
        path: &Path,
        text: &str,
        read: &dyn Fn(&Path) -> Result<String, LoadError>,
        bus: &Bus,
        clock_hz: u64,
    ) -> Result<Self, Vec<LoadError>> {
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut paths = vec![path.to_path_buf()];
        let mut texts = vec![Some(text.to_string())];
        let mut files = Vec::new();
        let mut errors = Vec::new();
        let mut index = 0;
        while index < paths.len() {
            let path = paths[index].clone();
            let name = file_name(&path);
            let text = match texts[index].take() {
                Some(text) => Ok(text),
                None => read(&path),
            };
            let program = match text {
                Err(error) => {
                    errors.push(error);
                    Program {
                        path,
                        name,
                        ops: Vec::new(),
                        devices: Vec::new(),
                    }
                }
                Ok(text) => {
                    let mut other_file = |file: &str| {
                        let other = dir.join(file);
                        match paths.iter().position(|known| *known == other) {
                            Some(position) => position,
                            None => {
                                paths.push(other);
                                texts.push(None);
                                paths.len() - 1
                            }
                        }
                    };
                    match bind(&text, bus, clock_hz, &mut other_file) {
                        Ok((ops, devices)) => Program {
                            path,
                            name,
                            ops,
                            devices,
                        },
                        Err(found) => {
                            errors.extend(found.into_iter().map(|error| LoadError {
                                file: name.clone(),
                                line: Some(error.line),
                                message: error.message,
                            }));
                            Program {
                                path,
                                name,
                                ops: Vec::new(),
                                devices: Vec::new(),
                            }
                        }
                    }
                }
            };
            files.push(program);
            index += 1;
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut items: Vec<ItemId> = Vec::new();
        for op in files.iter().flat_map(|file| &file.ops) {
            if let OpKind::Assign(Assignment { item, .. }) | OpKind::Wait { item, .. } = op.kind
                && !items.contains(&item)
            {
                items.push(item);
            }
        }
        Ok(Self {
            files,
            processes: Vec::new(),
            items,
            driven: Vec::new(),
            events: Vec::new(),
            wake: u64::MAX,
            watching: false,
        })
    }

    /// The path of the first file.
    pub fn path(&self) -> &Path {
        &self.files[0].path
    }

    /// The devices the files drive or watch: the machine advances them one
    /// cycle at a time while the generator runs.
    pub fn items(&self) -> &[ItemId] {
        &self.items
    }

    /// The device chosen at `line` (from 1) of the first file, if any.
    pub fn device_at_line(&self, line: usize) -> Option<ItemId> {
        self.files[0]
            .devices
            .get(line.checked_sub(1)?)
            .copied()
            .flatten()
    }

    /// Starts the first file at cycle `cycle` (again from its beginning if
    /// it runs already); the files it started end.
    pub fn start(&mut self, cycle: u64) {
        self.processes = vec![Process {
            file: 0,
            next: 0,
            loops: Vec::new(),
            state: ProcessState::Ready,
        }];
        self.driven.clear();
        self.wake = cycle;
        self.watching = false;
    }

    /// Stops all files.
    pub fn stop(&mut self) {
        self.processes.clear();
        self.watching = false;
        self.wake = u64::MAX;
    }

    /// Whether a file runs.
    pub fn is_running(&self) -> bool {
        !self.processes.is_empty()
    }

    /// The pins driven since the start, per device (bit n: pin n).
    pub fn driven(&self) -> &[(ItemId, u64)] {
        &self.driven
    }

    /// The running files, the first one first; `bus` names the pins.
    pub fn processes(&self, bus: &Bus) -> Vec<ProcessView> {
        self.processes
            .iter()
            .map(|process| {
                let file = &self.files[process.file];
                let line = file.ops.get(process.next).map(|op| op.line);
                let doing = match process.state {
                    ProcessState::Ready => "running".to_string(),
                    ProcessState::Sleeping(until) => format!("waiting until cycle {until}"),
                    ProcessState::Waiting {
                        item, pin, until, ..
                    } => {
                        let name = bus
                            .device(item)
                            .and_then(|device| device.pin_names().get(pin))
                            .copied()
                            .unwrap_or("?");
                        format!("waiting for {name} {}", until.name())
                    }
                    ProcessState::Done => "ended".to_string(),
                };
                // While waiting, the line is that of the wait.
                let line = match process.state {
                    ProcessState::Waiting { .. } => process
                        .next
                        .checked_sub(1)
                        .and_then(|index| file.ops.get(index))
                        .map(|op| op.line),
                    _ => line,
                };
                ProcessView {
                    file: file.name.clone(),
                    line,
                    doing,
                    first: process.file == 0,
                }
            })
            .collect()
    }

    /// Returns and clears the events since the last call.
    pub fn take_events(&mut self) -> Vec<GeneratorEvent> {
        std::mem::take(&mut self.events)
    }

    /// The machine is at cycle `cycle`: the files that wait for a pin look
    /// at it, and the files whose time has come carry out their commands
    /// (which drive the pins of `bus` at this cycle). Nothing happens while
    /// no file runs or none is due. `owned`: pins that others drive (the
    /// columns of keypads), per device; driving one gives an event.
    pub fn run(&mut self, cycle: u64, bus: &mut Bus, owned: &[(ItemId, u64)]) {
        if self.processes.is_empty() || (cycle < self.wake && !self.watching) {
            return;
        }
        let mut index = 0;
        while index < self.processes.len() {
            self.advance(index, cycle, bus, owned);
            index += 1;
        }
        self.processes
            .retain(|process| process.state != ProcessState::Done);
        self.wake = self
            .processes
            .iter()
            .filter_map(|process| match process.state {
                ProcessState::Sleeping(until) => Some(until),
                ProcessState::Ready => Some(cycle),
                _ => None,
            })
            .min()
            .unwrap_or(u64::MAX);
        self.watching = self
            .processes
            .iter()
            .any(|process| matches!(process.state, ProcessState::Waiting { .. }));
    }

    /// Lets process `index` look at its pin or wake up, and carry out its
    /// commands until it waits again.
    fn advance(&mut self, index: usize, cycle: u64, bus: &mut Bus, owned: &[(ItemId, u64)]) {
        let process = &mut self.processes[index];
        match process.state {
            ProcessState::Sleeping(until) if until <= cycle => process.state = ProcessState::Ready,
            ProcessState::Waiting {
                item,
                pin,
                until,
                last,
            } => {
                let level = pin_level(bus, item, pin);
                if satisfied(until, last, level) {
                    process.state = ProcessState::Ready;
                } else {
                    process.state = ProcessState::Waiting {
                        item,
                        pin,
                        until,
                        last: level,
                    };
                }
            }
            _ => {}
        }
        if self.processes[index].state != ProcessState::Ready {
            return;
        }
        for _ in 0..MAX_COMMANDS_AT_ONCE {
            let process = &self.processes[index];
            let program = &self.files[process.file];
            let Some(op) = program.ops.get(process.next).cloned() else {
                self.processes[index].state = ProcessState::Done;
                return;
            };
            self.processes[index].next += 1;
            match op.kind {
                OpKind::Delay(0) => {}
                OpKind::Delay(cycles) => {
                    self.processes[index].state = ProcessState::Sleeping(cycle + cycles);
                    return;
                }
                OpKind::Assign(assignment) => self.assign(index, op.line, bus, assignment, owned),
                OpKind::Wait { item, pin, until } => {
                    let level = pin_level(bus, item, pin);
                    let now = match until {
                        WaitFor::High => level,
                        WaitFor::Low => !level,
                        _ => false,
                    };
                    if !now {
                        self.processes[index].state = ProcessState::Waiting {
                            item,
                            pin,
                            until,
                            last: level,
                        };
                        return;
                    }
                }
                OpKind::Repeat {
                    count: Some(0),
                    end,
                } => self.processes[index].next = end + 1,
                OpKind::Repeat { count, .. } => {
                    let start = self.processes[index].next - 1;
                    self.processes[index].loops.push((start, count));
                }
                OpKind::EndRepeat { start } => {
                    let process = &mut self.processes[index];
                    match process.loops.last_mut() {
                        Some((_, None)) => process.next = start + 1,
                        Some((_, Some(left))) if *left > 1 => {
                            *left -= 1;
                            process.next = start + 1;
                        }
                        _ => {
                            process.loops.pop();
                        }
                    }
                }
                OpKind::Break => self.event(index, op.line, GeneratorEventKind::Break),
                OpKind::Quit => {
                    self.processes[index].state = ProcessState::Done;
                    return;
                }
                OpKind::Stimulate(file) => {
                    if self.processes.len() >= MAX_PROCESSES {
                        self.event(
                            index,
                            op.line,
                            GeneratorEventKind::Error(format!(
                                "`$stimulate`: already {MAX_PROCESSES} files running"
                            )),
                        );
                    } else {
                        self.processes.push(Process {
                            file,
                            next: 0,
                            loops: Vec::new(),
                            state: ProcessState::Ready,
                        });
                    }
                }
            }
        }
        let line = self.files[self.processes[index].file]
            .ops
            .get(self.processes[index].next.saturating_sub(1))
            .map_or(0, |op| op.line);
        self.event(
            index,
            line,
            GeneratorEventKind::Error(format!(
                "more than {MAX_COMMANDS_AT_ONCE} commands without time passing (a `$repeat` without a delay?); the file ends"
            )),
        );
        self.processes[index].state = ProcessState::Done;
    }

    /// Carries out an assignment of process `index` at `line`.
    fn assign(
        &mut self,
        index: usize,
        line: usize,
        bus: &mut Bus,
        assignment: Assignment,
        owned: &[(ItemId, u64)],
    ) {
        let Assignment {
            item,
            target,
            op,
            value,
        } = assignment;
        let levels = bus.device(item).map_or(0, |device| device.pin_levels());
        let read = |target: Target| match target {
            Target::Pin(pin) => u32::from(levels & 1 << pin != 0),
            Target::Port(pins) => pins
                .iter()
                .enumerate()
                .filter(|(_, pin)| levels & 1 << **pin != 0)
                .fold(0, |value, (bit, _)| value | 1 << bit),
        };
        let operand = match value {
            Value::Number(number) => number,
            Value::Copy(source) => read(source),
        };
        let new = op.apply(read(target), operand);
        let pins: Vec<(usize, bool)> = match target {
            Target::Pin(pin) => vec![(pin, new & 1 != 0)],
            Target::Port(pins) => pins
                .iter()
                .enumerate()
                .map(|(bit, pin)| (*pin, new & 1 << bit != 0))
                .collect(),
        };
        let Some(device) = bus.device_mut(item) else {
            return;
        };
        let outputs = device.output_pins();
        let keypad = owned
            .iter()
            .filter(|(owner, _)| *owner == item)
            .fold(0, |mask, (_, pins)| mask | pins);
        let mut conflicts = Vec::new();
        let mut keypad_pins = Vec::new();
        for (pin, high) in pins {
            if keypad & 1 << pin != 0 {
                // The keypad drives it: left as it is.
                keypad_pins.push(device.pin_names()[pin].to_string());
                continue;
            }
            if outputs & 1 << pin != 0 && (levels & 1 << pin != 0) != high {
                conflicts.push(device.pin_names()[pin].to_string());
            }
            device.drive_pin(pin, high);
        }
        let mask = target_mask(target);
        match self.driven.iter_mut().find(|(driven, _)| *driven == item) {
            Some((_, driven)) => *driven |= mask,
            None => self.driven.push((item, mask)),
        }
        for pin in conflicts {
            self.event(index, line, GeneratorEventKind::DrivesOutput { item, pin });
        }
        for pin in keypad_pins {
            self.event(index, line, GeneratorEventKind::DrivesKeypad { item, pin });
        }
    }

    /// Records an event of process `index` at `line`.
    fn event(&mut self, index: usize, line: usize, kind: GeneratorEventKind) {
        let file = self.files[self.processes[index].file].name.clone();
        self.events.push(GeneratorEvent { file, line, kind });
    }
}

/// The level of pin `pin` of the device added as `item`.
fn pin_level(bus: &Bus, item: ItemId, pin: usize) -> bool {
    bus.device(item)
        .is_some_and(|device| device.pin_levels() & 1 << pin != 0)
}

/// Whether a wait for `until` ends when the pin, `last` before, is at
/// `level`.
fn satisfied(until: WaitFor, last: bool, level: bool) -> bool {
    match until {
        WaitFor::Rise => !last && level,
        WaitFor::Fall => last && !level,
        WaitFor::Change => last != level,
        WaitFor::High => level,
        WaitFor::Low => !level,
    }
}
