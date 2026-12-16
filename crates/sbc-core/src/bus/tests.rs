//! Tests of the bus: layout validation, decoding, banks, devices, events.

use super::*;
use crate::devices::vga::AREA_SIZE;
use crate::devices::{Vga, VgaArea};
use crate::test_support::{FakeDevice, range};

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
fn a_register_that_cannot_be_read_reads_like_an_unmapped_address() {
    let mut builder = BusBuilder::new();
    builder.add_device(
        range(0x8300, 0x8303),
        Box::new(crate::devices::PortOut::new()),
    );
    let mut bus = builder.build().unwrap();
    bus.write(0x8302, 0x5A);
    assert!(bus.take_events().is_empty(), "the write reaches the port");
    assert_eq!(bus.read(0x8301), 0xFF);
    assert_eq!(bus.peek(0x8301), 0xFF);
    assert_eq!(
        bus.take_events(),
        vec![BusEvent {
            kind: BusEventKind::UnmappedRead,
            address: 0x8301,
            value: 0xFF
        }]
    );
    let port = bus.devices().next().unwrap().device.as_any();
    assert_eq!(
        port.downcast_ref::<crate::devices::PortOut>()
            .unwrap()
            .value(),
        0x5A,
        "one register repeated over the range"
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
fn devices_are_listed_with_their_places() {
    let (first, _) = FakeDevice::boxed();
    let (second, second_state) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x0FFF));
    let first_item = builder.add_device(range(0x8000, 0x80FF), first);
    let second_item = builder.add_device(range(0x8100, 0x810F), second);
    let mut bus = builder.build().unwrap();

    let places: Vec<(ItemId, AddressRange, &str)> = bus
        .devices()
        .map(|entry| (entry.item, entry.range, entry.device.name()))
        .collect();
    assert_eq!(
        places,
        [
            (first_item, range(0x8000, 0x80FF), "fake chip"),
            (second_item, range(0x8100, 0x810F), "fake chip")
        ]
    );

    let device = bus.device_mut(second_item).unwrap();
    device.write(2, 0x99);
    assert!(device.as_any().downcast_ref::<FakeDevice>().is_some());
    assert_eq!(second_state.borrow().registers[2], 0x99);
    assert!(bus.device_mut(ItemId(0)).is_none(), "item 0 is RAM");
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

// ---------------------------------------------------------------------------
// VGA areas

/// The reference machine with the four VGA areas of VGA4 (specification,
/// section 4.5): text, colours over `RAM BANK 0`, the font over ROM.
fn g3_vga_bus() -> Bus {
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
    let rom: Vec<u8> = (0..0x7C00).map(|i| (i % 251) as u8).collect();
    builder.add_rom(range(0x8400, 0xFFFF), rom);
    builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
    builder.add_vga_area(range(0x7000, 0x77FF), VgaArea::Foreground, None);
    builder.add_vga_area(range(0x7800, 0x7FFF), VgaArea::Background, None);
    builder.add_vga_area(range(0xF000, 0xF7FF), VgaArea::Font, None);
    builder.build().unwrap()
}

fn vga(bus: &Bus) -> &Vga {
    bus.vga().expect("the bus has VGA areas")
}

#[test]
fn copying_the_font_through_the_bus_counts_as_changes() {
    // The BIOS copies the font by reading the ROM under VGA_FONT and writing
    // the bytes back: the ROM keeps them, the VGA font gets them.
    let mut bus = g3_vga_bus();
    let before = vga(&bus).changes();
    for address in 0xF000..=0xF00F {
        let byte = bus.read(address);
        bus.write(address, byte);
    }
    let changed = (0xF000..=0xF00Fu16).filter(|&a| bus.peek(a) != 0).count() as u64;
    assert_eq!(
        vga(&bus).changes(),
        before + changed,
        "each byte that differs"
    );
    assert!(changed > 0, "the test ROM has data there");
}

#[test]
fn bus_without_vga_areas_has_no_vga() {
    let bus = g3_bus();
    assert!(bus.vga().is_none());
    assert_eq!(bus.vga_area_at(0x6800), None);
}

#[test]
fn vga_starts_with_the_power_on_content() {
    let bus = g3_vga_bus();
    assert_eq!(vga(&bus).area(VgaArea::Foreground), &[0xFF; AREA_SIZE]);
    assert_eq!(vga(&bus).area(VgaArea::Text), &[0x00; AREA_SIZE]);
    assert_eq!(bus.vga_area_at(0x67FF), None);
    assert_eq!(bus.vga_area_at(0x6800), Some(VgaArea::Text));
    assert_eq!(bus.vga_area_at(0x77FF), Some(VgaArea::Foreground));
    assert_eq!(bus.vga_area_at(0x7800), Some(VgaArea::Background));
    assert_eq!(bus.vga_area_at(0xF7FF), Some(VgaArea::Font));
    assert_eq!(bus.vga_area_at(0xF800), None);
}

#[test]
fn write_over_ram_reaches_ram_and_video_ram() {
    let mut bus = g3_vga_bus();
    bus.write(0x6800, 0x41);
    bus.write(0x74AF, 0x38);
    bus.write(0x7FFF, 0xC0);
    assert_eq!(bus.read(0x6800), 0x41, "reads come from the RAM");
    assert_eq!(bus.read(0x74AF), 0x38);
    assert_eq!(bus.peek_in_bank(0x2800, 0), Some(0x41), "RAM BANK 0");
    assert_eq!(vga(&bus).area(VgaArea::Text)[0x000], 0x41);
    assert_eq!(vga(&bus).area(VgaArea::Foreground)[0x4AF], 0x38);
    assert_eq!(vga(&bus).area(VgaArea::Background)[0x7FF], 0xC0);
    assert!(bus.take_events().is_empty());
}

#[test]
fn reads_come_from_ram_not_from_video_ram() {
    let mut bus = g3_vga_bus();
    // Bank 0 is selected: $2800 is the same RAM as $6800, but no VGA area
    // listens at $2800, so the VGA keeps its power-on content there.
    bus.write(0x2800, 0x55);
    assert_eq!(bus.read(0x6800), 0x55);
    assert_eq!(vga(&bus).area(VgaArea::Text)[0], 0x00);
}

#[test]
fn write_over_rom_reaches_only_video_ram_without_a_warning() {
    let mut bus = g3_vga_bus();
    let rom_byte = bus.peek(0xF123);
    bus.write(0xF123, 0x99);
    assert_eq!(bus.read(0xF123), rom_byte, "the ROM is not changed");
    assert_eq!(vga(&bus).area(VgaArea::Font)[0x123], 0x99);
    assert!(bus.take_events().is_empty(), "no ROM write warning");

    bus.write(0xF800, 0x99);
    assert_eq!(
        bus.take_events(),
        vec![BusEvent {
            kind: BusEventKind::RomWrite,
            address: 0xF800,
            value: 0x99
        }],
        "ROM outside VGA_FONT still warns"
    );
}

#[test]
fn font_copy_through_rom_fills_the_vga_font() {
    // What the BIOS does at start-up: read $F000-$F7FF and write the same
    // bytes back.
    let mut bus = g3_vga_bus();
    for address in 0xF000..=0xF7FF {
        let value = bus.read(address);
        bus.write(address, value);
    }
    let rom: Vec<u8> = (0xF000..=0xF7FF).map(|address| bus.peek(address)).collect();
    assert_eq!(vga(&bus).area(VgaArea::Font)[..], rom[..]);
    assert!(bus.take_events().is_empty());
}

#[test]
fn vga_area_over_unmapped_addresses() {
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
    let mut bus = builder.build().unwrap();
    bus.write(0x6801, 0x42);
    assert_eq!(vga(&bus).area(VgaArea::Text)[1], 0x42);
    assert!(bus.take_events().is_empty(), "the VGA heard the write");
    assert_eq!(bus.read(0x6801), 0xFF, "nothing to read");
    assert_eq!(
        bus.take_events(),
        vec![BusEvent {
            kind: BusEventKind::UnmappedRead,
            address: 0x6801,
            value: 0xFF
        }]
    );
}

#[test]
fn vga_area_over_plain_ram_and_the_bank_window() {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x0FFF));
    builder.add_vga_area(range(0x0800, 0x0FFF), VgaArea::Background, None);
    builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
    let mut bus = builder.build().unwrap();
    bus.write(0x6802, 0x11);
    bus.write(0x8200, 0x02);
    bus.write(0x0803, 0x22);
    assert_eq!(bus.peek(0x6802), 0x11);
    assert_eq!(bus.peek_in_bank(0x0803, 2), Some(0x22));
    assert_eq!(bus.peek_in_bank(0x0803, 0), Some(0x00));
    assert_eq!(vga(&bus).area(VgaArea::Text)[2], 0x11);
    assert_eq!(vga(&bus).area(VgaArea::Background)[3], 0x22);
}

