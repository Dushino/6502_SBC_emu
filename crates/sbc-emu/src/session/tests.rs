//! Tests of the session with simulated time.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sbc_core::config::{FileSource, MapItem, StartupOptions, power_on};
use sbc_core::debugger::{Event, Location, WatchKind, parse_location};
use sbc_core::devices::{Acia, Via};
use sbc_core::serial::{LineSettings, NoSerialPorts, OfflineLink, SerialLink};

use super::*;
use crate::source_files::{SourceLevel, SourceRef};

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

/// The labels of the test ROM.
const LABELS: &str = "al 00F000 .start\nal 00F002 .loop\n";

/// The files of a machine with RAM and a 4 KiB ROM at `$F000` holding
/// `code`, with the reset vector `$F000` and an `RTI` at `$F010` for NMI
/// and IRQ; `items` are more lines of configuration.
fn machine_files(clock: Option<&str>, code: &[u8], items: &str, labels: &str) -> Files {
    let mut rom = vec![0xEA; 0x1000];
    rom[..code.len()].copy_from_slice(code);
    rom[0x010] = 0x40;
    rom[0xFFA..].copy_from_slice(&[0x10, 0xF0, 0x00, 0xF0, 0x10, 0xF0]);
    let clock = clock.map_or(String::new(), |clock| format!("CLOCK {clock}\n"));
    let config = format!(
        "CPU 65C02\n{clock}$0000-$7FFF RAM\n$F000-$FFFF ROM rom.bin\nLABELS rom.lbl\n{items}"
    );
    Files(vec![
        (PathBuf::from("/m/machine.cfg"), config.into_bytes()),
        (PathBuf::from("/m/rom.bin"), rom),
        (PathBuf::from("/m/rom.lbl"), labels.as_bytes().to_vec()),
    ])
}

/// The command line of the test machine.
fn options() -> StartupOptions {
    StartupOptions {
        config: PathBuf::from("/m/machine.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    }
}

/// The test machine with `code` in ROM.
fn setup_with(clock: Option<&str>, code: &[u8]) -> MachineSetup {
    setup_with_items(clock, code, "")
}

/// [`setup_with`] with more lines of configuration (`items`).
fn setup_with_items(clock: Option<&str>, code: &[u8], items: &str) -> MachineSetup {
    let files = machine_files(clock, code, items, LABELS);
    power_on(&options(), &files, &NoSerialPorts).unwrap()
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
    assert_eq!(session.speed(), Speed::Slowed(1), "real time");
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
    assert_eq!(session.speed(), Speed::Maximum, "without CLOCK always");
    session.set_speed(Speed::Slowed(1), ms(0));
    session.apply(Control::Speed(Speed::Slowed(10)), ms(0));
    assert_eq!(session.speed(), Speed::Maximum, "cannot be changed");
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
    session.apply(Control::Speed(Speed::Maximum), ms(0));
    assert_eq!(session.speed(), Speed::Maximum);
    let mut now = Duration::ZERO;
    session.frame(&mut || {
        now += ms(1);
        now
    });
    assert!(
        session.setup.machine.cycles() > 100_000,
        "far more than real time"
    );

    session.apply(Control::Speed(Speed::Slowed(1)), ms(20));
    assert_eq!(session.speed(), Speed::Slowed(1));
    let cycles = session.setup.machine.cycles();
    frame_at(&mut session, ms(30));
    let run = session.setup.machine.cycles() - cycles;
    assert!(
        run.abs_diff(10_000) < 8,
        "real time again from the switch: {run}"
    );
}

#[test]
fn run_to_cursor_while_running_stops_there() {
    // LDA #0; loop: INC $10; BRA loop.
    let mut session = session(Some("1MHz"));
    frame_at(&mut session, ms(1));
    assert!(session.is_running());
    session.run_to(0xF004, ms(1));
    assert!(session.is_running(), "runs on to the cursor");
    frame_at(&mut session, ms(2));
    assert!(!session.is_running(), "stopped at the cursor");
    assert_eq!(session.machine().cpu().registers().pc, 0xF004);
    // Without a pause or a breakpoint as the reason.
    assert_eq!(session.status().state, "Paused");
}

#[test]
fn slower_and_faster_step_along_the_speeds() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::Slower, ms(0));
    session.apply(Control::Slower, ms(0));
    assert_eq!(session.speed(), Speed::Slowed(100));
    for _ in 0..3 {
        session.apply(Control::Faster, ms(0));
    }
    assert_eq!(session.speed(), Speed::Maximum);
    // Without a clock nothing changes.
    let mut session = self::session(None);
    session.apply(Control::Slower, ms(0));
    assert_eq!(session.speed(), Speed::Maximum);
}

