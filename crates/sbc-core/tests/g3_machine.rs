//! End-to-end test of the reference machine Ex65C02SBC_G3 + VGA4: the
//! machine is built from a configuration file and runs a test ROM written
//! for ca65 (`tests/data/g3/`) through the debugger, as the user interface
//! will run it. All parts work together: CPU, bus with bank switching, VIA,
//! ACIA with the terminal, VGA4, configuration, labels and the debugger.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use sbc_core::config::{DiskFiles, MachineSetup, StartupOptions, power_on};
use sbc_core::debugger::{Command, Debugger, Location, Stop, WatchKind, parse_location};
use sbc_core::devices::vga::{AREA_SIZE, COLUMNS};
use sbc_core::devices::{Acia, Vga, VgaArea};
use sbc_core::formats::Labels;
use sbc_core::machine::Machine;
use sbc_core::serial::{NoSerialPorts, TerminalBuffer, TerminalLink};

/// Clock of the reference machine.
const CLOCK: u64 = 6_125_000;

/// Cycles of one frame of the user interface (60 frames per second).
const FRAME: u64 = CLOCK / 60;

/// Colours used by the test ROM.
const SCREEN_FG: u8 = 0xFE;
const SCREEN_BG: u8 = 0x51;
const TITLE_FG: u8 = 0x3F;
const TITLE_BG: u8 = 0xC0;