#[test]
fn vga_area_repeats_over_a_larger_range() {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_vga_area(range(0x6000, 0x6FFF), VgaArea::Text, None);
    let mut bus = builder.build().unwrap();
    bus.write(0x6005, 0x01);
    assert_eq!(vga(&bus).area(VgaArea::Text)[5], 0x01);
    bus.write(0x6805, 0x02);
    assert_eq!(vga(&bus).area(VgaArea::Text)[5], 0x02);
    assert_eq!(bus.peek(0x6005), 0x01, "two different RAM bytes");
    assert_eq!(bus.peek(0x6805), 0x02);
}

#[test]
fn vga_area_content_can_be_given() {
    let mut font = Box::new([0; AREA_SIZE]);
    font[0x208] = 0x7E;
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0xF000, 0xF7FF), VgaArea::Font, Some(font.clone()));
    let bus = builder.build().unwrap();
    assert_eq!(vga(&bus).area(VgaArea::Font), font.as_ref());
    assert_eq!(
        vga(&bus).area(VgaArea::Foreground),
        &[0xFF; AREA_SIZE],
        "the other areas keep the power-on content"
    );
}

#[test]
fn peek_and_reset_leave_video_ram_alone() {
    let mut bus = g3_vga_bus();
    bus.write(0x6800, 0x41);
    assert_eq!(bus.peek(0x6800), 0x41);
    bus.reset();
    assert_eq!(
        vga(&bus).area(VgaArea::Text)[0],
        0x41,
        "reset keeps video RAM"
    );
    assert_eq!(bus.peek(0x6800), 0x41, "and RAM");
}

