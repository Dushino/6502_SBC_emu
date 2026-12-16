//! The trace: the last executed instructions and interrupts (specification,
//! section 9.5), to see how the program got to where it stopped.

use std::collections::VecDeque;

use crate::cpu::{CpuKind, InterruptKind, Registers};

use super::disasm::{Instruction, disassemble};

/// What a traced step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    /// An instruction; its bytes as they were when it was executed (only
    /// the first [`Instruction::len`] belong to it).
    Instruction {
        /// Opcode and operand bytes.
        bytes: [u8; 3],
    },
    /// The CPU served an interrupt.
    Interrupt(InterruptKind),
}

/// One traced step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceEntry {
    /// Cycle count when the step began.
    pub cycle: u64,
    /// The registers before the step; `pc` is the address of the
    /// instruction (or where the interrupt came).
    pub registers: Registers,
    /// The bank selected by `MBANK` before the step; `None` without `MBANK`.
    pub bank: Option<u8>,
    /// What the step did.
    pub kind: TraceKind,
}

impl TraceEntry {
    /// The instruction, disassembled from the bytes kept; `None` for an
    /// interrupt.
    pub fn instruction(&self, cpu: CpuKind) -> Option<Instruction> {
        let TraceKind::Instruction { bytes } = self.kind else {
            return None;
        };
        let pc = self.registers.pc;
        Some(disassemble(cpu, pc, |address| {
            bytes[usize::from(address.wrapping_sub(pc)).min(2)]
        }))
    }
}

/// The last traced steps, oldest first.
#[derive(Debug, Clone)]
pub struct Trace {
    entries: VecDeque<TraceEntry>,
    capacity: usize,
}

impl Default for Trace {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl Trace {
    /// Number of steps kept by default.
    pub const DEFAULT_CAPACITY: usize = 1000;

    /// An empty trace keeping the last `capacity` steps (0 keeps none).
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Adds a step; the oldest is dropped when the trace is full.
    pub fn push(&mut self, entry: TraceEntry) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// The steps, oldest first.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &TraceEntry> + ExactSizeIterator {
        self.entries.iter()
    }

    /// Number of steps kept now.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the trace is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The most steps kept.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Changes how many steps are kept; drops the oldest if needed.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        while self.entries.len() > capacity {
            self.entries.pop_front();
        }
    }

    /// Empties the trace.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::Labels;

    fn entry(cycle: u64, pc: u16, bytes: [u8; 3]) -> TraceEntry {
        TraceEntry {
            cycle,
            registers: Registers {
                pc,
                ..Registers::default()
            },
            bank: None,
            kind: TraceKind::Instruction { bytes },
        }
    }

    #[test]
    fn keeps_the_last_steps() {
        let mut trace = Trace::new(3);
        for cycle in 0..5 {
            trace.push(entry(cycle, 0x0200, [0xEA, 0, 0]));
        }
        let cycles: Vec<u64> = trace.iter().map(|entry| entry.cycle).collect();
        assert_eq!(cycles, [2, 3, 4]);
        trace.set_capacity(2);
        assert_eq!(trace.len(), 2);
        assert_eq!(trace.iter().next().unwrap().cycle, 3);
        assert_eq!(trace.capacity(), 2);
        trace.clear();
        assert!(trace.is_empty());

        let mut none = Trace::new(0);
        none.push(entry(0, 0x0200, [0xEA, 0, 0]));
        assert!(none.is_empty());
        assert_eq!(Trace::default().capacity(), Trace::DEFAULT_CAPACITY);
    }

    #[test]
    fn instructions_are_disassembled_from_the_kept_bytes() {
        let jsr = entry(0, 0x8400, [0x20, 0xA5, 0x84]);
        let mut labels = Labels::new();
        labels.add("_VGA_INIT", 0x84A5);
        let instruction = jsr.instruction(CpuKind::Wdc65c02).unwrap();
        assert_eq!(instruction.address, 0x8400);
        assert_eq!(instruction.text(&labels), "JSR _VGA_INIT");

        let irq = TraceEntry {
            kind: TraceKind::Interrupt(InterruptKind::Irq),
            ..jsr
        };
        assert_eq!(irq.instruction(CpuKind::Wdc65c02), None);
    }
}
