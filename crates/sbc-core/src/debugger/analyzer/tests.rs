//! Tests of the logic analyser: recording through the debugger on small
//! programs with a VIA, the ring buffer, the trigger, power cycles and the
//! VCD export.

use super::*;
use crate::bus::BusBuilder;
use crate::cpu::CpuKind;
use crate::debugger::{Command, Debugger, RunReport, Stop};
use crate::devices::{ControlLine, Via};
use crate::formats::Segment;
use crate::test_support::range;

/// A machine with a VIA at `$8000`, RAM below and above, `program` at
/// `$0200` (the reset vector); returns it with the item of the VIA.
fn machine_with_via(program: &[u8]) -> (Machine, ItemId) {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let via = builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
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

/// A machine with RAM only (another configuration after a power cycle).
fn machine_without_via() -> Machine {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0xFFFF));
    Machine::new(CpuKind::Wdc65c02, builder.build().unwrap())
}

/// The VIA of the machine, e.g. to switch an input as its window does.
fn chip(machine: &mut Machine, item: ItemId) -> &mut Via {
    machine
        .bus_mut()
        .device_mut(item)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<Via>()
        .unwrap()
}

/// Starts the program and runs it for `cycles` cycles (or until it
/// stops).
fn run(debugger: &mut Debugger, machine: &mut Machine, cycles: u64) -> RunReport {
    debugger.start(Command::Run, machine);
    debugger.run(machine, cycles)
}

/// The recorded pin changes: cycle, PC, channel, level, cause.
fn pins(recording: &Recording) -> Vec<(u64, u16, u16, bool, Cause)> {
    recording
        .entries()
        .iter()
        .filter_map(|entry| match entry.what {
            What::Pin {
                channel,
                high,
                cause,
            } => Some((entry.cycle, entry.pc, channel, high, cause)),
            _ => None,
        })
        .collect()
}

/// `LDA #$01; STA $8003` (PA0 output, low); `STA $8001` (PA0 high); then
/// `BRA *` at `$0208`.
const PA0_PROGRAM: [u8; 10] = [0xA9, 0x01, 0x8D, 0x03, 0x80, 0x8D, 0x01, 0x80, 0x80, 0xFE];

/// Timer 1 of the VIA in free-run mode with a square wave on PB7, a
/// toggle every 5 cycles (latch 3 + 2); `BRA *` at `$020F`.
///
/// ```text
/// 0200  A9 C0     LDA #$C0
/// 0202  8D 0B 80  STA $800B   ; ACR: T1 free run, PB7 output
/// 0205  A9 03     LDA #$03
/// 0207  8D 04 80  STA $8004   ; T1 latch low
/// 020A  A9 00     LDA #$00
/// 020C  8D 05 80  STA $8005   ; T1 latch high: start
/// 020F  80 FE     BRA $020F
/// ```
const SQUARE_WAVE: [u8; 17] = [
    0xA9, 0xC0, 0x8D, 0x0B, 0x80, 0xA9, 0x03, 0x8D, 0x04, 0x80, 0xA9, 0x00, 0x8D, 0x05, 0x80, 0x80,
    0xFE,
];

/// The pin `pin` of the VIA as a channel or a pin of the trigger.
fn pin(machine: &Machine, via: ItemId, pin: &str) -> DevicePin {
    DevicePin::find(machine.bus(), via, pin).unwrap()
}

/// A trigger on an edge of `pin`, `after` cycles, stopping or not.
fn edge_trigger(pin: DevicePin, edge: Edge, after: u64, stop: bool) -> Trigger {
    Trigger {
        condition: Condition::Pins {
            edge: Some((pin, edge)),
            pattern: Vec::new(),
        },
        after,
        stop,
    }
}

// ---------------------------------------------------------------------------
// Recording

#[test]
fn an_entry_takes_16_bytes() {
    assert_eq!(std::mem::size_of::<Entry>(), 16);
}

