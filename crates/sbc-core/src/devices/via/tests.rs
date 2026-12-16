//! Register-level tests of the 6522 VIA.

use super::*;

/// Writes a register.
fn write(via: &mut Via, register: u16, value: u8) {
    Device::write(via, register, value);
}

/// Reads a register as the CPU does.
fn read(via: &mut Via, register: u16) -> u8 {
    Device::read(via, register)
}

/// Starts timer 1 with `count` (low byte, then high byte).
fn start_t1(via: &mut Via, count: u16) {
    write(via, reg::T1C_L, count as u8);
    write(via, reg::T1C_H, (count >> 8) as u8);
}

/// Ticks until the timer 1 flag is set; returns the cycles taken.
fn cycles_until_t1(via: &mut Via, limit: u32) -> u32 {
    for cycle in 1..=limit {
        via.tick(1);
        if via.registers().ifr & irq::T1 != 0 {
            return cycle;
        }
    }
    panic!("no timer 1 interrupt within {limit} cycles");
}

// ---------------------------------------------------------------------------
// Registers and ports

#[test]
fn power_on_state() {
    let via = Via::new();
    let registers = via.registers();
    assert_eq!(registers.ddra, 0);
    assert_eq!(registers.ddrb, 0);
    assert_eq!(registers.ifr, 0);
    assert_eq!(registers.ier, 0x80, "bit 7 of IER reads as 1");
    assert_eq!(via.port_a_pins(), 0xFF, "inputs read as 1");
    assert_eq!(via.port_b_pins(), 0xFF);
    assert!(!via.irq());
    assert_eq!(via.name(), "6522 VIA");
    assert_eq!(via.register_count(), 16);
}

#[test]
fn ports_mix_outputs_and_inputs() {
    let mut via = Via::new();
    write(&mut via, reg::DDRA, 0xF0);
    write(&mut via, reg::ORA, 0xAA);
    via.set_port_a_input(0x0F);
    assert_eq!(via.port_a_pins(), 0xAF);
    assert_eq!(read(&mut via, reg::ORA), 0xAF);
    assert_eq!(read(&mut via, reg::ORA_NH), 0xAF);
    assert_eq!(via.port_a_outputs(), 0xF0);

    write(&mut via, reg::DDRB, 0x0F);
    write(&mut via, reg::ORB, 0x55);
    via.set_port_b_input(0x30);
    assert_eq!(via.port_b_pins(), 0x35);
    assert_eq!(read(&mut via, reg::ORB), 0x35);
    assert_eq!(read(&mut via, reg::DDRB), 0x0F);
    assert_eq!(read(&mut via, reg::DDRA), 0xF0);
}

#[test]
fn output_register_keeps_its_value_while_the_pin_is_an_input() {
    let mut via = Via::new();
    write(&mut via, reg::ORA, 0x01);
    via.set_port_a_input(0x00);
    assert_eq!(via.port_a_pins(), 0x00, "input pin follows outside");
    write(&mut via, reg::DDRA, 0x01);
    assert_eq!(via.port_a_pins(), 0x01, "now driven by ORA");
}

#[test]
fn control_registers_are_stored() {
    let mut via = Via::new();
    write(&mut via, reg::SR, 0x5A);
    write(&mut via, reg::ACR, 0x1C);
    write(&mut via, reg::PCR, 0xEE);
    assert_eq!(read(&mut via, reg::SR), 0x5A);
    assert_eq!(read(&mut via, reg::ACR), 0x1C);
    assert_eq!(read(&mut via, reg::PCR), 0xEE);
}

#[test]
fn ier_sets_and_clears_with_bit_7() {
    let mut via = Via::new();
    write(&mut via, reg::IER, 0x80 | irq::T1 | irq::T2);
    assert_eq!(read(&mut via, reg::IER), 0x80 | irq::T1 | irq::T2);
    write(&mut via, reg::IER, irq::T2); // bit 7 clear: clear T2
    assert_eq!(read(&mut via, reg::IER), 0x80 | irq::T1);
    write(&mut via, reg::IER, 0x80); // set nothing
    assert_eq!(read(&mut via, reg::IER), 0x80 | irq::T1);
}

