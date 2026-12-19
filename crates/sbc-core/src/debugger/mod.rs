//! The debugger core (specification, section 9): execution control,
//! breakpoints, watchpoints and pin points, automatic stops and warnings
//! with the messages list, the trace, the stopwatch, the logic analyser,
//! the disassembler and addresses entered by the user.
//!
//! The [`Debugger`] runs a [`Machine`] for the user interface: it carries
//! out a [`Command`] (run, step into, step over, step out, run to cursor)
//! in slices of cycles given by the caller, e.g. once per frame as much as
//! the real-time pacer allows. It stops at breakpoints, watchpoints and the
//! events set to stop, writes messages and keeps the trace.
//!
//! # Stack frames and processes
//!
//! Step over and step out must recognise when the code returns to the
//! level where the command started. They identify a level by the stack
//! pointer and, when the stack page `$0100-$01FF` lies in the `MBANK`
//! window, by the selected bank: then every bank has its own stack (one
//! process per bank on the reference machine), and the same code running
//! in another bank is not mistaken for the code being stepped.

pub mod analyzer;
pub mod breakpoints;
pub mod disasm;
pub mod events;
pub mod location;
pub mod pins;
pub mod stopwatch;
pub mod trace;
pub mod watchpoints;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

pub use analyzer::{Analyzer, Capture};
pub use breakpoints::{Breakpoint, BreakpointId, Breakpoints, PointError};
pub use disasm::{Instruction, disassemble, disassemble_around, disassemble_from};
pub use events::{Detail, Event, EventSetting, EventSettings, Message, Messages};
pub use location::{Location, Resolve, parse_location};
pub use pins::{Edge, PinPoint, PinPointError, PinPointId, PinPoints};
pub use stopwatch::Stopwatch;
pub use trace::{Trace, TraceEntry, TraceKind};
pub use watchpoints::{WatchKind, Watchpoint, WatchpointId, Watchpoints};

use crate::bus::{Access, AccessKind, Bus, BusEvent, BusEventKind, DeviceWarningKind, ItemId};
use crate::cpu::{Halt, Mnemonic, NextStep, Step};

use crate::generator::{GeneratorEvent, GeneratorEventKind};
use crate::machine::{EventKind, Machine, PinEdge};

/// What the user asks the debugger to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Run until a breakpoint or a pause.
    Run,
    /// Execute one instruction, or enter an interrupt handler when an
    /// interrupt comes first. While the CPU waits (`WAI`), wait until it
    /// continues.
    StepInto,
    /// Like step into, but a `JSR` or `BRK` is executed as a whole, up to
    /// the return to the next instruction; interrupts that come meanwhile
    /// are executed as a whole too.
    StepOver,
    /// Run until the current subroutine or interrupt handler returns
    /// (`RTS` or `RTI`); calls and interrupts made meanwhile are executed
    /// as a whole.
    StepOut,
    /// Run until the PC reaches the start of a source line (of the debug
    /// files, see [`Debugger::set_line_starts`]): one line of the source,
    /// into calls and interrupts. Code without source lines is run through,
    /// unless the starts include it ([`crate::config::line_stops`]: then it
    /// is stepped by instructions).
    StepLine,
    /// Like [`Command::StepLine`], but calls (`JSR`, `BRK`, the jumps of
    /// [`Debugger::set_jump_calls`]) and interrupts made meanwhile are
    /// executed as a whole.
    StepOverLine,
    /// Run until the instruction at `address` is about to be executed (in
    /// the `MBANK` window: while `bank` is selected, if given).
    RunTo {
        /// The address, e.g. selected in the disassembly.
        address: u16,
        /// Limits the stop to one bank, as for breakpoints.
        bank: Option<u8>,
    },
}

