//! The machine: the CPU and the bus with its devices, wired together
//! (specification, sections 7.1 and 8).
//!
//! The machine executes the CPU step by step. Before every step it sets the
//! CPU's IRQ input from the devices and the IRQ button; after every step it
//! advances the devices by the cycles the step took, and attaches the
//! program counter and cycle count to the events the bus recorded.

mod timing;

#[cfg(test)]
mod tests;

pub use timing::{Pacer, SpeedMeter};

use crate::bus::{Bus, BusEvent, DeviceWarning, ItemId};
use crate::cpu::{Cpu, CpuKind, Halt, NextStep, Step};

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// Something on the bus, e.g. an access to an unmapped address.
    Bus(BusEvent),
    /// A warning of a device, e.g. a transmit overrun of the ACIA.
    Device {
        /// The configuration item of the device.
        item: ItemId,
        /// The warning.
        warning: DeviceWarning,
    },
}

/// An event with the moment it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineEvent {
    /// Cycle count of the machine when the step that caused the event began.
    pub cycle: u64,
    /// Address of the instruction (or the program counter at the start of
    /// the interrupt sequence) that caused the event.
    pub pc: u16,
    /// What happened.
    pub kind: EventKind,
}

/// Why [`Machine::run`] ended before its cycle budget was used up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The CPU met an undocumented or reserved opcode.
    InvalidOpcode {
        /// Address of the opcode.
        address: u16,
        /// The opcode.
        opcode: u8,
    },
}

/// Result of [`Machine::run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOutcome {
    /// Cycles actually run; may exceed the budget by less than one
    /// instruction.
    pub cycles: u64,
    /// Set when the run ended early.
    pub stop: Option<StopReason>,
}

/// The emulated computer.
pub struct Machine {
    cpu: Cpu,
    bus: Bus,
    /// The IRQ button of the user interface: one more input of the wired
    /// AND of all IRQ outputs.
    irq_button: bool,
    events: Vec<MachineEvent>,
    /// Cycles the CPU spent waiting for an interrupt (`WAI`).
    waiting_cycles: u64,
}

impl Machine {
    /// Builds the machine and performs the power-on reset. The bus must
    /// already hold everything loaded at power-on (ROM, programs), because
    /// the CPU reads the reset vector here.
    pub fn new(kind: CpuKind, bus: Bus) -> Self {
        let mut machine = Self {
            cpu: Cpu::new(kind),
            bus,
            irq_button: false,
            events: Vec::new(),
            waiting_cycles: 0,
        };
        machine.reset();
        machine
    }

    /// The RES line: resets the devices and the bank switch, then the CPU.
    /// Memory keeps its content.
    pub fn reset(&mut self) {
        self.bus.reset();
        let cycles = self.cpu.reset(&mut self.bus);
        self.bus.tick(cycles);
        self.collect_events(self.cpu.registers().pc, self.cpu.cycles());
    }

    /// Generates one NMI edge (the NMI button).
    pub fn trigger_nmi(&mut self) {
        self.cpu.set_nmi(true);
        self.cpu.set_nmi(false);
    }

    /// Presses (`true`) or releases the IRQ button.
    pub fn set_irq_button(&mut self, pressed: bool) {
        self.irq_button = pressed;
    }

    /// Whether the IRQ button is pressed.
    pub fn irq_button(&self) -> bool {
        self.irq_button
    }

    /// Whether the IRQ input of the CPU is active (a device requests an
    /// interrupt or the IRQ button is pressed).
    pub fn irq_active(&self) -> bool {
        self.irq_button || self.bus.irq()
    }

    /// What the next [`Machine::step`] will do: execute an instruction,
    /// serve an interrupt or stay halted.
    pub fn next_step(&self) -> NextStep {
        self.cpu.next_step(self.irq_active())
    }

    /// Executes one CPU step and advances the devices by its cycles.
    pub fn step(&mut self) -> Step {
        let pc = self.cpu.registers().pc;
        let start = self.cpu.cycles();
        self.cpu.set_irq(self.irq_active());
        let step = self.cpu.step(&mut self.bus);
        if let Step::Halted {
            halt: Halt::Waiting,
            cycles,
        } = step
        {
            self.waiting_cycles += u64::from(cycles);
        }
        let pc = match step {
            Step::Instruction { address, .. } | Step::InvalidOpcode { address, .. } => address,
            Step::Interrupt { .. } | Step::Halted { .. } => pc,
        };
        self.bus.tick(step.cycles());
        self.collect_events(pc, start);
        step
    }

    /// Runs until at least `budget` cycles have passed or the CPU meets an
    /// invalid opcode.
    pub fn run(&mut self, budget: u64) -> RunOutcome {
        let start = self.cycles();
        while self.cycles() - start < budget {
            if let Step::InvalidOpcode { address, opcode } = self.step() {
                return RunOutcome {
                    cycles: self.cycles() - start,
                    stop: Some(StopReason::InvalidOpcode { address, opcode }),
                };
            }
        }
        RunOutcome {
            cycles: self.cycles() - start,
            stop: None,
        }
    }

    /// Cycles since power-on.
    pub fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Cycles the CPU spent waiting for an interrupt (`WAI`) since
    /// power-on, e.g. to show how busy the program is.
    pub fn waiting_cycles(&self) -> u64 {
        self.waiting_cycles
    }

    /// The CPU.
    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    /// The CPU, for changes by the debugger.
    pub fn cpu_mut(&mut self) -> &mut Cpu {
        &mut self.cpu
    }

    /// The bus with memory and devices.
    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    /// The bus, for changes by the debugger and for loading programs.
    pub fn bus_mut(&mut self) -> &mut Bus {
        &mut self.bus
    }

    /// Returns and clears the events recorded since the last call. The
    /// caller should take them regularly (e.g. every frame); they are kept
    /// until then.
    pub fn take_events(&mut self) -> Vec<MachineEvent> {
        std::mem::take(&mut self.events)
    }

    /// Moves the bus events and device warnings of the last step into
    /// `events`.
    fn collect_events(&mut self, pc: u16, cycle: u64) {
        for event in self.bus.take_events() {
            self.events.push(MachineEvent {
                cycle,
                pc,
                kind: EventKind::Bus(event),
            });
        }
        for (item, warning) in self.bus.take_device_warnings() {
            self.events.push(MachineEvent {
                cycle,
                pc,
                kind: EventKind::Device { item, warning },
            });
        }
    }
}
