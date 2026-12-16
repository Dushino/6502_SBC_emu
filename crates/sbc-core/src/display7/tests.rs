//! Tests of the seven-segment display: a machine with a VIA whose port A
//! drives the segments and port B selects the digits, as a program would.

use super::*;
use crate::bus::{BusBuilder, ItemId};
use crate::config::{LineSelect, PinList};
use crate::cpu::CpuKind;
use crate::devices::{PortOut, Via};
use crate::formats::Segment;
use crate::machine::Machine;
use crate::test_support::range;

/// The codes of `1 2 3 4` (bit 0: a).
const CODES: [u8; 4] = [0x06, 0x5B, 0x4F, 0x66];

/// A machine at 1 MHz with a VIA at `$8000`, an output port at `$8010`,
/// running `program` at `$0200` with `data` at `$0300`.
fn machine(program: &[u8], data: &[u8]) -> Machine {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_device(range(0x8000, 0x800F), Box::new(Via::new()));
    builder.add_device(range(0x8010, 0x8010), Box::new(PortOut::new()));
    builder.add_ram(range(0x8011, 0xFFFF));
    let mut bus = builder.build().unwrap();
    bus.load(
        &[
            Segment {
                start: 0x0200,
                data: program.to_vec(),
            },
            Segment {
                start: 0x0300,
                data: data.to_vec(),
            },
            Segment {
                start: 0xFFFA,
                data: vec![0x00, 0x04, 0x00, 0x02, 0x00, 0x04],
            },
        ]
        .into_iter()
        .filter(|segment| !segment.data.is_empty())
        .collect::<Vec<_>>(),
        None,
    )
    .unwrap();
    Machine::new(CpuKind::Wdc65c02, bus)
}

fn pins(address: u16, names: &[&str]) -> PinList {
    PinList {
        address,
        pins: names.iter().map(|name| name.to_string()).collect(),
    }
}

/// 4 digits: segments PA0-PA6 high, digits PB0-PB1 into a decoder from 0.
fn config() -> Display7Config {
    Display7Config {
        digits: 4,
        segments: pins(0x8000, &["PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6"]),
        segment_high: true,
        digit_select: Some(LineSelect::Decoder {
            pins: pins(0x8000, &["PB0", "PB1"]),
            first: 0,
            down: false,
        }),
        groups: Vec::new(),
        color: DisplayColor::Red,
    }
}

/// Multiplexes the 4 codes at `$0300`: segments first, then the digit (a
/// ghost of 4 cycles on the digit before), about 270 cycles per digit.
fn multiplexing() -> Vec<u8> {
    vec![
        0xA9, 0xFF, // LDA #$FF
        0x8D, 0x03, 0x80, // STA DDRA
        0x8D, 0x02, 0x80, // STA DDRB
        0xA2, 0x00, // loop: LDX #0
        0xBD, 0x00, 0x03, // next: LDA $0300,X
        0x8D, 0x01, 0x80, // STA ORA
        0x8E, 0x00, 0x80, // STX ORB
        0xA0, 0x32, // LDY #50
        0x88, // wait: DEY
        0xD0, 0xFD, // BNE wait
        0xE8, // INX
        0xE0, 0x04, // CPX #4
        0xD0, 0xED, // BNE next
        0x80, 0xE9, // BRA loop
    ]
}

/// The machine with the display of `config` after `cycles` cycles.
fn with_display(config: &Display7Config, program: &[u8], data: &[u8], cycles: u64) -> Machine {
    let mut machine = machine(program, data);
    let setup = bind(config, machine.bus(), 1_000_000).unwrap();
    machine.add_display(Display7::new(setup));
    run(&mut machine, cycles);
    machine
}

fn run(machine: &mut Machine, cycles: u64) {
    let end = machine.cycles() + cycles;
    while machine.cycles() < end {
        machine.step();
    }
}

fn picture(machine: &Machine) -> Vec<DigitView> {
    machine.displays()[0].picture(machine.cycles())
}

fn via(machine: &Machine) -> ItemId {
    machine.bus().devices().next().unwrap().item
}

