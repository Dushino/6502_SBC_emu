//! Tests of the pattern generator: binding files to a machine with a VIA
//! and an input port, and driving and watching pins at exact cycles, seen
//! through the logic analyser.

use std::path::{Path, PathBuf};

use super::*;
use crate::bus::BusBuilder;
use crate::cpu::CpuKind;
use crate::debugger::analyzer::{Cause, Recording, What};
use crate::debugger::{Command, Debugger, Event, RunReport, Stop};
use crate::devices::{ControlLine, PortIn, Via};
use crate::formats::Segment;
use crate::machine::Machine;
use crate::test_support::range;

/// Files in memory.
struct Files(Vec<(PathBuf, String)>);

impl FileSource for Files {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.clone().into_bytes())
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    }
}

/// `BRA *`: 3 cycles a step.
const LOOP: [u8; 2] = [0x80, 0xFE];

/// A machine with a VIA at `$8000`, with `PORT_IN` at `$8100` too if
/// `port`, and `program` at `$0200`; returns the items of both.
fn machine(program: &[u8], port: bool) -> (Machine, ItemId, Option<ItemId>) {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let via = builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
    let port = port.then(|| builder.add_device(range(0x8100, 0x8100), Box::new(PortIn::new())));
    builder.add_ram(range(0x9000, 0xFFFF));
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
    (Machine::new(CpuKind::Wdc65c02, bus), via, port)
}

/// Loads `files` (the first one is started) into the generator of
/// `machine` at `clock_hz`, from directory `/s`.
fn load(
    machine: &mut Machine,
    files: &[(&str, &str)],
    clock_hz: u64,
) -> Result<(), Vec<LoadError>> {
    let files = Files(
        files
            .iter()
            .map(|(name, text)| (Path::new("/s").join(name), text.to_string()))
            .collect(),
    );
    let first = files.0[0].0.clone();
    let generator = Generator::load(&first, &files, machine.bus(), clock_hz)?;
    machine.set_generator(Some(generator));
    machine.start_generator();
    Ok(())
}

/// Starts the program and runs it for `cycles` cycles (or until it stops).
fn run(debugger: &mut Debugger, machine: &mut Machine, cycles: u64) -> RunReport {
    debugger.start(Command::Run, machine);
    debugger.run(machine, cycles)
}

/// The recorded changes: cycle, channel, level, cause.
fn changes(recording: &Recording) -> Vec<(u64, u16, bool, Cause)> {
    recording
        .entries()
        .iter()
        .filter_map(|entry| match entry.what {
            What::Pin {
                channel,
                high,
                cause,
            } => Some((entry.cycle, channel, high, cause)),
            _ => None,
        })
        .collect()
}

/// A debugger recording `pins` of the VIA.
fn recording(machine: &Machine, via: ItemId, pins: &[&str]) -> Debugger {
    let mut debugger = Debugger::new();
    for pin in pins {
        debugger
            .analyzer_mut()
            .add_channel(machine, via, pin)
            .unwrap();
    }
    debugger
}

fn via(machine: &Machine, item: ItemId) -> &Via {
    machine
        .bus()
        .device(item)
        .unwrap()
        .as_any()
        .downcast_ref::<Via>()
        .unwrap()
}

#[test]
fn pins_change_at_exact_cycles_also_inside_instructions() {
    let (mut machine, via_item, _) = machine(&LOOP, true);
    let mut debugger = recording(&machine, via_item, &["CA1"]);
    let start = machine.cycles();
    load(
        &mut machine,
        &[(
            "main.stim",
            "$device $8000\nCA1 = 0\n#10\nCA1 = 1\n#7\nCA1 = 0\n",
        )],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 100);
    let generator = Cause::Generator;
    assert_eq!(
        changes(debugger.analyzer().recording()),
        [
            (start, 0, false, generator),
            (start + 10, 0, true, generator),
            (start + 17, 0, false, generator)
        ],
        "BRA takes 3 cycles: +10 and +17 are inside instructions"
    );
    assert_ne!(
        via(&machine, via_item).registers().ifr & crate::devices::via::irq::CA1,
        0,
        "the falling edges of CA1 set its flag"
    );
    assert!(!machine.generator().unwrap().is_running(), "the file ended");
}

