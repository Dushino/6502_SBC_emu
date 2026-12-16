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

// ---------------------------------------------------------------------------
// Control lines and handshake (plan step 21)

/// The level of a control line.
fn level(via: &Via, line: ControlLine) -> bool {
    via.control_line(line).high
}

/// Drives a control line low and high again (one pulse).
fn pulse(via: &mut Via, line: ControlLine) {
    via.set_control_input(line, false);
    via.set_control_input(line, true);
}

#[test]
fn control_lines_are_inputs_read_as_1_at_power_on() {
    let via = Via::new();
    for line in ControlLine::ALL {
        assert_eq!(
            via.control_line(line),
            LineState {
                output: false,
                high: true
            },
            "{}",
            line.name()
        );
    }
}

#[test]
fn ca1_sets_its_flag_on_the_active_edge() {
    let mut via = Via::new();
    via.set_control_input(ControlLine::Ca1, false);
    assert_eq!(via.registers().ifr, irq::CA1, "falling edge by default");
    read(&mut via, reg::ORA);
    via.set_control_input(ControlLine::Ca1, true);
    assert_eq!(via.registers().ifr, 0, "the rising edge is not active");

    write(&mut via, reg::PCR, 0x01);
    via.set_control_input(ControlLine::Ca1, false);
    assert_eq!(via.registers().ifr, 0);
    via.set_control_input(ControlLine::Ca1, true);
    assert_eq!(via.registers().ifr, irq::CA1, "rising edge with PCR bit 0");
    read(&mut via, reg::ORA);
    via.set_control_input(ControlLine::Ca1, true);
    assert_eq!(via.registers().ifr, 0, "the same level again is no edge");
}

#[test]
fn ora_access_clears_the_ca_flags_but_register_15_does_not() {
    let mut via = Via::new();
    write(&mut via, reg::IER, 0x80 | irq::CA1 | irq::CA2);
    pulse(&mut via, ControlLine::Ca1);
    pulse(&mut via, ControlLine::Ca2);
    assert_eq!(via.registers().ifr, 0x80 | irq::CA1 | irq::CA2);
    assert!(via.irq());
    read(&mut via, reg::ORA_NH);
    write(&mut via, reg::ORA_NH, 0);
    assert_eq!(
        via.registers().ifr & 0x7F,
        irq::CA1 | irq::CA2,
        "no handshake"
    );
    read(&mut via, reg::ORA);
    assert_eq!(via.registers().ifr, 0);
    assert!(!via.irq());
    pulse(&mut via, ControlLine::Ca1);
    write(&mut via, reg::ORA, 0x12);
    assert_eq!(via.registers().ifr, 0, "a write clears too");
}

#[test]
fn an_independent_ca2_flag_is_cleared_only_through_the_ifr() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0b0000_0110); // CA2 independent, rising edge
    via.set_control_input(ControlLine::Ca2, false);
    assert_eq!(via.registers().ifr, 0);
    via.set_control_input(ControlLine::Ca2, true);
    assert_eq!(via.registers().ifr, irq::CA2);
    read(&mut via, reg::ORA);
    assert_eq!(via.registers().ifr, irq::CA2, "independent");
    write(&mut via, reg::IFR, irq::CA2);
    assert_eq!(via.registers().ifr, 0);
}

#[test]
fn orb_access_clears_the_cb_flags() {
    let mut via = Via::new();
    pulse(&mut via, ControlLine::Cb1);
    pulse(&mut via, ControlLine::Cb2);
    assert_eq!(via.registers().ifr, irq::CB1 | irq::CB2);
    read(&mut via, reg::ORB);
    assert_eq!(via.registers().ifr, 0);

    write(&mut via, reg::PCR, 0b0011_0000); // CB2 independent, falling edge
    pulse(&mut via, ControlLine::Cb2);
    pulse(&mut via, ControlLine::Cb1);
    assert_eq!(
        via.registers().ifr,
        irq::CB1 | irq::CB2,
        "CB1 active on rising"
    );
    write(&mut via, reg::ORB, 0);
    assert_eq!(via.registers().ifr, irq::CB2, "independent CB2 stays");
}

