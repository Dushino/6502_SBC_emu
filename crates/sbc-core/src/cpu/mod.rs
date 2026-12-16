//! The CPU: MOS 6502 (NMOS) or WDC 65C02, instruction by instruction with
//! exact cycle counts (specification, section 5).
//!
//! The CPU reaches memory only through the [`CpuBus`] trait, implemented by
//! the machine's [`Bus`](crate::bus::Bus) and, for tests, by [`FlatMemory`].
//! Dummy bus accesses inside an instruction are not emulated.

mod execute;
mod flat;
pub mod opcodes;

#[cfg(test)]
mod tests;

pub use flat::FlatMemory;
pub use opcodes::{AddressingMode, Mnemonic, OpInfo};

use crate::bus::Bus;

/// Memory as seen by the CPU.
pub trait CpuBus {
    /// Reads a byte of data; may have side effects in peripherals.
    fn read(&mut self, address: u16) -> u8;
    /// Writes a byte.
    fn write(&mut self, address: u16, value: u8);
    /// Reads a byte of the instruction stream: an opcode or an operand. The
    /// same as [`CpuBus::read`], but a bus may tell the two apart (the
    /// debugger's watchpoints count data accesses only).
    fn fetch(&mut self, address: u16) -> u8 {
        self.read(address)
    }
}

impl CpuBus for Bus {
    fn read(&mut self, address: u16) -> u8 {
        Bus::read(self, address)
    }

    fn fetch(&mut self, address: u16) -> u8 {
        Bus::fetch(self, address)
    }

    fn write(&mut self, address: u16, value: u8) {
        Bus::write(self, address, value);
    }
}

/// Bits of the processor status register P.
pub mod flags {
    /// Carry.
    pub const C: u8 = 0x01;
    /// Zero.
    pub const Z: u8 = 0x02;
    /// Interrupt disable.
    pub const I: u8 = 0x04;
    /// Decimal mode.
    pub const D: u8 = 0x08;
    /// Break: not a real flag; set in the copy of P pushed by `BRK` and `PHP`.
    pub const B: u8 = 0x10;
    /// Unused bit; always reads as 1.
    pub const U: u8 = 0x20;
    /// Overflow.
    pub const V: u8 = 0x40;
    /// Negative.
    pub const N: u8 = 0x80;
}

/// Interrupt vectors.
pub mod vectors {
    /// NMI vector.
    pub const NMI: u16 = 0xFFFA;
    /// Reset vector.
    pub const RESET: u16 = 0xFFFC;
    /// IRQ and `BRK` vector.
    pub const IRQ: u16 = 0xFFFE;
}

/// Which CPU is emulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuKind {
    /// MOS 6502 (NMOS).
    Nmos6502,
    /// WDC W65C02S.
    Wdc65c02,
}

impl CpuKind {
    /// Opcode table of the CPU.
    pub fn opcodes(self) -> &'static [Option<OpInfo>; 256] {
        match self {
            CpuKind::Nmos6502 => &opcodes::NMOS_6502,
            CpuKind::Wdc65c02 => &opcodes::WDC_65C02,
        }
    }

    /// Whether this is the CMOS 65C02 rather than the NMOS 6502.
    pub fn is_cmos(self) -> bool {
        self == CpuKind::Wdc65c02
    }
}

/// Why the CPU executes no instructions (65C02 only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// After `WAI`: waiting for an interrupt.
    Waiting,
    /// After `STP`: stopped until reset.
    Stopped,
}

/// The CPU registers, as shown and edited by the debugger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Registers {
    /// Accumulator.
    pub a: u8,
    /// Index register X.
    pub x: u8,
    /// Index register Y.
    pub y: u8,
    /// Stack pointer (the stack is at `$0100 + S`).
    pub s: u8,
    /// Processor status; the unused bit 5 reads as 1, the B bit as 0.
    pub p: u8,
    /// Program counter.
    pub pc: u16,
}

/// Kind of a hardware interrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptKind {
    /// Maskable interrupt request.
    Irq,
    /// Non-maskable interrupt.
    Nmi,
}

/// What the next call of [`Cpu::step`] will do, as told by
/// [`Cpu::next_step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextStep {
    /// Execute the instruction at the program counter.
    Instruction,
    /// Serve an interrupt instead of an instruction.
    Interrupt(InterruptKind),
    /// Stay halted by `WAI` or `STP` for one more cycle.
    Halted(Halt),
}

