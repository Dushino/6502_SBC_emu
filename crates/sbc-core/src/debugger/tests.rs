//! Tests of the execution control: every command on small programs,
//! breakpoints, interrupts, `WAI`/`STP` and process switching by banks.

use super::*;
use crate::address::AddressRange;
use crate::bus::BusBuilder;
use crate::cpu::CpuKind;
use crate::formats::{Labels, Segment};
use crate::test_support::range;

/// Subroutines and an interrupt handler (65C02):
///
/// ```text
/// 0200  58        CLI
/// 0201  A9 01     LDA #$01
/// 0203  20 10 02  JSR $0210
/// 0206  A9 02     LDA #$02
/// 0208  80 FE     BRA $0208
/// 0210  E8        INX            ; sub
/// 0211  20 20 02  JSR $0220
/// 0214  E8        INX
/// 0215  60        RTS
/// 0220  C8        INY            ; sub2
/// 0221  60        RTS
/// 0300  E6 10     INC $10        ; NMI and IRQ handler
/// 0302  40        RTI
/// ```
const PROGRAM: [(u16, &[u8]); 4] = [
    (
        0x0200,
        &[0x58, 0xA9, 0x01, 0x20, 0x10, 0x02, 0xA9, 0x02, 0x80, 0xFE],
    ),
    (0x0210, &[0xE8, 0x20, 0x20, 0x02, 0xE8, 0x60]),
    (0x0220, &[0xC8, 0x60]),
    (0x0300, &[0xE6, 0x10, 0x40]),
];

/// A 65C02 (or 6502) with RAM everywhere, `segments` loaded, NMI and IRQ
/// vectors at `$0300` and the reset vector at `$0200`; after reset.
fn machine_with(kind: CpuKind, segments: &[(u16, &[u8])]) -> Machine {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0xFFFF));
    let mut bus = builder.build().unwrap();
    let mut all: Vec<Segment> = segments
        .iter()
        .map(|&(start, data)| Segment {
            start,
            data: data.to_vec(),
        })
        .collect();
    all.push(Segment {
        start: 0xFFFA,
        data: vec![0x00, 0x03, 0x00, 0x02, 0x00, 0x03],
    });
    bus.load(&all, None).unwrap();
    Machine::new(kind, bus)
}

fn program() -> Machine {
    machine_with(CpuKind::Wdc65c02, &PROGRAM)
}

/// Starts `command` and runs it with a large budget.
fn finish(debugger: &mut Debugger, machine: &mut Machine, command: Command) -> RunReport {
    debugger.start(command, machine);
    debugger.run(machine, 100_000)
}

/// Executes `count` instructions with step into.
fn step_into(debugger: &mut Debugger, machine: &mut Machine, count: usize) {
    for _ in 0..count {
        let report = finish(debugger, machine, Command::StepInto);
        assert_eq!(report.stop, Some(Stop::Done));
    }
}

fn pc(machine: &Machine) -> u16 {
    machine.cpu().registers().pc
}

// ---------------------------------------------------------------------------
// Step into, step over, step out

#[test]
fn step_into_executes_one_instruction() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let report = finish(&mut debugger, &mut machine, Command::StepInto);
    assert_eq!(
        report,
        RunReport {
            cycles: 2,
            stop: Some(Stop::Done)
        }
    );
    assert_eq!(pc(&machine), 0x0201);
    assert!(!debugger.is_running(), "paused after the stop");
    assert_eq!(debugger.command(), None);
    step_into(&mut debugger, &mut machine, 2);
    assert_eq!(pc(&machine), 0x0210, "into the subroutine");
}

#[test]
fn step_over_executes_a_subroutine_as_a_whole() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 2);
    assert_eq!(pc(&machine), 0x0203);
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206);
    let registers = machine.cpu().registers();
    assert_eq!((registers.x, registers.y), (2, 1), "both subroutines ran");
    assert_eq!(registers.s, 0xFD, "back at the level of the call");
}

#[test]
fn step_over_another_instruction_is_one_step() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 1);
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0203);
    assert_eq!(machine.cpu().registers().a, 1);
}

#[test]
fn step_out_returns_from_nested_calls() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 3);
    assert_eq!(pc(&machine), 0x0210);
    let report = finish(&mut debugger, &mut machine, Command::StepOut);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206, "after the JSR in the caller");
    let registers = machine.cpu().registers();
    assert_eq!((registers.x, registers.y), (2, 1));

    let mut machine = program();
    step_into(&mut debugger, &mut machine, 5);
    assert_eq!(pc(&machine), 0x0220, "in the inner subroutine");
    finish(&mut debugger, &mut machine, Command::StepOut);
    assert_eq!(pc(&machine), 0x0214);
}

#[test]
fn step_over_brk_executes_the_handler() {
    // 0200 BRK; 0201 signature; 0202 LDA #$07 -- the handler returns to $0202.
    let mut machine = machine_with(
        CpuKind::Wdc65c02,
        &[
            (0x0200, &[0x00, 0xEA, 0xA9, 0x07]),
            (0x0300, &[0xE6, 0x10, 0x40]),
        ],
    );
    let mut debugger = Debugger::new();
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0202);
    assert_eq!(machine.bus().peek(0x0010), 1, "the handler ran");
}

// ---------------------------------------------------------------------------
// Interrupts during the commands

#[test]
fn step_into_enters_an_interrupt_handler() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 1);
    machine.trigger_nmi();
    let report = finish(&mut debugger, &mut machine, Command::StepInto);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(
        pc(&machine),
        0x0300,
        "at the first instruction of the handler"
    );
    assert_eq!(machine.bus().peek(0x0010), 0, "not executed yet");
}

#[test]
fn step_over_executes_interrupts_as_a_whole() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 1);
    machine.trigger_nmi();
    finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(pc(&machine), 0x0203, "the handler, then LDA");
    assert_eq!(machine.bus().peek(0x0010), 1);
    assert_eq!(machine.cpu().registers().a, 1);

    machine.trigger_nmi();
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206, "the handler, then the whole JSR");
    assert_eq!(machine.bus().peek(0x0010), 2);
    assert_eq!(machine.cpu().registers().x, 2);
}

