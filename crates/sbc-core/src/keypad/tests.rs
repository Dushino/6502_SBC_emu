//! Tests of the keypad: a machine with a VIA whose port B scans a 4 × 4
//! matrix (rows PB0-PB3, columns PB4-PB7), as the program would.

use super::*;
use crate::bus::BusBuilder;
use crate::config::{ExtraKey, KeyLabel, KeypadConfig, LineSelect, PinList};
use crate::cpu::CpuKind;
use crate::devices::Via;
use crate::formats::Segment;
use crate::machine::Machine;
use crate::test_support::range;

/// A machine with a VIA at `$8000` running `program` at `$0200`.
fn machine(program: &[u8]) -> Machine {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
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
    Machine::new(CpuKind::Wdc65c02, bus)
}

fn pins(names: &[&str]) -> PinList {
    PinList {
        address: 0x8000,
        pins: names.iter().map(|name| name.to_string()).collect(),
    }
}

/// A 4 × 4 hex keypad: rows PB0-PB3 active low, columns PB4-PB7 low.
fn config() -> KeypadConfig {
    let label = |label: &str| {
        Some(KeyLabel {
            label: label.to_string(),
            key: None,
        })
    };
    KeypadConfig {
        rows: 4,
        columns: 4,
        row_select: LineSelect::Pins {
            pins: pins(&["PB0", "PB1", "PB2", "PB3"]),
            high: false,
        },
        column_pins: pins(&["PB4", "PB5", "PB6", "PB7"]),
        column_high: false,
        keys: ["1 2 3 A", "4 5 6 B", "7 8 9 C", "E 0 F D"]
            .iter()
            .map(|line| line.split(' ').map(label).collect())
            .collect(),
        layout: None,
        extras: vec![ExtraKey {
            key: KeyLabel {
                label: "RS".to_string(),
                key: Some("F12".to_string()),
            },
            line: KeyLine::Reset,
        }],
        ghosting: false,
        bounce_us: None,
    }
}

/// `LDA #$0F; STA $8002` (PB0-PB3 outputs); `LDA #<rows>; STA $8000`
/// (the active rows low); `BRA *`.
fn scanning(rows: u8) -> Vec<u8> {
    vec![
        0xA9, 0x0F, 0x8D, 0x02, 0x80, 0xA9, rows, 0x8D, 0x00, 0x80, 0x80, 0xFE,
    ]
}

/// The machine with the keypad of `config`, after `steps` steps.
fn with_keypad(config: &KeypadConfig, program: &[u8], steps: usize) -> Machine {
    let mut machine = machine(program);
    let setup = bind(config, machine.bus(), 1_000_000).unwrap();
    machine.add_keypad(Keypad::new(setup));
    for _ in 0..steps {
        machine.step();
    }
    machine
}

/// The item of the VIA.
fn via(machine: &Machine) -> ItemId {
    machine.bus().devices().next().unwrap().item
}

/// The columns as the program reads them (PB4-PB7: pins 12-15).
fn columns(machine: &Machine) -> u8 {
    let levels = machine
        .bus()
        .device(via(machine))
        .map_or(0, |via| via.pin_levels());
    (levels >> 12) as u8 & 0x0F
}

fn key(machine: &Machine, label: &str) -> usize {
    machine.keypads()[0]
        .setup()
        .keys
        .iter()
        .position(|key| key.label == label)
        .unwrap()
}

#[test]
fn a_pressed_key_pulls_its_column_while_its_row_is_active() {
    // Row 1 active (PB1 low).
    let mut machine = with_keypad(&config(), &scanning(0x0D), 4);
    assert_eq!(columns(&machine), 0x0F, "no key: all high (pull-ups)");
    let four = key(&machine, "4");
    machine.press_key(0, four, true);
    assert_eq!(columns(&machine), 0x0E, "4 is in row 1, column 0: at once");
    let six = key(&machine, "6");
    machine.press_key(0, six, true);
    assert_eq!(columns(&machine), 0x0A);
    let one = key(&machine, "1");
    machine.press_key(0, one, true);
    assert_eq!(
        columns(&machine),
        0x0A,
        "1 is in row 0, which is not active"
    );
    machine.press_key(0, four, false);
    machine.press_key(0, six, false);
    assert_eq!(columns(&machine), 0x0F);
    assert!(machine.keypads()[0].pressed(one));
    assert_eq!(machine.keypads()[0].active_rows(machine.bus()), 0b0010);
}

