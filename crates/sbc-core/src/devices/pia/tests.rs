//! Register-level tests of the 6520 PIA.

use super::*;

fn write(pia: &mut Pia, register: u16, value: u8) {
    Device::write(pia, register, value);
}

fn read(pia: &mut Pia, register: u16) -> u8 {
    Device::read(pia, register)
}

fn level(pia: &Pia, line: ControlLine) -> bool {
    pia.control_line(line).high
}

/// Selects the peripheral registers of both ports, with `cra` and `crb`
/// for the rest of the control registers.
fn select_ports(pia: &mut Pia, cra: u8, crb: u8) {
    write(pia, reg::CRA, cra | cr::PORT);
    write(pia, reg::CRB, crb | cr::PORT);
}

#[test]
fn power_on_state() {
    let mut pia = Pia::new();
    assert_eq!(
        pia.registers(),
        PiaRegisters {
            ora: 0,
            ddra: 0,
            cra: 0,
            orb: 0,
            ddrb: 0,
            crb: 0
        }
    );
    assert!(pia.ddr_selected('A') && pia.ddr_selected('B'));
    assert_eq!(read(&mut pia, reg::PORT_A), 0x00, "DDRA");
    write(&mut pia, reg::CRA, cr::PORT);
    assert_eq!(read(&mut pia, reg::PORT_A), 0xFF, "inputs read as 1");
    for line in ControlLine::ALL {
        assert_eq!(
            pia.control_line(line),
            LineState {
                output: false,
                high: true
            }
        );
    }
    assert!(!pia.irq());
}

#[test]
fn control_register_bit_2_selects_the_ddr_or_the_port() {
    let mut pia = Pia::new();
    write(&mut pia, reg::PORT_B, 0x0F);
    assert_eq!(pia.registers().ddrb, 0x0F, "DDRB first");
    write(&mut pia, reg::CRB, cr::PORT);
    write(&mut pia, reg::PORT_B, 0xA5);
    assert_eq!(pia.registers().orb, 0xA5);
    assert_eq!(pia.registers().ddrb, 0x0F);
    pia.set_port_b_input(0x30);
    assert_eq!(
        read(&mut pia, reg::PORT_B),
        0x35,
        "outputs ORB, inputs outside"
    );
    assert_eq!(pia.port_b_pins(), 0x35);
    assert_eq!(pia.port_b_outputs(), 0x0F);
    write(&mut pia, reg::CRB, 0);
    assert_eq!(read(&mut pia, reg::PORT_B), 0x0F, "DDRB again");
}

#[test]
fn the_flags_cannot_be_written() {
    let mut pia = Pia::new();
    write(&mut pia, reg::CRA, 0xFF);
    assert_eq!(pia.registers().cra, 0x3F);
}

#[test]
fn ca1_sets_irq1_and_requests_an_interrupt_when_enabled() {
    let mut pia = Pia::new();
    select_ports(&mut pia, 0, 0);
    pia.set_control_input(ControlLine::Ca1, false);
    assert_eq!(
        pia.registers().cra,
        cr::IRQ1 | cr::PORT,
        "falling edge by default"
    );
    assert!(!pia.irq(), "not enabled");
    write(&mut pia, reg::CRA, cr::PORT | cr::C1_ENABLE);
    assert!(
        pia.irq() && pia.irq_a() && !pia.irq_b(),
        "a flag set before counts"
    );
    write(&mut pia, reg::PORT_A, 0);
    assert!(pia.irq(), "writing the port does not clear the flag");
    read(&mut pia, reg::PORT_A);
    assert!(!pia.irq());
    assert_eq!(pia.registers().cra & 0xC0, 0);

    write(&mut pia, reg::CRA, cr::PORT | cr::C1_EDGE);
    pia.set_control_input(ControlLine::Ca1, true);
    assert_eq!(
        pia.registers().cra & cr::IRQ1,
        cr::IRQ1,
        "rising edge with bit 1"
    );
}