#[test]
fn slowed_down_runs_the_cycles_of_the_slower_clock() {
    let mut session = session(Some("1MHz"));
    session.apply(Control::Speed(Speed::Slowed(1000)), ms(0));
    assert_eq!(session.speed(), Speed::Slowed(1000));
    assert_eq!(session.status().state, "Running 1000× slower");
    // A second at 1 kHz: a thousand cycles, give or take an instruction.
    let start = session.setup.machine.cycles();
    for frame in 1..=60 {
        frame_at(&mut session, Duration::from_nanos(16_666_667 * frame));
    }
    let run = session.setup.machine.cycles() - start;
    assert!(run.abs_diff(1000) < 8, "{run}");
    // The speed down to hertz.
    let speed = session.status().speed.expect("measured");
    assert!(speed.ends_with("kHz (0.1 %)"), "{speed}");

    session.apply(Control::Speed(Speed::Slowed(1_000_000)), ms(2000));
    let start = session.setup.machine.cycles();
    for frame in 1..=600 {
        frame_at(
            &mut session,
            ms(2000) + Duration::from_nanos(16_666_667 * frame),
        );
    }
    let run = session.setup.machine.cycles() - start;
    assert!(run.abs_diff(10) < 8, "ten seconds at 1 Hz: {run}");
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
    assert_eq!(status.cpu.as_deref(), Some("stopped (STP)"));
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
        Some(Command::RunTo {
            address: 0xF004,
            bank: None
        }),
        "also while running"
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
        debug_infos: Vec::new(),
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

#[test]
fn power_cycle_reads_everything_again_and_runs() {
    let mut session = session(Some("1MHz"));
    session
        .add_breakpoint(parse_location("loop").unwrap(), None)
        .unwrap();
    frame_at(&mut session, ms(1));
    assert!(!session.is_running(), "at the breakpoint");
    session.poke(0x0300, 0xAB, None).unwrap();
    let files = machine_files(Some("1MHz"), &LOOP, "", LABELS);
    session
        .load_program(&files, Path::new("/m/missing.com"), None)
        .unwrap_err();
    assert_eq!(session.debugger().messages().len(), 1);

    // The ROM was rebuilt: two NOPs in front, `loop` is now at $F004.
    let code = [0xEA, 0xEA, 0xA9, 0x00, 0xE6, 0x10, 0x80, 0xFC];
    let rebuilt = machine_files(
        Some("1MHz"),
        &code,
        "",
        "al 00F000 .start\nal 00F004 .loop\n",
    );
    session.set_speed(Speed::Slowed(100), ms(2));
    session
        .power_cycle(&options(), &rebuilt, &NoSerialPorts, ms(2))
        .unwrap();
    assert!(session.is_running(), "runs again");
    assert_eq!(session.speed(), Speed::Slowed(100), "the speed stays");
    let bus = session.machine().bus();
    assert_eq!(bus.peek(0x0300), 0x00, "RAM as at power-on");
    assert_eq!(bus.peek(0xF000), 0xEA, "the new ROM");
    let breakpoint = session.debugger().breakpoints().iter().next().unwrap();
    assert_eq!(
        breakpoint.address(),
        Some(0xF004),
        "the label's new address"
    );
    assert_eq!(session.debugger().messages().len(), 1, "messages stay");
    assert!(session.debugger().trace().is_empty());
    let cycles = session.machine().cycles();
    assert_eq!(session.debugger().stopwatch().elapsed(cycles), cycles);

    frame_at(&mut session, ms(3));
    assert!(!session.is_running());
    assert_eq!(session.machine().cpu().registers().pc, 0xF004);
}

#[test]
fn a_failed_power_cycle_keeps_the_machine() {
    let mut session = session(Some("1MHz"));
    frame_at(&mut session, ms(10));
    let cycles = session.machine().cycles();
    // The ROM is being rebuilt: the file is missing.
    let mut broken = machine_files(Some("1MHz"), &LOOP, "", LABELS);
    broken.0.retain(|(path, _)| !path.ends_with("rom.bin"));
    let error = session
        .power_cycle(&options(), &broken, &NoSerialPorts, ms(11))
        .unwrap_err();
    assert!(!error.powered_on);
    assert!(
        error
            .message
            .starts_with("/m/machine.cfg:4: ROM file `rom.bin`: "),
        "{}",
        error.message
    );
    assert_eq!(session.machine().cycles(), cycles, "the same machine");
    assert!(session.is_running(), "still running");
    let message = session.debugger().messages().last().unwrap();
    assert_eq!(message.event, Event::LoadFailed);
    assert_eq!(message.text(), format!("power cycle: {}", error.message));
}

/// Serial devices that can be open only once, like the real ones.
#[derive(Default)]
struct ExclusivePorts {
    open: Rc<Cell<bool>>,
    unplugged: Cell<bool>,
}

/// The link of [`ExclusivePorts`]; closes the device when dropped.
struct ExclusiveLink(Rc<Cell<bool>>);

impl Drop for ExclusiveLink {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl SerialLink for ExclusiveLink {
    fn send(&mut self, _byte: u8) {}

    fn receive(&mut self) -> Option<u8> {
        None
    }

    fn configure(&mut self, _settings: LineSettings) -> Option<String> {
        None
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl SerialPorts for ExclusivePorts {
    fn open(&self, _path: &Path, _fixed_baud: Option<u32>) -> Result<Box<dyn SerialLink>, String> {
        if self.unplugged.get() {
            Err("does not exist".to_string())
        } else if self.open.get() {
            Err("is in use by another program".to_string())
        } else {
            self.open.set(true);
            Ok(Box::new(ExclusiveLink(Rc::clone(&self.open))))
        }
    }
}

/// The link of the ACIA of `session`.
fn acia_link(session: &Session) -> &dyn SerialLink {
    session
        .machine()
        .bus()
        .devices()
        .find_map(|entry| entry.device.as_any().downcast_ref::<Acia>())
        .expect("the ACIA")
        .link()
}

#[test]
fn power_cycle_opens_the_serial_device_again() {
    let ports = ExclusivePorts::default();
    let files = machine_files(None, &LOOP, "$8100-$810F ACIA /dev/ttyUSB0\n", LABELS);
    let setup = power_on(&options(), &files, &ports).unwrap();
    let mut session = Session::new(setup, Duration::ZERO);
    assert!(ports.open.get());

    session
        .power_cycle(&options(), &files, &ports, ms(1))
        .expect("the old machine closes the device first");
    assert!(ports.open.get());
    assert!(acia_link(&session).as_any().is::<ExclusiveLink>());

    // The adapter was unplugged: the new machine runs without it.
    ports.unplugged.set(true);
    let error = session
        .power_cycle(&options(), &files, &ports, ms(2))
        .unwrap_err();
    assert!(error.powered_on);
    assert!(
        error.message.ends_with("does not exist"),
        "{}",
        error.message
    );
    assert!(!ports.open.get(), "closed by the old machine");
    let offline = acia_link(&session).as_any().downcast_ref::<OfflineLink>();
    assert_eq!(
        offline.map(OfflineLink::path),
        Some(Path::new("/dev/ttyUSB0"))
    );
    assert!(session.is_running());
    assert_eq!(session.debugger().messages().len(), 1);

    // Plugged in again.
    ports.unplugged.set(false);
    session
        .power_cycle(&options(), &files, &ports, ms(3))
        .unwrap();
    assert!(ports.open.get());
}

#[test]
fn programs_are_loaded_only_while_paused() {
    let mut session = session(None);
    let files = Files(vec![
        (
            PathBuf::from("/p/prog.com"),
            vec![0xFF, 0xFF, 0x00, 0x03, 0x01, 0x03, 0x12, 0x34],
        ),
        (
            PathBuf::from("/p/rom.com"),
            vec![
                0xFF, 0xFF, 0x00, 0x03, 0x00, 0x03, 0x56, 0x00, 0xF0, 0x00, 0xF0, 0x99,
            ],
        ),
    ]);
    let prog = Path::new("/p/prog.com");
    assert_eq!(
        session.load_program(&files, prog, None).unwrap_err(),
        "a program can be loaded only while paused"
    );
    session.pause();
    let loaded = session.load_program(&files, prog, None).unwrap();
    assert_eq!((loaded.segments, loaded.bytes, loaded.bank), (1, 2, None));
    let bus = session.machine().bus();
    assert_eq!((bus.peek(0x0300), bus.peek(0x0301)), (0x12, 0x34));
    assert!(session.debugger().messages().is_empty());
    assert!(!session.is_running(), "not started");

    // The second segment would go into ROM: nothing is loaded.
    let error = session
        .load_program(&files, Path::new("/p/rom.com"), None)
        .unwrap_err();
    assert!(error.starts_with("program `/p/rom.com`: "), "{error}");
    assert_eq!(session.machine().bus().peek(0x0300), 0x12, "unchanged");
    let message = session.debugger().messages().last().unwrap();
    assert_eq!((message.event, message.text()), (Event::LoadFailed, error));
}

#[test]
fn a_pin_point_set_from_a_window_stops_the_program() {
    use sbc_core::debugger::Edge;

    let setup = setup_with_items(Some("1MHz"), &LOOP, "$8000-$800F VIA\n");
    let mut session = Session::new(setup, Duration::ZERO);
    let devices = session.devices_with_pins();
    assert_eq!(devices.len(), 1, "only the VIA has pins");
    let (item, name, pins) = devices[0].clone();
    assert_eq!(name, "6522 VIA ($8000-$800F)");
    assert_eq!(pins.len(), 21);
    assert_eq!(
        session.set_pin_point(item, "PA9", Some(Edge::Any)),
        Err(PinPointError::NoPin("PA9".to_string()))
    );
    let id = session
        .set_pin_point(item, "PA0", Some(Edge::Rising))
        .unwrap()
        .expect("a point");
    let again = session.set_pin_point(item, "PA0", Some(Edge::Falling));
    assert_eq!(again, Ok(Some(id)), "the same point, another edge");
    frame_at(&mut session, ms(1));
    assert!(session.is_running());

    // PA0 switched low in the window while the program runs.
    session
        .device_mut(item)
        .and_then(|device| device.as_any_mut().downcast_mut::<Via>())
        .expect("the VIA")
        .set_port_a_input(0xFE);
    frame_at(&mut session, ms(2));
    assert!(!session.is_running());
    let state = session.status().state;
    assert!(
        state.contains("pin PA0 of 6522 VIA ($8000-$800F) went low (changed from outside)"),
        "{state}"
    );

    assert_eq!(session.set_pin_point(item, "PA0", None), Ok(None));
    assert!(session.debugger().pin_points().is_empty());
    assert_eq!(
        session.set_pin_point(item, "PA0", None),
        Ok(None),
        "nothing to remove"
    );
}

#[test]
fn a_pin_recorded_from_a_window_is_a_channel_of_the_analyser() {
    let setup = setup_with_items(Some("1MHz"), &LOOP, "$8000-$800F VIA\n");
    let mut session = Session::new(setup, Duration::ZERO);
    let devices = session.devices();
    assert_eq!(devices.len(), 1);
    let (item, name) = devices[0].clone();
    assert_eq!(name, "6522 VIA ($8000-$800F)");
    assert_eq!(
        session.record_pin(item, "PA9", true),
        Err(PinPointError::NoPin("PA9".to_string()))
    );
    session.record_pin(item, "PA0", true).unwrap();
    frame_at(&mut session, ms(1));
    // PA0 switched low in the window while the program runs.
    session
        .device_mut(item)
        .and_then(|device| device.as_any_mut().downcast_mut::<Via>())
        .expect("the VIA")
        .set_port_a_input(0xFE);
    frame_at(&mut session, ms(2));
    assert!(session.is_running(), "recording does not stop");
    let (analyzer, _) = session.analyzer_and_machine();
    assert_eq!(analyzer.recording().entries().len(), 1);
    session.record_pin(item, "PA0", false).unwrap();
    assert!(session.debugger().analyzer().channels().is_empty());
}

/// Files in memory for the pattern generator.
struct StimFiles(Vec<(PathBuf, String)>);

impl FileSource for StimFiles {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.clone().into_bytes())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "file not found"))
    }
}