/// Why the debugger stopped running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The step command or run to cursor reached its goal.
    Done,
    /// The program reached an enabled breakpoint; the instruction there is
    /// not executed yet.
    Breakpoint {
        /// The breakpoint.
        id: BreakpointId,
        /// Its address.
        address: u16,
    },
    /// The CPU met an undocumented or reserved opcode; nothing was
    /// executed.
    InvalidOpcode {
        /// Address of the opcode.
        address: u16,
        /// The opcode.
        opcode: u8,
    },
    /// A step command or run to cursor cannot complete: the CPU is stopped
    /// by `STP` until reset.
    CpuStopped,
    /// An instruction made an access a watchpoint waits for; the
    /// instruction is executed.
    Watchpoint {
        /// The watchpoint.
        id: WatchpointId,
        /// The access.
        access: Access,
    },
    /// An event set to stop happened (its message is the newest one); the
    /// instruction is executed.
    Event(Event),
    /// A watched pin changed: during the instruction (or interrupt) just
    /// executed, or from outside before the next one.
    Pin {
        /// The pin point.
        id: PinPointId,
        /// The change.
        edge: PinEdge,
    },
    /// The logic analyser's capture is complete and its trigger stops the
    /// program: after the instruction during which the time after the
    /// trigger passed (or the buffer filled up), or before the next one
    /// for a change from outside.
    Capture(Capture),
}

/// Result of [`Debugger::run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReport {
    /// Cycles run; may exceed the budget by less than one instruction.
    pub cycles: u64,
    /// Set when the debugger stopped (it is paused then).
    pub stop: Option<Stop>,
}

/// The level of the stack: the stack pointer and, if the stack is banked,
/// the selected bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Frame {
    stack: Option<u8>,
    s: u8,
}

/// The bank whose stack the CPU uses: the selected bank if the stack page
/// lies in the `MBANK` window, otherwise `None` (one stack for all).
fn stack_bank(bus: &Bus) -> Option<u8> {
    match bus.bank_window() {
        Some(window) if window.start() <= 0x01FF && window.end() >= 0x0100 => bus.selected_bank(),
        _ => None,
    }
}

fn current_frame(machine: &Machine) -> Frame {
    Frame {
        stack: stack_bank(machine.bus()),
        s: machine.cpu().registers().s,
    }
}

/// What a running command waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Goal {
    /// Nothing: run until stopped.
    None,
    /// The first instruction or interrupt.
    AnyStep,
    /// The instruction at `address`, started at the level `frame`.
    Instruction { address: u16, frame: Frame },
    /// The return to `address` at the level `frame` (after `JSR`, `BRK`).
    Return { address: u16, frame: Frame },
    /// An `RTS` or `RTI` at the level `stack` that is not matched by a call
    /// or interrupt seen meanwhile; `depth` counts the calls and interrupts
    /// still open, per stack.
    Exit {
        stack: Option<u8>,
        depth: HashMap<Option<u8>, i64>,
    },
    /// The instruction at `address` is about to be executed.
    Address { address: u16, bank: Option<u8> },
    /// The start of a source line, after at least one step; with `over`,
    /// calls and interrupts are executed as a whole: `returning` is the
    /// return waited for (its address and level).
    Line {
        over: bool,
        returning: Option<(u16, Frame)>,
    },
}

/// The addresses where source lines start (one bit per address).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineStarts(Vec<u64>);

impl Default for LineStarts {
    fn default() -> Self {
        Self(vec![0; 0x1_0000 / 64])
    }
}

impl LineStarts {
    /// The starts `addresses`.
    pub fn new(addresses: impl IntoIterator<Item = u16>) -> Self {
        let mut starts = Self::default();
        for address in addresses {
            starts.insert(address);
        }
        starts
    }

    /// Adds a start at `address`.
    pub fn insert(&mut self, address: u16) {
        self.0[usize::from(address) / 64] |= 1 << (address % 64);
    }

    /// Whether a source line starts at `address`.
    pub fn contains(&self, address: u16) -> bool {
        self.0[usize::from(address) / 64] & 1 << (address % 64) != 0
    }
}

/// A command being carried out.
#[derive(Debug, Clone)]
struct Running {
    command: Command,
    goal: Goal,
    /// The instruction the command started at and its level. Until that
    /// instruction is executed, a breakpoint or the run to cursor target
    /// there does not stop the command, even when an interrupt comes first
    /// and returns to it.
    resume: Option<(u16, Frame)>,
}

/// Breakpoints, watchpoints and pin points lost by a power cycle (a label
/// or a device pin is gone).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lost {
    /// Breakpoints without an address now.
    pub breakpoints: Vec<BreakpointId>,
    /// Watchpoints without a range now.
    pub watchpoints: Vec<WatchpointId>,
    /// Pin points without their pin now.
    pub pins: Vec<PinPointId>,
}