#[test]
fn the_columns_follow_the_rows_after_every_instruction() {
    // Row 0 active, then (LDA #$07; STA $8000) row 3; BRA *.
    let mut program = scanning(0x0E);
    program.truncate(10);
    program.extend([0xA9, 0x07, 0x8D, 0x00, 0x80, 0x80, 0xFE]);
    let mut machine = with_keypad(&config(), &program, 4);
    let d = key(&machine, "D");
    machine.press_key(0, d, true);
    assert_eq!(columns(&machine), 0x0F, "D is in row 3");
    machine.step(); // LDA
    machine.step(); // STA: row 3
    assert_eq!(columns(&machine), 0x07, "D is in column 3");
}

#[test]
fn all_rows_active_find_any_key() {
    let mut machine = with_keypad(&config(), &scanning(0x00), 4);
    let nine = key(&machine, "9");
    machine.press_key(0, nine, true);
    assert_eq!(columns(&machine), 0x0B);
}

#[test]
fn rows_through_a_decoder() {
    // PB0-PB1 binary into a decoder; row r is output 1 + r: rows 0-2.
    let mut config = config();
    config.rows = 3;
    config.keys.truncate(3);
    config.row_select = LineSelect::Decoder {
        pins: pins(&["PB0", "PB1"]),
        first: 1,
        down: false,
    };
    // PB0-PB1 = 2 (binary 10): row 1.
    let mut machine = with_keypad(&config, &scanning(0x02), 4);
    assert_eq!(machine.keypads()[0].active_rows(machine.bus()), 0b010);
    let five = key(&machine, "5");
    machine.press_key(0, five, true);
    assert_eq!(columns(&machine), 0x0D);
    // 0 selects output 0: no row.
    let mut machine = with_keypad(&config, &scanning(0x00), 4);
    assert_eq!(machine.keypads()[0].active_rows(machine.bus()), 0);
    let five = key(&machine, "5");
    machine.press_key(0, five, true);
    assert_eq!(columns(&machine), 0x0F);
}

#[test]
fn without_diodes_phantom_keys_appear() {
    // Row 0 active; 1 (row 0, column 0), 4 (row 1, column 0) and 5 (row 1,
    // column 1) pressed: column 1 is reached through 1, row 1 and 5.
    for (ghosting, expected) in [(false, 0x0E), (true, 0x0C)] {
        let mut config = config();
        config.ghosting = ghosting;
        let mut machine = with_keypad(&config, &scanning(0x0E), 4);
        for label in ["1", "4", "5"] {
            let index = key(&machine, label);
            machine.press_key(0, index, true);
        }
        assert_eq!(columns(&machine), expected, "ghosting: {ghosting}");
    }
}

#[test]
fn a_bouncing_contact_chatters_then_settles() {
    let mut config = config();
    config.bounce_us = Some(160);
    let mut machine = machine(&scanning(0x0E));
    let setup = bind(&config, machine.bus(), 1_000_000).unwrap();
    assert_eq!(setup.bounce_cycles, 160);
    let mut keypad = Keypad::new(setup);
    let one = 0;
    keypad.set_pressed(one, true, 1000);
    let bus = machine.bus_mut();
    let mut seen = Vec::new();
    for now in 1000..1200 {
        keypad.update(now, bus);
        seen.push(keypad.contact(one));
    }
    let changes = seen.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(changes >= 4, "chatters: {changes} changes");
    assert!(
        seen[160..].iter().all(|contact| *contact),
        "closed after 160 cycles"
    );
}

#[test]
fn keys_of_the_computer() {
    assert_eq!(canonical_key("enter"), Some("Enter"));
    assert_eq!(canonical_key("keypadadd"), Some("KeypadAdd"));
    assert_eq!(canonical_key("Hyper"), None);
    assert_eq!(keys_of_label("1"), ["1", "Keypad1"]);
    assert_eq!(keys_of_label("a"), ["A"]);
    assert_eq!(keys_of_label("+"), ["KeypadAdd"]);
    assert_eq!(keys_of_label("-"), ["KeypadSubtract", "Minus"]);
    assert!(keys_of_label("GO").is_empty());
    let machine = with_keypad(&config(), &scanning(0x0E), 0);
    let setup = machine.keypads()[0].setup();
    assert_eq!(setup.keys[0].keys, ["1", "Keypad1"]);
    assert_eq!(setup.extras[0].keys, ["F12"]);
    assert_eq!(
        setup.layout.last().unwrap(),
        &[KeyRef::Extra(0)],
        "without LAYOUT: the matrix, then the extra keys"
    );
}

