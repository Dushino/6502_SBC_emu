//! Unit tests of the CPU: reset, interrupts, cycle counts, special cases.
//! The full instruction set is checked by the public test suites in
//! `tests/` (Klaus Dormann's functional test and the SingleStepTests).

use super::*;
use crate::address::AddressRange;
use crate::bus::BusBuilder;

/// Address where the test programs are loaded.
const ORIGIN: u16 = 0x0200;

/// Memory with `program` at [`ORIGIN`], the reset vector pointing to it,
/// the IRQ/BRK vector to `$9000` and the NMI vector to `$A000`.
fn memory_with(program: &[u8]) -> FlatMemory {
    let mut memory = FlatMemory::new();
    memory.load(ORIGIN, program);
    memory.load(vectors::RESET, &ORIGIN.to_le_bytes());
    memory.load(vectors::IRQ, &[0x00, 0x90]);
    memory.load(vectors::NMI, &[0x00, 0xA0]);
    memory
}

/// A reset NMOS 6502 and its memory with `program` loaded.
fn start(program: &[u8]) -> (Cpu, FlatMemory) {
    start_kind(CpuKind::Nmos6502, program)
}

/// A reset CPU of the given kind and its memory with `program` loaded.
fn start_kind(kind: CpuKind, program: &[u8]) -> (Cpu, FlatMemory) {
    let mut memory = memory_with(program);
    let mut cpu = Cpu::new(kind);
    cpu.reset(&mut memory);
    (cpu, memory)
}

/// A reset WDC 65C02 and its memory with `program` loaded.
fn start_cmos(program: &[u8]) -> (Cpu, FlatMemory) {
    start_kind(CpuKind::Wdc65c02, program)
}

/// Executes one instruction and returns its cycle count.
fn step_cycles(cpu: &mut Cpu, memory: &mut FlatMemory) -> u32 {
    match cpu.step(memory) {
        Step::Instruction { cycles, .. } => cycles,
        other => panic!("expected an instruction, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Reset and registers

#[test]
fn reset_loads_the_vector_and_disables_interrupts() {
    let mut memory = memory_with(&[]);
    let mut cpu = Cpu::new(CpuKind::Nmos6502);
    assert_eq!(cpu.reset(&mut memory), 7);
    let registers = cpu.registers();
    assert_eq!(registers.pc, ORIGIN);
    assert_eq!(registers.s, 0xFD, "S moves down by three from 0");
    assert_ne!(registers.p & flags::I, 0);
    assert_eq!(cpu.cycles(), 7);
}

#[test]
fn status_shows_unused_bit_set_and_break_bit_clear() {
    let (mut cpu, _) = start(&[]);
    cpu.set_registers(Registers {
        p: 0xFF,
        ..cpu.registers()
    });
    assert_eq!(cpu.registers().p, !flags::B, "all flags set, B clear");
    cpu.set_registers(Registers {
        p: 0x00,
        ..cpu.registers()
    });
    assert_eq!(cpu.registers().p, flags::U);
}

#[test]
fn invalid_opcode_executes_nothing() {
    let (mut cpu, mut memory) = start(&[0x02]);
    let before = cpu.registers();
    let cycles = cpu.cycles();
    assert_eq!(
        cpu.step(&mut memory),
        Step::InvalidOpcode {
            address: ORIGIN,
            opcode: 0x02
        }
    );
    assert_eq!(cpu.registers(), before, "PC still points at the opcode");
    assert_eq!(cpu.cycles(), cycles);
}

#[test]
fn cpu_runs_on_the_machine_bus() {
    let mut builder = BusBuilder::new();
    builder.add_ram(AddressRange::new(0x0000, 0x7FFF).unwrap());
    let mut rom = vec![0xEA; 0x8000];
    rom[0x0000..0x0004].copy_from_slice(&[0xA9, 0x42, 0x85, 0x10]); // LDA #$42; STA $10
    rom[0x7FFC] = 0x00;
    rom[0x7FFD] = 0x80;
    builder.add_rom(AddressRange::new(0x8000, 0xFFFF).unwrap(), rom);
    let mut bus = builder.build().unwrap();

    let mut cpu = Cpu::new(CpuKind::Nmos6502);
    cpu.reset(&mut bus);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(bus.peek(0x0010), 0x42);
}

// ---------------------------------------------------------------------------
// Cycle counts

#[test]
fn indexed_read_costs_one_cycle_more_across_a_page() {
    // LDX #$01; LDA $20FE,X (no crossing); LDA $20FF,X (crossing)
    let (mut cpu, mut memory) = start(&[0xA2, 0x01, 0xBD, 0xFE, 0x20, 0xBD, 0xFF, 0x20]);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 4);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 5);
}

#[test]
fn indexed_store_always_takes_the_extra_cycle() {
    // LDX #$01; STA $20FE,X
    let (mut cpu, mut memory) = start(&[0xA2, 0x01, 0x9D, 0xFE, 0x20]);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 5);
}