#[test]
fn step_out_is_not_ended_by_the_return_of_an_interrupt() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 3);
    machine.trigger_nmi();
    let report = finish(&mut debugger, &mut machine, Command::StepOut);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206);
    assert_eq!(machine.bus().peek(0x0010), 1);
}

#[test]
fn irq_held_by_a_device_is_entered_by_step_into() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 2); // CLI takes effect after LDA
    machine.set_irq_button(true);
    finish(&mut debugger, &mut machine, Command::StepInto);
    assert_eq!(pc(&machine), 0x0300);
}

// ---------------------------------------------------------------------------
// Run to cursor, run, pause

#[test]
fn run_to_cursor_stops_before_the_instruction() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let report = finish(
        &mut debugger,
        &mut machine,
        Command::RunTo {
            address: 0x0206,
            bank: None,
        },
    );
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206);
    assert_eq!(machine.cpu().registers().a, 1, "LDA #$02 not executed yet");
}

#[test]
fn run_to_cursor_at_the_pc_goes_once_around() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let to_loop = Command::RunTo {
        address: 0x0208,
        bank: None,
    };
    finish(&mut debugger, &mut machine, to_loop);
    assert_eq!(pc(&machine), 0x0208);
    let report = finish(&mut debugger, &mut machine, to_loop);
    assert_eq!(
        report,
        RunReport {
            cycles: 3,
            stop: Some(Stop::Done)
        },
        "one BRA"
    );
}

#[test]
fn run_continues_until_paused() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.command(), Some(Command::Run));
    let report = debugger.run(&mut machine, 1000);
    assert_eq!(report.stop, None);
    assert!(report.cycles >= 1000 && report.cycles < 1010);
    assert!(debugger.is_running());
    debugger.pause();
    assert!(!debugger.is_running());
    assert_eq!(
        debugger.run(&mut machine, 1000),
        RunReport {
            cycles: 0,
            stop: None
        },
        "nothing happens while paused"
    );
}

#[test]
fn a_command_may_take_several_slices() {
    // 0200 JSR $0210; 0203 BRA $0203; 0210 LDX #$FF; DEX; BNE $0212; RTS
    let mut machine = machine_with(
        CpuKind::Wdc65c02,
        &[
            (0x0200, &[0x20, 0x10, 0x02, 0x80, 0xFE]),
            (0x0210, &[0xA2, 0xFF, 0xCA, 0xD0, 0xFD, 0x60]),
        ],
    );
    let mut debugger = Debugger::new();
    debugger.start(Command::StepOver, &machine);
    let first = debugger.run(&mut machine, 100);
    assert_eq!(first.stop, None);
    assert_eq!(debugger.command(), Some(Command::StepOver), "still running");
    let rest = debugger.run(&mut machine, 100_000);
    assert_eq!(rest.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0203);
    assert!(first.cycles + rest.cycles > 1000, "the delay loop ran");
}

// ---------------------------------------------------------------------------
// Breakpoints

#[test]
fn breakpoint_stops_before_the_instruction_and_run_continues_past_it() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let id = debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0220),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        report.stop,
        Some(Stop::Breakpoint {
            id,
            address: 0x0220
        })
    );
    assert_eq!(machine.cpu().registers().y, 0, "INY not executed yet");

    debugger.start(Command::Run, &machine);
    let report = debugger.run(&mut machine, 1000);
    assert_eq!(report.stop, None, "does not stop at the same place again");
    assert_eq!(machine.cpu().registers().y, 1);
}

#[test]
fn disabled_breakpoint_does_not_stop() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let id = debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0220),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    debugger.breakpoints_mut().set_enabled(id, false);
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 1000).stop, None);
}

#[test]
fn breakpoint_inside_a_stepped_over_subroutine_stops() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 2);
    let id = debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0220),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(
        report.stop,
        Some(Stop::Breakpoint {
            id,
            address: 0x0220
        })
    );
}

#[test]
fn breakpoint_in_an_interrupt_handler_stops_step_over() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 1);
    let id = debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0300),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    machine.trigger_nmi();
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert_eq!(
        report.stop,
        Some(Stop::Breakpoint {
            id,
            address: 0x0300
        })
    );
}

#[test]
fn interrupt_at_a_breakpoint_does_not_stop_there_twice() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0201),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(pc(&machine), 0x0201);

    // The interrupt comes before LDA and returns to it: still no stop.
    machine.trigger_nmi();
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 1000).stop, None);
    assert_eq!(machine.bus().peek(0x0010), 1, "the handler ran");
    assert_eq!(machine.cpu().registers().a, 2, "LDA #$01 and LDA #$02 ran");
}

#[test]
fn breakpoint_on_a_label() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let mut labels = Labels::new();
    labels.add("sub2", 0x0220);
    let location = parse_location("sub2").unwrap();
    debugger
        .breakpoints_mut()
        .add(location, None, &labels, machine.bus())
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert!(matches!(
        report.stop,
        Some(Stop::Breakpoint {
            address: 0x0220,
            ..
        })
    ));
}

// ---------------------------------------------------------------------------
// Invalid opcodes, STP, WAI

#[test]
fn invalid_opcode_always_stops() {
    let mut machine = machine_with(CpuKind::Nmos6502, &[(0x0200, &[0xEA, 0x02])]);
    let mut debugger = Debugger::new();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        report,
        RunReport {
            cycles: 2,
            stop: Some(Stop::InvalidOpcode {
                address: 0x0201,
                opcode: 0x02
            })
        }
    );
    assert!(!debugger.is_running());
    let again = finish(&mut debugger, &mut machine, Command::StepInto);
    assert_eq!(again.cycles, 0, "nothing is executed");
    assert!(matches!(again.stop, Some(Stop::InvalidOpcode { .. })));
}

