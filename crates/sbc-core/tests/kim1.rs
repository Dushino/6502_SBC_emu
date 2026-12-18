//! The KIM-1 of `machines/KIM-1/kim1.cfg` with its original ROMs: the
//! monitor is worked by the keypad and read from the display, as a person
//! would (KIM-1 User Manual, section 2). Together: the 6530s, `MIRROR`, the
//! keypad and the seven-segment display.

use std::path::PathBuf;

use sbc_core::config::{DiskFiles, StartupOptions, power_on};
use sbc_core::machine::Machine;
use sbc_core::serial::NoSerialPorts;

/// Cycles of a millisecond at 1 MHz.
const MS: u64 = 1_000;

/// The segment codes of 0-F (the table of the monitor, without bit 7).
const DIGITS: [u8; 16] = [
    0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F, 0x77, 0x7C, 0x39, 0x5E, 0x79, 0x71,
];

fn power() -> Machine {
    let config = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../machines/KIM-1/kim1.cfg");
    let options = StartupOptions {
        config,
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let setup = power_on(&options, &DiskFiles, &NoSerialPorts).expect("the KIM-1 builds");
    let mut machine = setup.machine;
    run(&mut machine, 100);
    machine
}

fn run(machine: &mut Machine, ms: u64) {
    let end = machine.cycles() + ms * MS;
    while machine.cycles() < end {
        let before = machine.cycles();
        machine.step();
        assert!(
            machine.cycles() > before,
            "the CPU stands at ${:04X}",
            machine.cpu().registers().pc
        );
    }
}

/// What the display shows, `?` for a digit that is not a hex digit.
fn shown(machine: &Machine) -> String {
    machine.displays()[0]
        .picture(machine.cycles())
        .iter()
        .map(|digit| {
            digit
                .code
                .and_then(|code| DIGITS.iter().position(|known| *known == code & 0x7F))
                .map_or('?', |value| {
                    char::from_digit(value as u32, 16)
                        .unwrap()
                        .to_ascii_uppercase()
                })
        })
        .collect()
}

/// Presses the keys of `labels` one after another, each for 40 ms.
fn press(machine: &mut Machine, labels: &[&str]) {
    for label in labels {
        let key = machine.keypads()[0]
            .setup()
            .keys
            .iter()
            .position(|key| key.label == *label)
            .unwrap_or_else(|| panic!("no key {label}"));
        machine.press_key(0, key, true);
        run(machine, 40);
        machine.press_key(0, key, false);
        run(machine, 40);
    }
}

#[test]
fn the_monitor_shows_the_address_and_its_data() {
    let mut machine = power();
    assert_eq!(
        machine.cpu().registers().pc >> 10,
        0x1C >> 2,
        "in the monitor"
    );
    assert_eq!(shown(&machine), "000000");
    // The vectors of vectors.com.
    assert_eq!(machine.bus().peek(0x17FA), 0x00);
    assert_eq!(machine.bus().peek(0x17FB), 0x1C);

    // AD, an address, DA, data, +.
    press(&mut machine, &["AD", "0", "2", "0", "0"]);
    assert_eq!(shown(&machine), "020000");
    press(&mut machine, &["DA", "A", "9"]);
    assert_eq!(shown(&machine), "0200A9");
    assert_eq!(machine.bus().peek(0x0200), 0xA9);
    press(&mut machine, &["+"]);
    assert_eq!(shown(&machine), "020100");
}

#[test]
fn go_runs_a_program_and_st_stops_it() {
    let mut machine = power();
    // $0200: LDA #$42; STA $0300; JMP $0205 (waits).
    for (offset, byte) in [0xA9, 0x42, 0x8D, 0x00, 0x03, 0x4C, 0x05, 0x02]
        .into_iter()
        .enumerate()
    {
        machine.bus_mut().write(0x0200 + offset as u16, byte);
    }
    press(&mut machine, &["AD", "0", "2", "0", "0", "GO"]);
    assert_eq!(machine.bus().peek(0x0300), 0x42, "the program ran");
    assert_eq!(machine.cpu().registers().pc, 0x0205, "and waits");
    // ST gives an NMI: the monitor shows where the program was.
    machine.trigger_nmi();
    run(&mut machine, 50);
    assert_eq!(shown(&machine), "02054C");
}