#[test]
fn branch_cycles_depend_on_taken_and_page() {
    // At $0200: CLC; BCS +0 (not taken); BCC +$7F (taken, to $0284)
    let (mut cpu, mut memory) = start(&[0x18, 0xB0, 0x00, 0x90, 0x7F]);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 2, "not taken");
    assert_eq!(step_cycles(&mut cpu, &mut memory), 3, "taken, same page");
    assert_eq!(cpu.registers().pc, 0x0284);

    // At $02F0: BCC +$20 (taken, to $0312: other page)
    let mut memory = memory_with(&[]);
    memory.load(0x02F0, &[0x90, 0x20]);
    let mut cpu = Cpu::new(CpuKind::Nmos6502);
    cpu.reset(&mut memory);
    cpu.set_registers(Registers {
        pc: 0x02F0,
        p: 0,
        ..cpu.registers()
    });
    assert_eq!(step_cycles(&mut cpu, &mut memory), 4, "taken, other page");
    assert_eq!(cpu.registers().pc, 0x0312);
}

#[test]
fn backward_branch() {
    // At $0200: NOP; BNE -3 (Z clear after reset? set Z clear explicitly)
    let (mut cpu, mut memory) = start(&[0xEA, 0xD0, 0xFD]);
    cpu.set_registers(Registers {
        p: 0,
        ..cpu.registers()
    });
    step_cycles(&mut cpu, &mut memory);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(cpu.registers().pc, ORIGIN);
}

// ---------------------------------------------------------------------------
// Jumps, subroutines, stack

#[test]
fn jmp_indirect_wraps_within_the_page() {
    // JMP ($10FF): low byte from $10FF, high byte from $1000 (NMOS bug)
    let (mut cpu, mut memory) = start(&[0x6C, 0xFF, 0x10]);
    memory.set(0x10FF, 0x34);
    memory.set(0x1000, 0x12);
    memory.set(0x1100, 0x99);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 5);
    assert_eq!(cpu.registers().pc, 0x1234);
}

#[test]
fn jsr_and_rts() {
    // $0200: JSR $0300; ... $0300: RTS
    let (mut cpu, mut memory) = start(&[0x20, 0x00, 0x03]);
    memory.set(0x0300, 0x60);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 6);
    assert_eq!(cpu.registers().pc, 0x0300);
    assert_eq!(cpu.registers().s, 0xFB);
    assert_eq!(memory.get(0x01FD), 0x02, "high byte of $0202");
    assert_eq!(memory.get(0x01FC), 0x02, "low byte of $0202");
    assert_eq!(step_cycles(&mut cpu, &mut memory), 6);
    assert_eq!(cpu.registers().pc, 0x0203);
    assert_eq!(cpu.registers().s, 0xFD);
}

#[test]
fn php_pushes_break_and_unused_bits_and_plp_ignores_them() {
    // SEC; PHP; CLC; PLP
    let (mut cpu, mut memory) = start(&[0x38, 0x08, 0x18, 0x28]);
    for _ in 0..2 {
        step_cycles(&mut cpu, &mut memory);
    }
    let pushed = memory.get(0x01FD);
    assert_eq!(
        pushed & (flags::B | flags::U | flags::C),
        flags::B | flags::U | flags::C
    );
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(cpu.registers().p & flags::C, 0);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 4);
    assert_eq!(cpu.registers().p & flags::C, flags::C);
    assert_eq!(cpu.registers().p & flags::B, 0);
}