#[test]
fn steps_cannot_complete_after_stp_but_run_lets_time_pass() {
    let mut machine = machine_with(CpuKind::Wdc65c02, &[(0x0200, &[0xDB])]);
    let mut debugger = Debugger::new();
    let report = finish(&mut debugger, &mut machine, Command::StepInto);
    assert_eq!(report.stop, Some(Stop::Done), "STP itself is executed");

    let to_handler = Command::RunTo {
        address: 0x0300,
        bank: None,
    };
    for command in [
        Command::StepInto,
        Command::StepOver,
        Command::StepOut,
        to_handler,
    ] {
        let report = finish(&mut debugger, &mut machine, command);
        assert_eq!(
            report,
            RunReport {
                cycles: 0,
                stop: Some(Stop::CpuStopped)
            },
            "{command:?}"
        );
    }
    debugger.start(Command::Run, &machine);
    let report = debugger.run(&mut machine, 50);
    assert_eq!(report.stop, None);
    assert_eq!(report.cycles, 50, "time passes while stopped");
}

#[test]
fn step_waits_while_the_cpu_waits() {
    // 0200 CLI; 0201 WAI; 0202 NOP
    let wai = [(0x0200, [0x58, 0xCB, 0xEA].as_slice()), PROGRAM[3]];
    let mut machine = machine_with(CpuKind::Wdc65c02, &wai);
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 2);
    assert_eq!(machine.cpu().halt(), Some(Halt::Waiting));

    debugger.start(Command::StepInto, &machine);
    let report = debugger.run(&mut machine, 100);
    assert_eq!(report.stop, None, "waiting for an interrupt");
    assert_eq!(report.cycles, 100);
    machine.trigger_nmi();
    assert_eq!(debugger.run(&mut machine, 100).stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0300, "into the handler");

    // Step over from WAI: the handler runs, then the NOP.
    let mut machine = machine_with(CpuKind::Wdc65c02, &wai);
    step_into(&mut debugger, &mut machine, 2);
    debugger.start(Command::StepOver, &machine);
    assert_eq!(debugger.run(&mut machine, 100).stop, None);
    machine.trigger_nmi();
    assert_eq!(debugger.run(&mut machine, 100).stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0203);
    assert_eq!(machine.bus().peek(0x0010), 1);
}

// ---------------------------------------------------------------------------
// Banks and processes

/// A machine with 4 banks of 16 KiB at `$0000-$3FFF` (the stack page is
/// banked), RAM at `$4000-$7FFF` and `$8300-$FFFF`, the given segments
/// loaded into the given banks, NMI and IRQ vectors at `$9000`, the reset
/// vector at `reset`.
fn banked_machine(reset: u16, segments: &[(u8, u16, &[u8])]) -> Machine {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x3FFF));
    builder.add_ram(range(0x4000, 0x7FFF));
    builder.add_ram(range(0x8300, 0xFFFF));
    let mut bus = builder.build().unwrap();
    for &(bank, start, data) in segments {
        let segment = Segment {
            start,
            data: data.to_vec(),
        };
        bus.load(&[segment], Some(bank)).unwrap();
    }
    let [low, high] = reset.to_le_bytes();
    let vectors = Segment {
        start: 0xFFFA,
        data: vec![0x00, 0x90, low, high, 0x00, 0x90],
    };
    bus.load(&[vectors], Some(0)).unwrap();
    Machine::new(CpuKind::Wdc65c02, bus)
}

#[test]
fn breakpoint_limited_to_a_bank() {
    // 8300 LDA #1; STA $8200; JSR $0400; LDA #2; STA $8200; JSR $0400; BRA *
    // Banks 1 and 2: 0400 INX; RTS
    let main: &[u8] = &[
        0xA9, 0x01, 0x8D, 0x00, 0x82, 0x20, 0x00, 0x04, 0xA9, 0x02, 0x8D, 0x00, 0x82, 0x20, 0x00,
        0x04, 0x80, 0xFE,
    ];
    let task: &[u8] = &[0xE8, 0x60];
    let segments = [(0, 0x8300, main), (1, 0x0400, task), (2, 0x0400, task)];

    let mut machine = banked_machine(0x8300, &segments);
    let mut debugger = Debugger::new();
    debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0400),
            Some(2),
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert!(matches!(report.stop, Some(Stop::Breakpoint { .. })));
    assert_eq!(machine.bus().selected_bank(), Some(2));
    assert_eq!(machine.cpu().registers().x, 1, "passed through bank 1");

    let mut machine = banked_machine(0x8300, &segments);
    let mut debugger = Debugger::new();
    debugger
        .breakpoints_mut()
        .add(
            Location::Address(0x0400),
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        machine.bus().selected_bank(),
        Some(1),
        "any bank: the first"
    );

    let mut machine = banked_machine(0x8300, &segments);
    let mut debugger = Debugger::new();
    let to_task_2 = Command::RunTo {
        address: 0x0400,
        bank: Some(2),
    };
    assert_eq!(
        finish(&mut debugger, &mut machine, to_task_2).stop,
        Some(Stop::Done)
    );
    assert_eq!(machine.bus().selected_bank(), Some(2));
}

