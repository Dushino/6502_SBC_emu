//! Tests of the session with simulated time.

use std::io;
use std::path::{Path, PathBuf};

use sbc_core::config::{FileSource, MapItem, StartupOptions, power_on};
use sbc_core::debugger::{Location, WatchKind, parse_location};
use sbc_core::devices::Via;
use sbc_core::serial::NoSerialPorts;

use super::*;

/// Files in memory.
struct Files(Vec<(PathBuf, Vec<u8>)>);

impl FileSource for Files {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, content)| content.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "file not found"))
    }
}

/// A machine with RAM and a 4 KiB ROM at `$F000` holding `code`, with the
/// reset vector `$F000` and an `RTI` at `$F010` for NMI and IRQ.
fn setup_with(clock: Option<&str>, code: &[u8]) -> MachineSetup {
    setup_with_items(clock, code, "")
}

/// [`setup_with`] with more lines of configuration (`items`).
fn setup_with_items(clock: Option<&str>, code: &[u8], items: &str) -> MachineSetup {
    let mut rom = vec![0xEA; 0x1000];
    rom[..code.len()].copy_from_slice(code);
    rom[0x010] = 0x40;
    rom[0xFFA..].copy_from_slice(&[0x10, 0xF0, 0x00, 0xF0, 0x10, 0xF0]);
    let clock = clock.map_or(String::new(), |clock| format!("CLOCK {clock}\n"));
    let config = format!(
        "CPU 65C02\n{clock}$0000-$7FFF RAM\n$F000-$FFFF ROM rom.bin\nLABELS rom.lbl\n{items}"
    );
    let files = Files(vec![
        (PathBuf::from("/m/machine.cfg"), config.into_bytes()),
        (PathBuf::from("/m/rom.bin"), rom),
        (
            PathBuf::from("/m/rom.lbl"),
            b"al 00F000 .start\nal 00F002 .loop\n".to_vec(),
        ),
    ]);
    let options = StartupOptions {
        config: PathBuf::from("/m/machine.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
    };
    power_on(&options, &files, &NoSerialPorts).unwrap()
}

/// `start: LDA #0; loop: INC $10; BRA loop` at 1 MHz; a round of the
/// loop takes 8 cycles.
const LOOP: [u8; 6] = [0xA9, 0x00, 0xE6, 0x10, 0x80, 0xFC];

fn session(clock: Option<&str>) -> Session {
    Session::new(setup_with(clock, &LOOP), Duration::ZERO)
}

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

/// One frame at the fixed time `now`.
fn frame_at(session: &mut Session, now: Duration) {
    session.frame(&mut || now);
}

#[test]
fn starts_running_after_power_on() {
    let session = session(Some("1MHz"));
    assert!(session.is_running());
    assert!(session.has_clock());
    assert!(!session.max_speed());
    let status = session.status();
    assert_eq!(status.state, "Running");
    assert_eq!(status.pc, "$F000 start");
    assert_eq!(status.cycles, "7", "the reset sequence");
    assert_eq!(status.speed, None, "not measured yet");
    assert_eq!(status.cpu, None);
}

#[test]
fn real_time_runs_the_cycles_owed() {
    let mut session = session(Some("1MHz"));
    frame_at(&mut session, ms(10));
    let after_first = session.setup.machine.cycles();
    assert!(
        after_first.abs_diff(7 + 10_000) < 8,
        "{after_first} cycles after 10 ms at 1 MHz"
    );
    frame_at(&mut session, ms(30));
    let after_second = session.setup.machine.cycles();
    assert!(after_second.abs_diff(7 + 30_000) < 8, "{after_second}");
    let speed = session.status().speed.expect("measured");
    assert!(speed.ends_with("(100 %)"), "{speed}");
}

#[test]
fn pause_and_run() {
    let mut session = session(Some("1MHz"));
    frame_at(&mut session, ms(10));
    session.apply(Control::Pause, ms(10));
    let cycles = session.setup.machine.cycles();
    frame_at(&mut session, ms(50));
    assert_eq!(session.setup.machine.cycles(), cycles, "nothing runs");
    let status = session.status();
    assert_eq!(status.state, "Paused");
    assert_eq!(status.speed, None);

    // Running again does not catch up with the paused time.
    session.apply(Control::Run, ms(50));
    frame_at(&mut session, ms(60));
    assert!(session.setup.machine.cycles() - cycles < 10_000 + 8);
}

#[test]
fn step_into_executes_one_instruction() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::Pause, ms(0));
    session.apply(Control::StepInto, ms(0));
    assert!(session.is_running());
    frame_at(&mut session, ms(1));
    assert!(!session.is_running());
    assert_eq!(
        session.status().state,
        "Paused",
        "a finished step is no news"
    );
    assert_eq!(session.status().pc, "$F002 loop");
    assert_eq!(session.last_stop.as_ref(), Some(&Stop::Done));
}