#[test]
fn the_pattern_generator_runs_and_its_pins_take_precedence() {
    use crate::port_window::PortInWindow;
    use crate::test_support::{headless_context, imgui_lock};
    use sbc_core::devices::PortIn;

    let setup = setup_with_items(
        Some("1MHz"),
        &LOOP,
        "$8000-$800F VIA\n$8300-$8300 PORT_IN\n",
    );
    let mut session = Session::new(setup, Duration::ZERO);
    let devices = session.pin_devices();
    assert_eq!(devices.len(), 2);
    let (via, port) = (devices[0].item, devices[1].item);
    assert_eq!(session.generator_driven(via), (0, None));
    let files = StimFiles(vec![(
        PathBuf::from("/m/clock.stim"),
        "$device $8000\nCB1 = 0\n".into(),
    )]);
    let text = "$device $8000\nPA0 = 0\n$device $8300\nD0 = 1\n$stimulate clock.stim\n#1000000\n";
    assert_eq!(
        session
            .start_generator(Path::new("/m/main.stim"), "PZ = 1\n", &files)
            .unwrap_err()[0]
            .to_string(),
        "main.stim, line 1: no device chosen: write `$device <address>` above, e.g. `$device $8000`"
    );
    session
        .start_generator(Path::new("/m/main.stim"), text, &files)
        .unwrap();
    frame_at(&mut session, ms(1));
    assert_eq!(
        session.generator_driven(via),
        (1 << 0 | 1 << 18, Some("main.stim".to_string())),
        "PA0 and CB1 (from clock.stim)"
    );
    assert_eq!(session.generator_driven(port).0, 1);

    // The window of the input port leaves D0 to the generator.
    let range = sbc_core::address::AddressRange::new(0x8300, 0x8300).unwrap();
    let mut window = PortInWindow::new(port, range, &PortIn::new());
    window.open = false;
    {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let ui = context.frame();
        window.draw(ui, &mut session);
        let _ = context.render_legacy();
    }
    let levels = session.machine().bus().device(port).unwrap().pin_levels();
    assert_eq!(levels, 1, "D0 high by the generator, the switches off");

    session.stop_generator();
    assert_eq!(session.generator_driven(via), (0, None), "released");
}