#[test]
fn vga_area_must_be_aligned_and_a_multiple_of_its_size() {
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0x6400, 0x6BFF), VgaArea::Text, None);
    let error = build_error(builder);
    assert_eq!(
        error.to_string(),
        "start address $6400 is not aligned to the device size $0800"
    );

    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0x6800, 0x6BFF), VgaArea::Text, None);
    let error = build_error(builder);
    assert_eq!(
        error.to_string(),
        "range size $0400 is not a multiple of the device size $0800"
    );
}

#[test]
fn each_vga_area_may_appear_once() {
    let mut builder = BusBuilder::new();
    let first = builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
    builder.add_vga_area(range(0x7000, 0x77FF), VgaArea::Foreground, None);
    let second = builder.add_vga_area(range(0x9800, 0x9FFF), VgaArea::Text, None);
    let error = build_error(builder);
    assert_eq!(error.item, second);
    assert_eq!(
        error.kind,
        MapErrorKind::SecondVgaArea {
            area: VgaArea::Text,
            other: first
        }
    );
    assert_eq!(error.to_string(), "only one VGA_TEXT is allowed");
}

#[test]
fn vga_areas_must_not_overlap_devices_registers_or_each_other() {
    // A device after the area.
    let (device, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0x8000, 0x87FF), VgaArea::Text, None);
    builder.add_device(range(0x8000, 0x80FF), device);
    assert_eq!(
        build_error(builder).to_string(),
        "overlaps VGA_TEXT $8000-$87FF"
    );

    // The area after a device.
    let (device, _) = FakeDevice::boxed();
    let mut builder = BusBuilder::new();
    builder.add_device(range(0x8000, 0x80FF), device);
    builder.add_vga_area(range(0x8000, 0x87FF), VgaArea::Font, None);
    assert_eq!(
        build_error(builder).to_string(),
        "overlaps fake chip $8000-$80FF"
    );

    // The MBANK register.
    let mut builder = BusBuilder::new();
    builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
    builder.add_vga_area(range(0x8000, 0x87FF), VgaArea::Font, None);
    assert_eq!(
        build_error(builder).to_string(),
        "overlaps MBANK $8200-$82FF"
    );

    // Two VGA areas.
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0x6000, 0x6FFF), VgaArea::Text, None);
    builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Foreground, None);
    assert_eq!(
        build_error(builder).to_string(),
        "overlaps VGA_TEXT $6000-$6FFF"
    );
}