#[test]
fn reading_the_ddr_does_not_clear_the_flags() {
    let mut pia = Pia::new();
    pia.set_control_input(ControlLine::Cb1, false);
    read(&mut pia, reg::PORT_B);
    assert_eq!(pia.registers().crb, cr::IRQ1, "DDRB was read");
}

#[test]
fn c2_as_input_sets_irq2() {
    let mut pia = Pia::new();
    select_ports(&mut pia, 0, cr::C2_EDGE_OR_MANUAL | cr::C2_ENABLE_OR_LEVEL);
    pia.set_control_input(ControlLine::Cb2, false);
    assert_eq!(pia.registers().crb & 0xC0, 0, "the rising edge is active");
    pia.set_control_input(ControlLine::Cb2, true);
    assert_eq!(pia.registers().crb & 0xC0, cr::IRQ2);
    assert!(pia.irq_b());
    read(&mut pia, reg::PORT_B);
    assert!(!pia.irq());
    pia.set_control_input(ControlLine::Ca2, false);
    assert_eq!(pia.registers().cra & 0xC0, cr::IRQ2, "CA2 falling edge");
    assert!(!pia.irq(), "CA2 interrupt not enabled");
}

#[test]
fn ca2_read_strobe_restored_by_ca1() {
    let mut pia = Pia::new();
    select_ports(&mut pia, cr::C2_OUTPUT, 0);
    assert_eq!(pia.c2_mode('A'), C2Mode::Strobe { pulse: false });
    assert_eq!(
        pia.control_line(ControlLine::Ca2),
        LineState {
            output: true,
            high: true
        }
    );
    write(&mut pia, reg::PORT_A, 0x12);
    assert!(
        level(&pia, ControlLine::Ca2),
        "writing port A does not strobe"
    );
    read(&mut pia, reg::PORT_A);
    assert!(!level(&pia, ControlLine::Ca2), "low after reading");
    pia.tick(5);
    assert!(!level(&pia, ControlLine::Ca2));
    pia.set_control_input(ControlLine::Ca1, false);
    assert!(level(&pia, ControlLine::Ca2), "high at the active CA1 edge");
}

#[test]
fn ca2_read_strobe_as_a_pulse() {
    let mut pia = Pia::new();
    select_ports(&mut pia, cr::C2_OUTPUT | cr::C2_ENABLE_OR_LEVEL, 0);
    read(&mut pia, reg::PORT_A);
    assert!(!level(&pia, ControlLine::Ca2));
    pia.tick(1);
    assert!(level(&pia, ControlLine::Ca2), "one cycle");
}

#[test]
fn cb2_write_strobe() {
    let mut pia = Pia::new();
    select_ports(&mut pia, 0, cr::C2_OUTPUT);
    read(&mut pia, reg::PORT_B);
    assert!(
        level(&pia, ControlLine::Cb2),
        "reading port B does not strobe"
    );
    write(&mut pia, reg::PORT_B, 0x55);
    assert!(!level(&pia, ControlLine::Cb2));
    pia.set_control_input(ControlLine::Cb1, false);
    assert!(level(&pia, ControlLine::Cb2), "data taken on CB1");

    write(
        &mut pia,
        reg::CRB,
        cr::PORT | cr::C2_OUTPUT | cr::C2_ENABLE_OR_LEVEL,
    );
    write(&mut pia, reg::PORT_B, 0x56);
    assert!(!level(&pia, ControlLine::Cb2));
    pia.tick(1);
    assert!(level(&pia, ControlLine::Cb2));
}

#[test]
fn c2_manual_output_and_its_flag() {
    let mut pia = Pia::new();
    pia.set_control_input(ControlLine::Ca2, false);
    assert_eq!(pia.registers().cra, cr::IRQ2);
    write(&mut pia, reg::CRA, cr::C2_OUTPUT | cr::C2_EDGE_OR_MANUAL);
    assert_eq!(
        pia.registers().cra & 0xC0,
        0,
        "IRQ2 is 0 while C2 is an output"
    );
    assert_eq!(
        pia.control_line(ControlLine::Ca2),
        LineState {
            output: true,
            high: false
        }
    );
    write(
        &mut pia,
        reg::CRA,
        cr::C2_OUTPUT | cr::C2_EDGE_OR_MANUAL | cr::C2_ENABLE_OR_LEVEL,
    );
    assert_eq!(
        pia.control_line(ControlLine::Ca2),
        LineState {
            output: true,
            high: true
        }
    );
    pia.set_control_input(ControlLine::Ca2, true);
    pia.set_control_input(ControlLine::Ca2, false);
    assert_eq!(pia.registers().cra & 0xC0, 0, "an output takes no edges");
}