#[test]
fn warnings_of_the_power_on_become_messages() {
    let labels = "al 00F000 .start\nal 5D75C8 .CPU_FREQ\n";
    let files = machine_files(Some("1MHz"), &LOOP, "", labels);
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let mut session = Session::new(setup, Duration::ZERO);
    let texts = |session: &Session| -> Vec<String> {
        session
            .debugger()
            .messages()
            .iter()
            .map(|message| message.text())
            .collect()
    };
    let warning = "label file `rom.lbl`, line 2: `CPU_FREQ` = $5D75C8 exceeds $FFFF: a constant, not an address; left out";
    assert_eq!(texts(&session), [warning]);
    assert_eq!(
        session.debugger().messages().last().unwrap().event,
        Event::LoadWarning
    );
    assert!(session.is_running(), "a warning does not stop");
    session
        .power_cycle(&options(), &files, &NoSerialPorts, ms(1))
        .unwrap();
    assert_eq!(
        session.debugger().messages().last().unwrap().count,
        2,
        "again after the power cycle (counted)"
    );
}

/// A VIA at `$8000` with a 4 × 4 keypad on port B and three extra keys.
const KEYPAD_ITEMS: &str = "$8000-$800F VIA\n\
    KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \\\n\
    KEYS \"1 2 3 A\" \"4 5 6 B\" \"7 8 9 C\" \"E 0 F D\" EXTRA RS:RESET ST:NMI IQ:IRQ\n";