#[test]
fn ca2_handshake_output_for_reading_and_writing() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0b0000_1000); // CA2 handshake, CA1 falling
    let ca2 = |via: &Via| via.control_line(ControlLine::Ca2);
    assert_eq!(
        ca2(&via),
        LineState {
            output: true,
            high: true
        }
    );
    read(&mut via, reg::ORA);
    assert!(!ca2(&via).high, "data taken: low after reading");
    via.tick(10);
    assert!(!ca2(&via).high, "stays low");
    via.set_control_input(ControlLine::Ca1, false);
    assert!(ca2(&via).high, "data ready on CA1: high");
    assert_eq!(via.registers().ifr, irq::CA1);
    write(&mut via, reg::ORA, 0x55);
    assert!(!ca2(&via).high, "data ready: low after writing");
    read(&mut via, reg::ORA_NH);
    via.set_control_input(ControlLine::Ca1, true);
    assert!(!ca2(&via).high, "the rising edge of CA1 is not active");
}

#[test]
fn ca2_pulse_output_lasts_one_cycle() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0b0000_1010); // CA2 pulse
    assert!(level(&via, ControlLine::Ca2));
    write(&mut via, reg::ORA, 1);
    assert!(!level(&via, ControlLine::Ca2));
    via.tick(1);
    assert!(level(&via, ControlLine::Ca2));
}

#[test]
fn cb2_handshake_only_on_writing_orb() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0b1000_0000); // CB2 handshake, CB1 falling
    read(&mut via, reg::ORB);
    assert!(level(&via, ControlLine::Cb2), "reading does not start it");
    write(&mut via, reg::ORB, 0xAA);
    assert!(!level(&via, ControlLine::Cb2));
    via.set_control_input(ControlLine::Cb1, false);
    assert!(level(&via, ControlLine::Cb2), "data taken on CB1");

    write(&mut via, reg::PCR, 0b1010_0000); // CB2 pulse
    write(&mut via, reg::ORB, 0);
    assert!(!level(&via, ControlLine::Cb2));
    via.tick(1);
    assert!(level(&via, ControlLine::Cb2));
}

#[test]
fn manual_outputs_and_inputs_by_pcr() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0b1100_1110); // CB2 low, CA2 high
    assert_eq!(
        via.control_line(ControlLine::Ca2),
        LineState {
            output: true,
            high: true
        }
    );
    assert_eq!(
        via.control_line(ControlLine::Cb2),
        LineState {
            output: true,
            high: false
        }
    );
    via.set_control_input(ControlLine::Cb2, false);
    assert_eq!(via.registers().ifr, 0, "an output takes no edges");
    write(&mut via, reg::PCR, 0);
    assert_eq!(
        via.control_line(ControlLine::Cb2),
        LineState {
            output: false,
            high: false
        },
        "the outside level counts again"
    );
    assert_eq!(
        via.ca2_mode(),
        LineMode::Input {
            positive: false,
            independent: false
        }
    );
}

#[test]
fn port_a_is_latched_on_ca1_until_read() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0x01);
    via.set_port_a_input(0x5A);
    via.set_control_input(ControlLine::Ca1, false);
    via.set_port_a_input(0xC3);
    assert_eq!(via.peek(reg::ORA), 0x5A, "peek sees the latch");
    assert_eq!(read(&mut via, reg::ORA), 0x5A, "the pins at the edge");
    assert_eq!(read(&mut via, reg::ORA), 0xC3, "transparent after reading");

    write(&mut via, reg::ACR, 0x00);
    via.set_control_input(ControlLine::Ca1, true);
    via.set_control_input(ControlLine::Ca1, false);
    via.set_port_a_input(0x11);
    assert_eq!(
        read(&mut via, reg::ORA),
        0x11,
        "no latching without ACR bit 0"
    );
}

#[test]
fn port_b_latches_only_its_inputs() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0x02);
    write(&mut via, reg::DDRB, 0xF0);
    write(&mut via, reg::ORB, 0xA0);
    via.set_port_b_input(0x05);
    via.set_control_input(ControlLine::Cb1, false);
    via.set_port_b_input(0x0F);
    write(&mut via, reg::ORB, 0x50);
    assert_eq!(
        read(&mut via, reg::ORB),
        0x55,
        "outputs: ORB now; inputs: latched"
    );
    assert_eq!(read(&mut via, reg::ORB), 0x5F);
}

