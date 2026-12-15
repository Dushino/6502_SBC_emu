//! Klaus Dormann's functional test of the NMOS 6502 (see
//! `tests/data/klaus2m5/README.md`).

use sbc_core::cpu::{Cpu, CpuKind, FlatMemory, Registers, Step};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/klaus2m5");

/// Upper limit of cycles; the test needs fewer than 100 million.
const CYCLE_LIMIT: u64 = 200_000_000;

/// Lines of the listing around `address`, to explain a failed test.
fn listing_context(listing: &str, address: u16) -> String {
    let marker = format!("{address:04x} :");
    let lines: Vec<&str> = listing.lines().collect();
    match lines.iter().position(|line| line.starts_with(&marker)) {
        Some(index) => lines[index.saturating_sub(12)..(index + 3).min(lines.len())].join("\n"),
        None => format!("(address ${address:04X} not found in the listing)"),
    }
}

/// Runs a test image from `start` until it jumps or branches to itself;
/// returns the address where it stopped.
fn run_until_trap(kind: CpuKind, image: &[u8], start: u16) -> u16 {
    let mut memory = FlatMemory::new();
    memory.load(0x0000, image);
    let mut cpu = Cpu::new(kind);
    cpu.set_registers(Registers {
        pc: start,
        s: 0xFF,
        ..Registers::default()
    });
    loop {
        let before = cpu.registers().pc;
        if let Step::InvalidOpcode { address, opcode } = cpu.step(&mut memory) {
            panic!("invalid opcode ${opcode:02X} at ${address:04X}");
        }
        if cpu.registers().pc == before {
            return before;
        }
        assert!(cpu.cycles() < CYCLE_LIMIT, "the test did not finish");
    }
}

#[test]
fn nmos_6502_functional_test() {
    const SUCCESS: u16 = 0x3469;
    let image = std::fs::read(format!("{DATA}/6502_functional_test.bin")).unwrap();
    let stop = run_until_trap(CpuKind::Nmos6502, &image, 0x0400);
    if stop != SUCCESS {
        let listing = std::fs::read_to_string(format!("{DATA}/6502_functional_test.lst")).unwrap();
        panic!(
            "the test failed at ${stop:04X}:\n{}",
            listing_context(&listing, stop)
        );
    }
}