/// The debugger: execution control, breakpoints, watchpoints, events and
/// messages, trace and stopwatch.
#[derive(Debug, Clone, Default)]
pub struct Debugger {
    breakpoints: Breakpoints,
    watchpoints: Watchpoints,
    pin_points: PinPoints,
    /// The next run takes the pin levels as they are (the program starts
    /// again: changes made while it was paused do not stop it).
    pins_sync: bool,
    analyzer: Analyzer,
    settings: EventSettings,
    messages: Messages,
    trace: Trace,
    stopwatch: Stopwatch,
    running: Option<Running>,
    /// Where source lines start, for stepping by lines.
    line_starts: LineStarts,
    /// The calls made as jumps (the address of the instruction, the start
    /// of the subroutine), sorted.
    jump_calls: Vec<(u16, u16)>,
}

impl Debugger {
    /// Sets where the source lines of the program start (the first address
    /// of each place of the code of each line), for [`Command::StepLine`]
    /// and [`Command::StepOverLine`].
    pub fn set_line_starts(&mut self, starts: LineStarts) {
        self.line_starts = starts;
    }

    /// Sets the calls made as jumps, for [`Command::StepOverLine`]: the
    /// address of each instruction and the start of the subroutine it jumps
    /// to (a compiler makes `JMP sub` of `JSR sub`, `RTS`). Such a
    /// subroutine returns for the one that jumped to it.
    pub fn set_jump_calls(&mut self, mut calls: Vec<(u16, u16)>) {
        calls.sort_unstable();
        self.jump_calls = calls;
    }

    /// A paused debugger without breakpoints and watchpoints, with the
    /// default event settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// The breakpoints.
    pub fn breakpoints(&self) -> &Breakpoints {
        &self.breakpoints
    }

    /// The breakpoints, for adding and changing them.
    pub fn breakpoints_mut(&mut self) -> &mut Breakpoints {
        &mut self.breakpoints
    }

    /// The pin points.
    pub fn pin_points(&self) -> &PinPoints {
        &self.pin_points
    }

    /// The pin points, for adding and changing them.
    pub fn pin_points_mut(&mut self) -> &mut PinPoints {
        &mut self.pin_points
    }

    /// The logic analyser.
    pub fn analyzer(&self) -> &Analyzer {
        &self.analyzer
    }

    /// The logic analyser, for its channels and trigger.
    pub fn analyzer_mut(&mut self) -> &mut Analyzer {
        &mut self.analyzer
    }

    /// The watchpoints.
    pub fn watchpoints(&self) -> &Watchpoints {
        &self.watchpoints
    }

    /// The watchpoints, for adding and changing them.
    pub fn watchpoints_mut(&mut self) -> &mut Watchpoints {
        &mut self.watchpoints
    }

    /// What every event does.
    pub fn settings(&self) -> &EventSettings {
        &self.settings
    }

    /// What every event does, for changing it.
    pub fn settings_mut(&mut self) -> &mut EventSettings {
        &mut self.settings
    }

    /// The messages list.
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// The messages list, e.g. for clearing it.
    pub fn messages_mut(&mut self) -> &mut Messages {
        &mut self.messages
    }

    /// The trace of the last steps.
    pub fn trace(&self) -> &Trace {
        &self.trace
    }

    /// The trace, e.g. for changing its length.
    pub fn trace_mut(&mut self) -> &mut Trace {
        &mut self.trace
    }

    /// The stopwatch.
    pub fn stopwatch(&self) -> &Stopwatch {
        &self.stopwatch
    }

    /// The stopwatch, for resetting it.
    pub fn stopwatch_mut(&mut self) -> &mut Stopwatch {
        &mut self.stopwatch
    }

    /// After a power cycle (a new machine and new labels): pauses, finds
    /// the addresses of breakpoints and watchpoints set at labels again and
    /// the pins of the pin points and of the logic analyser, empties the
    /// trace, starts the stopwatch at cycle 0 and a new recording of the
    /// analyser. Messages, settings and all points stay. Returns the points
    /// whose label or pin is gone.
    pub fn power_cycled(&mut self, labels: &dyn Resolve, machine: &Machine) -> Lost {
        let bus = machine.bus();
        self.running = None;
        self.trace.clear();
        self.stopwatch.reset(0);
        self.analyzer.power_cycled(machine);
        Lost {
            breakpoints: self.breakpoints.resolve(labels),
            watchpoints: self.watchpoints.resolve(labels),
            pins: self.pin_points.resolve(bus),
        }
    }