/// Two processes running the same code in banks 1 and 2, each with its own
/// stack page; an NMI handler switches between them (a tiny scheduler):
///
/// ```text
/// banks 1, 2:
/// 0400  20 10 04  JSR $0410
/// 0403  E8        INX
/// 0404  80 FA     BRA $0400
/// 0410  C8        INY
/// 0411  60        RTS
///
/// 9000  48        PHA               ; save the registers on the own stack
/// 9001  DA        PHX
/// 9002  BA        TSX
/// 9003  8A        TXA
/// 9004  AE 00 40  LDX CURRENT
/// 9007  9D 01 40  STA SAVED_S,X     ; S of the current process
/// 900A  8A        TXA
/// 900B  49 03     EOR #$03          ; the other process: 1 <-> 2
/// 900D  8D 00 40  STA CURRENT
/// 9010  8D 00 82  STA MBANK         ; its bank, with its stack page
/// 9013  AA        TAX
/// 9014  BD 01 40  LDA SAVED_S,X
/// 9017  AA        TAX
/// 9018  9A        TXS
/// 9019  FA        PLX
/// 901A  68        PLA
/// 901B  40        RTI
/// ```
///
/// Process 2 is suspended inside the subroutine, at `$0410`: its stack
/// holds the return address of the `JSR` and the interrupt frame with the
/// saved X and A. Process 1 (bank 1 selected) starts at `pc` with the
/// stack pointer `s` and `stack` on its stack page from `$01FF` down.
fn scheduler(pc: u16, s: u8, stack: &[u8]) -> Machine {
    let task: &[u8] = &[
        0x20, 0x10, 0x04, 0xE8, 0x80, 0xFA, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xC8, 0x60,
    ];
    let handler: &[u8] = &[
        0x48, 0xDA, 0xBA, 0x8A, 0xAE, 0x00, 0x40, 0x9D, 0x01, 0x40, 0x8A, 0x49, 0x03, 0x8D, 0x00,
        0x40, 0x8D, 0x00, 0x82, 0xAA, 0xBD, 0x01, 0x40, 0xAA, 0x9A, 0xFA, 0x68, 0x40,
    ];
    // $01F9: X, A, P, PCL, PCH (of $0410), return address $0402 of the JSR.
    let stack_2: &[u8] = &[0x00, 0x00, 0x20, 0x10, 0x04, 0x02, 0x04];
    // CURRENT = 1; SAVED_S of process 2 = $F8.
    let variables: &[u8] = &[0x01, 0x00, 0x00, 0xF8];
    let mut segments = vec![
        (1, 0x0400, task),
        (2, 0x0400, task),
        (2, 0x01F9, stack_2),
        (0, 0x9000, handler),
        (0, 0x4000, variables),
    ];
    if !stack.is_empty() {
        segments.push((1, 0x0200 - stack.len() as u16, stack));
    }
    let mut machine = banked_machine(0x0400, &segments);
    machine.bus_mut().write(0x8200, 1);
    let mut registers = machine.cpu().registers();
    registers.pc = pc;
    registers.s = s;
    machine.cpu_mut().set_registers(registers);
    machine
}

#[test]
fn step_over_is_not_ended_by_the_same_code_in_another_process() {
    let mut machine = scheduler(0x0400, 0xFF, &[]);
    let mut debugger = Debugger::new();
    machine.trigger_nmi();
    debugger.start(Command::StepOver, &machine);

    // The scheduler switches to process 2, which soon returns to $0403
    // with S = $FF too, but on its own stack.
    let report = debugger.run(&mut machine, 300);
    assert_eq!(report.stop, None);
    assert_eq!(machine.bus().selected_bank(), Some(2));

    machine.trigger_nmi();
    let report = debugger.run(&mut machine, 10_000);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0403);
    assert_eq!(machine.bus().selected_bank(), Some(1));
    assert_eq!(machine.cpu().registers().s, 0xFF);
}

#[test]
fn step_out_is_not_ended_by_another_process() {
    // Process 1 inside the subroutine: return address $0402 on its stack.
    let mut machine = scheduler(0x0410, 0xFD, &[0x02, 0x04]);
    let mut debugger = Debugger::new();
    machine.trigger_nmi();
    debugger.start(Command::StepOut, &machine);
    let report = debugger.run(&mut machine, 300);
    assert_eq!(report.stop, None, "process 2's RTS does not count");
    assert_eq!(machine.bus().selected_bank(), Some(2));

    machine.trigger_nmi();
    let report = debugger.run(&mut machine, 10_000);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0403);
    assert_eq!(machine.bus().selected_bank(), Some(1));
}

// ---------------------------------------------------------------------------
// Watchpoints

/// ```text
/// 0200  A9 41     LDA #$41
/// 0202  8D 00 81  STA $8100
/// 0205  AD 00 81  LDA $8100
/// 0208  80 FE     BRA $0208
/// ```
const STORE_LOAD: [(u16, &[u8]); 1] = [(
    0x0200,
    &[0xA9, 0x41, 0x8D, 0x00, 0x81, 0xAD, 0x00, 0x81, 0x80, 0xFE],
)];

fn watch(
    debugger: &mut Debugger,
    machine: &Machine,
    start: u16,
    end: Option<u16>,
    kind: WatchKind,
) -> WatchpointId {
    debugger
        .watchpoints_mut()
        .add(
            Location::Address(start),
            end.map(Location::Address),
            kind,
            None,
            &Labels::new(),
            machine.bus(),
        )
        .unwrap()
}

#[test]
fn write_watchpoint_stops_after_the_instruction() {
    let mut machine = machine_with(CpuKind::Wdc65c02, &STORE_LOAD);
    let mut debugger = Debugger::new();
    let id = watch(&mut debugger, &machine, 0x8100, None, WatchKind::Write);
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        report.stop,
        Some(Stop::Watchpoint {
            id,
            access: Access {
                kind: AccessKind::Write,
                address: 0x8100,
                value: 0x41,
                bank: None
            }
        })
    );
    assert_eq!(pc(&machine), 0x0205, "the STA is executed");
    assert!(machine.bus().accesses().is_empty(), "the log is off again");

    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 1000).stop, None, "the LDA reads");
}

#[test]
fn read_and_access_watchpoints() {
    let mut machine = machine_with(CpuKind::Wdc65c02, &STORE_LOAD);
    let mut debugger = Debugger::new();
    watch(&mut debugger, &machine, 0x8100, None, WatchKind::Read);
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(pc(&machine), 0x0208, "after the LDA");

    let mut machine = machine_with(CpuKind::Wdc65c02, &STORE_LOAD);
    let mut debugger = Debugger::new();
    watch(
        &mut debugger,
        &machine,
        0x8000,
        Some(0x81FF),
        WatchKind::Access,
    );
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(pc(&machine), 0x0205, "after the STA");
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(pc(&machine), 0x0208, "after the LDA");
}

#[test]
fn fetching_instructions_does_not_trigger_read_watchpoints() {
    let mut machine = machine_with(CpuKind::Wdc65c02, &STORE_LOAD);
    let mut debugger = Debugger::new();
    watch(
        &mut debugger,
        &machine,
        0x0200,
        Some(0x0209),
        WatchKind::Read,
    );
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 1000).stop, None);
}