#[test]
fn changes_made_by_the_program_have_the_cycle_and_pc_of_the_instruction() {
    let (mut machine, via) = machine_with_via(&PA0_PROGRAM);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "PA0")
        .unwrap();
    run(&mut debugger, &mut machine, 100);
    let recording = debugger.analyzer().recording();
    assert_eq!(recording.start(), start);
    assert_eq!(recording.initial_levels(), [true], "an input is high");
    assert_eq!(
        pins(recording),
        [
            // STA $8003 after LDA # (2 cycles).
            (start + 2, 0x0202, 0, false, Cause::Program),
            // STA $8001 after STA abs (4 cycles).
            (start + 6, 0x0205, 0, true, Cause::Program),
        ]
    );
    assert!(recording.end() >= start + 100);
    assert_eq!(recording.end(), machine.cycles());
}

#[test]
fn a_timer_output_is_recorded_cycle_by_cycle() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "PB7")
        .unwrap();
    run(&mut debugger, &mut machine, 200);
    let changes = pins(debugger.analyzer().recording());
    assert!(
        changes
            .iter()
            .any(|change| change.1 == 0x020C && !change.3 && change.4 == Cause::Program),
        "starting timer 1 sets PB7 low: {changes:?}"
    );
    // Timer 1 counts before it is started, too; the square wave runs once
    // the program waits in BRA *.
    let toggles: Vec<_> = changes
        .into_iter()
        .filter(|change| change.1 == 0x020F)
        .collect();
    assert!(toggles.iter().all(|toggle| toggle.4 == Cause::Device));
    assert!(toggles.len() > 30, "{toggles:?}");
    for pair in toggles.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, 5, "period N + 2: {pair:?}");
        assert_ne!(pair[1].3, pair[0].3, "toggles");
    }
}

#[test]
fn changes_from_outside_are_recorded_also_while_paused() {
    // BRA *
    let (mut machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "CA1")
        .unwrap();
    debugger
        .pin_points_mut()
        .add(machine.bus(), via, "CA1", Edge::Any)
        .unwrap();
    assert_eq!(
        debugger.analyzer().recording().initial_levels(),
        [true],
        "an input is high"
    );
    run(&mut debugger, &mut machine, 100);
    debugger.pause();

    // A click in the window while paused: recorded at once (the frame
    // collects the events), and no stop when the program starts again.
    chip(&mut machine, via).set_control_input(ControlLine::Ca1, false);
    debugger.collect_events(&mut machine);
    let paused_at = machine.cycles();
    assert_eq!(
        pins(debugger.analyzer().recording()),
        [(paused_at, 0x0200, 0, false, Cause::Outside)]
    );
    assert_eq!(run(&mut debugger, &mut machine, 100).stop, None);

    // A click while running: recorded once, and the pin point stops.
    chip(&mut machine, via).set_control_input(ControlLine::Ca1, true);
    let report = debugger.run(&mut machine, 100);
    assert!(matches!(report.stop, Some(Stop::Pin { .. })), "{report:?}");
    let recorded = pins(debugger.analyzer().recording());
    assert_eq!(recorded.len(), 2, "{recorded:?}");
    assert_eq!(
        recorded[1],
        (machine.cycles(), 0x0200, 0, true, Cause::Outside)
    );
}

#[test]
fn changes_made_by_the_reset_are_recorded() {
    // LDA #$01; STA $8003 (PA0 output, low); BRA *
    let (mut machine, via) = machine_with_via(&[0xA9, 0x01, 0x8D, 0x03, 0x80, 0x80, 0xFE]);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "PA0")
        .unwrap();
    run(&mut debugger, &mut machine, 50);
    machine.reset();
    debugger.collect_events(&mut machine);
    let recorded = pins(debugger.analyzer().recording());
    assert_eq!(recorded.len(), 2);
    assert_eq!(
        recorded[1],
        (machine.cycles(), 0x0200, 0, true, Cause::Outside),
        "an input again"
    );
}

