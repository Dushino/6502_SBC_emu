//! The debugger core (specification, section 9): execution control,
//! breakpoints and watchpoints, automatic stops and warnings with the
//! messages list, the trace, the stopwatch, the disassembler and addresses
//! entered by the user.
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

pub use breakpoints::{Breakpoint, BreakpointId, Breakpoints, PointError};
pub use disasm::{Instruction, disassemble, disassemble_around, disassemble_from};
pub use events::{Detail, Event, EventSetting, EventSettings, Message, Messages};
pub use location::{Location, parse_location};
pub use pins::{Edge, PinPoint, PinPointError, PinPointId, PinPoints};
pub use stopwatch::Stopwatch;
pub use trace::{Trace, TraceEntry, TraceKind};
pub use watchpoints::{WatchKind, Watchpoint, WatchpointId, Watchpoints};

use crate::bus::{Access, AccessKind, Bus, BusEvent, BusEventKind, DeviceWarningKind, ItemId};
use crate::cpu::{Halt, Mnemonic, NextStep, Step};
use crate::formats::Labels;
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
    settings: EventSettings,
    messages: Messages,
    trace: Trace,
    stopwatch: Stopwatch,
    running: Option<Running>,
}

impl Debugger {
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
    /// the addresses of breakpoints and watchpoints set at labels again,
    /// empties the trace and starts the stopwatch at cycle 0. Messages,
    /// settings, breakpoints and watchpoints stay. Returns those whose
    /// label is gone.
    pub fn power_cycled(&mut self, labels: &Labels, bus: &Bus) -> Lost {
        self.running = None;
        self.trace.clear();
        self.stopwatch.reset(0);
        Lost {
            breakpoints: self.breakpoints.resolve(labels),
            watchpoints: self.watchpoints.resolve(labels),
            pins: self.pin_points.resolve(bus),
        }
    }

    /// Turns the machine's pending events (e.g. after a reset or a change
    /// by the user) into messages, without stopping. [`Debugger::run`] does
    /// this itself.
    pub fn collect_events(&mut self, machine: &mut Machine) {
        self.report_machine_events(machine);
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
            .set_access_log(self.watchpoints.any_active());
        machine.set_pin_watches(&self.pin_points.watches());
        if std::mem::take(&mut self.pins_sync) {
            machine.sync_pins();
        } else {
            machine.poll_pins();
        }
        // A pin changed from outside (e.g. in a window): stop before the
        // next instruction.
        let mut stop = self.pin_stop(machine);
        while stop.is_none() && machine.cycles() - start < budget {
            stop = self.step(&mut running, machine);
            if stop.is_some() {
                break;
            }
        }
        machine.bus_mut().set_access_log(false);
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

        // Watchpoints, events, the goal; the most specific stop wins.
        let window = machine.bus().bank_window();
        let watched = machine.bus().accesses().iter().find_map(|access| {
            self.watchpoints
                .hit(access, window)
                .map(|id| Stop::Watchpoint {
                    id,
                    access: *access,
                })
        });
        machine.bus_mut().clear_accesses();
        let pin = self.pin_stop(machine);
        let event = self.report_machine_events(machine);
        let event = self.report_step(step, cycle, machine).or(event);
        let goal = check_after(&mut running.goal, step, frame, machine);
        match goal {
            Some(Stop::InvalidOpcode { .. }) => goal,
            _ => watched.or(pin).or(event.map(Stop::Event)).or(goal),
        }
    }

    /// The stop for the first change of a watched pin that a pin point
    /// waits for, if any.
    fn pin_stop(&self, machine: &mut Machine) -> Option<Stop> {
        machine
            .take_pin_edges()
            .into_iter()
            .find_map(|edge| self.pin_points.hit(&edge).map(|id| Stop::Pin { id, edge }))
    }

    /// Reports that the user interface could not load a file (*Load
    /// program*, power cycle): a message, if set so, at the current PC and
    /// cycle; the program goes on.
    pub fn report_load_failure(&mut self, machine: &Machine, text: String) {
        let pc = machine.cpu().registers().pc;
        self.report(Event::LoadFailed, pc, machine.cycles(), Detail::Text(text));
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
                        Detail::Access {
                            kind: AccessKind::Read,
                            address,
                        },
                    ),
                    BusEventKind::UnmappedWrite => (
                        Event::UnmappedAccess,
                        Detail::Access {
                            kind: AccessKind::Write,
                            address,
                        },
                    ),
                    BusEventKind::RomWrite => (
                        Event::RomWrite,
                        Detail::Access {
                            kind: AccessKind::Write,
                            address,
                        },
                    ),
                },
                EventKind::Device { item, warning } => {
                    let event = match warning.kind {
                        DeviceWarningKind::AciaTransmitOverrun => Event::AciaTransmitOverrun,
                        DeviceWarningKind::AciaUnsupportedSettings => {
                            Event::AciaUnsupportedSettings
                        }
                        DeviceWarningKind::SerialDeviceError => Event::SerialDeviceError,
                    };
                    let text = format!("{}: {}", device_place(machine.bus(), item), warning);
                    (event, Detail::Device { item, text })
                }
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

/// Whether the command stops after `step`, which started at the level
/// `before`.
fn check_after(goal: &mut Goal, step: Step, before: Frame, machine: &Machine) -> Option<Stop> {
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