#[test]
fn delays_in_time_count_at_the_clock() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["CB1"]);
    let start = machine.cycles();
    load(
        &mut machine,
        &[("main.stim", "#1.5us\nCB1 = 0\n#100ns\nCB1 = 1\n")],
        2_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 50);
    let cycles: Vec<u64> = changes(debugger.analyzer().recording())
        .iter()
        .map(|change| change.0 - start)
        .collect();
    assert_eq!(cycles, [3, 4], "1.5 µs at 2 MHz; 100 ns at least one cycle");
}

#[test]
fn ports_operators_and_copies() {
    let (mut machine, via_item, port) = machine(&LOOP, true);
    let mut debugger = Debugger::new();
    let text = "$device $8000\nPA = 0x41\nPA |= $80\nPA &= 0xFE\npa ^= %00001111\nPB = *PA\n\
                PB0 = 1\n$device $8100\nD = 0x0F\nD7 ^= 1\n";
    load(&mut machine, &[("main.stim", text)], 1_000_000).unwrap();
    run(&mut debugger, &mut machine, 10);
    let chip = via(&machine, via_item);
    assert_eq!(chip.port_a_input(), 0xCF, "$41 | $80 & $FE ^ $0F");
    assert_eq!(chip.port_b_input(), 0xCF, "a copy of PA, then PB0 = 1");
    let port_in = machine.bus().device(port.unwrap()).unwrap();
    assert_eq!(port_in.pin_levels(), 0x8F);
    let driven = machine.generator().unwrap().driven();
    assert_eq!(driven, [(via_item, 0xFFFF), (port.unwrap(), 0xFF)]);
}

#[test]
fn repeats_count_nest_and_can_be_empty() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["PB0", "PB1"]);
    let start = machine.cycles();
    let text = "$repeat 3\n  PB0 = 0\n  #2\n  PB0 = 1\n  #2\n$endrep\n\
                $repeat 2\n  $repeat 2\n    PB1 ^= 1\n    #1\n  $endrep\n$endrep\n\
                $repeat 0\n  PB0 = 0\n$endrep\n";
    load(&mut machine, &[("main.stim", text)], 1_000_000).unwrap();
    run(&mut debugger, &mut machine, 100);
    let recorded = changes(debugger.analyzer().recording());
    let pb0: Vec<u64> = recorded
        .iter()
        .filter(|change| change.1 == 0)
        .map(|change| change.0 - start)
        .collect();
    assert_eq!(
        pb0,
        [0, 2, 4, 6, 8, 10],
        "three rounds; none of `$repeat 0`"
    );
    let pb1: Vec<u64> = recorded
        .iter()
        .filter(|change| change.1 == 1)
        .map(|change| change.0 - start)
        .collect();
    assert_eq!(pb1, [12, 13, 14, 15], "2 × 2 rounds");
}

/// `LDA #$0E; STA $800C` (CA2 high), `LDA #$0C; STA $800C` (CA2 low, at
/// +8 cycles), `BRA *`.
const CA2_FALLS: [u8; 12] = [
    0xA9, 0x0E, 0x8D, 0x0C, 0x80, 0xA9, 0x0C, 0x8D, 0x0C, 0x80, 0x80, 0xFE,
];

#[test]
fn a_wait_answers_the_program_at_the_cycle_it_asked() {
    let (mut machine, via_item, _) = machine(&CA2_FALLS, false);
    let mut debugger = recording(&machine, via_item, &["CA2", "PA7"]);
    let start = machine.cycles();
    load(
        &mut machine,
        &[("main.stim", "$wait CA2 fall\n#5\nPA = 0x41\n")],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 100);
    let recorded = changes(debugger.analyzer().recording());
    assert_eq!(
        recorded,
        [
            (start + 8, 0, false, Cause::Program),
            (start + 13, 1, false, Cause::Generator)
        ],
        "PA7 falls 5 cycles after CA2"
    );
}