#[test]
fn register_accesses_of_the_chosen_devices_are_recorded() {
    // LDA #$01; STA $8003; LDA $8001; STA $10; BRA *
    let program = [
        0xA9, 0x01, 0x8D, 0x03, 0x80, 0xAD, 0x01, 0x80, 0x85, 0x10, 0x80, 0xFE,
    ];
    let (mut machine, via) = machine_with_via(&program);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    debugger
        .analyzer_mut()
        .add_register_device(&machine, via)
        .unwrap();
    assert!(debugger.analyzer().wants_accesses());
    run(&mut debugger, &mut machine, 50);
    let entries: Vec<_> = debugger
        .analyzer()
        .recording()
        .entries()
        .iter()
        .copied()
        .collect();
    assert_eq!(
        entries,
        [
            Entry {
                cycle: start + 2,
                pc: 0x0202,
                what: What::Write {
                    address: 0x8003,
                    value: 0x01
                }
            },
            Entry {
                cycle: start + 6,
                pc: 0x0205,
                what: What::Read {
                    address: 0x8001,
                    // PA0 is a low output, the others high inputs.
                    value: 0xFE
                }
            },
        ],
        "the write to RAM is not recorded"
    );
    assert_eq!(
        debugger
            .analyzer_mut()
            .add_register_device(&machine, ItemId(9)),
        Err(PinPointError::NoDevice)
    );
}

#[test]
fn a_full_buffer_drops_the_oldest_and_keeps_the_levels_before() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer.set_capacity(&machine, 3);
    run(&mut debugger, &mut machine, 200);
    let recording = debugger.analyzer().recording();
    let kept = pins(recording);
    assert_eq!(kept.len(), 3);
    assert_eq!(
        recording.start(),
        kept[0].0 - 5,
        "the cycle of the dropped toggle"
    );
    assert_eq!(
        recording.initial_levels(),
        [!kept[0].3],
        "the level before the oldest kept toggle"
    );
}

#[test]
fn channels_are_added_once_and_changes_start_a_new_recording() {
    let (mut machine, via) = machine_with_via(&PA0_PROGRAM);
    let mut debugger = Debugger::new();
    let analyzer = debugger.analyzer_mut();
    assert_eq!(
        analyzer.add_channel(&machine, via, "PZ9"),
        Err(PinPointError::NoPin("PZ9".to_string()))
    );
    analyzer.add_channel(&machine, via, "PA0").unwrap();
    analyzer.add_channel(&machine, via, "PA0").unwrap();
    assert_eq!(analyzer.channels().len(), 1);
    run(&mut debugger, &mut machine, 100);
    assert_eq!(pins(debugger.analyzer().recording()).len(), 2);

    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PA1").unwrap();
    let recording = analyzer.recording();
    assert!(recording.entries().is_empty());
    assert_eq!(recording.start(), machine.cycles());
    assert_eq!(recording.initial_levels(), [true, true]);
    assert_eq!(
        analyzer.watches(),
        [(via, 0b11)],
        "the machine watches both pins"
    );
    assert!(analyzer.remove_channel(&machine, via, "PA0"));
    assert!(!analyzer.remove_channel(&machine, via, "PA0"));
    assert_eq!(analyzer.recording().channels()[0].pin, "PA1");
}

#[test]
fn pin_points_and_channels_work_together() {
    // The square wave, then a pin point on PA0 that never changes, and one
    // on PB7 itself.
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "PB7")
        .unwrap();
    debugger
        .pin_points_mut()
        .add(machine.bus(), via, "PA0", Edge::Any)
        .unwrap();
    assert_eq!(run(&mut debugger, &mut machine, 100).stop, None);
    let before = pins(debugger.analyzer().recording()).len();
    assert!(before > 10);
    debugger
        .pin_points_mut()
        .add(machine.bus(), via, "PB7", Edge::Rising)
        .unwrap();
    let report = run(&mut debugger, &mut machine, 100);
    assert!(matches!(report.stop, Some(Stop::Pin { .. })), "{report:?}");
    let after = pins(debugger.analyzer().recording());
    assert!(after.len() > before);
    assert!(after.last().unwrap().3, "the rising edge is recorded too");
}

// ---------------------------------------------------------------------------
// Trigger

