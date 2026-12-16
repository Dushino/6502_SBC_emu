//! Tests of the machine: reset, device timing, interrupt wiring, runs,
//! events.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::bus::{BusBuilder, BusEventKind, ItemId};
use crate::cpu::{Halt, InterruptKind, flags};
use crate::test_support::{FakeDevice, FakeState, range};

/// Start of the program in ROM.
const PROGRAM: u16 = 0xC000;
/// NMI handler: `RTI`.
const NMI_HANDLER: u16 = 0xC100;
/// IRQ handler: `RTI`.
const IRQ_HANDLER: u16 = 0xC200;
/// Address of the fake device's registers.
const DEVICE: u16 = 0x8000;

/// A machine with RAM at `$0000-$7FFF`, a fake device at `$8000-$800F` and
/// ROM at `$C000-$FFFF` holding `program` at `$C000` and the vectors.
fn machine_with(kind: CpuKind, program: &[u8]) -> (Machine, Rc<RefCell<FakeState>>) {
    let mut rom = vec![0xEA; 0x4000]; // NOP everywhere
    let at = |address: u16| usize::from(address - 0xC000);
    rom[at(PROGRAM)..at(PROGRAM) + program.len()].copy_from_slice(program);
    rom[at(NMI_HANDLER)] = 0x40;
    rom[at(IRQ_HANDLER)] = 0x40;
    rom[at(0xFFFA)..].copy_from_slice(&[
        NMI_HANDLER as u8,
        (NMI_HANDLER >> 8) as u8,
        PROGRAM as u8,
        (PROGRAM >> 8) as u8,
        IRQ_HANDLER as u8,
        (IRQ_HANDLER >> 8) as u8,
    ]);

    let (device, state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_device(range(DEVICE, 0x800F), device);
    builder.add_rom(range(0xC000, 0xFFFF), rom);
    (Machine::new(kind, builder.build().unwrap()), state)
}

fn machine(program: &[u8]) -> (Machine, Rc<RefCell<FakeState>>) {
    machine_with(CpuKind::Wdc65c02, program)
}

// ---------------------------------------------------------------------------
// Power-on and reset

#[test]
fn power_on_resets_cpu_and_devices() {
    let (machine, device) = machine(&[]);
    assert_eq!(machine.cpu().registers().pc, PROGRAM);
    assert_eq!(machine.cycles(), 7);
    assert_eq!(device.borrow().resets, 1);
    assert_eq!(
        device.borrow().cycles,
        7,
        "the reset sequence takes time too"
    );
}

#[test]
fn reset_keeps_memory_and_resets_devices() {
    // LDA #$5A; STA $0300
    let (mut machine, device) = machine(&[0xA9, 0x5A, 0x8D, 0x00, 0x03, 0xEA]);
    machine.step();
    machine.step();
    machine.step();
    machine.reset();
    assert_eq!(machine.bus().peek(0x0300), 0x5A);
    assert_eq!(machine.cpu().registers().pc, PROGRAM);
    assert_eq!(device.borrow().resets, 2);
}

#[test]
fn reset_selects_bank_0() {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    let mut rom = vec![0xEA; 0x4000];
    rom[0x3FFC] = 0x00;
    rom[0x3FFD] = 0xC0;
    builder.add_rom(range(0xC000, 0xFFFF), rom);
    let mut machine = Machine::new(CpuKind::Wdc65c02, builder.build().unwrap());
    machine.bus_mut().write(0x8200, 0x05);
    assert_eq!(machine.bus().selected_bank(), Some(5));
    machine.reset();
    assert_eq!(machine.bus().selected_bank(), Some(0));
}

// ---------------------------------------------------------------------------
// Device timing

#[test]
fn devices_advance_by_the_cycles_of_each_step() {
    // LDA #$01 (2 cycles); STA $8003 (4 cycles)
    let (mut machine, device) = machine(&[0xA9, 0x01, 0x8D, 0x03, 0x80]);
    assert_eq!(machine.step().cycles(), 2);
    assert_eq!(machine.step().cycles(), 4);
    assert_eq!(device.borrow().cycles, 7 + 2 + 4);
    assert_eq!(device.borrow().registers[3], 0x01);
    assert_eq!(machine.cycles(), 13);
}

#[test]
fn halted_cpu_still_lets_time_pass() {
    // STP
    let (mut machine, device) = machine(&[0xDB]);
    machine.step();
    assert_eq!(machine.cpu().halt(), Some(Halt::Stopped));
    let before = device.borrow().cycles;
    for _ in 0..10 {
        machine.step();
    }
    assert_eq!(device.borrow().cycles, before + 10);
}

#[test]
fn cycles_waiting_for_an_interrupt_are_counted() {
    // NOP; WAI
    let (mut machine, device) = machine(&[0xEA, 0xCB]);
    machine.step();
    machine.step();
    assert_eq!(machine.waiting_cycles(), 0, "NOP and WAI themselves");
    for _ in 0..10 {
        machine.step();
    }
    assert_eq!(machine.waiting_cycles(), 10);
    // An interrupt wakes it (masked: the next instruction runs).
    device.borrow_mut().irq = true;
    machine.step();
    assert_eq!(machine.waiting_cycles(), 10);
    assert_eq!(machine.cpu().halt(), None);

    // STP is not waiting.
    let (mut machine, _) = machine_with(CpuKind::Wdc65c02, &[0xDB]);
    for _ in 0..5 {
        machine.step();
    }
    assert_eq!(machine.waiting_cycles(), 0);
}

// ---------------------------------------------------------------------------
// Interrupts

#[test]
fn device_irq_reaches_the_cpu() {
    // CLI; NOP; NOP
    let (mut machine, device) = machine(&[0x58, 0xEA, 0xEA]);
    machine.step(); // CLI
    machine.step(); // NOP: interrupts now enabled
    assert!(!machine.irq_active());
    device.borrow_mut().irq = true;
    assert!(machine.irq_active());
    assert_eq!(
        machine.step(),
        Step::Interrupt {
            kind: InterruptKind::Irq,
            cycles: 7
        }
    );
    assert_eq!(machine.cpu().registers().pc, IRQ_HANDLER);
}

#[test]
fn irq_button_is_another_input_of_the_wired_and() {
    let (mut machine, _) = machine(&[0x58, 0xEA, 0xEA, 0xEA]);
    machine.step();
    machine.step();
    machine.set_irq_button(true);
    assert!(machine.irq_button());
    assert!(matches!(machine.step(), Step::Interrupt { .. }));
    machine.step(); // RTI
    machine.set_irq_button(false);
    assert!(!machine.irq_active());
    assert!(matches!(machine.step(), Step::Instruction { .. }));
}

#[test]
fn nmi_button_gives_one_interrupt() {
    let (mut machine, _) = machine(&[0xEA, 0xEA, 0xEA]);
    assert_ne!(
        machine.cpu().registers().p & flags::I,
        0,
        "I set after reset"
    );
    machine.trigger_nmi();
    assert_eq!(
        machine.step(),
        Step::Interrupt {
            kind: InterruptKind::Nmi,
            cycles: 7
        }
    );
    machine.step(); // RTI
    assert!(
        matches!(machine.step(), Step::Instruction { .. }),
        "only one NMI"
    );
}

// ---------------------------------------------------------------------------
// Runs

#[test]
fn run_uses_the_cycle_budget() {
    let (mut machine, _) = machine(&[0x80, 0xFE]); // BRA *, 3 cycles each
    let outcome = machine.run(1001);
    assert_eq!(outcome.stop, None);
    assert_eq!(outcome.cycles, 1002, "the last instruction may run over");
    let outcome = machine.run(0);
    assert_eq!(outcome.cycles, 0);
}

#[test]
fn run_stops_at_an_invalid_opcode() {
    // NOP; NOP; reserved opcode $02
    let (mut machine, _) = machine(&[0xEA, 0xEA, 0x02]);
    let outcome = machine.run(1_000_000);
    assert_eq!(outcome.cycles, 4);
    assert_eq!(
        outcome.stop,
        Some(StopReason::InvalidOpcode {
            address: 0xC002,
            opcode: 0x02
        })
    );
    assert_eq!(machine.cpu().registers().pc, 0xC002);
}

// ---------------------------------------------------------------------------
// Events

#[test]
fn bus_events_carry_pc_and_cycle() {
    // NOP; LDA $9000 (unmapped); STA $C000 (ROM)
    let (mut machine, _) = machine(&[0xEA, 0xAD, 0x00, 0x90, 0x8D, 0x00, 0xC0]);
    machine.step();
    machine.step();
    machine.step();
    let events = machine.take_events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].pc, 0xC001);
    assert_eq!(events[0].cycle, 7 + 2);
    let EventKind::Bus(event) = &events[0].kind else {
        panic!("expected a bus event");
    };
    assert_eq!(event.kind, BusEventKind::UnmappedRead);
    assert_eq!(event.address, 0x9000);
    assert_eq!(events[1].pc, 0xC004);
    assert_eq!(events[1].cycle, 7 + 2 + 4);
    assert!(matches!(
        &events[1].kind,
        EventKind::Bus(BusEvent {
            kind: BusEventKind::RomWrite,
            ..
        })
    ));
    assert!(machine.take_events().is_empty());
}