#[test]
fn stack_accesses_trigger_watchpoints() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    watch(
        &mut debugger,
        &machine,
        0x0100,
        Some(0x01FF),
        WatchKind::Write,
    );
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert!(matches!(
        report.stop,
        Some(Stop::Watchpoint {
            access: Access {
                address: 0x01FD,
                value: 0x02,
                ..
            },
            ..
        })
    ));
    assert_eq!(pc(&machine), 0x0210, "after the JSR");
}

#[test]
fn disabled_watchpoint_does_not_stop_and_stops_steps_when_enabled() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let id = watch(
        &mut debugger,
        &machine,
        0x0100,
        Some(0x01FF),
        WatchKind::Write,
    );
    debugger.watchpoints_mut().set_enabled(id, false);
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 1000).stop, None);

    let mut machine = program();
    debugger.watchpoints_mut().set_enabled(id, true);
    step_into(&mut debugger, &mut machine, 2);
    let report = finish(&mut debugger, &mut machine, Command::StepOver);
    assert!(
        matches!(report.stop, Some(Stop::Watchpoint { .. })),
        "the JSR writes the stack"
    );
}

#[test]
fn watchpoint_limited_to_a_bank() {
    // 8300 LDA #1; STA $8200; STA $10; LDA #2; STA $8200; STA $10; BRA *
    let main: &[u8] = &[
        0xA9, 0x01, 0x8D, 0x00, 0x82, 0x85, 0x10, 0xA9, 0x02, 0x8D, 0x00, 0x82, 0x85, 0x10, 0x80,
        0xFE,
    ];
    let mut machine = banked_machine(0x8300, &[(0, 0x8300, main)]);
    let mut debugger = Debugger::new();
    debugger
        .watchpoints_mut()
        .add(
            Location::Address(0x0010),
            None,
            WatchKind::Write,
            Some(2),
            &Labels::new(),
            machine.bus(),
        )
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    let Some(Stop::Watchpoint { access, .. }) = report.stop else {
        panic!("expected a watchpoint, got {:?}", report.stop);
    };
    assert_eq!((access.value, access.bank), (2, Some(2)));
    assert_eq!(pc(&machine), 0x830E);
}

// ---------------------------------------------------------------------------
// Events and messages

/// A machine with RAM at `$0000-$7FFF` and ROM at `$F000-$FFFF` holding
/// `code` at `$F000`, reset vector `$F000`, NMI and IRQ vectors `$F010`
/// (an `RTI` there), and `device` at `$8100-$81FF` if given.
fn rom_machine(code: &[u8], device: Option<Box<dyn crate::bus::Device>>) -> Machine {
    let mut rom = vec![0xEA; 0x1000];
    rom[..code.len()].copy_from_slice(code);
    rom[0x010] = 0x40;
    rom[0xFFA..].copy_from_slice(&[0x10, 0xF0, 0x00, 0xF0, 0x10, 0xF0]);
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    if let Some(device) = device {
        builder.add_device(range(0x8100, 0x81FF), device);
    }
    builder.add_rom(range(0xF000, 0xFFFF), rom);
    Machine::new(CpuKind::Wdc65c02, builder.build().unwrap())
}

/// ```text
/// F000  AD 00 90  LDA $9000      ; unmapped read
/// F003  8D 00 F8  STA $F800      ; write to ROM
/// F006  8D 00 90  STA $9000      ; unmapped write
/// F009  00 EA     BRK            ; to the RTI at $F010, back to $F00B
/// F00B  DB        STP
/// ```
const EVENTS: [u8; 12] = [
    0xAD, 0x00, 0x90, 0x8D, 0x00, 0xF8, 0x8D, 0x00, 0x90, 0x00, 0xEA, 0xDB,
];

fn texts(debugger: &Debugger) -> Vec<String> {
    debugger
        .messages()
        .iter()
        .map(|message| format!("${:04X} {}", message.pc, message.text()))
        .collect()
}

#[test]
fn events_write_messages_by_default_without_stopping() {
    let mut machine = rom_machine(&EVENTS, None);
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    let report = debugger.run(&mut machine, 1000);
    assert_eq!(report.stop, None, "nothing stops by default");
    assert_eq!(machine.cpu().halt(), Some(Halt::Stopped));
    assert_eq!(
        texts(&debugger),
        [
            "$F000 read of $9000, where nothing can be read",
            "$F003 write to ROM at $F800",
            "$F006 write to $9000, where nothing is connected",
            "$F00B STP: the CPU is stopped until reset",
        ],
        "no message for BRK by default"
    );
    let first = debugger.messages().iter().next().unwrap();
    assert_eq!(first.cycle, 7, "after the reset sequence");
    assert_eq!(first.addresses(), Some(AddressRange::single(0x9000)));
}

/// A loop like the one of a BIOS that copies a page too many.
///
/// ```text
/// F000  A2 00     LDX #$00
/// F002  9D 00 F8  STA $F800,X
/// F005  E8        INX
/// F006  D0 FA     BNE $F002
/// F008  DB        STP
/// ```
#[test]
fn a_loop_writing_to_a_page_of_rom_writes_one_message() {
    let code = [0xA2, 0x00, 0x9D, 0x00, 0xF8, 0xE8, 0xD0, 0xFA, 0xDB];
    let mut machine = rom_machine(&code, None);
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 10_000);
    assert_eq!(
        texts(&debugger),
        [
            "$F002 write to ROM at $F800-$F8FF",
            "$F008 STP: the CPU is stopped until reset",
        ]
    );
    assert_eq!(debugger.messages().iter().next().unwrap().count, 256);
}

#[test]
fn events_set_to_stop_stop_after_the_instruction() {
    let stop = EventSetting {
        message: true,
        stop: true,
    };
    let cases = [
        (Event::UnmappedAccess, 0xF003),
        (Event::RomWrite, 0xF006),
        (Event::Brk, 0xF010),
        (Event::Stp, 0xF00C),
    ];
    for (event, stopped_at) in cases {
        let mut machine = rom_machine(&EVENTS, None);
        let mut debugger = Debugger::new();
        debugger.settings_mut().set(event, stop);
        let report = finish(&mut debugger, &mut machine, Command::Run);
        assert_eq!(report.stop, Some(Stop::Event(event)), "{event:?}");
        assert_eq!(pc(&machine), stopped_at, "{event:?}");
        assert_eq!(debugger.messages().last().unwrap().event, event);
    }
}

