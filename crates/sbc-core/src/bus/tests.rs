//! Tests of the bus: layout validation, decoding, banks, devices, events.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

fn range(start: u16, end: u16) -> AddressRange {
    AddressRange::new(start, end).unwrap()
}

/// State of a [`FakeDevice`], shared with the test.
#[derive(Default)]
struct FakeState {
    registers: [u8; 16],
    reads: Vec<u16>,
    cycles: u64,
    irq: bool,
    resets: usize,
}

/// A device with 16 plain registers that records how it is used.
struct FakeDevice {
    state: Rc<RefCell<FakeState>>,
    register_count: u16,
}

impl FakeDevice {
    /// A boxed fake device with 16 registers and its shared state.
    fn boxed() -> (Box<dyn Device>, Rc<RefCell<FakeState>>) {
        Self::with_size(16)
    }

    fn with_size(register_count: u16) -> (Box<dyn Device>, Rc<RefCell<FakeState>>) {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let device = FakeDevice {
            state: Rc::clone(&state),
            register_count,
        };
        (Box::new(device), state)
    }
}

impl Device for FakeDevice {
    fn name(&self) -> &str {
        "fake chip"
    }

    fn register_count(&self) -> u16 {
        self.register_count
    }

    fn read(&mut self, register: u16) -> u8 {
        let mut state = self.state.borrow_mut();
        state.reads.push(register);
        state.registers[usize::from(register % 16)]
    }

    fn peek(&self, register: u16) -> u8 {
        self.state.borrow().registers[usize::from(register % 16)]
    }

    fn write(&mut self, register: u16, value: u8) {
        self.state.borrow_mut().registers[usize::from(register % 16)] = value;
    }

    fn tick(&mut self, cycles: u32) {
        self.state.borrow_mut().cycles += u64::from(cycles);
    }

    fn irq(&self) -> bool {
        self.state.borrow().irq
    }

    fn reset(&mut self) {
        self.state.borrow_mut().resets += 1;
    }
}

/// The reference machine Ex65C02SBC_G3 (specification, section 4.5),
/// without the peripherals: 8 banks of 16 KiB at `$0000-$3FFF`, bank 0
/// always at `$4000-$7FFF`, ROM at `$8400-$FFFF`.
fn g3_bus() -> Bus {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
    let rom: Vec<u8> = (0..0x7C00).map(|i| (i % 251) as u8).collect();
    builder.add_rom(range(0x8400, 0xFFFF), rom);
    builder.build().unwrap()
}

fn build_error(builder: BusBuilder) -> MapError {
    match builder.build() {
        Ok(_) => panic!("the layout must be rejected"),
        Err(error) => error,
    }
}

// ---------------------------------------------------------------------------
// Unmapped addresses

#[test]
fn empty_bus_reads_ff_and_records_events() {
    let mut bus = BusBuilder::new().build().unwrap();
    assert_eq!(bus.read(0x1234), 0xFF);
    bus.write(0x4321, 0x55);
    assert_eq!(
        bus.take_events(),
        vec![
            BusEvent {
                kind: BusEventKind::UnmappedRead,
                address: 0x1234,
                value: 0xFF
            },
            BusEvent {
                kind: BusEventKind::UnmappedWrite,
                address: 0x4321,
                value: 0x55
            },
        ]
    );
    assert!(
        bus.take_events().is_empty(),
        "events are cleared when taken"
    );
}

#[test]
fn peek_of_unmapped_address_records_no_event() {
    let bus = BusBuilder::new().build().unwrap();
    assert_eq!(bus.peek(0x0000), 0xFF);
    let mut bus = bus;
    assert!(bus.take_events().is_empty());
}

// ---------------------------------------------------------------------------
// RAM and ROM

#[test]
fn ram_starts_zeroed_and_keeps_writes() {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let mut bus = builder.build().unwrap();
    assert_eq!(bus.read(0x0000), 0x00);
    assert_eq!(bus.read(0x7FFF), 0x00);
    bus.write(0x0200, 0xA5);
    bus.write(0x7FFF, 0x5A);
    assert_eq!(bus.read(0x0200), 0xA5);
    assert_eq!(bus.peek(0x7FFF), 0x5A);
    assert_eq!(bus.read(0x8000), 0xFF, "just past the RAM is unmapped");
    assert_eq!(bus.take_events().len(), 1);
}