#[test]
fn machine_runs_the_nmos_cpu_too() {
    let (machine, _) = machine_with(CpuKind::Nmos6502, &[]);
    assert_eq!(machine.cpu().kind(), CpuKind::Nmos6502);
}

// ---------------------------------------------------------------------------
// Watched pins

/// A machine with a VIA at `$8000` and `program` in ROM at `$C000`; returns
/// it with the item of the VIA.
fn machine_with_via(program: &[u8]) -> (Machine, ItemId) {
    let mut rom = vec![0xEA; 0x4000];
    rom[..program.len()].copy_from_slice(program);
    rom[0x3FFC..0x3FFE].copy_from_slice(&[0x00, 0xC0]);
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let via = builder.add_device(range(0x8000, 0x800F), Box::new(crate::devices::Via::new()));
    builder.add_rom(range(0xC000, 0xFFFF), rom);
    (
        Machine::new(CpuKind::Wdc65c02, builder.build().unwrap()),
        via,
    )
}

/// Bits of `Via::pin_names`.
const PA0: usize = 0;
const CA1: usize = 16;
const CA2: usize = 17;

#[test]
fn a_pin_changed_by_the_program() {
    // LDA #$01; STA $8003 (DDRA: PA0 output, ORA 0: low); STA $8001 (high)
    let (mut machine, via) = machine_with_via(&[0xA9, 0x01, 0x8D, 0x03, 0x80, 0x8D, 0x01, 0x80]);
    machine.set_pin_watches(&[(via, 1 << PA0)]);
    machine.step(); // LDA
    assert!(machine.take_pin_edges().is_empty());
    let start = machine.cycles();
    machine.step(); // STA DDRA
    assert_eq!(
        machine.take_pin_edges(),
        [PinEdge {
            item: via,
            pin: PA0,
            high: false,
            cycle: start,
            origin: Origin::Machine
        }]
    );
    machine.step(); // STA ORA
    let edges = machine.take_pin_edges();
    assert_eq!(edges.len(), 1);
    assert!(edges[0].high);
}

