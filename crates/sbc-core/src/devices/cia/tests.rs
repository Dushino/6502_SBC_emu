//! Register-level tests of the 6526 CIA.

use super::*;

/// A clock where a tenth of a second is 100 cycles.
const CLOCK_HZ: u64 = 1000;

fn write(cia: &mut Cia, register: u16, value: u8) {
    Device::write(cia, register, value);
}

fn read(cia: &mut Cia, register: u16) -> u8 {
    Device::read(cia, register)
}

/// Loads a timer's latch (low, then high byte).
fn latch(cia: &mut Cia, low_register: u16, value: u16) {
    write(cia, low_register, value as u8);
    write(cia, low_register + 1, (value >> 8) as u8);
}

/// Ticks until `flag` is set in the ICR; returns the cycles taken.
fn cycles_until(cia: &mut Cia, flag: u8, limit: u32) -> u32 {
    for cycle in 1..=limit {
        cia.tick(1);
        if cia.registers().icr & flag != 0 {
            return cycle;
        }
    }
    panic!("no flag {flag:#04X} within {limit} cycles");
}

#[test]
fn power_on_state() {
    let mut cia = Cia::new(CLOCK_HZ);
    let registers = cia.registers();
    assert_eq!((registers.ta_latch, registers.tb_latch), (0xFFFF, 0xFFFF));
    assert_eq!(
        (registers.cra, registers.crb, registers.icr, registers.mask),
        (0, 0, 0, 0)
    );
    assert_eq!(registers.tod, [0x00, 0x00, 0x00, 0x01], "1:00:00.0 AM");
    assert_eq!(read(&mut cia, reg::PRA), 0xFF, "inputs read as 1");
    assert_eq!(
        cia.line(CiaLine::Pc),
        LineState {
            output: true,
            high: true
        }
    );
    assert_eq!(
        cia.line(CiaLine::Flag),
        LineState {
            output: false,
            high: true
        }
    );
    assert!(!cia.irq());
}

#[test]
fn ports_mix_outputs_and_inputs() {
    let mut cia = Cia::new(CLOCK_HZ);
    write(&mut cia, reg::DDRA, 0xF0);
    write(&mut cia, reg::PRA, 0xA5);
    cia.set_port_a_input(0x0C);
    assert_eq!(read(&mut cia, reg::PRA), 0xAC);
    assert_eq!(cia.port_a_outputs(), 0xF0);
}

#[test]
fn continuous_timer_a_period_is_n_plus_1() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 99);
    write(&mut cia, reg::CRA, ctrl::START);
    assert_eq!(cycles_until(&mut cia, icr::TA, 1000), 100);
    assert_eq!(read(&mut cia, reg::ICR), icr::TA, "not enabled: no bit 7");
    assert_eq!(read(&mut cia, reg::ICR), 0, "reading clears the flags");
    assert_eq!(cycles_until(&mut cia, icr::TA, 1000), 100, "reloaded");
}

#[test]
fn one_shot_timer_stops_after_the_underflow() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TB_LO, 10);
    write(&mut cia, reg::CRB, ctrl::START | ctrl::ONE_SHOT);
    assert_eq!(cycles_until(&mut cia, icr::TB, 100), 11);
    assert_eq!(read(&mut cia, reg::CRB) & ctrl::START, 0, "stopped");
    assert_eq!(cia.registers().tb_counter, 10, "reloaded");
    read(&mut cia, reg::ICR);
    cia.tick(100);
    assert_eq!(cia.registers().icr, 0);
}

#[test]
fn the_latch_and_the_counter() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 0x1234);
    assert_eq!(
        cia.registers().ta_counter,
        0x1234,
        "high byte of a stopped timer loads"
    );
    write(&mut cia, reg::CRA, ctrl::START);
    cia.tick(4);
    latch(&mut cia, reg::TA_LO, 0x0100);
    assert_eq!(
        cia.registers().ta_counter,
        0x1230,
        "a running timer is not reloaded"
    );
    write(&mut cia, reg::CRA, ctrl::START | ctrl::LOAD);
    assert_eq!(cia.registers().ta_counter, 0x0100, "force load");
    assert_eq!(read(&mut cia, reg::CRA), ctrl::START, "LOAD reads as 0");
    assert_eq!(read(&mut cia, reg::TA_HI), 0x01);
}

#[test]
fn icr_mask_and_irq() {
    let mut cia = Cia::new(CLOCK_HZ);
    write(&mut cia, reg::ICR, icr::IR | icr::TA | icr::FLAG);
    assert_eq!(cia.registers().mask, icr::TA | icr::FLAG);
    write(&mut cia, reg::ICR, icr::TA);
    assert_eq!(cia.registers().mask, icr::FLAG, "bit 7 clear: clears");
    cia.set_line_input(CiaLine::Flag, false);
    assert!(cia.irq());
    assert_eq!(read(&mut cia, reg::ICR), icr::IR | icr::FLAG);
    assert!(!cia.irq());
    cia.set_line_input(CiaLine::Flag, true);
    assert_eq!(cia.registers().icr, 0, "the rising edge does nothing");
}