#[test]
fn events_without_message_are_silent() {
    let mut machine = rom_machine(&EVENTS, None);
    let mut debugger = Debugger::new();
    let quiet = EventSetting {
        message: false,
        stop: false,
    };
    debugger.settings_mut().set(Event::UnmappedAccess, quiet);
    debugger.settings_mut().set(Event::RomWrite, quiet);
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 1000);
    assert_eq!(
        texts(&debugger),
        ["$F00B STP: the CPU is stopped until reset"]
    );
}

#[test]
fn invalid_opcode_writes_a_message() {
    let mut machine = machine_with(CpuKind::Nmos6502, &[(0x0200, &[0x02])]);
    let mut debugger = Debugger::new();
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        texts(&debugger),
        ["$0200 undocumented or reserved opcode $02"]
    );
}

#[test]
fn repeated_warnings_are_counted() {
    // F000 LDA $9000; BRA $F000
    let mut machine = rom_machine(&[0xAD, 0x00, 0x90, 0x80, 0xFB], None);
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 700); // 100 rounds of 7 cycles
    assert_eq!(debugger.messages().len(), 1);
    assert_eq!(debugger.messages().last().unwrap().count, 100);
}

#[test]
fn device_warnings_name_the_device() {
    use crate::devices::Acia;
    use crate::serial::TerminalLink;

    // F000 LDA #$0B; STA $8102 (command: DTR, transmitter on)
    // F005 LDA #$1F; STA $8103 (control: 19200 baud 8N1)
    // F00A LDA #'A'; STA $8100; STA $8100 (too early); BRA *
    let code = [
        0xA9, 0x0B, 0x8D, 0x02, 0x81, 0xA9, 0x1F, 0x8D, 0x03, 0x81, 0xA9, 0x41, 0x8D, 0x00, 0x81,
        0x8D, 0x00, 0x81, 0x80, 0xFE,
    ];
    let (link, _buffer) = TerminalLink::new();
    let acia = Box::new(Acia::new(1_000_000, Box::new(link)));
    let mut machine = rom_machine(&code, Some(acia));
    let mut debugger = Debugger::new();
    debugger.settings_mut().set(
        Event::AciaTransmitOverrun,
        EventSetting {
            message: true,
            stop: true,
        },
    );
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(report.stop, Some(Stop::Event(Event::AciaTransmitOverrun)));
    assert_eq!(pc(&machine), 0xF012, "after the second STA");
    let message = debugger.messages().last().unwrap();
    assert_eq!(message.pc, 0xF00F);
    assert!(
        message
            .text()
            .starts_with("6551 ACIA $8100-$81FF: byte $41 written"),
        "{}",
        message.text()
    );
}

#[test]
fn events_outside_a_run_become_messages_without_a_stop() {
    let mut machine = rom_machine(&EVENTS, None);
    let mut debugger = Debugger::new();
    debugger.settings_mut().set(
        Event::UnmappedAccess,
        EventSetting {
            message: true,
            stop: true,
        },
    );
    machine.step(); // LDA $9000, not through the debugger
    debugger.collect_events(&mut machine);
    assert_eq!(debugger.messages().len(), 1);
    assert!(!debugger.is_running());
}

// ---------------------------------------------------------------------------
// Trace, stopwatch, power cycle

#[test]
fn trace_keeps_instructions_and_interrupts_with_the_registers_before() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 2);
    machine.trigger_nmi();
    step_into(&mut debugger, &mut machine, 2);

    let entries: Vec<&TraceEntry> = debugger.trace().iter().collect();
    assert_eq!(entries.len(), 4);
    let kind = CpuKind::Wdc65c02;
    let texts: Vec<String> = entries
        .iter()
        .map(|entry| match entry.instruction(kind) {
            Some(instruction) => instruction.text(&Labels::new()),
            None => format!("{:?}", entry.kind),
        })
        .collect();
    assert_eq!(texts, ["CLI", "LDA #$01", "Interrupt(Nmi)", "INC $10"]);
    assert_eq!(entries[1].registers.a, 0, "A before LDA");
    assert_eq!(entries[2].registers.pc, 0x0203, "where the NMI came");
    assert_eq!(entries[0].cycle, 7);
    assert_eq!(entries[1].cycle, 9);
}

#[test]
fn trace_keeps_the_bytes_before_the_instruction_changed_them() {
    // 0200 INC $0201 -- increments its own operand
    let mut machine = machine_with(CpuKind::Wdc65c02, &[(0x0200, &[0xEE, 0x01, 0x02])]);
    let mut debugger = Debugger::new();
    step_into(&mut debugger, &mut machine, 1);
    let entry = debugger.trace().iter().next().unwrap();
    assert_eq!(
        entry.kind,
        TraceKind::Instruction {
            bytes: [0xEE, 0x01, 0x02]
        }
    );
    assert_eq!(machine.bus().peek(0x0201), 0x02, "changed afterwards");
}

#[test]
fn waiting_is_not_traced() {
    let wai = [(0x0200, [0x58, 0xCB, 0xEA].as_slice())];
    let mut machine = machine_with(CpuKind::Wdc65c02, &wai);
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 100);
    assert_eq!(debugger.trace().len(), 2, "CLI and WAI only");
}

#[test]
fn stopwatch_measures_between_two_points() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    debugger.stopwatch_mut().reset(machine.cycles());
    finish(
        &mut debugger,
        &mut machine,
        Command::RunTo {
            address: 0x0206,
            bank: None,
        },
    );
    // CLI 2, LDA 2, JSR 6, INX 2, JSR 6, INY 2, RTS 6, INX 2, RTS 6
    assert_eq!(debugger.stopwatch().elapsed(machine.cycles()), 34);
}