#[test]
fn ifr_bit_7_and_irq_follow_enabled_flags() {
    let mut via = Via::new();
    start_t1(&mut via, 0);
    via.tick(1);
    assert_eq!(read(&mut via, reg::IFR), irq::T1, "flag set, not enabled");
    assert!(!via.irq());
    write(&mut via, reg::IER, 0x80 | irq::T1);
    assert_eq!(read(&mut via, reg::IFR), 0x80 | irq::T1);
    assert!(via.irq());
    write(&mut via, reg::IFR, irq::T1); // writing 1 clears the flag
    assert_eq!(read(&mut via, reg::IFR), 0);
    assert!(!via.irq());
}

// ---------------------------------------------------------------------------
// Timer 1

#[test]
fn timer1_one_shot_interrupts_once() {
    let mut via = Via::new();
    start_t1(&mut via, 10);
    assert_eq!(via.registers().t1_counter, 10);
    via.tick(10);
    assert_eq!(via.registers().t1_counter, 0);
    assert_eq!(via.registers().ifr & irq::T1, 0, "not yet");
    via.tick(1);
    assert_eq!(via.registers().t1_counter, 0xFFFF);
    assert_ne!(via.registers().ifr & irq::T1, 0, "N + 1 cycles");
    via.tick(1);
    assert_eq!(via.registers().t1_counter, 10, "reloaded from the latch");

    read(&mut via, reg::T1C_L); // clears the flag
    via.tick(100);
    assert_eq!(
        via.registers().ifr & irq::T1,
        0,
        "one-shot: no second interrupt"
    );
}

#[test]
fn timer1_free_run_period_is_n_plus_2() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, ACR_T1_FREE_RUN);
    start_t1(&mut via, 100);
    assert_eq!(cycles_until_t1(&mut via, 1000), 101);
    for _ in 0..5 {
        read(&mut via, reg::T1C_L);
        assert_eq!(cycles_until_t1(&mut via, 1000), 102);
    }
}

#[test]
fn bios_100_hz_system_timer() {
    // The reference BIOS: CPU_FREQ / 100 - 2 at 6.125 MHz, free-run, T1
    // interrupt enabled.
    const CPU_FREQ: u32 = 6_125_000;
    const VIA_TMR: u16 = (CPU_FREQ / 100 - 2) as u16;
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0b0100_0000);
    write(&mut via, reg::IER, 0b1100_0000);
    start_t1(&mut via, VIA_TMR);
    cycles_until_t1(&mut via, 100_000);
    assert!(via.irq());
    for _ in 0..10 {
        read(&mut via, reg::T1C_L);
        assert!(!via.irq());
        assert_eq!(cycles_until_t1(&mut via, 100_000), CPU_FREQ / 100);
    }
}

#[test]
fn writing_the_latch_does_not_restart_the_timer() {
    let mut via = Via::new();
    start_t1(&mut via, 0x1234);
    via.tick(4);
    write(&mut via, reg::T1L_L, 0x78);
    write(&mut via, reg::T1L_H, 0x56);
    let registers = via.registers();
    assert_eq!(registers.t1_counter, 0x1230);
    assert_eq!(registers.t1_latch, 0x5678);
    assert_eq!(read(&mut via, reg::T1L_L), 0x78);
    assert_eq!(read(&mut via, reg::T1L_H), 0x56);
    assert_eq!(read(&mut via, reg::T1C_L), 0x30);
    assert_eq!(read(&mut via, reg::T1C_H), 0x12);
}

#[test]
fn writing_t1l_h_clears_the_flag() {
    let mut via = Via::new();
    start_t1(&mut via, 0);
    via.tick(1);
    assert_ne!(via.registers().ifr & irq::T1, 0);
    write(&mut via, reg::T1L_H, 0);
    assert_eq!(via.registers().ifr & irq::T1, 0);
}

#[test]
fn timer1_one_shot_pulse_on_pb7() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, ACR_T1_PB7);
    assert_eq!(via.port_b_outputs() & PB7, PB7, "PB7 driven by the timer");
    start_t1(&mut via, 5);
    assert_eq!(via.port_b_pins() & PB7, 0, "low while counting");
    via.tick(5);
    assert_eq!(via.port_b_pins() & PB7, 0);
    via.tick(1);
    assert_eq!(via.port_b_pins() & PB7, PB7, "high at time-out");
    via.tick(20);
    assert_eq!(via.port_b_pins() & PB7, PB7, "stays high");
}