#[test]
fn rom_is_read_only_and_reports_writes() {
    let mut builder = BusBuilder::new();
    builder.add_rom(range(0xFFFC, 0xFFFF), vec![0x00, 0x84, 0x12, 0x34]);
    let mut bus = builder.build().unwrap();
    assert_eq!(bus.read(0xFFFC), 0x00);
    assert_eq!(bus.read(0xFFFD), 0x84);
    bus.write(0xFFFD, 0x99);
    assert_eq!(bus.read(0xFFFD), 0x84, "the write has no effect");
    assert_eq!(
        bus.take_events(),
        vec![BusEvent {
            kind: BusEventKind::RomWrite,
            address: 0xFFFD,
            value: 0x99
        }]
    );
}

#[test]
fn rom_content_must_fill_the_range() {
    for size in [0x0FFF, 0x1001] {
        let mut builder = BusBuilder::new();
        builder.add_rom(range(0xF000, 0xFFFF), vec![0; size]);
        let error = build_error(builder);
        assert_eq!(
            error.kind,
            MapErrorKind::RomSize {
                range_size: 0x1000,
                data_size: size
            }
        );
    }
}

// ---------------------------------------------------------------------------
// Devices and mirroring

#[test]
fn device_registers_repeat_over_the_range() {
    let (device, state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x80FF), device);
    let mut bus = builder.build().unwrap();

    bus.write(0x8003, 0x11);
    assert_eq!(bus.read(0x8013), 0x11, "$8013 is register 3 too");
    assert_eq!(bus.read(0x80F3), 0x11, "$80F3 is register 3 too");
    bus.write(0x80FF, 0x22);
    assert_eq!(state.borrow().registers[15], 0x22);
    assert_eq!(state.borrow().reads, vec![3, 3]);
}

#[test]
fn device_register_follows_low_address_bits() {
    let (device, state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x6010, 0x601F), device);
    let mut bus = builder.build().unwrap();
    bus.write(0x6015, 0x77);
    assert_eq!(state.borrow().registers[5], 0x77);
}

#[test]
fn peek_does_not_touch_the_device() {
    let (device, state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8100, 0x810F), device);
    let mut bus = builder.build().unwrap();
    bus.write(0x8101, 0x42);
    assert_eq!(bus.peek(0x8101), 0x42);
    assert!(state.borrow().reads.is_empty(), "peek is not a read");
    assert_eq!(bus.read(0x8101), 0x42);
    assert_eq!(state.borrow().reads, vec![1]);
}

#[test]
fn device_start_must_be_aligned() {
    let (device, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8008, 0x8017), device);
    let error = build_error(builder);
    assert_eq!(
        error.kind,
        MapErrorKind::Misaligned {
            start: 0x8008,
            register_count: 16
        }
    );
    assert_eq!(
        error.to_string(),
        "start address $8008 is not aligned to the device size $0010"
    );
}

#[test]
fn device_range_must_be_a_multiple_of_its_size() {
    let (device, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x8017), device);
    let error = build_error(builder);
    assert_eq!(
        error.kind,
        MapErrorKind::SizeNotMultiple {
            range_size: 0x18,
            register_count: 16
        }
    );
}

#[test]
fn device_size_must_be_a_power_of_two() {
    let (device, _) = FakeDevice::with_size(12);
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x80FF), device);
    let error = build_error(builder);
    assert_eq!(error.kind, MapErrorKind::DeviceSize { register_count: 12 });
}

#[test]
fn tick_irq_and_reset_reach_all_devices() {
    let (first, first_state) = FakeDevice::boxed();
    let (second, second_state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x800F), first);
    builder.add_device(range(0x8010, 0x801F), second);
    let mut bus = builder.build().unwrap();

    bus.tick(7);
    bus.tick(3);
    assert_eq!(first_state.borrow().cycles, 10);
    assert_eq!(second_state.borrow().cycles, 10);

    assert!(!bus.irq());
    second_state.borrow_mut().irq = true;
    assert!(bus.irq(), "one active IRQ output is enough");
    first_state.borrow_mut().irq = true;
    second_state.borrow_mut().irq = false;
    assert!(bus.irq());
    first_state.borrow_mut().irq = false;
    assert!(!bus.irq());

    bus.reset();
    assert_eq!(first_state.borrow().resets, 1);
    assert_eq!(second_state.borrow().resets, 1);
}

// ---------------------------------------------------------------------------
// Overlaps

#[test]
fn overlapping_items_are_rejected_at_the_later_item() {
    let mut builder = BusBuilder::new();
    let ram = builder.add_ram(range(0x0000, 0x7FFF));
    let rom = builder.add_rom(range(0x7000, 0xFFFF), vec![0; 0x9000]);
    let error = build_error(builder);
    assert_eq!(error.item, rom);
    assert_eq!(
        error.kind,
        MapErrorKind::Overlap {
            other: ram,
            other_name: "RAM".to_string(),
            other_range: range(0x0000, 0x7FFF)
        }
    );
    assert_eq!(error.to_string(), "overlaps RAM $0000-$7FFF");
}