    /// Turns the machine's pending events (e.g. after a reset or a change
    /// by the user) into messages, without stopping, and lets the logic
    /// analyser record the pins changed from outside (a window, the RES
    /// line). [`Debugger::run`] does this itself; while paused, the caller
    /// should do it regularly (e.g. every frame).
    pub fn collect_events(&mut self, machine: &mut Machine) {
        self.report_machine_events(machine);
        self.analyzer.poll(machine);
        self.analyzer.advance(machine.cycles());
        if self.running.is_none() {
            // A capture completed while paused stops nothing.
            self.analyzer.take_capture();
        }
    }

    /// The command being carried out; `None` while paused.
    pub fn command(&self) -> Option<Command> {
        self.running.as_ref().map(|running| running.command)
    }

    /// Whether a command is being carried out.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a command in the current state of `machine`; replaces a
    /// command still running.
    pub fn start(&mut self, command: Command, machine: &Machine) {
        let pc = machine.cpu().registers().pc;
        let frame = current_frame(machine);
        let goal = match command {
            Command::Run => Goal::None,
            Command::StepInto => Goal::AnyStep,
            Command::StepOver => {
                let opcode = machine.bus().peek(pc);
                let mnemonic =
                    machine.cpu().kind().opcodes()[usize::from(opcode)].map(|op| op.mnemonic);
                match mnemonic {
                    Some(Mnemonic::Jsr) => Goal::Return {
                        address: pc.wrapping_add(3),
                        frame,
                    },
                    Some(Mnemonic::Brk) => Goal::Return {
                        address: pc.wrapping_add(2),
                        frame,
                    },
                    _ => Goal::Instruction { address: pc, frame },
                }
            }
            Command::StepOut => Goal::Exit {
                stack: frame.stack,
                depth: HashMap::new(),
            },
            Command::RunTo { address, bank } => Goal::Address { address, bank },
            Command::StepLine => Goal::Line {
                over: false,
                returning: None,
            },
            Command::StepOverLine => Goal::Line {
                over: true,
                returning: None,
            },
        };
        self.pins_sync = true;
        self.running = Some(Running {
            command,
            goal,
            resume: Some((pc, frame)),
        });
    }

    /// Pauses: the command being carried out is abandoned.
    pub fn pause(&mut self) {
        self.running = None;
    }

    /// Carries out the current command for at least `budget` cycles, or
    /// until it stops. Does nothing while paused, except turning pending
    /// events into messages.
    pub fn run(&mut self, machine: &mut Machine, budget: u64) -> RunReport {
        self.collect_events(machine);
        let start = machine.cycles();
        let Some(mut running) = self.running.take() else {
            return RunReport {
                cycles: 0,
                stop: None,
            };
        };
        machine
            .bus_mut()
            .set_access_log(self.watchpoints.any_active() || self.analyzer.wants_accesses());
        let mut watches = self.pin_points.watches();
        for (item, mask) in self.analyzer.watches() {
            match watches.iter_mut().find(|(watched, _)| *watched == item) {
                Some((_, watched)) => *watched |= mask,
                None => watches.push((item, mask)),
            }
        }
        machine.set_pin_watches(&watches);
        if std::mem::take(&mut self.pins_sync) {
            machine.sync_pins();
        } else {
            machine.poll_pins();
        }
        // A pin changed from outside (e.g. in a window): stop before the
        // next instruction.
        let pc = machine.cpu().registers().pc;
        let mut stop = self
            .pin_changes(machine, None, pc)
            .or_else(|| self.capture_stop(machine.cycles()));
        while stop.is_none() && machine.cycles() - start < budget {
            stop = self.step(&mut running, machine);
            if stop.is_some() {
                break;
            }
        }
        machine.bus_mut().set_access_log(false);
        self.analyzer.advance(machine.cycles());
        if stop.is_none() {
            self.running = Some(running);
        }
        RunReport {
            cycles: machine.cycles() - start,
            stop,
        }
    }