/// What one call of [`Cpu::step`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// An instruction was executed.
    Instruction {
        /// Address of the opcode.
        address: u16,
        /// The opcode.
        opcode: u8,
        /// Cycles taken.
        cycles: u32,
    },
    /// An interrupt sequence was performed instead of an instruction.
    Interrupt {
        /// Which interrupt.
        kind: InterruptKind,
        /// Cycles taken (7).
        cycles: u32,
    },
    /// The opcode at `address` is undocumented or reserved: nothing was
    /// executed and the program counter still points at the opcode.
    InvalidOpcode {
        /// Address of the opcode.
        address: u16,
        /// The opcode.
        opcode: u8,
    },
    /// The CPU is halted by `WAI` or `STP`; one cycle passed.
    Halted {
        /// Why the CPU is halted.
        halt: Halt,
        /// Cycles passed (1).
        cycles: u32,
    },
}

impl Step {
    /// Cycles taken by the step (0 for an invalid opcode).
    pub fn cycles(self) -> u32 {
        match self {
            Step::Instruction { cycles, .. }
            | Step::Interrupt { cycles, .. }
            | Step::Halted { cycles, .. } => cycles,
            Step::InvalidOpcode { .. } => 0,
        }
    }
}

/// Cycles of the interrupt and reset sequences.
const INTERRUPT_CYCLES: u32 = 7;

/// The emulated CPU.
pub struct Cpu {
    kind: CpuKind,
    a: u8,
    x: u8,
    y: u8,
    s: u8,
    /// Status flags N V - - D I Z C; the B and unused bits are never stored.
    p: u8,
    pc: u16,
    /// Level of the IRQ input (true = interrupt requested).
    irq_line: bool,
    /// Level of the NMI input (true = active).
    nmi_line: bool,
    /// An NMI edge was seen and not yet served.
    nmi_pending: bool,
    /// The I flag as the interrupt logic sees it. `CLI`, `SEI` and `PLP`
    /// change it one instruction late, as on the real chip.
    irq_masked: bool,
    /// Set by `WAI` and `STP`.
    halt: Option<Halt>,
    /// Cycles since power-on.
    cycles: u64,
}

impl Cpu {
    /// A CPU in its power-on state: registers zero, interrupts disabled.
    /// Call [`Cpu::reset`] before running it.
    pub fn new(kind: CpuKind) -> Self {
        Self {
            kind,
            a: 0,
            x: 0,
            y: 0,
            s: 0,
            p: flags::I,
            pc: 0,
            irq_line: false,
            nmi_line: false,
            nmi_pending: false,
            irq_masked: true,
            halt: None,
            cycles: 0,
        }
    }

    /// Which CPU this is.
    pub fn kind(&self) -> CpuKind {
        self.kind
    }

    /// Current registers.
    pub fn registers(&self) -> Registers {
        Registers {
            a: self.a,
            x: self.x,
            y: self.y,
            s: self.s,
            p: self.p | flags::U,
            pc: self.pc,
        }
    }

    /// Replaces the registers (debugger). The B and unused bits of `p` are
    /// ignored.
    pub fn set_registers(&mut self, registers: Registers) {
        self.a = registers.a;
        self.x = registers.x;
        self.y = registers.y;
        self.s = registers.s;
        self.p = registers.p & !(flags::B | flags::U);
        self.pc = registers.pc;
        self.irq_masked = self.p & flags::I != 0;
    }

    /// Cycles since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// Whether the CPU is halted by `WAI` or `STP`.
    pub fn halt(&self) -> Option<Halt> {
        self.halt
    }

    /// Sets the level of the IRQ input (true = interrupt requested). IRQ is
    /// level-triggered: it is served while requested and not masked.
    pub fn set_irq(&mut self, active: bool) {
        self.irq_line = active;
    }

    /// Sets the level of the NMI input (true = active). NMI is
    /// edge-triggered: only the change from inactive to active counts.
    pub fn set_nmi(&mut self, active: bool) {
        if active && !self.nmi_line {
            self.nmi_pending = true;
        }
        self.nmi_line = active;
    }