#[test]
fn the_keypad_and_its_extra_keys() {
    let setup = setup_with_items(Some("1MHz"), &LOOP, KEYPAD_ITEMS);
    let mut session = Session::new(setup, Duration::ZERO);
    let via = session.devices()[0].0;
    assert_eq!(
        session.pin_owners(via),
        [(0xF000, "keypad 1".to_string())],
        "PB4-PB7"
    );
    assert_eq!(session.pin_owner(via, 12).as_deref(), Some("keypad 1"));
    assert_eq!(session.pin_owner(via, 8), None);

    // All rows are inputs (high), so no row is active: a key changes nothing.
    session.press_key(0, 0, true);
    assert!(session.machine().keypads()[0].pressed(0));

    // IRQ: held while the key is held, together with the toolbar's button.
    session.hold_extra(0, 2, true, ms(1));
    assert!(session.machine().irq_button());
    session.set_irq_button(false);
    assert!(session.machine().irq_button(), "the key still holds it");
    session.hold_extra(0, 2, false, ms(1));
    assert!(!session.machine().irq_button());

    // RES resets the machine (the PC at the reset vector again).
    frame_at(&mut session, ms(5));
    assert_ne!(session.machine().cpu().registers().pc, 0xF000);
    session.hold_extra(0, 0, true, ms(5));
    assert_eq!(session.machine().cpu().registers().pc, 0xF000);
    session.hold_extra(0, 0, false, ms(5));
}

#[test]
fn the_ports_test_machine_copies_its_font_to_vga4_without_messages() {
    let options = StartupOptions {
        config: PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/ports/ports.cfg"
        )),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let setup = power_on(&options, &sbc_core::config::DiskFiles, &NoSerialPorts).unwrap();
    let mut session = Session::new(setup, Duration::ZERO);
    frame_at(&mut session, ms(100));
    let rom_writes = session
        .debugger()
        .messages()
        .iter()
        .filter(|message| message.event == Event::RomWrite)
        .count();
    assert_eq!(rom_writes, 0);
    assert!(session.machine().bus().vga().is_some());
}

