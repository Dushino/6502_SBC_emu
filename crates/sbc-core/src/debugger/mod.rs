//! The debugger core (specification, section 9): execution control,
//! breakpoints, the disassembler and addresses entered by the user.
//!
//! The [`Debugger`] runs a [`Machine`] for the user interface: it carries
//! out a [`Command`] (run, step into, step over, step out, run to cursor)
//! in slices of cycles given by the caller, e.g. once per frame as much as
//! the real-time pacer allows, and stops at breakpoints.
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
pub mod location;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

pub use breakpoints::{Breakpoint, BreakpointError, BreakpointId, Breakpoints};
pub use disasm::{Instruction, disassemble, disassemble_around, disassemble_from};
pub use location::{Location, parse_location};

use crate::bus::Bus;
use crate::cpu::{Halt, Mnemonic, NextStep, Step};
use crate::machine::Machine;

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

/// Execution control and breakpoints.
#[derive(Debug, Clone, Default)]
pub struct Debugger {
    breakpoints: Breakpoints,
    running: Option<Running>,
}

impl Debugger {
    /// A paused debugger without breakpoints.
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
    /// until it stops. Does nothing while paused.
    pub fn run(&mut self, machine: &mut Machine, budget: u64) -> RunReport {
        let start = machine.cycles();
        let mut stop = None;
        while let Some(running) = &mut self.running {
            if machine.cycles() - start >= budget {
                break;
            }
            if let Some(reason) = check_before(running, &self.breakpoints, machine) {
                stop = Some(reason);
                break;
            }
            let frame = current_frame(machine);
            let step = machine.step();
            if let Step::Instruction { address, .. } = step
                && running.resume == Some((address, frame))
            {
                running.resume = None;
            }
            if let Some(reason) = check_after(&mut running.goal, step, frame, machine) {
                stop = Some(reason);
                break;
            }
        }
        if stop.is_some() {
            self.running = None;
        }
        RunReport {
            cycles: machine.cycles() - start,
            stop,
        }
    }
}

/// Whether the command stops before the next step: at a breakpoint or the
/// run to cursor target, or because the CPU is stopped by `STP`.
fn check_before(running: &Running, breakpoints: &Breakpoints, machine: &Machine) -> Option<Stop> {
    let next = machine.next_step();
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