#[test]
fn an_edge_trigger_records_the_time_after_and_stops() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let pb7 = pin(&machine, via, "PB7");
    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer
        .set_trigger(Some(edge_trigger(pb7, Edge::Rising, 20, true)))
        .unwrap();
    assert!(analyzer.arm(&machine));
    assert_eq!(analyzer.state(), State::Armed);
    let report = run(&mut debugger, &mut machine, 10_000);
    let Some(Stop::Capture(capture)) = report.stop else {
        panic!("{report:?}");
    };
    assert!(!capture.full);
    let recording = debugger.analyzer().recording();
    let first_rise = pins(recording)
        .into_iter()
        .find(|change| change.3)
        .unwrap()
        .0;
    assert_eq!(capture.trigger, first_rise);
    assert_eq!(recording.trigger(), Some(first_rise));
    assert_eq!(debugger.analyzer().state(), State::Complete(capture));
    // It stops after the instruction during which the time passed (BRA:
    // 3 cycles).
    let end = first_rise + 20;
    assert!(
        (end..end + 3).contains(&machine.cycles()),
        "{}",
        machine.cycles()
    );
    assert_eq!(recording.end(), machine.cycles());
    assert!(
        pins(recording)
            .iter()
            .all(|change| change.0 <= recording.end())
    );

    // Nothing more is recorded, and nothing is watched.
    let kept = recording.entries().len();
    assert!(debugger.analyzer().watches().is_empty());
    assert_eq!(run(&mut debugger, &mut machine, 100).stop, None);
    assert_eq!(debugger.analyzer().recording().entries().len(), kept);
}

#[test]
fn a_trigger_without_stop_only_completes_the_capture() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let pb7 = pin(&machine, via, "PB7");
    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer
        .set_trigger(Some(edge_trigger(pb7, Edge::Falling, 0, false)))
        .unwrap();
    analyzer.arm(&machine);
    assert_eq!(run(&mut debugger, &mut machine, 1000).stop, None);
    assert!(matches!(
        debugger.analyzer().state(),
        State::Complete(Capture { full: false, .. })
    ));
}

#[test]
fn a_pattern_fires_when_it_becomes_true() {
    // LDA #$FF; STA $8003 (PA all low outputs); LDA #$41; STA $8001
    // (PA0 and PA6 high at once); BRA *
    let program = [
        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0xA9, 0x41, 0x8D, 0x01, 0x80, 0x80, 0xFE,
    ];
    let (mut machine, via) = machine_with_via(&program);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    let trigger = Trigger {
        condition: Condition::Pins {
            edge: None,
            pattern: vec![
                (pin(&machine, via, "PA0"), true),
                (pin(&machine, via, "PA6"), true),
                (pin(&machine, via, "PA1"), false),
            ],
        },
        after: 0,
        stop: true,
    };
    let analyzer = debugger.analyzer_mut();
    analyzer.set_trigger(Some(trigger)).unwrap();
    analyzer.arm(&machine);
    assert_eq!(
        analyzer.watches(),
        [(via, 0b100_0011)],
        "the pins of the trigger are watched without channels"
    );
    let report = run(&mut debugger, &mut machine, 100);
    // Not at the start (PA0 and PA6 high as inputs, but PA1 too), but
    // when STA $8001 makes it true.
    assert_eq!(
        report.stop,
        Some(Stop::Capture(Capture {
            trigger: start + 8,
            full: false
        }))
    );
    assert_eq!(machine.cpu().registers().pc, 0x020A, "right after it");
}

#[test]
fn a_pattern_true_when_armed_must_become_true_again() {
    // LDA #$01; STA $8003 (PA0 low output); STA $8001 (PA0 high); BRA *
    let (mut machine, via) = machine_with_via(&PA0_PROGRAM);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    let trigger = Trigger {
        condition: Condition::Pins {
            edge: None,
            pattern: vec![(pin(&machine, via, "PA0"), true)],
        },
        after: 0,
        stop: true,
    };
    let analyzer = debugger.analyzer_mut();
    analyzer.set_trigger(Some(trigger)).unwrap();
    analyzer.arm(&machine);
    let report = run(&mut debugger, &mut machine, 100);
    assert_eq!(
        report.stop,
        Some(Stop::Capture(Capture {
            trigger: start + 6,
            full: false
        }))
    );
}