#[test]
fn a_multiplexed_display_shows_its_digits_with_the_ghosts_of_scanning() {
    let machine = with_display(&config(), &multiplexing(), &CODES, 40_000);
    let picture = picture(&machine);
    for (digit, view) in picture.iter().enumerate() {
        assert_eq!(view.code, Some(CODES[digit]), "digit {digit}");
        assert!(
            (view.selected - 0.25).abs() < 0.02,
            "digit {digit} selected {}",
            view.selected
        );
        let next = CODES[(digit + 1) % 4];
        for (segment, &brightness) in view.segments.iter().enumerate() {
            if CODES[digit] & 1 << segment != 0 {
                assert!(brightness > 0.9, "digit {digit} {segment}: {brightness}");
            } else if next & 1 << segment != 0 {
                // Lit with the next digit's segments for 4 cycles.
                assert!(
                    brightness > 0.0 && brightness < 0.15,
                    "ghost {digit} {segment}: {brightness}"
                );
            } else {
                assert_eq!(brightness, 0.0, "digit {digit} {segment}");
            }
        }
    }
    // Only the last 20 ms are kept.
    let spans = machine.displays()[0].spans.len();
    assert!(spans < 20_000 / 270 * 2 + 4, "{spans} spans");
}

#[test]
fn the_picture_stays_while_the_machine_stands_and_fades_after_20_ms() {
    // Digit 0 shows `1`, then `BRA *`: nothing is written any more.
    let program = [
        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0x8D, 0x02, 0x80, // DDRA, DDRB
        0xA9, 0x06, 0x8D, 0x01, 0x80, // ORA = `1`
        0xA9, 0x00, 0x8D, 0x00, 0x80, // ORB = digit 0
        0xA9, 0x00, 0x8D, 0x01, 0x80, // ORA = 0: dark
        0x80, 0xFE, // BRA *
    ];
    let mut machine = with_display(&config(), &program, &[], 100);
    let display = &machine.displays()[0];
    assert!(!display.wants_update(machine.bus()), "nothing written");
    let now = machine.cycles();
    let lit = display.picture(now)[0].segments[1];
    assert!(lit > 0.0, "b was lit a while: {lit}");
    assert_eq!(display.picture(now), display.picture(now), "it stays");
    assert_eq!(display.picture(now)[0].code, Some(0x00), "dark longest");
    run(&mut machine, 25_000);
    let view = picture(&machine)[0];
    assert_eq!(view.segments[1], 0.0, "faded");
    assert_eq!(view.code, Some(0x00));
    assert_eq!(view.selected, 1.0);
}

#[test]
fn only_a_write_to_the_devices_of_the_pins_makes_it_look() {
    // Segments on the output port, digits on the VIA.
    let mut config = config();
    config.segments = pins(0x8010, &["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"]);
    let program = [0xE6, 0x10, 0x80, 0xFC]; // INC $10; BRA
    let mut machine = with_display(&config, &program, &[], 100);
    let display = &machine.displays()[0];
    assert!(!display.wants_update(machine.bus()));
    machine.bus_mut().write(0x8010, 0x80);
    assert!(machine.displays()[0].wants_update(machine.bus()));
    machine.step();
    // VIA after reset: port B inputs, high: 3 into the decoder.
    assert_eq!(machine.displays()[0].lit_now(), (0b1000, 0x80));
    machine.bus_mut().write(0x8000 + 2, 0x03); // DDRB: PB0-PB1 outputs, ORB 0
    machine.step();
    assert_eq!(machine.displays()[0].lit_now(), (0b0001, 0x80));
}