#[test]
fn devices_must_not_overlap_memory_or_each_other() {
    let (device, _) = FakeDevice::boxed();
    let (other, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x80FF));
    builder.add_device(range(0x8000, 0x800F), device);
    assert!(matches!(
        build_error(builder).kind,
        MapErrorKind::Overlap { .. }
    ));

    let (device, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x80FF), device);
    builder.add_device(range(0x8080, 0x808F), other);
    let error = build_error(builder);
    assert_eq!(error.item.index(), 1);
    assert_eq!(error.to_string(), "overlaps fake chip $8000-$80FF");
}

// ---------------------------------------------------------------------------
// Bank switching

#[test]
fn g3_bank_0_appears_at_both_addresses() {
    let mut bus = g3_bus();
    assert_eq!(bus.selected_bank(), Some(0));
    assert_eq!(bus.bank_count(), 8);
    bus.write(0x1234, 0xAB);
    assert_eq!(bus.read(0x5234), 0xAB, "$1234 and $5234 are the same byte");
    bus.write(0x7FFF, 0xCD);
    assert_eq!(bus.read(0x3FFF), 0xCD);
}

#[test]
fn g3_other_bank_leaves_the_mirror_on_bank_0() {
    let mut bus = g3_bus();
    bus.write(0x1234, 0xAB); // bank 0
    bus.write(0x8200, 0x03); // select bank 3
    assert_eq!(bus.selected_bank(), Some(3));
    assert_eq!(bus.read(0x1234), 0x00, "bank 3 is still empty");
    assert_eq!(bus.read(0x5234), 0xAB, "$5234 still shows bank 0");

    bus.write(0x1234, 0x33); // bank 3
    bus.write(0x5000, 0x50); // bank 0 through the mirror
    bus.write(0x82FF, 0x00); // mirrored register: select bank 0
    assert_eq!(bus.read(0x1234), 0xAB);
    assert_eq!(bus.read(0x1000), 0x50);
    bus.write(0x8280, 0x03);
    assert_eq!(bus.read(0x1234), 0x33, "bank 3 kept its content");
}

#[test]
fn bank_number_is_masked() {
    let mut bus = g3_bus();
    bus.write(0x8200, 0xFF);
    assert_eq!(bus.selected_bank(), Some(7), "the low three bits select");
    bus.write(0x8200, 0x0A);
    assert_eq!(bus.selected_bank(), Some(2));
}

#[test]
fn bank_register_is_write_only() {
    let mut bus = g3_bus();
    bus.write(0x8200, 0x05);
    assert_eq!(bus.read(0x8200), 0xFF);
    assert_eq!(bus.peek(0x8200), 0xFF);
    assert_eq!(
        bus.take_events(),
        vec![BusEvent {
            kind: BusEventKind::UnmappedRead,
            address: 0x8200,
            value: 0xFF
        }]
    );
}

#[test]
fn reset_selects_bank_0_and_keeps_memory() {
    let mut bus = g3_bus();
    bus.write(0x8200, 0x06);
    bus.write(0x0100, 0x66);
    bus.reset();
    assert_eq!(bus.selected_bank(), Some(0));
    bus.write(0x8200, 0x06);
    assert_eq!(bus.read(0x0100), 0x66);
}

#[test]
fn peek_in_bank_shows_a_bank_without_switching() {
    let mut bus = g3_bus();
    bus.write(0x8200, 0x02);
    bus.write(0x0010, 0x22); // bank 2
    bus.write(0x8200, 0x00);
    assert_eq!(bus.peek_in_bank(0x0010, 2), Some(0x22));
    assert_eq!(bus.peek_in_bank(0x0010, 0), Some(0x00));
    assert_eq!(bus.selected_bank(), Some(0), "peeking does not switch");
    assert_eq!(bus.peek_in_bank(0x8400, 2), Some(bus.peek(0x8400)));
    assert_eq!(bus.peek_in_bank(0x0010, 8), None, "there is no bank 8");
    assert_eq!(
        BusBuilder::new().build().unwrap().peek_in_bank(0x0010, 0),
        None
    );
}