#[test]
fn an_edge_fires_only_while_the_pattern_holds() {
    // LDA #$FF; STA $8003 (PA low); LDA #$41; STA $8001 (PA0 rises, PA6
    // high); LDA #$00; STA $8001 (PA0 falls); LDA #$01; STA $8001 (PA0
    // rises, PA6 low); BRA *
    let program = [
        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0xA9, 0x41, 0x8D, 0x01, 0x80, 0xA9, 0x00, 0x8D, 0x01, 0x80,
        0xA9, 0x01, 0x8D, 0x01, 0x80, 0x80, 0xFE,
    ];
    let (mut machine, via) = machine_with_via(&program);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    let trigger = Trigger {
        condition: Condition::Pins {
            edge: Some((pin(&machine, via, "PA0"), Edge::Rising)),
            pattern: vec![(pin(&machine, via, "PA6"), false)],
        },
        after: 0,
        stop: true,
    };
    let analyzer = debugger.analyzer_mut();
    analyzer.set_trigger(Some(trigger)).unwrap();
    analyzer.arm(&machine);
    let report = run(&mut debugger, &mut machine, 100);
    // The last STA $8001: 2+4+2+4+2+4+2 cycles after the start.
    assert_eq!(
        report.stop,
        Some(Stop::Capture(Capture {
            trigger: start + 20,
            full: false
        }))
    );
}

#[test]
fn an_access_trigger_with_a_value() {
    // LDX #$01; STX $8000; INX; STX $8000; INX; STX $8000; BRA *
    let program = [
        0xA2, 0x01, 0x8E, 0x00, 0x80, 0xE8, 0x8E, 0x00, 0x80, 0xE8, 0x8E, 0x00, 0x80, 0x80, 0xFE,
    ];
    let (mut machine, _via) = machine_with_via(&program);
    let mut debugger = Debugger::new();
    let start = machine.cycles();
    let analyzer = debugger.analyzer_mut();
    analyzer
        .set_trigger(Some(Trigger {
            condition: Condition::Access {
                address: 0x8000,
                kind: WatchKind::Write,
                value: Some(0x02),
            },
            after: 0,
            stop: true,
        }))
        .unwrap();
    assert!(!analyzer.wants_accesses(), "not armed yet");
    analyzer.arm(&machine);
    assert!(analyzer.wants_accesses());
    let report = run(&mut debugger, &mut machine, 100);
    // The second STX: 2+4+2 cycles after the start.
    assert_eq!(
        report.stop,
        Some(Stop::Capture(Capture {
            trigger: start + 8,
            full: false
        }))
    );
}

#[test]
fn a_full_buffer_after_the_trigger_completes_the_capture_early() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let pb7 = pin(&machine, via, "PB7");
    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer.set_capacity(&machine, 4);
    analyzer
        .set_trigger(Some(edge_trigger(pb7, Edge::Rising, 1000, true)))
        .unwrap();
    analyzer.arm(&machine);
    let report = run(&mut debugger, &mut machine, 10_000);
    let Some(Stop::Capture(capture)) = report.stop else {
        panic!("{report:?}");
    };
    assert!(capture.full);
    let recording = debugger.analyzer().recording();
    let kept = pins(recording);
    assert_eq!(kept.len(), 4);
    assert_eq!(kept[0].0, capture.trigger, "the trigger is kept");
    // Known up to the end of the last step with all its changes recorded.
    assert!((kept[3].0..kept[3].0 + 5).contains(&recording.end()));
}

#[test]
fn arming_restarting_and_disarming() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let pb7 = pin(&machine, via, "PB7");
    let analyzer = debugger.analyzer_mut();
    assert!(!analyzer.arm(&machine), "no trigger");
    assert_eq!(
        analyzer.set_trigger(Some(Trigger {
            condition: Condition::Pins {
                edge: None,
                pattern: Vec::new()
            },
            after: 0,
            stop: false
        })),
        Err(TriggerError::NoCondition)
    );
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer
        .set_trigger(Some(edge_trigger(pb7.clone(), Edge::Rising, 0, false)))
        .unwrap();
    analyzer.arm(&machine);
    run(&mut debugger, &mut machine, 1000);
    let State::Complete(capture) = debugger.analyzer().state() else {
        panic!("{:?}", debugger.analyzer().state());
    };

    // Arming again starts a new recording.
    let analyzer = debugger.analyzer_mut();
    analyzer.arm(&machine);
    assert_eq!(analyzer.state(), State::Armed);
    assert_eq!(analyzer.recording().start(), machine.cycles());
    assert_eq!(analyzer.recording().trigger(), None);
    run(&mut debugger, &mut machine, 1000);
    let State::Complete(again) = debugger.analyzer().state() else {
        panic!();
    };
    assert!(again.trigger > capture.trigger);

    // A restart keeps an armed trigger armed.
    let analyzer = debugger.analyzer_mut();
    analyzer.restart(&machine);
    assert_eq!(analyzer.state(), State::Recording, "a complete capture");
    analyzer.arm(&machine);
    analyzer.restart(&machine);
    assert_eq!(analyzer.state(), State::Armed);

    // A new trigger and disarming leave the analyser recording.
    analyzer
        .set_trigger(Some(edge_trigger(pb7, Edge::Falling, 0, false)))
        .unwrap();
    assert_eq!(analyzer.state(), State::Recording);
    analyzer.arm(&machine);
    analyzer.disarm();
    assert_eq!(analyzer.state(), State::Recording);
    run(&mut debugger, &mut machine, 1000);
    assert_eq!(debugger.analyzer().state(), State::Recording);
    assert_eq!(debugger.analyzer().recording().trigger(), None);
}