#[test]
fn the_rule_for_people_and_binding_errors() {
    let machine = with_keypad(&config(), &scanning(0x0E), 0);
    assert_eq!(
        machine.keypads()[0].rule(),
        "a row is active while its pin (PB0, PB1, PB2, PB3) of 6522 VIA ($8000-$800F) is low; \
         a column (PB4, PB5, PB6, PB7 of 6522 VIA ($8000-$800F)) is low while a pressed key \
         connects it to an active row, otherwise high"
    );
    let bus = machine.bus();
    let mut wrong = config();
    wrong.column_pins = pins(&["PB4", "PB5", "PB6", "IRQ"]);
    assert_eq!(
        bind(&wrong, bus, 1_000_000).unwrap_err(),
        "`IRQ` of 6522 VIA ($8000-$800F) cannot be driven: the device drives it itself"
    );
    wrong.column_pins = pins(&["PB4", "PB5", "PB6", "PZ7"]);
    assert_eq!(
        bind(&wrong, bus, 1_000_000).unwrap_err(),
        "6522 VIA ($8000-$800F) has no pin `PZ7`"
    );
    wrong.column_pins.address = 0x9000;
    assert_eq!(
        bind(&wrong, bus, 1_000_000).unwrap_err(),
        "no device with pins at $9000"
    );
}

#[test]
fn column_changes_are_seen_as_the_keypads() {
    use crate::debugger::analyzer::{Cause, What};
    use crate::debugger::{Command, Debugger};

    let mut machine = with_keypad(&config(), &scanning(0x0E), 0);
    let mut debugger = Debugger::new();
    debugger
        .analyzer_mut()
        .add_channel(&machine, via(&machine), "PB4")
        .unwrap();
    // 1 pressed while row 0 is not active yet: the program selects it.
    let one = key(&machine, "1");
    machine.press_key(0, one, true);
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 20);
    let causes: Vec<(bool, Cause)> = debugger
        .analyzer()
        .recording()
        .entries()
        .iter()
        .filter_map(|entry| match entry.what {
            What::Pin { high, cause, .. } => Some((high, cause)),
            _ => None,
        })
        .collect();
    assert_eq!(causes, [(false, Cause::Keypad)]);
}

#[test]
fn the_generator_driving_a_column_is_reported() {
    use crate::debugger::{Command, Debugger, Event};
    use crate::generator::{Generator, LoadError};

    let mut machine = with_keypad(&config(), &scanning(0x0E), 4);
    let read = |_: &std::path::Path| -> Result<String, LoadError> { unreachable!() };
    let generator = Generator::from_text(
        std::path::Path::new("/s/main.stim"),
        "PB4 = 0\n",
        &read,
        machine.bus(),
        1_000_000,
    )
    .unwrap();
    machine.set_generator(Some(generator));
    machine.start_generator();
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &machine);
    debugger.run(&mut machine, 10);
    let message = debugger.messages().last().unwrap();
    assert_eq!(message.event, Event::GeneratorDrivesOutput);
    assert_eq!(
        message.text(),
        "pattern generator: main.stim, line 1 drives PB4 of 6522 VIA $8000-$800F, a column of a keypad (the keypad drives it)"
    );
    // No key is pressed: the column stays high, as the keypad drives it.
    assert_eq!(columns(&machine), 0x0F);
}

#[test]
fn only_a_write_to_the_device_of_the_rows_wakes_the_keypad() {
    // Rows set, then INC $10 (RAM) in a loop: no write to the VIA.
    let mut program = scanning(0x0E);
    program.truncate(10);
    program.extend([0xE6, 0x10, 0x80, 0xFC]);
    let mut machine = with_keypad(&config(), &program, 4);
    let via = via(&machine);
    assert_eq!(machine.bus().device_writes(via), 2, "DDRB and ORB");
    assert!(!machine.keypads()[0].wants_update(machine.bus()));
    machine.step(); // INC $10
    assert!(!machine.keypads()[0].wants_update(machine.bus()));
    machine.bus_mut().write(0x8000, 0x0D);
    assert!(machine.keypads()[0].wants_update(machine.bus()));
}