#[test]
fn breakpoint_is_shown_in_the_state() {
    let mut session = session(Some("1MHz"));
    let location = parse_location("loop").unwrap();
    let Session {
        setup, debugger, ..
    } = &mut session;
    debugger
        .breakpoints_mut()
        .add(location, None, &setup.labels, setup.machine.bus())
        .unwrap();
    frame_at(&mut session, ms(5));
    assert!(!session.is_running());
    assert_eq!(session.status().state, "Paused: breakpoint at $F002 loop");
}

#[test]
fn controls_that_are_disabled_do_nothing() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::StepInto, ms(0));
    assert_eq!(session.debugger.command(), Some(Command::Run));
    session.apply(Control::Pause, ms(0));
    session.apply(Control::Pause, ms(0));
    assert!(!session.is_running());
}

#[test]
fn maximum_speed_fills_the_frame_time() {
    let mut session = session(None);
    assert!(!session.has_clock());
    assert!(session.max_speed(), "without CLOCK always");
    session.set_max_speed(false, ms(0));
    assert!(session.max_speed(), "cannot be switched off");
    assert_eq!(session.status().state, "Running at maximum speed");

    // Every look at the clock takes 1 ms: ten slices fit into 10 ms.
    let mut now = Duration::ZERO;
    session.frame(&mut || {
        now += ms(1);
        now
    });
    let cycles = session.setup.machine.cycles();
    let expected = 10 * MAX_SPEED_SLICE;
    assert!(
        cycles.abs_diff(expected) <= MAX_SPEED_SLICE,
        "{cycles} cycles, about {expected} expected"
    );
}

#[test]
fn maximum_speed_switch_with_a_clock() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::MaxSpeed, ms(0));
    assert!(session.max_speed());
    let mut now = Duration::ZERO;
    session.frame(&mut || {
        now += ms(1);
        now
    });
    assert!(
        session.setup.machine.cycles() > 100_000,
        "far more than real time"
    );

    session.apply(Control::MaxSpeed, ms(20));
    assert!(!session.max_speed());
    let cycles = session.setup.machine.cycles();
    frame_at(&mut session, ms(30));
    let run = session.setup.machine.cycles() - cycles;
    assert!(
        run.abs_diff(10_000) < 8,
        "real time again from the switch: {run}"
    );
}

#[test]
fn reset_keeps_running_but_ends_a_step() {
    let mut session = session(Some("1MHz"));
    frame_at(&mut session, ms(10));
    session.apply(Control::Reset, ms(10));
    assert!(session.is_running());
    assert_eq!(session.status().pc, "$F000 start");

    // Step out of the endless loop never ends by itself.
    session.apply(Control::Pause, ms(10));
    session.apply(Control::StepOut, ms(10));
    frame_at(&mut session, ms(20));
    assert_eq!(session.debugger.command(), Some(Command::StepOut));
    assert_eq!(session.status().state, "Stepping out");
    session.apply(Control::Reset, ms(20));
    assert!(!session.is_running());
}

#[test]
fn nmi_and_irq_buttons_reach_the_machine() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::Pause, ms(0));
    session.apply(Control::Nmi, ms(0));
    session.apply(Control::StepInto, ms(0));
    frame_at(&mut session, ms(1));
    assert_eq!(
        session.setup.machine.cpu().registers().pc,
        0xF010,
        "the handler"
    );

    session.set_irq_button(true);
    assert!(session.setup.machine.irq_active());
    session.set_irq_button(false);
    assert!(!session.setup.machine.irq_active());
}

#[test]
fn invalid_opcode_and_stp_in_the_status() {
    // $02 is reserved on the 65C02.
    let mut session = Session::new(setup_with(Some("1MHz"), &[0xEA, 0x02]), Duration::ZERO);
    frame_at(&mut session, ms(1));
    assert_eq!(
        session.status().state,
        "Paused: undocumented or reserved opcode $02 at $F001"
    );

    // STP: the CPU halts while the program "runs".
    let mut session = Session::new(setup_with(Some("1MHz"), &[0xDB]), Duration::ZERO);
    frame_at(&mut session, ms(1));
    let status = session.status();
    assert_eq!(status.state, "Running");
    assert_eq!(status.cpu, Some("stopped (STP)"));
}

// ---------------------------------------------------------------------------
// What the panels change

#[test]
fn registers_change_only_while_paused() {
    let mut session = session(Some("1MHz"));
    let mut registers = session.setup.machine.cpu().registers();
    registers.a = 0x42;
    assert!(!session.set_registers(registers), "running");
    session.apply(Control::Pause, ms(0));
    assert!(session.set_registers(registers));
    assert_eq!(session.machine().cpu().registers().a, 0x42);
}

#[test]
fn memory_changes_only_in_ram_and_without_messages() {
    let mut session = session(Some("1MHz"));
    assert_eq!(
        session.poke(0x0300, 0x55, None),
        Err("memory can be changed only while paused".to_string())
    );
    session.apply(Control::Pause, ms(0));
    session.poke(0x0300, 0x55, None).unwrap();
    assert_eq!(session.machine().bus().peek(0x0300), 0x55);
    assert_eq!(
        session.poke(0xF000, 0x00, None),
        Err("$F000 is ROM; only RAM can be changed".to_string())
    );
    assert_eq!(
        session.poke(0x9000, 0x00, None),
        Err("$9000 is unmapped; only RAM can be changed".to_string())
    );
    frame_at(&mut session, ms(10));
    assert!(session.debugger().messages().is_empty(), "no bus events");
}