#[test]
fn control_line_edges_request_interrupts_when_enabled() {
    let mut via = Via::new();
    pulse(&mut via, ControlLine::Cb1);
    assert!(!via.irq(), "not enabled");
    write(&mut via, reg::IER, 0x80 | irq::CB1);
    assert!(via.irq());
    read(&mut via, reg::ORB);
    assert!(!via.irq());
}

// ---------------------------------------------------------------------------
// Shift register

/// Ticks until the shift register flag is set; returns the cycles taken.
fn cycles_until_sr(via: &mut Via, limit: u32) -> u32 {
    for cycle in 1..=limit {
        via.tick(1);
        if via.registers().ifr & irq::SR != 0 {
            return cycle;
        }
    }
    panic!("no shift register interrupt within {limit} cycles");
}

#[test]
fn shift_out_with_the_system_clock() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0b0001_1000); // shift out under PHI2
    assert_eq!(via.shift_mode(), ShiftMode::OutPhi2);
    assert!(via.control_line(ControlLine::Cb1).output);
    assert!(via.control_line(ControlLine::Cb2).output);
    write(&mut via, reg::SR, 0b1011_0010);
    let mut bits = Vec::new();
    for _ in 0..8 {
        via.tick(1);
        assert!(!level(&via, ControlLine::Cb1), "clock low");
        bits.push(u8::from(level(&via, ControlLine::Cb2)));
        via.tick(1);
        assert!(level(&via, ControlLine::Cb1), "clock high");
    }
    assert_eq!(bits, [1, 0, 1, 1, 0, 0, 1, 0], "bit 7 first");
    assert_eq!(via.registers().ifr, irq::SR, "after 16 cycles");
    assert_eq!(via.registers().sr, 0b1011_0010, "rotated back");
    via.tick(10);
    assert!(level(&via, ControlLine::Cb1), "the clock stops");
    assert_eq!(via.registers().sr, 0b1011_0010);
    read(&mut via, reg::SR);
    assert_eq!(via.registers().ifr, 0, "an access clears the flag");
}

#[test]
fn shift_in_under_timer_2() {
    let mut via = Via::new();
    write(&mut via, reg::T2C_L, 3); // N = 3: CB1 changes every 5 cycles
    write(&mut via, reg::ACR, 0b0000_0100); // shift in under T2
    via.set_control_input(ControlLine::Cb2, false);
    read(&mut via, reg::SR);
    assert_eq!(
        cycles_until_sr(&mut via, 200),
        80,
        "8 bits of 2 x (N + 2) cycles"
    );
    assert_eq!(via.registers().sr, 0x00);

    via.set_control_input(ControlLine::Cb2, true);
    read(&mut via, reg::SR);
    via.tick(30); // three bits of 1
    via.set_control_input(ControlLine::Cb2, false);
    cycles_until_sr(&mut via, 200);
    assert_eq!(via.registers().sr, 0b1110_0000, "bit 0 first, shifted up");
}

#[test]
fn shift_out_free_running_repeats_without_interrupts() {
    let mut via = Via::new();
    write(&mut via, reg::T2C_L, 0); // CB1 changes every 2 cycles
    write(&mut via, reg::ACR, 0b0001_0000);
    write(&mut via, reg::SR, 0x81);
    let mut bits = Vec::new();
    for _ in 0..16 {
        via.tick(2);
        bits.push(u8::from(level(&via, ControlLine::Cb2)));
        via.tick(2);
    }
    assert_eq!(bits, [1, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(via.registers().ifr, 0, "never an interrupt");
}

#[test]
fn shift_in_with_the_clock_on_cb1() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0b0000_1100); // shift in, external clock
    assert!(!via.control_line(ControlLine::Cb1).output);
    read(&mut via, reg::SR);
    for bit in [1, 1, 0, 0, 1, 0, 1, 0] {
        via.set_control_input(ControlLine::Cb2, bit == 1);
        pulse(&mut via, ControlLine::Cb1);
    }
    assert_eq!(via.registers().sr, 0b1100_1010);
    assert_eq!(via.registers().ifr, irq::SR);
    assert_eq!(via.shift_count(), 0);
    pulse(&mut via, ControlLine::Cb1);
    assert_eq!(via.shift_count(), 1, "the counter goes on");
}

