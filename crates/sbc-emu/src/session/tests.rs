//! Tests of the session with simulated time.

use std::io;
use std::path::{Path, PathBuf};

use sbc_core::config::{FileSource, StartupOptions, power_on};
use sbc_core::debugger::parse_location;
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
    let mut rom = vec![0xEA; 0x1000];
    rom[..code.len()].copy_from_slice(code);
    rom[0x010] = 0x40;
    rom[0xFFA..].copy_from_slice(&[0x10, 0xF0, 0x00, 0xF0, 0x10, 0xF0]);
    let clock = clock.map_or(String::new(), |clock| format!("CLOCK {clock}\n"));
    let config =
        format!("CPU 65C02\n{clock}$0000-$7FFF RAM\n$F000-$FFFF ROM rom.bin\nLABELS rom.lbl\n");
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