#[test]
fn brk_and_rti() {
    // $0200: BRK, signature byte; $9000: RTI
    let (mut cpu, mut memory) = start(&[0x00, 0xFF, 0xEA]);
    memory.set(0x9000, 0x40);
    cpu.set_registers(Registers {
        p: flags::C,
        ..cpu.registers()
    });
    assert_eq!(step_cycles(&mut cpu, &mut memory), 7);
    assert_eq!(cpu.registers().pc, 0x9000);
    assert_ne!(cpu.registers().p & flags::I, 0);
    assert_eq!(memory.get(0x01FD), 0x02, "return address $0202, high");
    assert_eq!(memory.get(0x01FC), 0x02, "return address $0202, low");
    assert_eq!(memory.get(0x01FB), flags::B | flags::U | flags::C);

    assert_eq!(step_cycles(&mut cpu, &mut memory), 6);
    assert_eq!(cpu.registers().pc, 0x0202, "RTI skips the signature byte");
    assert_eq!(cpu.registers().p & flags::I, 0, "I restored from the stack");
}

// ---------------------------------------------------------------------------
// Interrupts

#[test]
fn irq_is_served_only_when_enabled() {
    // CLI; NOP; NOP
    let (mut cpu, mut memory) = start(&[0x58, 0xEA, 0xEA]);
    cpu.set_irq(true);
    assert!(
        matches!(cpu.step(&mut memory), Step::Instruction { .. }),
        "I set"
    );
    // CLI takes effect one instruction late.
    assert!(matches!(cpu.step(&mut memory), Step::Instruction { .. }));
    assert_eq!(
        cpu.step(&mut memory),
        Step::Interrupt {
            kind: InterruptKind::Irq,
            cycles: 7
        }
    );
    assert_eq!(cpu.registers().pc, 0x9000);
    assert_eq!(memory.get(0x01FD), 0x02);
    assert_eq!(memory.get(0x01FC), 0x02, "return to the second NOP");
    assert_eq!(memory.get(0x01FB) & flags::B, 0, "B clear for IRQ");
    assert_ne!(cpu.registers().p & flags::I, 0);
}

#[test]
fn irq_is_level_triggered() {
    // CLI; NOP; ... with an RTI handler at $9000
    let (mut cpu, mut memory) = start(&[0x58, 0xEA, 0xEA, 0xEA]);
    memory.set(0x9000, 0x40);
    cpu.step(&mut memory); // CLI
    cpu.step(&mut memory); // NOP
    cpu.set_irq(true);
    assert!(matches!(cpu.step(&mut memory), Step::Interrupt { .. }));
    cpu.step(&mut memory); // RTI
    assert!(
        matches!(cpu.step(&mut memory), Step::Interrupt { .. }),
        "still requested, served again"
    );
    cpu.step(&mut memory); // RTI
    cpu.set_irq(false);
    assert!(matches!(cpu.step(&mut memory), Step::Instruction { .. }));
}

#[test]
fn sei_masks_one_instruction_late() {
    // CLI; NOP; SEI; NOP
    let (mut cpu, mut memory) = start(&[0x58, 0xEA, 0x78, 0xEA]);
    cpu.step(&mut memory); // CLI
    cpu.step(&mut memory); // NOP: now enabled
    cpu.step(&mut memory); // SEI
    cpu.set_irq(true);
    assert!(
        matches!(cpu.step(&mut memory), Step::Interrupt { .. }),
        "an IRQ during SEI is still served"
    );
}

#[test]
fn nmi_is_edge_triggered_and_not_maskable() {
    let (mut cpu, mut memory) = start(&[0xEA; 8]);
    memory.set(0xA000, 0x40); // RTI
    cpu.set_nmi(true);
    assert_eq!(
        cpu.step(&mut memory),
        Step::Interrupt {
            kind: InterruptKind::Nmi,
            cycles: 7
        },
        "served although I is set"
    );
    assert_eq!(cpu.registers().pc, 0xA000);
    cpu.step(&mut memory); // RTI
    assert!(
        matches!(cpu.step(&mut memory), Step::Instruction { .. }),
        "no new edge"
    );
    cpu.set_nmi(false);
    cpu.set_nmi(true);
    assert!(matches!(cpu.step(&mut memory), Step::Interrupt { .. }));
}

#[test]
fn nmi_has_priority_over_irq() {
    let (mut cpu, mut memory) = start(&[0x58, 0xEA, 0xEA]);
    cpu.step(&mut memory);
    cpu.step(&mut memory);
    cpu.set_irq(true);
    cpu.set_nmi(true);
    assert_eq!(
        cpu.step(&mut memory),
        Step::Interrupt {
            kind: InterruptKind::Nmi,
            cycles: 7
        }
    );
}