#[test]
fn irqa_and_irqb_both_reach_the_cpu() {
    let mut pia = Pia::new();
    select_ports(&mut pia, cr::C1_ENABLE, cr::C1_ENABLE);
    pia.set_control_input(ControlLine::Cb1, false);
    assert!(pia.irq() && pia.irq_b() && !pia.irq_a());
    pia.set_control_input(ControlLine::Ca1, false);
    read(&mut pia, reg::PORT_B);
    assert!(pia.irq() && pia.irq_a(), "IRQA still");
    read(&mut pia, reg::PORT_A);
    assert!(!pia.irq());
}

#[test]
fn reset_clears_the_registers_but_not_the_outside() {
    let mut pia = Pia::new();
    select_ports(&mut pia, cr::C2_OUTPUT | cr::C2_EDGE_OR_MANUAL, 0);
    write(&mut pia, reg::PORT_A, 0x33);
    pia.set_port_a_input(0x0F);
    pia.set_control_input(ControlLine::Cb1, false);
    pia.reset();
    assert_eq!(pia.registers().cra, 0);
    assert_eq!(pia.registers().crb, 0, "flags too");
    assert_eq!(pia.registers().ora, 0);
    assert!(!pia.control_line(ControlLine::Ca2).output);
    assert_eq!(pia.port_a_input(), 0x0F);
    assert!(!pia.control_input(ControlLine::Cb1));
}

#[test]
fn peek_has_no_side_effects() {
    let mut pia = Pia::new();
    select_ports(&mut pia, cr::C2_OUTPUT, 0);
    pia.set_control_input(ControlLine::Ca1, false);
    assert_eq!(pia.peek(reg::CRA) & cr::IRQ1, cr::IRQ1);
    pia.peek(reg::PORT_A);
    assert_eq!(pia.registers().cra & cr::IRQ1, cr::IRQ1);
    assert!(level(&pia, ControlLine::Ca2), "no strobe");
}

#[test]
fn pin_levels_follow_the_ports_lines_and_irqs() {
    let mut pia = Pia::new();
    let pin = |pia: &Pia, name: &str| {
        let index = PIN_NAMES.iter().position(|pin| *pin == name).unwrap();
        pia.pin_levels() & 1 << index != 0
    };
    assert_eq!(pia.pin_names().len(), 22);
    assert_eq!(pia.pin_levels(), (1 << 22) - 1, "all high at power on");
    pia.set_port_a_input(0xFE);
    assert!(!pin(&pia, "PA0") && pin(&pia, "PA1"));
    select_ports(&mut pia, cr::C1_ENABLE, cr::C1_ENABLE);
    pia.set_control_input(ControlLine::Cb1, false);
    assert!(!pin(&pia, "CB1"));
    assert!(!pin(&pia, "IRQB"), "active low");
    assert!(pin(&pia, "IRQA"));
}

#[test]
fn pins_are_driven_from_outside_by_their_number() {
    let mut pia = Pia::new();
    assert_eq!(pia.input_pins(), 0xF_FFFF);
    assert_eq!(pia.output_pins(), 0b11 << 20, "IRQA and IRQB");
    assert!(pia.drive_pin(0, false));
    assert_eq!(pia.port_a_input(), 0xFE);
    assert!(pia.drive_pin(9, false));
    assert_eq!(pia.port_b_input(), 0xFD);
    assert!(pia.drive_pin(18, false));
    assert!(!pia.control_input(ControlLine::Cb1));
    assert!(!pia.drive_pin(20, true), "IRQA is an output");
}