#[test]
fn digits_by_pins_a_decoder_downwards_and_a_static_digit() {
    // PB0-PB3 low select digits 0-3; ORB = %1101: digit 1.
    let program = [
        0xA9, 0xFF, 0x8D, 0x03, 0x80, 0x8D, 0x02, 0x80, // DDRA, DDRB
        0xA9, 0xF9, 0x8D, 0x01, 0x80, // ORA = !`1` (low = lit)
        0xA9, 0x0D, 0x8D, 0x00, 0x80, // ORB
        0x80, 0xFE,
    ];
    let mut by_pins = config();
    by_pins.segment_high = false;
    by_pins.segments.pins.push("PA7".to_string());
    by_pins.digit_select = Some(LineSelect::Pins {
        pins: pins(0x8000, &["PB0", "PB1", "PB2", "PB3"]),
        high: false,
    });
    let machine = with_display(&by_pins, &program, &[], 40);
    assert_eq!(machine.displays()[0].lit_now(), (0b0010, 0x06));

    // DECODER 3-0: PB0-PB1 = 1 (ORB = %1101) is output 1: digit 2.
    let mut down = by_pins.clone();
    down.digit_select = Some(LineSelect::Decoder {
        pins: pins(0x8000, &["PB0", "PB1"]),
        first: 3,
        down: true,
    });
    let machine = with_display(&down, &program, &[], 40);
    assert_eq!(machine.displays()[0].lit_now(), (0b0100, 0x06));

    // One digit without `DIGITS`: always selected.
    let mut one = by_pins;
    one.digits = 1;
    one.digit_select = None;
    let machine = with_display(&one, &program, &[], 40);
    assert_eq!(machine.displays()[0].lit_now(), (0b0001, 0x06));
    let view = picture(&machine)[0];
    assert_eq!(view.selected, 1.0);
    assert_eq!(machine.displays()[0].digit_rule(0), "always selected");
}

#[test]
fn a_reset_makes_it_look_again() {
    let mut machine = with_display(&config(), &multiplexing(), &CODES, 1_000);
    machine.reset();
    let display = &machine.displays()[0];
    assert_eq!(display.lit_now(), display.read(machine.bus()));
    assert_eq!(
        display.spans.back().map(|span| span.start),
        Some(machine.cycles())
    );
}

#[test]
fn no_time_passed_shows_what_is_lit_now() {
    let machine = with_display(&config(), &multiplexing(), &CODES, 0);
    let display = &machine.displays()[0];
    let views = display.picture(machine.cycles());
    // After reset: port B inputs, high: digit 3; port A inputs, high.
    assert_eq!(views[3].code, Some(0x7F));
    assert_eq!(views[3].segments[..7], [1.0; 7]);
    assert_eq!(views[0], DigitView::default());
}

#[test]
fn the_rule_for_people_and_binding_errors() {
    let mut config = config();
    config.digit_select = Some(LineSelect::Decoder {
        pins: pins(0x8000, &["PB0", "PB1"]),
        first: 3,
        down: true,
    });
    let machine = with_display(&config, &multiplexing(), &CODES, 0);
    let display = &machine.displays()[0];
    assert_eq!(
        display.rule(),
        "digit d is selected while PB0, PB1 of 6522 VIA ($8000-$800F) (bit 0 first) hold 3 - d; \
         a segment (PA0 a, PA1 b, PA2 c, PA3 d, PA4 e, PA5 f, PA6 g of 6522 VIA ($8000-$800F)) \
         is lit while its pin is high"
    );
    assert_eq!(
        display.digit_rule(1),
        "selected by decoder output 2 of PB0, PB1"
    );
    assert_eq!(display.setup().persistence_cycles, 20_000);

    let mut wrong = config.clone();
    wrong.segments = pins(0x4000, &["PA0"]);
    assert_eq!(
        bind(&wrong, machine.bus(), 1_000_000).unwrap_err(),
        "no device with pins at $4000"
    );
    let mut wrong = config;
    wrong.segments.pins[0] = "PC0".to_string();
    assert_eq!(
        bind(&wrong, machine.bus(), 1_000_000).unwrap_err(),
        "6522 VIA ($8000-$800F) has no pin `PC0`"
    );
    let by_pins = Display7 {
        setup: Display7Setup {
            digit_select: Some(Selection {
                pins: Pins {
                    item: via(&machine),
                    device: String::new(),
                    pins: vec![8],
                    names: vec!["PB0".to_string()],
                },
                mode: SelectMode::Pins { high: false },
            }),
            ..machine.displays()[0].setup().clone()
        },
        spans: VecDeque::new(),
        writes: (0, 0),
        looked: false,
    };
    assert_eq!(by_pins.digit_rule(0), "selected while pin PB0 is low");
}