#[test]
fn power_cycle_keeps_points_and_finds_labels_again() {
    let mut machine = program();
    let mut debugger = Debugger::new();
    let mut labels = Labels::new();
    labels.add("sub2", 0x0220);
    labels.add("counter", 0x0010);
    let breakpoint = debugger
        .breakpoints_mut()
        .add(
            parse_location("sub2").unwrap(),
            None,
            &labels,
            machine.bus(),
        )
        .unwrap();
    let watchpoint = debugger
        .watchpoints_mut()
        .add(
            parse_location("counter").unwrap(),
            None,
            WatchKind::Write,
            None,
            &labels,
            machine.bus(),
        )
        .unwrap();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 5);
    debugger.stopwatch_mut().reset(5);
    assert!(!debugger.trace().is_empty());

    let mut rebuilt = Labels::new();
    rebuilt.add("sub2", 0x0221);
    let lost = debugger.power_cycled(&rebuilt, &machine);
    assert_eq!(
        lost,
        Lost {
            breakpoints: vec![],
            watchpoints: vec![watchpoint],
            pins: vec![],
        }
    );
    assert!(!debugger.is_running());
    assert!(debugger.trace().is_empty());
    assert_eq!(debugger.stopwatch().elapsed(7), 7);
    assert_eq!(
        debugger.breakpoints().get(breakpoint).unwrap().address(),
        Some(0x0221)
    );
}

#[test]
fn a_load_failure_is_a_message_without_a_stop() {
    let machine = program();
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    debugger.report_load_failure(&machine, "program `a.com`: not found".to_string());
    assert!(debugger.is_running(), "the program goes on");
    let message = debugger.messages().last().expect("a message");
    assert_eq!(message.event, Event::LoadFailed);
    assert_eq!(message.pc, pc(&machine));
    assert_eq!(message.text(), "program `a.com`: not found");

    debugger.settings_mut().set(
        Event::LoadFailed,
        EventSetting {
            message: false,
            stop: false,
        },
    );
    debugger.report_load_failure(&machine, "another".to_string());
    assert_eq!(debugger.messages().len(), 1, "switched off");
}

// ---------------------------------------------------------------------------
// Pin points

/// A machine with a VIA at `$8000`, RAM below and above, `program` at
/// `$0200` (the reset vector); returns it with the item of the VIA.
fn machine_with_via(program: &[u8]) -> (Machine, ItemId) {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let via = builder.add_device(range(0x8000, 0x800F), Box::new(crate::devices::Via::new()));
    builder.add_ram(range(0x8010, 0xFFFF));
    let mut bus = builder.build().unwrap();
    bus.load(
        &[
            Segment {
                start: 0x0200,
                data: program.to_vec(),
            },
            Segment {
                start: 0xFFFA,
                data: vec![0x00, 0x03, 0x00, 0x02, 0x00, 0x03],
            },
        ],
        None,
    )
    .unwrap();
    (Machine::new(CpuKind::Wdc65c02, bus), via)
}

/// `LDA #$01; STA $8003` (PA0 output, low); `STA $8001` (PA0 high); then
/// `BRA *`.
const PA0_PROGRAM: [u8; 10] = [0xA9, 0x01, 0x8D, 0x03, 0x80, 0x8D, 0x01, 0x80, 0x80, 0xFE];

#[test]
fn a_pin_point_stops_after_the_instruction_that_changed_the_pin() {
    let (mut machine, via) = machine_with_via(&PA0_PROGRAM);
    let mut debugger = Debugger::new();
    let id = debugger
        .pin_points_mut()
        .add(machine.bus(), via, "PA0", Edge::Rising)
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::Run);
    let Some(Stop::Pin { id: hit, edge }) = report.stop else {
        panic!("{report:?}");
    };
    assert_eq!(hit, id);
    assert!(edge.high && edge.origin == crate::machine::Origin::Machine);
    assert_eq!(
        pc(&machine),
        0x0208,
        "after STA $8001, not after STA $8003 (falling)"
    );
}

#[test]
fn any_edge_and_disabled_points() {
    let (mut machine, via) = machine_with_via(&PA0_PROGRAM);
    let mut debugger = Debugger::new();
    let id = debugger
        .pin_points_mut()
        .add(machine.bus(), via, "PA0", Edge::Any)
        .unwrap();
    finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(pc(&machine), 0x0205, "the falling edge of STA $8003");
    debugger.pin_points_mut().set_enabled(id, false);
    let report = finish(&mut debugger, &mut machine, Command::Run);
    assert_eq!(report.stop, None, "runs on without the point");
}

#[test]
fn a_pin_changed_from_outside_stops_before_the_next_instruction() {
    // BRA *
    let (mut machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut debugger = Debugger::new();
    debugger
        .pin_points_mut()
        .add(machine.bus(), via, "CA1", Edge::Falling)
        .unwrap();
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 100).stop, None);
    // A click in the VIA window while running.
    let chip = machine.bus_mut().device_mut(via).unwrap();
    let chip = chip
        .as_any_mut()
        .downcast_mut::<crate::devices::Via>()
        .unwrap();
    chip.set_control_input(crate::devices::ControlLine::Ca1, false);
    let report = debugger.run(&mut machine, 100);
    assert_eq!(report.cycles, 0, "nothing executed");
    let Some(Stop::Pin { edge, .. }) = report.stop else {
        panic!("{report:?}");
    };
    assert_eq!(edge.origin, crate::machine::Origin::Outside);
    assert!(!debugger.is_running());
}

#[test]
fn a_change_made_while_paused_does_not_stop() {
    let (mut machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut debugger = Debugger::new();
    debugger
        .pin_points_mut()
        .add(machine.bus(), via, "CA1", Edge::Any)
        .unwrap();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 100);
    debugger.pause();
    let chip = machine.bus_mut().device_mut(via).unwrap();
    let chip = chip
        .as_any_mut()
        .downcast_mut::<crate::devices::Via>()
        .unwrap();
    chip.set_control_input(crate::devices::ControlLine::Ca1, false);
    debugger.start(Command::Run, &machine);
    assert_eq!(debugger.run(&mut machine, 100).stop, None);
}