#[test]
fn breakpoint_toggles_and_run_to_cursor() {
    let mut session = session(Some("1MHz"));
    session.toggle_breakpoint(0xF004);
    assert_eq!(session.debugger().breakpoints().len(), 1);
    session.toggle_breakpoint(0xF004);
    assert!(session.debugger().breakpoints().is_empty());

    session.run_to(0xF004, ms(0));
    assert_eq!(
        session.debugger.command(),
        Some(Command::Run),
        "only while paused"
    );
    session.apply(Control::Pause, ms(0));
    session.run_to(0xF004, ms(0));
    frame_at(&mut session, ms(1));
    assert!(!session.is_running());
    assert_eq!(session.machine().cpu().registers().pc, 0xF004);
    assert_eq!(session.status().state, "Paused");
}

#[test]
fn breakpoints_and_watchpoints_with_labels() {
    let mut session = session(Some("1MHz"));
    session
        .add_breakpoint(parse_location("loop").unwrap(), None)
        .unwrap();
    let error = session
        .add_breakpoint(parse_location("nowhere").unwrap(), None)
        .unwrap_err();
    assert_eq!(error.to_string(), "unknown label `nowhere`");
    session
        .add_watchpoint(Location::Address(0x0010), None, WatchKind::Write, None)
        .unwrap();
    assert_eq!(session.debugger().watchpoints().len(), 1);
    frame_at(&mut session, ms(1));
    assert!(!session.is_running(), "stopped by one of them");
}

#[test]
fn clock_for_microseconds() {
    assert_eq!(session(Some("6.125MHz")).clock_hz(), 6_125_000);
    assert_eq!(session(None).clock_hz(), 1_000_000, "nominal without CLOCK");
}

#[test]
fn banks_in_the_cpu_view() {
    // RAM banked at $0000-$3FFF, bank 2 selected by the program.
    // F000 LDA #2; STA $8200; BRA *
    let code = [0xA9, 0x02, 0x8D, 0x00, 0x82, 0x80, 0xFE];
    let mut rom = vec![0xEA; 0x1000];
    rom[..code.len()].copy_from_slice(&code);
    rom[0xFFA..].copy_from_slice(&[0x00, 0xF0, 0x00, 0xF0, 0x00, 0xF0]);
    let files = Files(vec![
        (
            PathBuf::from("/m/machine.cfg"),
            b"CPU 65C02\nCLOCK 1MHz\n$8200-$82FF MBANK $03 $0000-$3FFF\n\
              $4000-$7FFF RAM\n$F000-$FFFF ROM rom.bin\n"
                .to_vec(),
        ),
        (PathBuf::from("/m/rom.bin"), rom),
    ]);
    let options = StartupOptions {
        config: PathBuf::from("/m/machine.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
    };
    let setup = power_on(&options, &files, &NoSerialPorts).unwrap();
    let mut session = Session::new(setup, Duration::ZERO);
    frame_at(&mut session, ms(1));
    session.apply(Control::Pause, ms(1));
    assert_eq!(session.bank_shown_at(0x0300), Some(2));
    assert_eq!(session.bank_shown_at(0x4000), None, "outside the window");
    session
        .poke(0x0300, 0x77, session.bank_shown_at(0x0300))
        .unwrap();
    let bus = session.machine().bus();
    assert_eq!(bus.peek_in_bank(0x0300, 2), Some(0x77));
    assert_eq!(bus.peek_in_bank(0x0300, 0), Some(0x00));
}

#[test]
fn a_device_is_changed_from_its_window() {
    let setup = setup_with_items(None, &LOOP, "$8000-$800F VIA\n");
    let mut session = Session::new(setup, Duration::ZERO);
    assert!(
        session
            .config()
            .items
            .iter()
            .any(|item| matches!(item.value, MapItem::Device { .. })),
        "the configuration of the machine"
    );
    let via_of = |session: &Session| {
        session
            .machine()
            .bus()
            .devices()
            .find_map(|entry| entry.device.as_any().downcast_ref::<Via>())
            .map(|via| (via.port_a_input(), via.port_a_pins()))
    };
    let item = session
        .machine()
        .bus()
        .devices()
        .find(|entry| entry.device.as_any().is::<Via>())
        .map(|entry| entry.item)
        .expect("the VIA");
    assert_eq!(via_of(&session), Some((0xFF, 0xFF)), "inputs high at first");
    // Also while running: the pins are outside hardware.
    assert!(session.is_running());
    session
        .device_mut(item)
        .and_then(|device| device.as_any_mut().downcast_mut::<Via>())
        .expect("the VIA by its item")
        .set_port_a_input(0x5A);
    assert_eq!(via_of(&session), Some((0x5A, 0x5A)));
}