#[test]
fn pins_changed_together_are_all_recorded_in_order() {
    // LDA #$C1; STA $8003: PA7, PA6 and PA0 become low outputs at once.
    let (mut machine, via) = machine_with_via(&[0xA9, 0xC1, 0x8D, 0x03, 0x80]);
    machine.set_pin_watches(&[(via, 0xC3 | 1 << CA1)]);
    machine.step();
    machine.step();
    let pins: Vec<(usize, bool)> = machine
        .take_pin_edges()
        .iter()
        .map(|edge| (edge.pin, edge.high))
        .collect();
    assert_eq!(
        pins,
        [(0, false), (6, false), (7, false)],
        "not PA1, not CA1"
    );
}

#[test]
fn a_pulse_of_one_cycle_is_caught() {
    // LDA #$0A; STA $800C (PCR: CA2 pulse output); LDA $8001 (pulse)
    let (mut machine, via) = machine_with_via(&[0xA9, 0x0A, 0x8D, 0x0C, 0x80, 0xAD, 0x01, 0x80]);
    machine.set_pin_watches(&[(via, 1 << CA2)]);
    machine.step();
    machine.step();
    assert!(
        machine.take_pin_edges().is_empty(),
        "CA2 becomes a high output"
    );
    let start = machine.cycles();
    machine.step(); // LDA ORA
    let edges = machine.take_pin_edges();
    let seen: Vec<(bool, u64)> = edges.iter().map(|edge| (edge.high, edge.cycle)).collect();
    assert_eq!(
        seen,
        [(false, start), (true, start + 1)],
        "low for one cycle"
    );
}

#[test]
fn a_change_from_outside_is_found_by_polling() {
    let (mut machine, via) = machine_with_via(&[]);
    machine.set_pin_watches(&[(via, 1 << CA1)]);
    let device = machine.bus_mut().device_mut(via).unwrap();
    let via_chip = device
        .as_any_mut()
        .downcast_mut::<crate::devices::Via>()
        .unwrap();
    via_chip.set_control_input(crate::devices::ControlLine::Ca1, false);
    machine.poll_pins();
    let edges = machine.take_pin_edges();
    assert_eq!(edges.len(), 1);
    assert!(edges[0].origin == Origin::Outside && !edges[0].high);
    assert_eq!(edges[0].cycle, machine.cycles());

    // Watched again: the level of the last look stays.
    machine.set_pin_watches(&[(via, 1 << CA1 | 1 << CA2)]);
    machine.poll_pins();
    assert!(machine.take_pin_edges().is_empty());
}

#[test]
fn reset_and_sync_report_nothing() {
    // LDA #$01; STA $8003 (PA0 output, low)
    let (mut machine, via) = machine_with_via(&[0xA9, 0x01, 0x8D, 0x03, 0x80]);
    machine.step();
    machine.step();
    machine.set_pin_watches(&[(via, 1 << PA0)]);
    machine.reset(); // PA0 an input again: high
    machine.poll_pins();
    assert!(machine.take_pin_edges().is_empty(), "RES is not reported");

    let device = machine.bus_mut().device_mut(via).unwrap();
    let via_chip = device
        .as_any_mut()
        .downcast_mut::<crate::devices::Via>()
        .unwrap();
    via_chip.set_port_a_input(0xFE);
    machine.sync_pins();
    machine.poll_pins();
    assert!(
        machine.take_pin_edges().is_empty(),
        "taken as the last look"
    );
}

#[test]
fn without_watches_nothing_is_recorded() {
    let (mut machine, _) = machine_with_via(&[0xA9, 0x01, 0x8D, 0x03, 0x80]);
    machine.step();
    machine.step();
    assert!(machine.take_pin_edges().is_empty());
}