#[test]
fn timer_outputs_on_pb6_and_pb7() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 3);
    write(&mut cia, reg::CRA, ctrl::START | ctrl::PBON | ctrl::TOGGLE);
    assert_eq!(cia.port_b_outputs(), 0x40);
    assert_eq!(cia.port_b_pins() & 0x40, 0x40, "high when started");
    cia.tick(4);
    assert_eq!(cia.port_b_pins() & 0x40, 0, "toggled at the underflow");
    cia.tick(4);
    assert_eq!(cia.port_b_pins() & 0x40, 0x40);

    latch(&mut cia, reg::TB_LO, 2);
    write(&mut cia, reg::CRB, ctrl::START | ctrl::PBON);
    assert_eq!(cia.port_b_pins() & 0x80, 0, "pulse mode: low");
    cia.tick(3);
    assert_eq!(cia.port_b_pins() & 0x80, 0x80, "a pulse at the underflow");
    cia.tick(1);
    assert_eq!(cia.port_b_pins() & 0x80, 0, "for one cycle");
}

#[test]
fn timer_b_counts_timer_a_underflows() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 9); // underflow every 10 cycles
    latch(&mut cia, reg::TB_LO, 4); // 5 underflows of timer A
    write(&mut cia, reg::CRB, ctrl::START | 0x40);
    assert_eq!(cia.timer_b_input(), TimerBInput::TimerA);
    write(&mut cia, reg::CRA, ctrl::START);
    assert_eq!(cycles_until(&mut cia, icr::TB, 1000), 50);
}

#[test]
fn timers_count_cnt_edges() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 2);
    write(&mut cia, reg::CRA, ctrl::START | ctrl::CRA_CNT);
    cia.tick(100);
    assert_eq!(cia.registers().ta_counter, 2, "the clock is not counted");
    for _ in 0..3 {
        cia.set_line_input(CiaLine::Cnt, false);
        cia.set_line_input(CiaLine::Cnt, true);
    }
    assert_eq!(
        cia.registers().icr & icr::TA,
        icr::TA,
        "after 3 rising edges"
    );
}

#[test]
fn the_time_of_day_counts_tenths_in_bcd() {
    let mut cia = Cia::new(CLOCK_HZ);
    // 11:59:59.8 AM
    write(&mut cia, reg::TOD_HR, 0x11);
    write(&mut cia, reg::TOD_MIN, 0x59);
    write(&mut cia, reg::TOD_SEC, 0x59);
    cia.tick(500);
    assert_eq!(cia.registers().tod[1], 0x59, "stopped by writing the hours");
    write(&mut cia, reg::TOD_10THS, 0x08);
    cia.tick(100);
    assert_eq!(cia.registers().tod, [0x09, 0x59, 0x59, 0x11]);
    cia.tick(100);
    assert_eq!(
        cia.registers().tod,
        [0x00, 0x00, 0x00, 0x92],
        "12:00:00.0 PM"
    );
    for _ in 0..(10 * 60 * 60) {
        cia.tick(100);
    }
    assert_eq!(cia.registers().tod[3], 0x81, "1 PM an hour later");
}

#[test]
fn reading_the_hours_latches_the_time() {
    let mut cia = Cia::new(CLOCK_HZ);
    assert_eq!(read(&mut cia, reg::TOD_HR), 0x01);
    cia.tick(300);
    assert_eq!(read(&mut cia, reg::TOD_10THS), 0x00, "latched");
    assert_eq!(read(&mut cia, reg::TOD_10THS), 0x03, "free again");
}

#[test]
fn the_alarm_sets_its_flag() {
    let mut cia = Cia::new(CLOCK_HZ);
    write(&mut cia, reg::CRB, ctrl::CRB_ALARM);
    write(&mut cia, reg::TOD_HR, 0x01);
    write(&mut cia, reg::TOD_MIN, 0x00);
    write(&mut cia, reg::TOD_SEC, 0x01);
    write(&mut cia, reg::TOD_10THS, 0x02);
    assert_eq!(cia.registers().alarm, [0x02, 0x01, 0x00, 0x01]);
    assert_eq!(
        cia.registers().tod,
        [0x00, 0x00, 0x00, 0x01],
        "the time is untouched"
    );
    assert_eq!(cycles_until(&mut cia, icr::ALARM, 10_000), 1200);
}

