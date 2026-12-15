//! The 100 Hz system timer of the reference BIOS on the whole machine:
//! CPU, bus, VIA and interrupt wiring together.

use sbc_core::address::AddressRange;
use sbc_core::bus::BusBuilder;
use sbc_core::cpu::{CpuKind, Step};
use sbc_core::devices::Via;
use sbc_core::machine::Machine;

/// Clock of the reference machine.
const CPU_FREQ: u64 = 6_125_000;

/// The timer set-up of the BIOS's `RESET_HANDLER` (VIA at `$8000`,
/// `VIA_TMR = CPU_FREQ / 100 - 2 = $EF40`) and an IRQ handler that
/// acknowledges the timer and counts the ticks in `$10`.
const PROGRAM: [u8; 33] = [
    0x78, // F000 SEI
    0xA9, 0x40, // F001 LDA #%01000000
    0x8D, 0x0B, 0x80, // F003 STA VIA.ACR     ; T1 free-run
    0xA9, 0xC0, // F006 LDA #%11000000
    0x8D, 0x0E, 0x80, // F008 STA VIA.IER     ; enable T1 interrupt
    0xA9, 0x40, // F00B LDA #<VIA_TMR
    0x8D, 0x04, 0x80, // F00D STA VIA.T1CL
    0xA9, 0xEF, // F010 LDA #>VIA_TMR
    0x8D, 0x05, 0x80, // F012 STA VIA.T1CH    ; start
    0x58, // F015 CLI
    0x4C, 0x16, 0xF0, // F016 JMP $F016
    0x48, // F019 PHA                         ; IRQ handler
    0xAD, 0x04, 0x80, // F01A LDA VIA.T1CL    ; acknowledge
    0xE6, 0x10, // F01D INC $10
    0x68, // F01F PLA
    0x40, // F020 RTI
];

fn machine() -> Machine {
    let mut rom = vec![0xEA; 0x1000];
    rom[..PROGRAM.len()].copy_from_slice(&PROGRAM);
    rom[0x0FFC..].copy_from_slice(&[0x00, 0xF0, 0x19, 0xF0]); // RESET, IRQ
    let mut builder = BusBuilder::new();
    builder.add_ram(AddressRange::new(0x0000, 0x7FFF).unwrap());
    builder.add_device(
        AddressRange::new(0x8000, 0x80FF).unwrap(),
        Box::new(Via::new()),
    );
    builder.add_rom(AddressRange::new(0xF000, 0xFFFF).unwrap(), rom);
    Machine::new(CpuKind::Wdc65c02, builder.build().unwrap())
}

#[test]
fn bios_timer_interrupts_100_times_per_second() {
    let mut machine = machine();
    let mut interrupts = Vec::new();
    while interrupts.len() < 101 {
        let start = machine.cycles();
        if let Step::Interrupt { .. } = machine.step() {
            interrupts.push(start);
        }
        assert!(machine.cycles() < 2 * CPU_FREQ, "too few interrupts");
    }

    // The CPU takes the interrupt at the end of the current instruction
    // (the 3-cycle JMP loop), so single periods vary by up to 3 cycles.
    let period = CPU_FREQ / 100;
    for pair in interrupts.windows(2) {
        let delta = pair[1] - pair[0];
        assert!(
            delta.abs_diff(period) <= 3,
            "period {delta} cycles, expected {period}"
        );
    }
    let hundred = interrupts[100] - interrupts[0];
    assert!(
        hundred.abs_diff(CPU_FREQ) <= 3,
        "100 periods: {hundred} cycles"
    );

    // Let the last handler finish, then check the tick counter.
    for _ in 0..10 {
        machine.step();
    }
    assert_eq!(machine.bus().peek(0x0010), 101);
}
