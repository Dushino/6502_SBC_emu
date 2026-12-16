//! File formats with real files built by ca65/ld65
//! (`tests/data/formats/`, rebuilt by `build.sh` there).

use sbc_core::address::AddressRange;
use sbc_core::bus::{Bus, BusBuilder};
use sbc_core::cpu::CpuKind;
use sbc_core::formats::{parse_com, parse_labels};
use sbc_core::machine::Machine;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/formats");

fn range(start: u16, end: u16) -> AddressRange {
    AddressRange::new(start, end).unwrap()
}

/// The memory of the reference machine: 8 banks at `$0000-$3FFF`, bank 0
/// at `$4000-$7FFF`, ROM at `$8400-$FFFF` whose reset vector points to
/// `$0300`.
fn g3_bus() -> Bus {
    let mut rom = vec![0xEA; 0x7C00];
    rom[0x7BFC] = 0x00; // $FFFC
    rom[0x7BFD] = 0x03; // $FFFD
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
    builder.add_rom(range(0x8400, 0xFFFF), rom);
    builder.build().unwrap()
}

fn program() -> Vec<sbc_core::formats::Segment> {
    let file = std::fs::read(format!("{DATA}/program.com")).unwrap();
    parse_com(&file).unwrap()
}

#[test]
fn ld65_binary_file_has_its_segments() {
    let segments = program();
    let ranges: Vec<String> = segments.iter().map(|s| s.range().to_string()).collect();
    assert_eq!(ranges, ["$0300-$030B", "$4800-$4803", "$02E0-$02E1"]);
    assert_eq!(&segments[0].data[8..11], b"SBC");
    assert_eq!(segments[1].data, [1, 2, 3, 4]);
    assert_eq!(segments[2].data, [0x00, 0x03], "run address, plain data");
}

#[test]
fn ld65_program_loads_into_a_bank() {
    let mut bus = g3_bus();
    bus.load(&program(), Some(2)).unwrap();
    assert_eq!(bus.peek_in_bank(0x0300, 2), Some(0xA9), "LDA #$42");
    assert_eq!(bus.peek_in_bank(0x0300, 0), Some(0x00), "bank 0 untouched");
    assert_eq!(bus.peek_in_bank(0x02E1, 2), Some(0x03));
    // $4800 is the bank 0 mirror: the table is in bank 0 at $0800.
    assert_eq!(bus.peek_in_bank(0x0800, 0), Some(1));
    assert_eq!(bus.peek(0x4803), 4);
}

#[test]
fn loaded_program_runs() {
    // Bank 0 is selected after reset, so the program goes there.
    let mut bus = g3_bus();
    bus.load(&program(), Some(0)).unwrap();
    let mut machine = Machine::new(CpuKind::Wdc65c02, bus);
    assert_eq!(machine.cpu().registers().pc, 0x0300);
    machine.step(); // LDA #$42
    machine.step(); // STA result
    machine.step(); // JMP loop
    let labels = parse_labels(&std::fs::read_to_string(format!("{DATA}/program.lbl")).unwrap())
        .unwrap()
        .labels;
    let result = labels.address_of("result").unwrap();
    assert_eq!(machine.bus().peek(result), 0x42);
    assert_eq!(
        Some(machine.cpu().registers().pc),
        labels.address_of("start").map(|start| start + 5),
        "looping at `loop`"
    );
}

#[test]
fn ld65_label_file_is_read() {
    let text = std::fs::read_to_string(format!("{DATA}/program.lbl")).unwrap();
    let file = parse_labels(&text).unwrap();
    assert!(file.warnings.is_empty());
    let labels = file.labels;
    assert_eq!(labels.len(), 4, "the eight `__` symbols are ignored");
    assert_eq!(labels.address_of("start"), Some(0x0300));
    assert_eq!(labels.address_of("message"), Some(0x0308));
    assert_eq!(labels.address_of("result"), Some(0x030B));
    assert_eq!(labels.address_of("table"), Some(0x4800));
    assert_eq!(labels.name_at(0x0300), Some("start"));
}
