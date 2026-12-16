//! Tests of the execution control: every command on small programs,
//! breakpoints, interrupts, `WAI`/`STP` and process switching by banks.

use super::*;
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