#[test]
fn a_wait_for_a_level_that_is_there_goes_on_at_once() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["PB0"]);
    let start = machine.cycles();
    load(
        &mut machine,
        &[(
            "main.stim",
            "$wait PA0 high\nPB0 = 0\n$wait PA0 low\nPB0 = 1\n",
        )],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 30);
    assert_eq!(
        changes(debugger.analyzer().recording()),
        [(start, 0, false, Cause::Generator)],
        "PA0 is high (an input), never low"
    );
    let generator = machine.generator().unwrap();
    assert_eq!(
        generator.processes(machine.bus()),
        [ProcessView {
            file: "main.stim".to_string(),
            line: Some(3),
            doing: "waiting for PA0 low".to_string(),
            first: true
        }]
    );
}

#[test]
fn stimulate_runs_another_file_at_the_same_time() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["CA1", "CB1"]);
    let start = machine.cycles();
    let main = "$stimulate clock.stim\n#10\nCA1 = 0\n";
    let clock = "$repeat\n  CB1 = 0\n  #4\n  CB1 = 1\n  #4\n$endrep\n";
    load(
        &mut machine,
        &[("main.stim", main), ("clock.stim", clock)],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 20);
    let recorded = changes(debugger.analyzer().recording());
    let cb1: Vec<u64> = recorded
        .iter()
        .filter(|change| change.1 == 1)
        .map(|change| change.0 - start)
        .collect();
    assert_eq!(&cb1[..5], [0, 4, 8, 12, 16]);
    assert!(recorded.contains(&(start + 10, 0, false, Cause::Generator)));
    let running = machine.generator().unwrap().processes(machine.bus());
    assert_eq!(running.len(), 1, "the clock goes on, main.stim ended");
    assert_eq!(running[0].file, "clock.stim");
    assert!(!running[0].first);
}

#[test]
fn quit_ends_a_file() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["PB0"]);
    load(
        &mut machine,
        &[("main.stim", "PB0 = 0\n$quit\nPB0 = 1\n")],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 20);
    assert_eq!(changes(debugger.analyzer().recording()).len(), 1);
    assert!(!machine.generator().unwrap().is_running());
}

#[test]
fn break_stops_the_program_and_the_file_goes_on() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["CA1"]);
    let start = machine.cycles();
    load(
        &mut machine,
        &[("main.stim", "#10\n$break\n#10\nCA1 = 0\n")],
        1_000_000,
    )
    .unwrap();
    let report = run(&mut debugger, &mut machine, 100);
    assert_eq!(report.stop, Some(Stop::Event(Event::GeneratorBreak)));
    assert!((start + 10..start + 13).contains(&machine.cycles()));
    assert_eq!(
        debugger.messages().last().unwrap().text(),
        "pattern generator: $break in main.stim, line 2"
    );
    run(&mut debugger, &mut machine, 100);
    assert_eq!(
        changes(debugger.analyzer().recording()),
        [(start + 20, 0, false, Cause::Generator)]
    );
}

#[test]
fn a_loop_without_a_delay_is_an_error_that_ends_the_file() {
    let (mut machine, _, _) = machine(&LOOP, false);
    let mut debugger = Debugger::new();
    load(
        &mut machine,
        &[("main.stim", "$repeat\n  PA0 = 1\n$endrep\n")],
        1_000_000,
    )
    .unwrap();
    let report = run(&mut debugger, &mut machine, 100);
    assert_eq!(report.stop, Some(Stop::Event(Event::GeneratorError)));
    let text = debugger.messages().last().unwrap().text();
    assert!(
        text.starts_with("pattern generator: main.stim, line 2: more than 100000 commands"),
        "{text}"
    );
    assert!(!machine.generator().unwrap().is_running());
}