// ---------------------------------------------------------------------------
// Arithmetic

/// Runs `SED; CLC/SEC; LDA #a; ADC/SBC #b` and returns A and P.
fn decimal(subtract: bool, carry: bool, a: u8, b: u8) -> (u8, u8) {
    let program = [
        0xF8,
        if carry { 0x38 } else { 0x18 },
        0xA9,
        a,
        if subtract { 0xE9 } else { 0x69 },
        b,
    ];
    let (mut cpu, mut memory) = start(&program);
    for _ in 0..4 {
        step_cycles(&mut cpu, &mut memory);
    }
    (cpu.registers().a, cpu.registers().p)
}

#[test]
fn decimal_addition() {
    let (a, p) = decimal(false, false, 0x15, 0x27);
    assert_eq!(a, 0x42);
    assert_eq!(p & flags::C, 0);
    let (a, p) = decimal(false, false, 0x99, 0x01);
    assert_eq!(a, 0x00);
    assert_eq!(p & flags::C, flags::C);
    assert_eq!(p & flags::Z, 0, "NMOS: Z from the binary sum $9A");
    let (a, _) = decimal(false, true, 0x58, 0x46);
    assert_eq!(a, 0x05);
}

#[test]
fn decimal_subtraction() {
    let (a, p) = decimal(true, true, 0x42, 0x15);
    assert_eq!(a, 0x27);
    assert_eq!(p & flags::C, flags::C, "no borrow");
    let (a, p) = decimal(true, true, 0x00, 0x01);
    assert_eq!(a, 0x99);
    assert_eq!(p & flags::C, 0, "borrow");
    let (a, _) = decimal(true, false, 0x46, 0x12);
    assert_eq!(a, 0x33);
}

#[test]
fn binary_overflow() {
    // CLC; LDA #$7F; ADC #$01
    let (mut cpu, mut memory) = start(&[0x18, 0xA9, 0x7F, 0x69, 0x01]);
    for _ in 0..3 {
        step_cycles(&mut cpu, &mut memory);
    }
    let registers = cpu.registers();
    assert_eq!(registers.a, 0x80);
    assert_ne!(registers.p & flags::V, 0);
    assert_ne!(registers.p & flags::N, 0);
    assert_eq!(registers.p & flags::C, 0);
}

// ---------------------------------------------------------------------------
// WDC 65C02

#[test]
fn reserved_opcodes_are_invalid_on_the_65c02_too() {
    let (mut cpu, mut memory) = start_cmos(&[0x02]);
    assert_eq!(
        cpu.step(&mut memory),
        Step::InvalidOpcode {
            address: ORIGIN,
            opcode: 0x02
        }
    );
}

#[test]
fn cmos_jmp_indirect_has_no_page_bug() {
    let (mut cpu, mut memory) = start_cmos(&[0x6C, 0xFF, 0x10]);
    memory.set(0x10FF, 0x34);
    memory.set(0x1000, 0x99);
    memory.set(0x1100, 0x12);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 6);
    assert_eq!(cpu.registers().pc, 0x1234);
}

#[test]
fn decimal_flag_is_cleared_by_reset_and_interrupts_on_the_65c02_only() {
    for (kind, cleared) in [(CpuKind::Nmos6502, false), (CpuKind::Wdc65c02, true)] {
        // SED; BRK
        let (mut cpu, mut memory) = start_kind(kind, &[0xF8, 0x00, 0x00]);
        step_cycles(&mut cpu, &mut memory);
        step_cycles(&mut cpu, &mut memory);
        assert_eq!(cpu.registers().p & flags::D == 0, cleared, "BRK, {kind:?}");

        cpu.set_registers(Registers {
            p: flags::D,
            ..cpu.registers()
        });
        cpu.set_irq(true);
        assert!(matches!(cpu.step(&mut memory), Step::Interrupt { .. }));
        assert_eq!(cpu.registers().p & flags::D == 0, cleared, "IRQ, {kind:?}");

        cpu.set_registers(Registers {
            p: flags::D,
            ..cpu.registers()
        });
        cpu.reset(&mut memory);
        assert_eq!(
            cpu.registers().p & flags::D == 0,
            cleared,
            "reset, {kind:?}"
        );
    }
}