    /// One step of the running command, with everything around it.
    fn step(&mut self, running: &mut Running, machine: &mut Machine) -> Option<Stop> {
        let next = machine.next_step();
        if let Some(stop) = check_before(running, next, &self.breakpoints, machine) {
            return Some(stop);
        }
        let frame = current_frame(machine);
        let cycle = machine.cycles();
        let registers = machine.cpu().registers();
        let bank = machine.bus().selected_bank();
        // The bytes before the instruction can change them.
        let bus = machine.bus();
        let bytes = [0, 1, 2].map(|offset| bus.peek(registers.pc.wrapping_add(offset)));
        let step = machine.step();

        // The trace.
        let kind = match step {
            Step::Instruction { .. } => Some(TraceKind::Instruction { bytes }),
            Step::Interrupt { kind, .. } => Some(TraceKind::Interrupt(kind)),
            Step::InvalidOpcode { .. } | Step::Halted { .. } => None,
        };
        if let Some(kind) = kind {
            self.trace.push(TraceEntry {
                cycle,
                registers,
                bank,
                kind,
            });
        }
        if let Step::Instruction { address, .. } = step
            && running.resume == Some((address, frame))
        {
            running.resume = None;
        }

        // Watchpoints, pin points, the analyser, events, the goal; the
        // most specific stop wins.
        // Most steps have no logged accesses and no pin changes: they cost
        // nothing here.
        let accesses = machine.bus().accesses();
        let watched = if accesses.is_empty() {
            None
        } else {
            let window = machine.bus().bank_window();
            let watched = accesses.iter().find_map(|access| {
                self.watchpoints
                    .hit(access, window)
                    .map(|id| Stop::Watchpoint {
                        id,
                        access: *access,
                    })
            });
            self.analyzer.record_accesses(accesses, cycle, registers.pc);
            machine.bus_mut().clear_accesses();
            watched
        };
        let pin = self.pin_changes(machine, Some(cycle), registers.pc);
        let capture = self.capture_stop(machine.cycles());
        let event = self.report_machine_events(machine);
        let event = self.report_step(step, cycle, machine).or(event);
        let goal = check_after(
            &mut running.goal,
            step,
            (registers.pc, frame),
            (&self.line_starts, running.resume),
            &self.jump_calls,
            machine,
        );
        match goal {
            Some(Stop::InvalidOpcode { .. }) => goal,
            _ => watched
                .or(pin)
                .or(capture)
                .or(event.map(Stop::Event))
                .or(goal),
        }
    }

    /// Gives the changes of the watched pins to the logic analyser: those
    /// of the step that began at cycle `step` with the instruction at `pc`,
    /// or, with `step` `None`, those found before the instruction at `pc`.
    /// Returns the stop for the first change a pin point waits for, if any.
    fn pin_changes(&mut self, machine: &mut Machine, step: Option<u64>, pc: u16) -> Option<Stop> {
        let edges = machine.take_pin_edges();
        if edges.is_empty() {
            return None;
        }
        self.analyzer.record_pins(&edges, step, pc);
        edges
            .into_iter()
            .find_map(|edge| self.pin_points.hit(&edge).map(|id| Stop::Pin { id, edge }))
    }

    /// The machine is at cycle `now`: the stop for a capture of the logic
    /// analyser that is complete now, if its trigger stops the program.
    fn capture_stop(&mut self, now: u64) -> Option<Stop> {
        if !self.analyzer.awaits_time() {
            return None;
        }
        self.analyzer.advance(now);
        let capture = self.analyzer.take_capture()?;
        self.analyzer
            .trigger()
            .is_some_and(|trigger| trigger.stop)
            .then_some(Stop::Capture(capture))
    }

    /// Reports that the user interface could not load a file (*Load
    /// program*, power cycle): a message, if set so, at the current PC and
    /// cycle; the program goes on.
    pub fn report_load_failure(&mut self, machine: &Machine, text: String) {
        let pc = machine.cpu().registers().pc;
        self.report(Event::LoadFailed, pc, machine.cycles(), Detail::Text(text));
    }

    /// Reports what was left out while loading (e.g. a label that is not
    /// an address): a message, if set so; the program goes on.
    pub fn report_load_warning(&mut self, machine: &Machine, text: String) {
        let pc = machine.cpu().registers().pc;
        self.report(Event::LoadWarning, pc, machine.cycles(), Detail::Text(text));
    }

    /// Writes a message for `event` if set so; returns whether it stops.
    fn report(&mut self, event: Event, pc: u16, cycle: u64, detail: Detail) -> bool {
        let setting = self.settings.get(event);
        if setting.message || setting.stop {
            self.messages.push(event, pc, cycle, detail);
        }
        setting.stop
    }