#[test]
fn driving_an_output_to_the_other_level_is_reported() {
    // LDA #$01; STA $8003 (PA0 a low output); BRA *
    let (mut machine, _, _) = machine(&[0xA9, 0x01, 0x8D, 0x03, 0x80, 0x80, 0xFE], false);
    let mut debugger = Debugger::new();
    run(&mut debugger, &mut machine, 20);
    load(
        &mut machine,
        &[("main.stim", "PA0 = 0\n#1\nPA0 = 1\n#1\nPA = 0xFE\n")],
        1_000_000,
    )
    .unwrap();
    assert_eq!(run(&mut debugger, &mut machine, 20).stop, None, "no stop");
    let texts: Vec<String> = debugger
        .messages()
        .iter()
        .map(|message| message.text())
        .collect();
    assert_eq!(
        texts,
        [
            "pattern generator: main.stim, line 3 drives PA0 of 6522 VIA $8000-$800F, an output of the device, to the other level"
        ],
        "the same level (lines 1 and 5) is no conflict"
    );
}

/// The errors of binding `text` as `/s/main.stim` to the machine.
fn errors(machine: &Machine, text: &str) -> Vec<String> {
    let read = |path: &Path| -> Result<String, LoadError> {
        Err(LoadError {
            file: path.display().to_string(),
            line: None,
            message: "not found".to_string(),
        })
    };
    Generator::from_text(
        Path::new("/s/main.stim"),
        text,
        &read,
        machine.bus(),
        1_000_000,
    )
    .unwrap_err()
    .iter()
    .map(ToString::to_string)
    .collect()
}

#[test]
fn mistakes_are_found_by_line_before_anything_runs() {
    let (machine, _, _) = machine(&LOOP, true);
    assert_eq!(
        errors(&machine, "PA0 = 1\n"),
        [
            "main.stim, line 1: no device chosen: write `$device <address>` above, e.g. `$device $8000`"
        ]
    );
    let text = "$device $8000\nPZ = 1\nPA0 = 2\nPA = 256\nIRQ = 0\nPA0 = *PB\n$wait PA fall\n\
                $device $9000\n$stimulate other.stim\nPA = 09\n";
    assert_eq!(
        errors(&machine, text),
        ["main.stim, line 10: `09` is not a number",],
        "a file that cannot be read is not bound"
    );
    let text = &text.replace("PA = 09\n", "");
    assert_eq!(
        errors(&machine, text),
        [
            "main.stim, line 2: 6522 VIA ($8000-$800F) has no pin or port `PZ`",
            "main.stim, line 3: `PA0` is a pin: 0 or 1",
            "main.stim, line 4: `PA` is a port of 8 pins: at most $FF",
            "main.stim, line 5: `IRQ` of 6522 VIA ($8000-$800F) cannot be driven: the device drives it itself",
            "main.stim, line 6: `PA0` and `PB` are not both pins or both ports",
            "main.stim, line 7: `$wait` waits for a pin, `PA` is a port",
            "main.stim, line 8: no device with pins at $9000",
            "/s/other.stim: not found",
        ]
    );
}

#[test]
fn the_only_device_with_pins_needs_no_device_line() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = Debugger::new();
    load(&mut machine, &[("main.stim", "CA1 = 0\n")], 1_000_000).unwrap();
    assert_eq!(
        machine.generator().unwrap().device_at_line(1),
        Some(via_item)
    );
    run(&mut debugger, &mut machine, 10);
    assert!(!via(&machine, via_item).control_input(ControlLine::Ca1));
}

#[test]
fn starting_again_begins_at_the_first_line_and_stopping_stops() {
    let (mut machine, via_item, _) = machine(&LOOP, false);
    let mut debugger = recording(&machine, via_item, &["CB2"]);
    load(
        &mut machine,
        &[("main.stim", "$repeat\n  CB2 ^= 1\n  #5\n$endrep\n")],
        1_000_000,
    )
    .unwrap();
    run(&mut debugger, &mut machine, 20);
    let first = changes(debugger.analyzer().recording()).len();
    assert_eq!(first, 5, "at +0, +5, +10, +15, +20");
    machine.stop_generator();
    assert!(!machine.generator().unwrap().is_running());
    run(&mut debugger, &mut machine, 20);
    assert_eq!(
        changes(debugger.analyzer().recording()).len(),
        first,
        "stopped"
    );
    machine.start_generator();
    run(&mut debugger, &mut machine, 3);
    assert_eq!(changes(debugger.analyzer().recording()).len(), first + 1);
}