#[test]
fn shift_out_with_the_clock_on_cb1() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0b0001_1100);
    write(&mut via, reg::SR, 0b0100_0000);
    via.set_control_input(ControlLine::Cb1, false);
    assert!(!level(&via, ControlLine::Cb2), "bit 7");
    via.set_control_input(ControlLine::Cb1, true);
    via.set_control_input(ControlLine::Cb1, false);
    assert!(level(&via, ControlLine::Cb2), "bit 6");
    for _ in 0..7 {
        via.set_control_input(ControlLine::Cb1, true);
        via.set_control_input(ControlLine::Cb1, false);
    }
    assert_eq!(via.registers().ifr, irq::SR, "after the 8th pulse");
}

#[test]
fn a_disabled_shift_register_holds_its_flag_low() {
    let mut via = Via::new();
    write(&mut via, reg::ACR, 0b0000_1000); // shift in under PHI2
    write(&mut via, reg::SR, 0);
    via.tick(16);
    assert_eq!(via.registers().ifr, irq::SR);
    write(&mut via, reg::ACR, 0);
    assert_eq!(via.registers().ifr, 0);
    write(&mut via, reg::SR, 0x42);
    via.tick(100);
    assert_eq!(via.registers().sr, 0x42, "no shifting");
    assert_eq!(via.registers().ifr, 0);
    assert!(!via.control_line(ControlLine::Cb1).output);
}

#[test]
fn reset_returns_the_control_lines_to_inputs() {
    let mut via = Via::new();
    write(&mut via, reg::PCR, 0xCC); // CA2 and CB2 low
    write(&mut via, reg::ACR, 0x18);
    write(&mut via, reg::SR, 0xFF);
    via.tick(3);
    via.set_control_input(ControlLine::Ca1, false);
    via.reset();
    for line in ControlLine::ALL {
        assert!(!via.control_line(line).output, "{}", line.name());
    }
    assert!(!level(&via, ControlLine::Ca1), "the outside level stays");
    assert_eq!(via.shift_count(), 0);
}

// ---------------------------------------------------------------------------
// Pins for the debugger

/// The level of the pin called `name` in `Device::pin_levels`.
fn pin(via: &Via, name: &str) -> bool {
    let index = PIN_NAMES.iter().position(|pin| *pin == name).unwrap();
    via.pin_levels() & 1 << index != 0
}

#[test]
fn pin_levels_follow_the_ports_lines_and_irq() {
    let mut via = Via::new();
    assert_eq!(via.pin_names().len(), 21);
    assert_eq!(via.pin_levels(), (1 << 21) - 1, "all high at power on");
    write(&mut via, reg::DDRA, 0x01);
    assert!(!pin(&via, "PA0"), "an output of ORA = 0");
    via.set_port_b_input(0x7F);
    assert!(!pin(&via, "PB7") && pin(&via, "PB6"));
    via.set_control_input(ControlLine::Cb1, false);
    assert!(!pin(&via, "CB1"));
    assert!(pin(&via, "IRQ"), "not requesting: high");
    start_t1(&mut via, 0);
    write(&mut via, reg::IER, 0x80 | irq::T1);
    via.tick(1);
    assert!(via.irq());
    assert!(!pin(&via, "IRQ"), "active low");
}

#[test]
fn pins_are_driven_from_outside_by_their_number() {
    let mut via = Via::new();
    assert_eq!(via.input_pins(), 0xF_FFFF, "ports and control lines");
    assert_eq!(via.output_pins(), 1 << 20, "only IRQ at power on");
    assert!(via.drive_pin(3, false));
    assert_eq!(via.port_a_input(), 0xF7);
    assert!(via.drive_pin(15, false));
    assert_eq!(via.port_b_input(), 0x7F);
    // CA1: a falling edge sets its flag, as a click in the window does.
    assert!(via.drive_pin(16, false));
    assert!(!via.control_input(ControlLine::Ca1));
    assert_eq!(via.registers().ifr, irq::CA1);
    assert!(!via.drive_pin(20, false), "IRQ is an output");
    assert!(!via.drive_pin(21, false));
    write(&mut via, reg::DDRA, 0x0F);
    write(&mut via, reg::PCR, 0xC0);
    assert_eq!(
        via.output_pins(),
        0x0F | 1 << 19 | 1 << 20,
        "PA0-PA3 and CB2 (manual output)"
    );
}