    /// Reports the events of the machine (bus events, device warnings);
    /// returns the first one set to stop.
    fn report_machine_events(&mut self, machine: &mut Machine) -> Option<Event> {
        let mut stop = None;
        for machine_event in machine.take_events() {
            let (event, detail) = match machine_event.kind {
                EventKind::Bus(BusEvent { kind, address, .. }) => match kind {
                    BusEventKind::UnmappedRead => (
                        Event::UnmappedAccess,
                        Detail::access(AccessKind::Read, address),
                    ),
                    BusEventKind::UnmappedWrite => (
                        Event::UnmappedAccess,
                        Detail::access(AccessKind::Write, address),
                    ),
                    BusEventKind::RomWrite => {
                        (Event::RomWrite, Detail::access(AccessKind::Write, address))
                    }
                },
                EventKind::Device { item, warning } => {
                    let event = match warning.kind {
                        DeviceWarningKind::AciaTransmitOverrun => Event::AciaTransmitOverrun,
                        DeviceWarningKind::AciaUnsupportedSettings => {
                            Event::AciaUnsupportedSettings
                        }
                        DeviceWarningKind::SerialDeviceError => Event::SerialDeviceError,
                        DeviceWarningKind::AciaCommandNotAllowed => Event::AciaCommandNotAllowed,
                    };
                    let text = format!("{}: {}", device_place(machine.bus(), item), warning);
                    (event, Detail::Device { item, text })
                }
                EventKind::Generator(GeneratorEvent { file, line, kind }) => match kind {
                    GeneratorEventKind::Break => (
                        Event::GeneratorBreak,
                        Detail::Text(format!("pattern generator: $break in {file}, line {line}")),
                    ),
                    GeneratorEventKind::Error(message) => (
                        Event::GeneratorError,
                        Detail::Text(format!("pattern generator: {file}, line {line}: {message}")),
                    ),
                    GeneratorEventKind::DrivesKeypad { item, pin } => (
                        Event::GeneratorDrivesOutput,
                        Detail::Device {
                            item,
                            text: format!(
                                "pattern generator: {file}, line {line} drives {pin} of {}, a column of a keypad (the keypad drives it)",
                                device_place(machine.bus(), item)
                            ),
                        },
                    ),
                    GeneratorEventKind::DrivesOutput { item, pin } => (
                        Event::GeneratorDrivesOutput,
                        Detail::Device {
                            item,
                            text: format!(
                                "pattern generator: {file}, line {line} drives {pin} of {}, an output of the device, to the other level",
                                device_place(machine.bus(), item)
                            ),
                        },
                    ),
                },
            };
            if self.report(event, machine_event.pc, machine_event.cycle, detail) && stop.is_none() {
                stop = Some(event);
            }
        }
        stop
    }

    /// Reports what the step itself did: an invalid opcode, `STP`, `BRK`;
    /// returns the event if it is set to stop.
    fn report_step(&mut self, step: Step, cycle: u64, machine: &Machine) -> Option<Event> {
        let (event, pc, detail) = match step {
            Step::InvalidOpcode { address, opcode } => {
                (Event::InvalidOpcode, address, Detail::Opcode(opcode))
            }
            Step::Instruction {
                address, opcode, ..
            } => match machine.cpu().kind().opcodes()[usize::from(opcode)].map(|op| op.mnemonic) {
                Some(Mnemonic::Stp) => (Event::Stp, address, Detail::None),
                Some(Mnemonic::Brk) => (Event::Brk, address, Detail::None),
                _ => return None,
            },
            Step::Interrupt { .. } | Step::Halted { .. } => return None,
        };
        self.report(event, pc, cycle, detail).then_some(event)
    }
}

/// Name and addresses of the device added as `item`, e.g.
/// `6551 ACIA $8100-$81FF`.
fn device_place(bus: &Bus, item: ItemId) -> String {
    bus.devices().find(|entry| entry.item == item).map_or_else(
        || "device".to_string(),
        |entry| format!("{} {}", entry.device.name(), entry.range),
    )
}