    /// What the next [`Cpu::step`] will do if the IRQ input has the level
    /// `irq_line` then. A CPU halted by `WAI` wakes when an interrupt is
    /// requested, even a masked IRQ (then it executes the next instruction);
    /// a CPU halted by `STP` stays halted until reset.
    pub fn next_step(&self, irq_line: bool) -> NextStep {
        if let Some(halt) = self.halt {
            let wake = halt == Halt::Waiting && (self.nmi_pending || irq_line);
            if !wake {
                return NextStep::Halted(halt);
            }
        }
        if self.nmi_pending {
            NextStep::Interrupt(InterruptKind::Nmi)
        } else if irq_line && !self.irq_masked {
            NextStep::Interrupt(InterruptKind::Irq)
        } else {
            NextStep::Instruction
        }
    }

    /// Hardware reset: loads the program counter from the reset vector,
    /// disables interrupts and moves the stack pointer down by three, as the
    /// real chip does; the 65C02 also clears decimal mode and leaves `WAI`
    /// or `STP`. Takes 7 cycles.
    pub fn reset(&mut self, bus: &mut impl CpuBus) -> u32 {
        self.s = self.s.wrapping_sub(3);
        self.p |= flags::I;
        if self.kind.is_cmos() {
            self.p &= !flags::D;
        }
        self.irq_masked = true;
        self.nmi_pending = false;
        self.halt = None;
        self.pc = read_word(bus, vectors::RESET);
        self.cycles += u64::from(INTERRUPT_CYCLES);
        INTERRUPT_CYCLES
    }

    /// Executes one instruction, or serves a pending interrupt instead, or
    /// stays halted for one cycle (see [`Cpu::next_step`]).
    pub fn step(&mut self, bus: &mut impl CpuBus) -> Step {
        match self.next_step(self.irq_line) {
            NextStep::Halted(halt) => {
                self.cycles += 1;
                return Step::Halted { halt, cycles: 1 };
            }
            NextStep::Interrupt(kind) => {
                self.halt = None;
                if kind == InterruptKind::Nmi {
                    self.nmi_pending = false;
                }
                return self.interrupt(bus, kind);
            }
            NextStep::Instruction => self.halt = None,
        }

        let address = self.pc;
        let opcode = bus.fetch(address);
        let Some(info) = self.kind.opcodes()[usize::from(opcode)] else {
            return Step::InvalidOpcode { address, opcode };
        };
        self.pc = self.pc.wrapping_add(1);

        let i_before = self.p & flags::I != 0;
        let cycles = self.execute(bus, info);
        self.irq_masked = match info.mnemonic {
            Mnemonic::Cli | Mnemonic::Sei | Mnemonic::Plp => i_before,
            _ => self.p & flags::I != 0,
        };
        self.cycles += u64::from(cycles);
        Step::Instruction {
            address,
            opcode,
            cycles,
        }
    }

    /// The IRQ or NMI sequence: pushes PC and P (with B clear), disables
    /// interrupts (the 65C02 also clears decimal mode) and jumps through the
    /// vector.
    fn interrupt(&mut self, bus: &mut impl CpuBus, kind: InterruptKind) -> Step {
        self.push_word(bus, self.pc);
        self.push(bus, self.p | flags::U);
        self.p |= flags::I;
        if self.kind.is_cmos() {
            self.p &= !flags::D;
        }
        self.irq_masked = true;
        self.pc = read_word(
            bus,
            match kind {
                InterruptKind::Irq => vectors::IRQ,
                InterruptKind::Nmi => vectors::NMI,
            },
        );
        self.cycles += u64::from(INTERRUPT_CYCLES);
        Step::Interrupt {
            kind,
            cycles: INTERRUPT_CYCLES,
        }
    }

    fn push(&mut self, bus: &mut impl CpuBus, value: u8) {
        bus.write(0x0100 | u16::from(self.s), value);
        self.s = self.s.wrapping_sub(1);
    }

    fn push_word(&mut self, bus: &mut impl CpuBus, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.push(bus, high);
        self.push(bus, low);
    }

    fn pull(&mut self, bus: &mut impl CpuBus) -> u8 {
        self.s = self.s.wrapping_add(1);
        bus.read(0x0100 | u16::from(self.s))
    }
}

/// Reads a little-endian word.
fn read_word(bus: &mut impl CpuBus, address: u16) -> u16 {
    let low = bus.read(address);
    let high = bus.read(address.wrapping_add(1));
    u16::from_le_bytes([low, high])
}