#[test]
fn a_capture_completed_while_paused_does_not_stop_the_next_run() {
    // BRA *
    let (mut machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut debugger = Debugger::new();
    let ca1 = pin(&machine, via, "CA1");
    let analyzer = debugger.analyzer_mut();
    analyzer
        .set_trigger(Some(edge_trigger(ca1, Edge::Falling, 0, true)))
        .unwrap();
    analyzer.arm(&machine);
    chip(&mut machine, via).set_control_input(ControlLine::Ca1, false);
    debugger.collect_events(&mut machine);
    assert!(matches!(
        debugger.analyzer().state(),
        State::Complete(Capture { full: false, .. })
    ));
    assert_eq!(run(&mut debugger, &mut machine, 100).stop, None);
}

#[test]
fn a_trigger_from_outside_while_running_stops_before_the_next_instruction() {
    // BRA *
    let (mut machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut debugger = Debugger::new();
    let ca1 = pin(&machine, via, "CA1");
    let analyzer = debugger.analyzer_mut();
    analyzer
        .set_trigger(Some(edge_trigger(ca1, Edge::Falling, 0, true)))
        .unwrap();
    analyzer.arm(&machine);
    assert_eq!(run(&mut debugger, &mut machine, 100).stop, None);
    chip(&mut machine, via).set_control_input(ControlLine::Ca1, false);
    let report = debugger.run(&mut machine, 100);
    assert_eq!(report.cycles, 0, "nothing executed");
    assert_eq!(
        report.stop,
        Some(Stop::Capture(Capture {
            trigger: machine.cycles(),
            full: false
        }))
    );
}

// ---------------------------------------------------------------------------
// Power cycle

#[test]
fn channels_and_an_armed_trigger_survive_a_power_cycle() {
    let (machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    let pb7 = pin(&machine, via, "PB7");
    let analyzer = debugger.analyzer_mut();
    analyzer.add_channel(&machine, via, "PB7").unwrap();
    analyzer.add_register_device(&machine, via).unwrap();
    analyzer
        .set_trigger(Some(edge_trigger(pb7, Edge::Rising, 10, true)))
        .unwrap();
    analyzer.arm(&machine);

    // Another configuration: no VIA.
    let other = machine_without_via();
    debugger.power_cycled(&crate::formats::Labels::new(), &other);
    let analyzer = debugger.analyzer();
    assert_eq!(analyzer.channels()[0].index, None);
    assert_eq!(analyzer.register_devices()[0].range, None);
    assert!(analyzer.recording().channels().is_empty());
    assert!(analyzer.watches().is_empty());

    // The first configuration again: the start of the program is captured.
    let (mut machine, _) = machine_with_via(&SQUARE_WAVE);
    debugger.power_cycled(&crate::formats::Labels::new(), &machine);
    let analyzer = debugger.analyzer();
    assert_eq!(analyzer.channels()[0].index, Some(15));
    assert_eq!(
        analyzer.register_devices()[0].range,
        Some(range(0x8000, 0x800F))
    );
    assert_eq!(analyzer.state(), State::Armed);
    let report = run(&mut debugger, &mut machine, 10_000);
    assert!(matches!(report.stop, Some(Stop::Capture(_))), "{report:?}");
    let recording = debugger.analyzer().recording();
    assert!(
        recording.entries().iter().any(|entry| matches!(
            entry.what,
            What::Write {
                address: 0x800B,
                ..
            }
        )),
        "the program's first write"
    );
}

// ---------------------------------------------------------------------------
// VCD

#[test]
fn identifier_codes_and_scope_names() {
    assert_eq!(vcd::code(0), "!");
    assert_eq!(vcd::code(93), "~");
    assert_eq!(vcd::code(94), "!!");
    assert_eq!(vcd::code(95), "\"!");
    assert_eq!(vcd::scope_name("6551 ACIA ($8100-$81FF)"), "6551_ACIA_8100");
    assert_eq!(vcd::scope_name("PORT_IN ($9000-$9000)"), "PORT_IN_9000");
}

#[test]
fn vcd_of_a_small_recording() {
    let (machine, via) = machine_with_via(&[0x80, 0xFE]);
    let channels = vec![pin(&machine, via, "PA0"), pin(&machine, via, "CA1")];
    let mut recording = Recording::new(channels, Vec::new(), 100, 100, vec![true, false]);
    let change = |cycle, channel, high| Entry {
        cycle,
        pc: 0x0200,
        what: What::Pin {
            channel,
            high,
            cause: Cause::Program,
        },
    };
    assert!(recording.push(change(102, 0, false)));
    recording.set_trigger(105);
    assert!(recording.push(change(105, 1, true)));
    assert!(recording.push(change(105, 0, true)));
    assert!(recording.push(Entry {
        cycle: 106,
        pc: 0x0200,
        what: What::Write {
            address: 0x8001,
            value: 1
        }
    }));
    recording.set_end(110);

    let mut out = Vec::new();
    write_vcd(&recording, 1_000_000, &mut out).unwrap();
    let expected = format!(
        "$version sbc-emu {} $end
$comment
  Logic analyser of sbc-emu, clock 1000000 Hz.
  Time 0 is cycle 100; the recording ends at cycle 110.
  Trigger at cycle 105.
$end
$timescale 1 ns $end
$scope module sbc $end
$scope module 6522_VIA_8000 $end
$var wire 1 ! PA0 $end
$var wire 1 \" CA1 $end
$upscope $end
$var wire 1 # trigger $end
$upscope $end
$enddefinitions $end
#0
$dumpvars
1!
0\"
0#
$end
#2000
0!
#5000
1#
1\"
1!
#10000
",
        crate::VERSION
    );
    assert_eq!(String::from_utf8(out).unwrap(), expected);
}

#[test]
fn vcd_times_are_rounded_to_nanoseconds() {
    let (machine, via) = machine_with_via(&[0x80, 0xFE]);
    let mut recording = Recording::new(
        vec![pin(&machine, via, "PA0")],
        Vec::new(),
        100,
        7,
        vec![false],
    );
    for (cycle, high) in [(8, true), (10, false)] {
        recording.push(Entry {
            cycle,
            pc: 0,
            what: What::Pin {
                channel: 0,
                high,
                cause: Cause::Device,
            },
        });
    }
    let mut out = Vec::new();
    // 6.125 MHz: 163.265... ns a cycle.
    write_vcd(&recording, 6_125_000, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.ends_with("$end\n#163\n1!\n#490\n0!\n"), "{text}");
    assert!(!text.contains("trigger"));
}

#[test]
fn vcd_of_a_run_has_every_change() {
    let (mut machine, via) = machine_with_via(&SQUARE_WAVE);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "PB7")
        .unwrap();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via, "IRQ")
        .unwrap();
    run(&mut debugger, &mut machine, 500);
    let recording = debugger.analyzer().recording();
    let mut out = Vec::new();
    write_vcd(recording, 1_000_000, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let changes = text
        .lines()
        .filter(|line| line.len() == 2 && (line.starts_with('0') || line.starts_with('1')))
        .count();
    // The initial levels and every change.
    assert_eq!(changes, 2 + pins(recording).len(), "{text}");
    let times: Vec<u64> = text
        .lines()
        .filter_map(|line| line.strip_prefix('#'))
        .map(|time| time.parse().unwrap())
        .collect();
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
}