/// The test program of the `.zap` level (`tests/data/zap`), powered on.
fn zap_session() -> (StartupOptions, Session) {
    let options = StartupOptions {
        config: PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/zap/zap.cfg"
        )),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let setup = power_on(&options, &sbc_core::config::DiskFiles, &NoSerialPorts).unwrap();
    (options, Session::new(setup, Duration::ZERO))
}

#[test]
fn a_program_of_zapc_has_two_levels_of_sources() {
    let (options, mut session) = zap_session();
    session.pause();
    assert!(session.has_zap());
    assert_eq!(session.source_level(), SourceLevel::Zap, "by default");
    assert_eq!(session.sources().files[0].name, "prog.zap");
    // `counter += 1` is line 11 of prog.zap and line 32 of prog.s.
    let line = session.source_line_at(0xF009).unwrap();
    assert_eq!(line.line, 11);
    assert_eq!(session.sources().place(line), "prog.zap:11");

    // A breakpoint on a `.zap` line resolves at both levels and after a
    // power cycle, which keeps the level.
    session
        .add_breakpoint(
            Location::Source {
                file: "prog.zap".to_string(),
                line: 12,
            },
            None,
        )
        .unwrap();
    session.set_source_level(SourceLevel::Assembly);
    assert_eq!(session.sources().files[0].name, "prog.s");
    let line = session.source_line_at(0xF009).unwrap();
    assert_eq!(session.sources().place(line), "prog.s:32");
    session
        .power_cycle(
            &options,
            &sbc_core::config::DiskFiles,
            &NoSerialPorts,
            ms(1),
        )
        .unwrap();
    assert_eq!(session.source_level(), SourceLevel::Assembly);
    let breakpoint = session.debugger().breakpoints().iter().next().unwrap();
    assert_eq!(breakpoint.addresses, [0xF00B]);
    session.set_source_level(SourceLevel::Zap);
    assert_eq!(session.sources().files[0].name, "prog.zap");
}

#[test]
fn without_zapc_the_sources_are_the_assembly() {
    let mut session = session(None);
    assert!(!session.has_zap());
    session.set_source_level(SourceLevel::Zap);
    assert_eq!(session.source_level(), SourceLevel::Assembly);
    assert!(session.sources().files.is_empty());
}

#[test]
fn the_dot_of_a_breakpoint_shows_on_every_line_that_holds_its_address() {
    let (_, mut session) = zap_session();
    session.pause();
    // `BRA` at $F00E: the second instruction of the `.zap` line 12
    // (`Twice()`), the line 35 of prog.s.
    session
        .add_breakpoint(Location::Address(0xF00E), None)
        .unwrap();
    let zap_line = SourceRef { file: 0, line: 12 };
    assert_eq!(session.source_marker(zap_line), Some(true));
    session.set_source_level(SourceLevel::Assembly);
    let assembly_line = SourceRef { file: 0, line: 35 };
    assert_eq!(session.source_marker(assembly_line), Some(true));
    assert_eq!(
        session.source_marker(SourceRef { file: 0, line: 34 }),
        None,
        "JSR"
    );

    // F9 on the `.zap` line removes it.
    session.set_source_level(SourceLevel::Zap);
    session.toggle_source_breakpoint(zap_line);
    assert!(session.debugger().breakpoints().is_empty());
}

/// Runs frames 10 ms apart from `*now` until the session pauses (at most a
/// second).
fn until_paused(session: &mut Session, now: &mut Duration) {
    for _ in 0..100 {
        if !session.is_running() {
            return;
        }
        *now += ms(10);
        frame_at(session, *now);
    }
    panic!("still running at {:?}", now);
}

/// The PC and where it is at the level shown (`-` without a source).
fn place_of_pc(session: &Session) -> (u16, String) {
    let pc = session.machine().cpu().registers().pc;
    let place = session
        .source_line_at(pc)
        .map_or_else(|| "-".to_string(), |line| session.sources().place(line));
    (pc, place)
}