#[test]
fn pin_points_are_checked_when_added_and_after_a_power_cycle() {
    let (machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut points = PinPoints::new();
    assert_eq!(
        points.add(machine.bus(), via, "PZ9", Edge::Any),
        Err(PinPointError::NoPin("PZ9".to_string()))
    );
    let id = points.add(machine.bus(), via, "IRQ", Edge::Rising).unwrap();
    assert_eq!(points.get(id).unwrap().device, "6522 VIA ($8000-$800F)");
    let again = points
        .add(machine.bus(), via, "IRQ", Edge::Falling)
        .unwrap();
    assert_eq!((again, points.len()), (id, 1), "the same point, a new edge");
    assert_eq!(points.get(id).unwrap().edge, Edge::Falling);
    assert_eq!(points.watches(), [(via, 1 << 20)]);

    // The new machine has RAM where the VIA was.
    let other = machine_with(CpuKind::Wdc65c02, &[]);
    assert_eq!(points.resolve(other.bus()), [id]);
    assert_eq!(points.get(id).unwrap().index, None);
    assert!(points.watches().is_empty());
    assert_eq!(points.resolve(machine.bus()), Vec::<PinPointId>::new());
}

// ---------------------------------------------------------------------------
// Stepping by source lines

/// The source lines of [`PROGRAM`]: `CLI`; `LDA #$01` with `JSR sub`;
/// `LDA #$02`; `BRA`; in `sub` `INX` with `JSR sub2`, and `INX` with
/// `RTS`; the handler. `sub2` has no source lines.
fn with_lines() -> Debugger {
    let mut debugger = Debugger::new();
    debugger.set_line_starts(LineStarts::new([
        0x0200, 0x0201, 0x0206, 0x0208, 0x0210, 0x0214, 0x0300,
    ]));
    debugger
}

#[test]
fn step_line_goes_into_calls_and_through_code_without_lines() {
    let mut machine = program();
    let mut debugger = with_lines();
    step_into(&mut debugger, &mut machine, 1);
    assert_eq!(pc(&machine), 0x0201);
    let report = finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0210, "the first line of the subroutine");
    // `sub2` has no lines: it runs through, to the next line of `sub`.
    finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(pc(&machine), 0x0214);
    assert_eq!(machine.cpu().registers().y, 1, "sub2 ran");
    // The last line of `sub` returns into the middle of a line of the
    // caller: on to the next line there.
    finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(pc(&machine), 0x0206);
}

#[test]
fn step_over_line_executes_calls_and_interrupts_as_a_whole() {
    let mut machine = program();
    let mut debugger = with_lines();
    step_into(&mut debugger, &mut machine, 1);
    let report = finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0206, "the whole line with its call");
    let registers = machine.cpu().registers();
    assert_eq!((registers.a, registers.x, registers.y), (1, 2, 1));

    // An interrupt before the first instruction of the line: the handler
    // runs as a whole, then the line.
    machine.trigger_nmi();
    let report = finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0208);
    assert_eq!(machine.bus().peek(0x0010), 1, "the handler ran");
    assert_eq!(machine.cpu().registers().a, 2, "and the line");
}

#[test]
fn step_line_enters_a_handler_with_lines_and_a_breakpoint_stops_it() {
    let mut machine = program();
    let mut debugger = with_lines();
    step_into(&mut debugger, &mut machine, 1);
    machine.trigger_nmi();
    finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(pc(&machine), 0x0300, "into the handler");

    let mut machine = program();
    let mut debugger = with_lines();
    step_into(&mut debugger, &mut machine, 1);
    let labels = Labels::new();
    debugger
        .breakpoints_mut()
        .add(Location::Address(0x0211), None, &labels, machine.bus())
        .unwrap();
    let report = finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(pc(&machine), 0x0210);
    assert_eq!(report.stop, Some(Stop::Done));
    let report = finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert!(matches!(
        report.stop,
        Some(Stop::Breakpoint {
            address: 0x0211,
            ..
        })
    ));
}

/// A call made as a jump (plan step 51): `sub` ends with `JMP sub2`.
#[test]
fn step_over_line_goes_over_a_call_made_as_a_jump() {
    // 0200 JSR $0210; 0203 LDX #$05; 0210 LDA #$01, JMP $0220;
    // 0220 INY, INY, RTS.
    let mut machine = machine_with(
        CpuKind::Wdc65c02,
        &[
            (0x0200, &[0x20, 0x10, 0x02, 0xA2, 0x05, 0x80, 0xFE]),
            (0x0210, &[0xA9, 0x01, 0x4C, 0x20, 0x02]),
            (0x0220, &[0xC8, 0xC8, 0x60]),
        ],
    );
    let mut debugger = Debugger::new();
    let starts = LineStarts::new([0x0200, 0x0203, 0x0205, 0x0210, 0x0220, 0x0221]);
    debugger.set_line_starts(starts);
    let in_sub = |debugger: &mut Debugger, machine: &mut Machine| {
        machine.reset();
        // The reset, if it is a step of its own, and the JSR.
        while pc(machine) != 0x0210 {
            step_into(debugger, machine, 1);
        }
    };

    // Without being told, the jump is a jump.
    in_sub(&mut debugger, &mut machine);
    finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert_eq!(pc(&machine), 0x0220);

    debugger.set_jump_calls(vec![(0x0212, 0x0220)]);
    in_sub(&mut debugger, &mut machine);
    let y = machine.cpu().registers().y;
    let report = finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert_eq!(report.stop, Some(Stop::Done));
    assert_eq!(pc(&machine), 0x0203, "back in the caller of `sub`");
    assert_eq!(machine.cpu().registers().y, y + 2, "sub2 ran");

    // Step into goes in.
    in_sub(&mut debugger, &mut machine);
    finish(&mut debugger, &mut machine, Command::StepLine);
    assert_eq!(pc(&machine), 0x0220);

    // Returned into the middle of a line: on to the next one.
    debugger.set_line_starts(LineStarts::new([0x0200, 0x0205, 0x0210, 0x0220]));
    in_sub(&mut debugger, &mut machine);
    finish(&mut debugger, &mut machine, Command::StepOverLine);
    assert_eq!(pc(&machine), 0x0205);
}