#[test]
fn memory_may_be_added_after_the_vga_area() {
    let mut builder = BusBuilder::new();
    builder.add_vga_area(range(0xF000, 0xF7FF), VgaArea::Font, None);
    builder.add_rom(range(0xF000, 0xFFFF), vec![0xAB; 0x1000]);
    builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
    builder.add_ram(range(0x0000, 0x7FFF));
    let mut bus = builder.build().unwrap();
    bus.write(0xF000, 0x01);
    bus.write(0x6800, 0x02);
    assert_eq!(bus.peek(0xF000), 0xAB);
    assert_eq!(bus.peek(0x6800), 0x02);
    assert_eq!(vga(&bus).area(VgaArea::Font)[0], 0x01);
    assert_eq!(vga(&bus).area(VgaArea::Text)[0], 0x02);
}

// ---------------------------------------------------------------------------
// Access log

#[test]
fn access_log_is_off_at_power_on() {
    let mut bus = g3_bus();
    bus.write(0x4000, 1);
    bus.read(0x4000);
    assert!(bus.accesses().is_empty());
}

#[test]
fn access_log_records_data_accesses_with_the_bank() {
    let mut bus = g3_bus();
    bus.set_access_log(true);
    bus.write(0x8200, 0x02); // selects bank 2; logged with the bank before
    bus.write(0x0010, 0x55);
    let value = bus.read(0x0010);
    bus.fetch(0x8400);
    bus.peek(0x0010);
    bus.load(
        &[crate::formats::Segment {
            start: 0x0300,
            data: vec![1],
        }],
        Some(1),
    )
    .unwrap();
    let access = |kind, address, value, bank| Access {
        kind,
        address,
        value,
        bank: Some(bank),
    };
    assert_eq!(
        bus.accesses(),
        [
            access(AccessKind::Write, 0x8200, 0x02, 0),
            access(AccessKind::Write, 0x0010, 0x55, 2),
            access(AccessKind::Read, 0x0010, value, 2),
        ],
        "fetch, peek and load are not data accesses of the CPU"
    );
    bus.clear_accesses();
    assert!(bus.accesses().is_empty());

    bus.read(0x0010);
    bus.set_access_log(true);
    assert_eq!(bus.accesses().len(), 1, "turning it on again keeps the log");
    bus.set_access_log(false);
    assert!(bus.accesses().is_empty(), "turning it off discards the log");
}

#[test]
fn fetch_reads_like_read() {
    let mut bus = g3_bus();
    assert_eq!(bus.fetch(0x8400), bus.peek(0x8400));
    assert_eq!(bus.fetch(0x8300), 0xFF, "unmapped");
    assert_eq!(bus.take_events().len(), 1, "with the unmapped read event");
}

#[test]
fn access_log_without_mbank_has_no_bank() {
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    let mut bus = builder.build().unwrap();
    bus.set_access_log(true);
    bus.write(0x0001, 7);
    assert_eq!(bus.accesses()[0].bank, None);
}