#[test]
fn stepping_goes_on_in_the_assembly_and_then_by_instructions() {
    let (_, mut session) = zap_session();
    let mut now = Duration::ZERO;
    // Stopped on `Store(counter)` (called from the loop of `main`).
    session
        .add_breakpoint(
            Location::Source {
                file: "prog.zap".to_string(),
                line: 17,
            },
            None,
        )
        .unwrap();
    until_paused(&mut session, &mut now);
    assert_eq!(place_of_pc(&session), (0xF014, "prog.zap:17".to_string()));
    session.clear_points();

    let mut step = |over: bool| {
        session.step_line(over, now);
        until_paused(&mut session, &mut now);
        place_of_pc(&session)
    };
    let at = |pc: u16, place: &str| (pc, place.to_string());
    // The tail call `JMP _STORE`: the start of `Store` stores its parameter
    // and belongs to its first line.
    assert_eq!(step(false), at(0xF019, "prog.zap:23"));
    // The block `asm` has no `.zap` lines: its assembly lines.
    assert_eq!(step(true), at(0xF01F, "prog.s:57"), "lda #$55");
    assert_eq!(step(false), at(0xF021, "prog.s:58"), "jsr $E000");
    // Into the routine without a source: by instructions.
    assert_eq!(step(false), at(0xE000, "-"), "LDX #$01");
    assert_eq!(step(false), at(0xE002, "-"), "INX");
    assert_eq!(step(true), at(0xE003, "-"), "RTS, F10 too");
    assert_eq!(step(false), at(0xF024, "prog.s:61"), "RTS after the block");
    // Back in `main`, in the middle of `Twice()`: it stops there, before
    // the `BRA` (plan step 52), then on to the next line.
    assert_eq!(step(false), at(0xF00E, "prog.zap:12"));
    assert_eq!(step(false), at(0xF009, "prog.zap:11"));
}

/// Plan steps 51 and 52: F11 on a `.zap` line without a call.
#[test]
fn stepping_into_a_line_without_a_call_goes_through_its_instructions() {
    let (_, mut session) = zap_session();
    let mut now = Duration::ZERO;
    session
        .add_breakpoint(Location::Address(0xF019), None)
        .unwrap();
    until_paused(&mut session, &mut now);
    session.clear_points();
    let shown = |session: &Session| {
        let place = |line| session.sources().place(line);
        let pc = session.machine().cpu().registers().pc;
        (
            pc,
            session.pc_line().map(place).unwrap_or_default(),
            session.stepped_line().map(place),
        )
    };
    let in_zap = |pc, place: &str| (pc, place.to_string(), None);
    let inside = |pc, place: &str| (pc, place.to_string(), Some("prog.zap:23".to_string()));
    assert_eq!(shown(&session), in_zap(0xF019, "prog.zap:23"));
    let mut step = |session: &mut Session, over: bool| {
        session.step_line(over, now);
        until_paused(session, &mut now);
        shown(session)
    };
    // First `STA _STORE$VAL` is only shown, in the assembly; nothing is
    // executed. Then every step executes the instruction shown.
    let before = session.machine().cycles();
    assert_eq!(step(&mut session, false), inside(0xF019, "prog.s:52"));
    assert_eq!(session.machine().cycles(), before);
    assert_eq!(step(&mut session, false), inside(0xF01B, "prog.s:54"));
    assert_eq!(session.machine().cycles(), before + 3, "one STA");
    assert_eq!(step(&mut session, false), inside(0xF01D, "prog.s:55"));
    // The end of the line: the block `asm`.
    assert_eq!(step(&mut session, false), in_zap(0xF01F, "prog.s:57"));

    // Step over finishes the line, from its first instruction shown and
    // from the middle.
    let back = |session: &mut Session| {
        let mut registers = session.machine().cpu().registers();
        registers.pc = 0xF019;
        session.set_registers(registers);
    };
    back(&mut session);
    assert_eq!(step(&mut session, false), inside(0xF019, "prog.s:52"));
    assert_eq!(step(&mut session, true), in_zap(0xF01F, "prog.s:57"));
    back(&mut session);
    step(&mut session, false);
    assert_eq!(step(&mut session, false), inside(0xF01B, "prog.s:54"));
    assert_eq!(step(&mut session, true), in_zap(0xF01F, "prog.s:57"));

    // Only a step shows the assembly: the PC set there is in the line.
    back(&mut session);
    step(&mut session, false);
    let mut registers = session.machine().cpu().registers();
    registers.pc = 0xF01D;
    session.set_registers(registers);
    assert_eq!(shown(&session), in_zap(0xF01D, "prog.zap:23"));

    // The assembly has the addresses of these lines too.
    let file = session.sources().files.len() - 1;
    let address = |line| session.source_address(SourceRef { file, line });
    assert_eq!(session.sources().files[file].name, "prog.s");
    assert_eq!((address(54), address(57)), (Some(0xF01B), Some(0xF01F)));

    // A line of one instruction is shown too, then on to the next line.
    let mut registers = session.machine().cpu().registers();
    registers.pc = 0xF009;
    session.set_registers(registers);
    let shown = (
        0xF009,
        "prog.s:32".to_string(),
        Some("prog.zap:11".to_string()),
    );
    assert_eq!(step(&mut session, false), shown);
    assert_eq!(step(&mut session, false), in_zap(0xF00B, "prog.zap:12"));
}