#[test]
fn the_serial_port_shifts_out_at_half_the_timer_a_rate() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 1); // underflow every 2 cycles
    write(&mut cia, reg::CRA, ctrl::START | ctrl::CRA_SP_OUT);
    assert!(cia.line(CiaLine::Cnt).output && cia.line(CiaLine::Sp).output);
    write(&mut cia, reg::SDR, 0b1010_0011);
    let mut bits = Vec::new();
    for _ in 0..8 {
        cia.tick(2);
        assert!(!cia.line(CiaLine::Cnt).high);
        bits.push(u8::from(cia.line(CiaLine::Sp).high));
        cia.tick(2);
        assert!(cia.line(CiaLine::Cnt).high);
    }
    assert_eq!(bits, [1, 0, 1, 0, 0, 0, 1, 1], "MSB first");
    assert_eq!(
        cia.registers().icr,
        icr::SP | icr::TA,
        "timer A sets its flag too"
    );
    assert_eq!(cia.serial_bits(), 0);
}

#[test]
fn the_serial_port_shifts_in_on_cnt() {
    let mut cia = Cia::new(CLOCK_HZ);
    assert!(!cia.line(CiaLine::Cnt).output);
    for bit in [0, 1, 1, 0, 1, 0, 0, 1] {
        cia.set_line_input(CiaLine::Sp, bit == 1);
        cia.set_line_input(CiaLine::Cnt, false);
        cia.set_line_input(CiaLine::Cnt, true);
    }
    assert_eq!(cia.registers().sdr, 0b0110_1001);
    assert_eq!(cia.registers().icr, icr::SP);
}

#[test]
fn pc_pulses_after_a_port_b_access() {
    let mut cia = Cia::new(CLOCK_HZ);
    read(&mut cia, reg::PRB);
    assert!(!cia.line(CiaLine::Pc).high);
    cia.tick(1);
    assert!(cia.line(CiaLine::Pc).high);
    write(&mut cia, reg::PRB, 0);
    assert!(!cia.line(CiaLine::Pc).high);
    read(&mut cia, reg::PRA);
    cia.tick(1);
    assert!(cia.line(CiaLine::Pc).high, "port A does not pulse");
}

#[test]
fn reset_stops_the_timers_and_keeps_the_outside() {
    let mut cia = Cia::new(CLOCK_HZ);
    latch(&mut cia, reg::TA_LO, 5);
    write(&mut cia, reg::CRA, ctrl::START);
    write(&mut cia, reg::ICR, icr::IR | icr::TA);
    cia.set_port_b_input(0x0F);
    cia.set_line_input(CiaLine::Flag, false);
    cia.reset();
    let registers = cia.registers();
    assert_eq!((registers.cra, registers.mask, registers.icr), (0, 0, 0));
    assert_eq!(registers.ta_latch, 0xFFFF);
    assert_eq!(cia.port_b_input(), 0x0F);
    assert!(!cia.line_input(CiaLine::Flag));
}

#[test]
fn peek_has_no_side_effects() {
    let mut cia = Cia::new(CLOCK_HZ);
    cia.set_line_input(CiaLine::Flag, false);
    assert_eq!(cia.peek(reg::ICR), icr::FLAG);
    cia.peek(reg::PRB);
    cia.peek(reg::TOD_HR);
    assert_eq!(cia.registers().icr, icr::FLAG);
    assert!(cia.line(CiaLine::Pc).high);
}

#[test]
fn pin_levels_follow_the_ports_lines_and_irq() {
    let mut cia = Cia::new(CLOCK_HZ);
    let pin = |cia: &Cia, name: &str| {
        let index = PIN_NAMES.iter().position(|pin| *pin == name).unwrap();
        cia.pin_levels() & 1 << index != 0
    };
    assert_eq!(cia.pin_names().len(), 21);
    cia.set_port_b_input(0xFE);
    assert!(!pin(&cia, "PB0") && pin(&cia, "PB1"));
    assert!(pin(&cia, "IRQ"));
    write(&mut cia, reg::ICR, icr::IR | icr::FLAG);
    cia.set_line_input(CiaLine::Flag, false);
    assert!(!pin(&cia, "FLAG"));
    assert!(cia.irq());
    assert!(!pin(&cia, "IRQ"), "active low");
}

#[test]
fn pins_are_driven_from_outside_by_their_number() {
    let mut cia = Cia::new(CLOCK_HZ);
    assert_eq!(cia.input_pins(), 0xF_FFFF & !(1 << 18), "all but PC");
    assert_eq!(cia.output_pins(), 1 << 18 | 1 << 20, "PC and IRQ");
    assert!(cia.drive_pin(8, false));
    assert_eq!(cia.port_b_input(), 0xFE);
    write(&mut cia, reg::ICR, icr::IR | icr::FLAG);
    assert!(cia.drive_pin(19, false), "FLAG");
    assert!(cia.irq(), "a falling edge on FLAG");
    assert!(!cia.drive_pin(18, false), "PC is an output");
    assert!(cia.drive_pin(16, false) && !cia.line_input(CiaLine::Cnt));
}