#[test]
fn cmos_decimal_mode_takes_one_more_cycle_and_sets_valid_flags() {
    // SED; CLC; LDA #$99; ADC #$01
    let (mut cpu, mut memory) = start_cmos(&[0xF8, 0x18, 0xA9, 0x99, 0x69, 0x01]);
    for _ in 0..3 {
        step_cycles(&mut cpu, &mut memory);
    }
    assert_eq!(
        step_cycles(&mut cpu, &mut memory),
        3,
        "2 + 1 in decimal mode"
    );
    let registers = cpu.registers();
    assert_eq!(registers.a, 0x00);
    assert_ne!(
        registers.p & flags::Z,
        0,
        "65C02: Z from the decimal result"
    );
    assert_ne!(registers.p & flags::C, 0);
}

#[test]
fn bit_immediate_changes_only_z() {
    // LDA #$01; BIT #$C0
    let (mut cpu, mut memory) = start_cmos(&[0xA9, 0x01, 0x89, 0xC0]);
    step_cycles(&mut cpu, &mut memory);
    step_cycles(&mut cpu, &mut memory);
    let p = cpu.registers().p;
    assert_ne!(p & flags::Z, 0);
    assert_eq!(p & (flags::N | flags::V), 0);
}

#[test]
fn bbr_and_bbs_test_a_zero_page_bit() {
    // BBS3 $10,+2; NOP; NOP; BBR3 $10,-7
    let (mut cpu, mut memory) = start_cmos(&[0xBF, 0x10, 0x02, 0xEA, 0xEA, 0x3F, 0x10, 0xF9]);
    memory.set(0x0010, 0x08);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 6, "taken");
    assert_eq!(cpu.registers().pc, 0x0205);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 5, "not taken");
    assert_eq!(cpu.registers().pc, 0x0208);
}

#[test]
fn wai_waits_and_an_enabled_irq_is_served() {
    // CLI; WAI; NOP
    let (mut cpu, mut memory) = start_cmos(&[0x58, 0xCB, 0xEA]);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(step_cycles(&mut cpu, &mut memory), 3);
    assert_eq!(cpu.halt(), Some(Halt::Waiting));
    for _ in 0..5 {
        assert_eq!(
            cpu.step(&mut memory),
            Step::Halted {
                halt: Halt::Waiting,
                cycles: 1
            }
        );
    }
    cpu.set_irq(true);
    assert!(matches!(cpu.step(&mut memory), Step::Interrupt { .. }));
    assert_eq!(cpu.halt(), None);
    assert_eq!(memory.get(0x01FC), 0x02, "returns to the NOP at $0202");
}

#[test]
fn wai_with_masked_irq_continues_with_the_next_instruction() {
    // WAI; LDA #$42 (interrupts disabled after reset)
    let (mut cpu, mut memory) = start_cmos(&[0xCB, 0xA9, 0x42]);
    step_cycles(&mut cpu, &mut memory);
    cpu.set_irq(true);
    assert!(matches!(cpu.step(&mut memory), Step::Instruction { .. }));
    assert_eq!(cpu.registers().a, 0x42);
}

#[test]
fn wai_is_ended_by_nmi() {
    let (mut cpu, mut memory) = start_cmos(&[0xCB]);
    step_cycles(&mut cpu, &mut memory);
    cpu.set_nmi(true);
    assert!(matches!(
        cpu.step(&mut memory),
        Step::Interrupt {
            kind: InterruptKind::Nmi,
            ..
        }
    ));
}

#[test]
fn stp_stops_until_reset() {
    let (mut cpu, mut memory) = start_cmos(&[0xDB]);
    step_cycles(&mut cpu, &mut memory);
    assert_eq!(cpu.halt(), Some(Halt::Stopped));
    cpu.set_irq(true);
    cpu.set_nmi(true);
    let cycles = cpu.cycles();
    for _ in 0..3 {
        assert_eq!(
            cpu.step(&mut memory),
            Step::Halted {
                halt: Halt::Stopped,
                cycles: 1
            },
            "interrupts do not end STP"
        );
    }
    assert_eq!(cpu.cycles(), cycles + 3, "time still passes");
    cpu.reset(&mut memory);
    assert_eq!(cpu.halt(), None);
    assert_eq!(cpu.registers().pc, ORIGIN);
}

// ---------------------------------------------------------------------------
// Predicting the next step