/// Plan step 52: F11 at a return stops where it leads to, also in the
/// middle of a `.zap` line; step over goes on to the next line as before.
#[test]
fn a_return_into_the_middle_of_a_line_is_shown() {
    let (_, mut session) = zap_session();
    let mut now = Duration::ZERO;
    for (over, pc, place, stepped) in [
        (false, 0xF00E, "prog.s:35", Some("prog.zap:12")),
        (true, 0xF009, "prog.zap:11", None),
    ] {
        // The `RTS` after the block `asm` of `Store`.
        session
            .add_breakpoint(Location::Address(0xF024), None)
            .unwrap();
        session.start(Command::Run, now);
        until_paused(&mut session, &mut now);
        session.clear_points();
        session.step_line(over, now);
        until_paused(&mut session, &mut now);
        assert_eq!(session.machine().cpu().registers().pc, pc);
        let name = |line: Option<SourceRef>| line.map(|line| session.sources().place(line));
        assert_eq!(name(session.pc_line()).as_deref(), Some(place));
        assert_eq!(name(session.stepped_line()).as_deref(), stepped);
    }

    // The return from an interrupt too: an `RTI` in RAM, back to the `LDA`
    // in the middle of `copy = val`.
    let mut registers = session.machine().cpu().registers();
    (registers.pc, registers.s) = (0x0300, 0xF0);
    session.set_registers(registers);
    for (address, byte) in [
        (0x0300, 0x40),
        (0x01F1, 0x04),
        (0x01F2, 0x1B),
        (0x01F3, 0xF0),
    ] {
        session.poke(address, byte, None).unwrap();
    }
    session.step_line(false, now);
    until_paused(&mut session, &mut now);
    let name = |line: Option<SourceRef>| line.map(|line| session.sources().place(line));
    assert_eq!(name(session.pc_line()).as_deref(), Some("prog.s:54"));
    assert_eq!(name(session.stepped_line()).as_deref(), Some("prog.zap:23"));
}

/// Plan step 51: `Store(counter)`, the last line of `Twice`, is `JMP
/// _STORE`.
#[test]
fn stepping_over_a_call_made_as_a_jump() {
    let (_, mut session) = zap_session();
    let mut now = Duration::ZERO;
    let mut at_call = |session: &mut Session| {
        session
            .add_breakpoint(Location::Address(0xF014), None)
            .unwrap();
        session.start(Command::Run, now);
        until_paused(session, &mut now);
        session.clear_points();
        assert_eq!(place_of_pc(session), (0xF014, "prog.zap:17".to_string()));
        now
    };
    let mut time = at_call(&mut session);
    session.step_line(true, time);
    until_paused(&mut session, &mut time);
    assert_eq!(
        place_of_pc(&session),
        (0xF009, "prog.zap:11".to_string()),
        "the next line of `main`, which called `Twice`"
    );

    // Step into enters it; the assembly level steps by its lines as before.
    let mut time = at_call(&mut session);
    session.step_line(false, time);
    until_paused(&mut session, &mut time);
    assert_eq!(place_of_pc(&session), (0xF019, "prog.zap:23".to_string()));
    let mut time = at_call(&mut session);
    session.set_source_level(SourceLevel::Assembly);
    for pc in [0xF016, 0xF019] {
        session.step_line(true, time);
        until_paused(&mut session, &mut time);
        assert_eq!(place_of_pc(&session).0, pc);
    }
}

#[test]
fn stepping_over_a_call_of_code_without_a_source() {
    let (_, mut session) = zap_session();
    let mut now = Duration::ZERO;
    session
        .add_breakpoint(Location::Address(0xF021), None)
        .unwrap();
    until_paused(&mut session, &mut now);
    assert_eq!(place_of_pc(&session), (0xF021, "prog.s:58".to_string()));
    session.clear_points();
    session.step_line(true, now);
    until_paused(&mut session, &mut now);
    assert_eq!(place_of_pc(&session), (0xF024, "prog.s:61".to_string()));

    // At the assembly level the same code is stepped by its own lines.
    session.set_source_level(SourceLevel::Assembly);
    assert_eq!(session.sources().files.len(), 1, "prog.s alone");
    assert_eq!(place_of_pc(&session), (0xF024, "prog.s:61".to_string()));
}