#[test]
fn window_may_lie_over_ram() {
    // The draft configuration in work/ToDo.md: RAM $0000-$B7FF with a window
    // of 16 banks at $1000-$1FFF.
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0xB7FF));
    builder.add_bank_switch(range(0xB820, 0xB82F), 0x0F, range(0x1000, 0x1FFF));
    let mut bus = builder.build().unwrap();
    assert_eq!(bus.bank_count(), 16);

    bus.write(0x0FFF, 0x01);
    bus.write(0x2000, 0x02);
    bus.write(0x1000, 0x10); // bank 0
    bus.write(0xB820, 0x0F);
    bus.write(0x1000, 0x1F); // bank 15
    assert_eq!(bus.read(0x0FFF), 0x01, "RAM below the window");
    assert_eq!(bus.read(0x2000), 0x02, "RAM above the window");
    assert_eq!(bus.read(0x1000), 0x1F);
    bus.write(0xB82F, 0x00);
    assert_eq!(bus.read(0x1000), 0x10);
}

#[test]
fn window_must_not_lie_over_rom() {
    let mut builder = BusBuilder::new();
    builder.add_rom(range(0xC000, 0xFFFF), vec![0; 0x4000]);
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0xC000, 0xDFFF));
    let error = build_error(builder);
    assert_eq!(error.to_string(), "overlaps ROM $C000-$FFFF");
}

#[test]
fn ram_placed_after_the_window_may_overlap_it() {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x01, range(0x1000, 0x1FFF));
    builder.add_ram(range(0x0000, 0x7FFF));
    let mut bus = builder.build().unwrap();
    bus.write(0x8200, 0x01);
    bus.write(0x1000, 0xEE);
    bus.write(0x8200, 0x00);
    assert_eq!(bus.read(0x1000), 0x00, "the window wins over RAM");
}

#[test]
fn bank_register_must_not_lie_in_its_window() {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x1000, 0x1000), 0x01, range(0x1000, 0x1FFF));
    let error = build_error(builder);
    assert_eq!(error.to_string(), "overlaps MBANK $1000-$1000");
}

#[test]
fn bank_mask_must_be_contiguous_low_bits() {
    for mask in [0x00, 0x01, 0x03, 0x07, 0x0F, 0x1F, 0x3F, 0x7F, 0xFF] {
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x8200), mask, range(0x0000, 0x00FF));
        let bus = builder.build().unwrap();
        assert_eq!(bus.bank_count(), usize::from(mask) + 1);
    }
    for mask in [0x02, 0x05, 0x0E, 0x80] {
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x8200), mask, range(0x0000, 0x00FF));
        assert_eq!(
            build_error(builder).kind,
            MapErrorKind::InvalidBankMask(mask)
        );
    }
}

#[test]
fn only_one_bank_switch_is_allowed() {
    let mut builder = BusBuilder::new();
    let first = builder.add_bank_switch(range(0x8200, 0x8200), 0x01, range(0x0000, 0x0FFF));
    builder.add_bank_switch(range(0x8300, 0x8300), 0x01, range(0x1000, 0x1FFF));
    let error = build_error(builder);
    assert_eq!(error.item.index(), 1);
    assert_eq!(error.kind, MapErrorKind::SecondBankSwitch { other: first });
}

#[test]
fn bank_mirror_needs_a_bank_switch() {
    let mut builder = BusBuilder::new();
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
    let error = build_error(builder);
    assert_eq!(error.kind, MapErrorKind::BankMirrorWithoutBankSwitch);
}

#[test]
fn bank_mirror_may_come_before_the_bank_switch() {
    let mut builder = BusBuilder::new();
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 1);
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    let mut bus = builder.build().unwrap();
    bus.write(0x8200, 0x01);
    bus.write(0x0000, 0x11);
    assert_eq!(bus.read(0x4000), 0x11);
}

#[test]
fn bank_mirror_bank_must_exist() {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    let mirror = builder.add_bank_mirror(range(0x4000, 0x7FFF), 8);
    let error = build_error(builder);
    assert_eq!(error.item, mirror);
    assert_eq!(
        error.to_string(),
        "bank 8 does not exist; MBANK has 8 banks (0-7)"
    );
}

#[test]
fn bank_mirror_size_must_match_the_window() {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_bank_mirror(range(0x4000, 0x5FFF), 0);
    let error = build_error(builder);
    assert_eq!(
        error.kind,
        MapErrorKind::BankMirrorSize {
            range_size: 0x2000,
            window_size: 0x4000
        }
    );
}

#[test]
fn bank_mirror_must_not_lie_over_ram() {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
    let error = build_error(builder);
    assert_eq!(error.item.index(), 2);
    assert_eq!(error.to_string(), "overlaps RAM $0000-$7FFF");
}

#[test]
fn first_error_in_order_of_adding_is_reported() {
    let mut builder = BusBuilder::new();
    builder.add_rom(range(0xF000, 0xFFFF), vec![0; 1]); // item 0: wrong size
    builder.add_ram(range(0xF000, 0xFFFF)); // item 1: overlap
    assert_eq!(build_error(builder).item.index(), 0);
}