/// Power-on of the machine of `tests/data/g3/g3.cfg`.
fn power() -> MachineSetup {
    let config = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/g3/g3.cfg");
    let options = StartupOptions {
        config,
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    power_on(&options, &DiskFiles, &NoSerialPorts).expect("the test machine builds")
}

/// The terminal the ACIA of the configuration is connected to.
fn terminal(machine: &Machine) -> Rc<RefCell<TerminalBuffer>> {
    let entry = machine
        .bus()
        .devices()
        .find(|entry| entry.device.name() == "6551 ACIA")
        .expect("the machine has an ACIA");
    let acia = entry.device.as_any().downcast_ref::<Acia>().unwrap();
    let link = acia.link().as_any().downcast_ref::<TerminalLink>();
    link.expect("the ACIA is on the terminal").buffer()
}

/// Lets the debugger's command run for `cycles`, one frame at a time, and
/// checks that it does not stop.
fn run_for(debugger: &mut Debugger, machine: &mut Machine, cycles: u64) {
    let start = machine.cycles();
    while machine.cycles() - start < cycles {
        let report = debugger.run(machine, FRAME);
        assert_eq!(report.stop, None, "stopped at cycle {}", machine.cycles());
    }
}

/// Runs a command until it stops; panics if it does not within a second.
fn run_until_stop(debugger: &mut Debugger, machine: &mut Machine, command: Command) -> Stop {
    debugger.start(command, machine);
    for _ in 0..60 {
        if let Some(stop) = debugger.run(machine, FRAME).stop {
            return stop;
        }
    }
    panic!("{command:?} did not stop within a second");
}

/// The messages of the debugger as text.
fn messages(debugger: &Debugger) -> Vec<String> {
    debugger
        .messages()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn address(labels: &Labels, name: &str) -> u16 {
    labels
        .address_of(name)
        .unwrap_or_else(|| panic!("no label {name}"))
}

fn vga(machine: &Machine) -> &Vga {
    machine.bus().vga().expect("the machine has VGA4")
}

/// A row of the screen as text.
fn text_row(machine: &Machine, row: usize) -> String {
    let text = vga(machine).area(VgaArea::Text);
    text[row * COLUMNS..(row + 1) * COLUMNS]
        .iter()
        .map(|&code| char::from(code))
        .collect()
}

/// The font of the test ROM: byte i is (i * 37 + 11) & $FF.
fn rom_font() -> Vec<u8> {
    (0..AREA_SIZE)
        .map(|index| (index * 37 + 11) as u8)
        .collect()
}

/// The machine after the test ROM has set it up (a tenth of a second).
fn started() -> (Machine, Labels, Debugger) {
    let setup = power();
    let mut machine = setup.machine;
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    run_for(&mut debugger, &mut machine, CLOCK / 10);
    (machine, setup.labels, debugger)
}

#[test]
fn the_whole_machine_runs_the_test_rom_for_one_second() {
    let setup = power();
    let labels = setup.labels;
    let mut machine = setup.machine;
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    run_for(&mut debugger, &mut machine, CLOCK);
    assert_eq!(messages(&debugger), Vec::<String>::new(), "no warnings");

    // Bank switching: every bank kept its marker; RAM BANK 0 shows bank 0.
    let bus = machine.bus();
    let results = address(&labels, "BANK_RESULTS");
    let read: Vec<u8> = (0..9).map(|offset| bus.peek(results + offset)).collect();
    assert_eq!(read, [0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB0]);
    for bank in 0..8 {
        assert_eq!(bus.peek_in_bank(0x0300, bank), Some(0xB0 + bank));
    }
    assert_eq!(bus.selected_bank(), Some(0));

    // VIA: 100 interrupts per second, less the time of the set-up.
    let ticks_at = address(&labels, "TICKS");
    let ticks = u16::from_le_bytes([bus.peek(ticks_at), bus.peek(ticks_at + 1)]);
    assert!((98..=100).contains(&ticks), "{ticks} ticks");

    // VGA4: the font copied through ROM, the cleared screen and the title.
    let vga = vga(&machine);
    assert_eq!(vga.area(VgaArea::Font)[..], rom_font()[..]);
    assert_eq!(
        text_row(&machine, 0),
        format!("{:<40}", "G3 TEST"),
        "the title on row 0"
    );
    assert_eq!(text_row(&machine, 29), " ".repeat(40), "the last row");
    assert_eq!(vga.area(VgaArea::Foreground)[0], TITLE_FG);
    assert_eq!(vga.area(VgaArea::Background)[0], TITLE_BG);
    assert_eq!(vga.area(VgaArea::Foreground)[1199], SCREEN_FG);
    assert_eq!(vga.area(VgaArea::Background)[1199], SCREEN_BG);
    assert_eq!(bus.peek(0x6800), b'G', "the RAM under the text area");
}

#[test]
fn the_picture_shows_the_screen() {
    let (machine, _, _) = started();
    let vga = vga(&machine);
    let font = rom_font();
    // Cell 0 is `G` of the title, cell 1199 a space of the cleared screen.
    let cells = [
        (0, 0, b'G', TITLE_FG, TITLE_BG),
        (39, 29, b' ', SCREEN_FG, SCREEN_BG),
    ];
    for (column, row, code, fg, bg) in cells {
        for line in 0..8 {
            let bits = font[usize::from(code) * 8 + line];
            for pixel in 0..8 {
                let expected = if bits & (0x80 >> pixel) != 0 { fg } else { bg };
                let (x, y) = (column * 8 + pixel, row * 8 + line);
                assert_eq!(vga.pixel(x, y), expected, "pixel ({x}, {y})");
            }
        }
    }
}

#[test]
fn bytes_typed_on_the_terminal_are_echoed_and_shown() {
    let (mut machine, _, mut debugger) = started();
    let terminal = terminal(&machine);
    terminal.borrow_mut().type_bytes(b"Hi, G3!");
    run_for(&mut debugger, &mut machine, CLOCK / 10);

    let output: Vec<u8> = terminal.borrow().output().collect();
    assert_eq!(output, b"Hi, G3!", "the echo");
    assert_eq!(terminal.borrow().pending_input(), 0);
    assert_eq!(text_row(&machine, 1), format!("{:<40}", "Hi, G3!"));
    assert_eq!(
        messages(&debugger),
        Vec::<String>::new(),
        "no transmit overrun"
    );
}

#[test]
fn the_debugger_works_on_the_whole_machine() {
    let (mut machine, labels, mut debugger) = started();
    debugger.pause();

    // A breakpoint at a label of the label file: the timer interrupt
    // handler, entered every 61,250 cycles.
    let irq = address(&labels, "irq");
    let breakpoint = debugger
        .breakpoints_mut()
        .add(parse_location("irq").unwrap(), None, &labels, machine.bus())
        .unwrap();
    let stop = run_until_stop(&mut debugger, &mut machine, Command::Run);
    assert_eq!(
        stop,
        Stop::Breakpoint {
            id: breakpoint,
            address: irq
        }
    );
    for _ in 0..3 {
        debugger.stopwatch_mut().reset(machine.cycles());
        run_until_stop(&mut debugger, &mut machine, Command::Run);
        let period = debugger.stopwatch().elapsed(machine.cycles());
        assert!(period.abs_diff(CLOCK / 100) <= 7, "period {period}");
    }

    // Step out of the handler: back after the WAI of the main loop.
    debugger.breakpoints_mut().remove(breakpoint);
    assert_eq!(
        run_until_stop(&mut debugger, &mut machine, Command::StepOut),
        Stop::Done
    );
    assert_eq!(machine.cpu().registers().pc, address(&labels, "check"));

    // A watchpoint on the ACIA data register catches the echo.
    debugger
        .watchpoints_mut()
        .add(
            Location::Address(0x8100),
            None,
            WatchKind::Write,
            None,
            &labels,
            machine.bus(),
        )
        .unwrap();
    terminal(&machine).borrow_mut().type_bytes(b"A");
    let Stop::Watchpoint { access, .. } = run_until_stop(&mut debugger, &mut machine, Command::Run)
    else {
        panic!("expected the watchpoint");
    };
    assert_eq!(access.value, b'A');
    let after_store = address(&labels, "acia_write") + 3;
    assert_eq!(machine.cpu().registers().pc, after_store);
    let last = debugger.trace().iter().last().unwrap();
    let instruction = last.instruction(machine.cpu().kind()).unwrap();
    assert_eq!(instruction.text(&labels), "STA $8100");
    assert_eq!(messages(&debugger), Vec::<String>::new());
}