/// Whether the command stops before the next step (which will do `next`):
/// at a breakpoint or the run to cursor target, or because the CPU is
/// stopped by `STP`.
fn check_before(
    running: &Running,
    next: NextStep,
    breakpoints: &Breakpoints,
    machine: &Machine,
) -> Option<Stop> {
    if next == NextStep::Halted(Halt::Stopped) && running.goal != Goal::None {
        return Some(Stop::CpuStopped);
    }
    let pc = machine.cpu().registers().pc;
    if next != NextStep::Instruction || running.resume == Some((pc, current_frame(machine))) {
        return None;
    }
    if let Some(id) = breakpoints.hit(pc, machine.bus()) {
        return Some(Stop::Breakpoint { id, address: pc });
    }
    match running.goal {
        Goal::Address { address, bank }
            if address == pc && breakpoints::bank_matches(bank, pc, machine.bus()) =>
        {
            Some(Stop::Done)
        }
        _ => None,
    }
}

/// Where the `RTS` of the subroutine at the level `frame` returns to: the
/// address on top of the stack, and the level then.
fn return_of(frame: Frame, machine: &Machine) -> (u16, Frame) {
    let pulled = |offset: u8| {
        let at = 0x0100 + u16::from(frame.s.wrapping_add(offset));
        machine.bus().peek(at)
    };
    let address = u16::from_le_bytes([pulled(1), pulled(2)]).wrapping_add(1);
    let s = frame.s.wrapping_add(2);
    (address, Frame { s, ..frame })
}

/// Whether the command stops after `step`, which started at the address and
/// level `before`; `starts` are the starts of the source lines, `resume` the
/// instruction the command started at while it is not executed yet (an
/// interrupt that comes first returns to it: no new line is reached),
/// `jump_calls` the calls made as jumps.
fn check_after(
    goal: &mut Goal,
    step: Step,
    (pc_before, before): (u16, Frame),
    (starts, resume): (&LineStarts, Option<(u16, Frame)>),
    jump_calls: &[(u16, u16)],
    machine: &Machine,
) -> Option<Stop> {
    let instruction = match step {
        Step::InvalidOpcode { address, opcode } => {
            return Some(Stop::InvalidOpcode { address, opcode });
        }
        Step::Halted { .. } => return None,
        Step::Interrupt { .. } => None,
        Step::Instruction {
            address, opcode, ..
        } => Some((
            address,
            machine.cpu().kind().opcodes()[usize::from(opcode)].map(|op| op.mnemonic),
        )),
    };
    let done = match goal {
        Goal::None | Goal::Address { .. } => false,
        Goal::AnyStep => true,
        Goal::Line { over, returning } => {
            let pc = machine.cpu().registers().pc;
            let frame_now = current_frame(machine);
            let at_start = starts.contains(pc) && resume != Some((pc, frame_now));
            match returning {
                // Back from a call or an interrupt: on with the line.
                Some((address, frame)) => {
                    if instruction.is_some() && pc == *address && frame_now == *frame {
                        *returning = None;
                        at_start
                    } else {
                        false
                    }
                }
                None => match instruction {
                    Some((at, Some(Mnemonic::Jsr))) if *over => {
                        *returning = Some((at.wrapping_add(3), before));
                        false
                    }
                    Some((at, Some(Mnemonic::Brk))) if *over => {
                        *returning = Some((at.wrapping_add(2), before));
                        false
                    }
                    // A jump to a subroutine: it returns to the caller of
                    // the code that jumped, whose return address is on top
                    // of the stack.
                    Some((at, _)) if *over && jump_calls.binary_search(&(at, pc)).is_ok() => {
                        *returning = Some(return_of(frame_now, machine));
                        false
                    }
                    // An interrupt returns to the instruction it came
                    // before.
                    None if *over => {
                        *returning = Some((pc_before, before));
                        false
                    }
                    _ => at_start,
                },
            }
        }
        Goal::Instruction { address, frame } => {
            instruction.is_some_and(|(at, _)| at == *address) && before == *frame
        }
        Goal::Return { address, frame } => {
            instruction.is_some()
                && machine.cpu().registers().pc == *address
                && current_frame(machine) == *frame
        }
        Goal::Exit { stack, depth } => {
            let open = depth.entry(before.stack).or_insert(0);
            match instruction {
                None | Some((_, Some(Mnemonic::Jsr | Mnemonic::Brk))) => {
                    *open += 1;
                    false
                }
                Some((_, Some(Mnemonic::Rts | Mnemonic::Rti))) => {
                    if before.stack == *stack && *open == 0 {
                        true
                    } else {
                        *open -= 1;
                        false
                    }
                }
                Some(_) => false,
            }
        }
    };
    done.then_some(Stop::Done)
}