/// Checks that `next_step` predicted what `step` then did.
fn assert_prediction(cpu: &mut Cpu, memory: &mut FlatMemory, irq: bool, expected: NextStep) {
    assert_eq!(cpu.next_step(irq), expected);
    cpu.set_irq(irq);
    let step = cpu.step(memory);
    let happened = match step {
        Step::Instruction { .. } => NextStep::Instruction,
        Step::Interrupt { kind, .. } => NextStep::Interrupt(kind),
        Step::Halted { halt, .. } => NextStep::Halted(halt),
        Step::InvalidOpcode { .. } => panic!("invalid opcode"),
    };
    assert_eq!(happened, expected, "the step did what was predicted");
}

#[test]
fn next_step_predicts_instructions_and_interrupts() {
    // CLI; NOP; NOP; SEI; NOP
    let (mut cpu, mut memory) = start(&[0x58, 0xEA, 0xEA, 0x78, 0xEA]);
    memory.load(0x9000, &[0xEA]);
    assert_prediction(&mut cpu, &mut memory, true, NextStep::Instruction); // CLI, I still set
    assert_prediction(&mut cpu, &mut memory, false, NextStep::Instruction); // NOP
    assert_prediction(
        &mut cpu,
        &mut memory,
        true,
        NextStep::Interrupt(InterruptKind::Irq),
    );
    cpu.set_nmi(true);
    assert_prediction(
        &mut cpu,
        &mut memory,
        false,
        NextStep::Interrupt(InterruptKind::Nmi),
    );
}

#[test]
fn next_step_predicts_wai_and_stp() {
    // WAI; LDA #$42; STP (interrupts disabled after reset)
    let (mut cpu, mut memory) = start_cmos(&[0xCB, 0xA9, 0x42, 0xDB]);
    assert_prediction(&mut cpu, &mut memory, false, NextStep::Instruction); // WAI
    assert_prediction(
        &mut cpu,
        &mut memory,
        false,
        NextStep::Halted(Halt::Waiting),
    );
    // A masked IRQ wakes the CPU, which executes LDA in the same step.
    assert_prediction(&mut cpu, &mut memory, true, NextStep::Instruction);
    assert_eq!(cpu.registers().a, 0x42);
    assert_prediction(&mut cpu, &mut memory, false, NextStep::Instruction); // STP
    assert_prediction(&mut cpu, &mut memory, true, NextStep::Halted(Halt::Stopped));
    cpu.set_nmi(true);
    assert_eq!(cpu.next_step(true), NextStep::Halted(Halt::Stopped));
}

// ---------------------------------------------------------------------------
// Instruction stream and data accesses

/// Memory that records which addresses were fetched and which were read
/// as data.
struct RecordingBus {
    memory: FlatMemory,
    fetched: Vec<u16>,
    read: Vec<u16>,
}

impl CpuBus for RecordingBus {
    fn read(&mut self, address: u16) -> u8 {
        self.read.push(address);
        self.memory.read(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory.write(address, value);
    }

    fn fetch(&mut self, address: u16) -> u8 {
        self.fetched.push(address);
        self.memory.read(address)
    }
}

#[test]
fn opcodes_and_operands_are_fetched_data_is_read() {
    for kind in [CpuKind::Nmos6502, CpuKind::Wdc65c02] {
        for opcode in 0..=255u8 {
            let Some(info) = kind.opcodes()[usize::from(opcode)] else {
                continue;
            };
            // Operand $44 / $4455: data lies far from the instruction at
            // $0200; the zero-page pointers at $44 point to $3000.
            let mut memory = memory_with(&[opcode, 0x44, 0x44]);
            memory.load(0x0044, &[0x00, 0x30, 0x00, 0x30]);
            let mut cpu = Cpu::new(kind);
            cpu.reset(&mut memory);
            let mut bus = RecordingBus {
                memory,
                fetched: Vec::new(),
                read: Vec::new(),
            };
            let step = cpu.step(&mut bus);
            assert!(matches!(step, Step::Instruction { .. }), "${opcode:02X}");
            let length = 1 + info.mode.operand_len();
            let instruction: Vec<u16> = (ORIGIN..ORIGIN + length).collect();
            assert_eq!(bus.fetched, instruction, "{kind:?} ${opcode:02X}: fetches");
            assert!(
                bus.read
                    .iter()
                    .all(|address| !instruction.contains(address)),
                "{kind:?} ${opcode:02X}: data reads {:04X?}",
                bus.read
            );
        }
    }
}