#[test]
fn timer1_free_run_square_wave_on_pb7() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, ACR_T1_FREE_RUN | ACR_T1_PB7);
    start_t1(&mut via, 3);
    let mut levels = Vec::new();
    for _ in 0..12 {
        via.tick(1);
        levels.push(via.port_b_pins() & PB7 != 0);
    }
    // Toggles at cycles 4, 9 (period 5 = N + 2).
    let toggles: Vec<usize> = (1..levels.len())
        .filter(|&i| levels[i] != levels[i - 1])
        .map(|i| i + 1)
        .collect();
    assert!(!levels[0], "low after the start");
    assert_eq!(toggles, [4, 9]);
}

// ---------------------------------------------------------------------------
// Timer 2

#[test]
fn timer2_one_shot_does_not_reload() {
    let mut via = Via::new();
    write(&mut via, reg::T2C_L, 0x05);
    write(&mut via, reg::T2C_H, 0x00);
    via.tick(5);
    assert_eq!(via.registers().ifr & irq::T2, 0);
    via.tick(1);
    assert_ne!(via.registers().ifr & irq::T2, 0);
    assert_eq!(via.registers().t2_counter, 0xFFFF, "keeps counting down");
    assert_eq!(read(&mut via, reg::T2C_L), 0xFF, "reading clears the flag");
    assert_eq!(via.registers().ifr & irq::T2, 0);
    via.tick(0x10000);
    assert_eq!(via.registers().ifr & irq::T2, 0, "only one interrupt");
}

#[test]
fn timer2_counts_pulses_on_pb6() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, ACR_T2_PULSES);
    write(&mut via, reg::T2C_L, 3);
    write(&mut via, reg::T2C_H, 0);
    via.tick(1000);
    assert_eq!(via.registers().t2_counter, 3, "the clock is not counted");

    let pulse = |via: &mut Via| {
        via.set_port_b_input(!PB6);
        via.set_port_b_input(0xFF);
    };
    pulse(&mut via);
    pulse(&mut via);
    assert_eq!(via.registers().t2_counter, 1);
    assert_eq!(via.registers().ifr & irq::T2, 0);
    pulse(&mut via);
    assert_eq!(via.registers().t2_counter, 0);
    assert_ne!(via.registers().ifr & irq::T2, 0, "after N pulses");
}

#[test]
fn pb6_as_output_is_not_counted() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, ACR_T2_PULSES);
    write(&mut via, reg::DDRB, PB6);
    write(&mut via, reg::T2C_L, 3);
    write(&mut via, reg::T2C_H, 0);
    via.set_port_b_input(0x00);
    via.set_port_b_input(0xFF);
    assert_eq!(via.registers().t2_counter, 3);
}

// ---------------------------------------------------------------------------
// Reset and peek

#[test]
fn reset_keeps_timers_and_shift_register() {
    let mut via = Via::new();
    write(&mut via, reg::DDRA, 0xFF);
    write(&mut via, reg::ORA, 0x12);
    write(&mut via, reg::ACR, ACR_T1_FREE_RUN);
    write(&mut via, reg::IER, 0xFF);
    write(&mut via, reg::SR, 0x77);
    start_t1(&mut via, 0x0100);
    via.reset();
    let registers = via.registers();
    assert_eq!(registers.ddra, 0);
    assert_eq!(registers.ora, 0);
    assert_eq!(registers.acr, 0);
    assert_eq!(registers.ier, 0x80);
    assert_eq!(registers.sr, 0x77);
    assert_eq!(registers.t1_latch, 0x0100);
    assert_eq!(registers.t1_counter, 0x0100);
    via.tick(0x0102);
    assert_eq!(via.registers().ifr, 0, "the one-shot is disarmed");
}

#[test]
fn peek_does_not_clear_flags() {
    let mut via = Via::new();
    start_t1(&mut via, 0);
    via.tick(1);
    assert_eq!(via.peek(reg::T1C_L), 0xFF);
    assert_ne!(via.registers().ifr & irq::T1, 0);
    assert_eq!(via.peek(reg::IER), 0x80);
}

#[test]
fn outside_levels_can_be_read_back() {
    let mut via = Via::new();
    assert_eq!(
        (via.port_a_input(), via.port_b_input()),
        (0xFF, 0xFF),
        "1 until set"
    );
    via.set_port_a_input(0x5A);
    via.set_port_b_input(0x0F);
    assert_eq!((via.port_a_input(), via.port_b_input()), (0x5A, 0x0F));
}
