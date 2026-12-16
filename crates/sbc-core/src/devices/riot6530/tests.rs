//! Tests of the 6530 registers, after the MCS6500 Hardware Manual and the
//! KIM-1 User Manual.

use super::*;

fn chip() -> Riot6530 {
    Riot6530::new("K003", 0, Some(InterruptLine::Irq))
}

/// The timer written with `count` through register `register`.
fn started(register: u16, count: u8) -> Riot6530 {
    let mut riot = chip();
    riot.write(register, count);
    riot
}

#[test]
fn ports_with_their_data_direction() {
    let mut riot = chip();
    assert_eq!(riot.name(), "6530 RRIOT K003");
    assert_eq!(riot.read(reg::PA), 0xFF, "inputs, pulled up");
    riot.write(reg::PADD, 0x0F);
    riot.write(reg::PA, 0x05);
    riot.set_port_a_input(0x30);
    assert_eq!(riot.read(reg::PA), 0x35, "outputs and inputs");
    assert_eq!(riot.read(reg::PADD), 0x0F);
    // A3 is not decoded for the ports, A4 and A5 not at all.
    assert_eq!(riot.read(8 + reg::PA), 0x35);
    riot.write(reg::PBDD, 0xFF);
    riot.write(reg::PB, 0x5A);
    assert_eq!(riot.read(reg::PB), 0x5A);
    assert_eq!(riot.pin_levels(), 0x5A35);
    assert_eq!(riot.output_pins(), 0xFF0F);
    assert!(riot.drive_pin(4, false));
    assert_eq!(riot.port_a_pins(), 0x25);
    // RES: all pins inputs, the levels from outside stay.
    riot.reset();
    assert_eq!(riot.registers().padd, 0);
    assert_eq!(riot.read(reg::PA), 0x20, "what was driven from outside");
}

#[test]
fn the_interrupt_comes_n_times_the_divider_plus_one_cycles_after_the_write() {
    // The example of the hardware manual: 52 at divide by 8 gives 417T.
    let mut riot = started(reg::TIMER + 1, 52);
    riot.tick(1);
    assert_eq!(riot.timer().count, 51, "one cycle after the write");
    riot.tick(415);
    assert_eq!(riot.timer().count, 0);
    assert!(!riot.timer().flag);
    riot.tick(1);
    let timer = riot.timer();
    assert!(timer.flag && timer.timed_out);
    assert_eq!(timer.count, 0xFF);
    // Then it goes on at one cycle.
    riot.tick(2);
    assert_eq!(riot.timer().count, 0xFD);
    // Reading the flag does not clear it; bit 7 only.
    assert_eq!(riot.read(reg::TIMER + reg::FLAG), 0x80);
    assert_eq!(riot.read(reg::TIMER + 2 + reg::FLAG), 0x80);
    assert!(riot.timer().flag);
}

#[test]
fn reading_the_count_clears_the_flag_and_restores_the_divider() {
    let mut riot = started(reg::TIMER + 2, 1); // divide by 64
    riot.tick(1 + 64);
    assert!(riot.timer().flag);
    riot.tick(10);
    assert_eq!(riot.read(reg::TIMER), 0xF5);
    let timer = riot.timer();
    assert!(!timer.flag && !timer.timed_out);
    assert_eq!(timer.divider, 64);
    riot.tick(63);
    assert_eq!(riot.timer().count, 0xF5);
    riot.tick(1);
    assert_eq!(riot.timer().count, 0xF4, "at the divider again");
    // A write clears the flag too.
    let mut riot = started(reg::TIMER, 0);
    riot.tick(1);
    assert!(riot.timer().flag);
    riot.write(reg::TIMER + 3, 9);
    assert!(!riot.timer().flag);
    assert_eq!(riot.timer().divider, 1024);
}

#[test]
fn pb7_is_the_interrupt_output() {
    // Interrupt enabled by A3: PB7 low when the flag is set.
    let mut riot = started(reg::TIMER + reg::ENABLE, 2);
    assert!(riot.timer().enabled);
    riot.tick(2);
    assert!(!riot.irq());
    riot.tick(1);
    assert!(riot.irq());
    assert_eq!(riot.read(reg::PB) & 0x80, 0, "PB7 reads low");
    assert_eq!(riot.output_pins() & 0x8000, 0x8000, "pulled low");
    // Reading the count with A3 = 0 disables it and clears the flag.
    riot.read(reg::TIMER);
    assert!(!riot.irq() && !riot.timer().enabled);
    assert_eq!(riot.read(reg::PB) & 0x80, 0x80);
    // With A3 = 1 it is enabled again.
    riot.read(reg::TIMER + reg::ENABLE);
    assert!(riot.timer().enabled);

    // Not enabled: the flag is set, PB7 stays high.
    let mut riot = started(reg::TIMER, 0);
    riot.tick(1);
    assert!(riot.timer().flag && !riot.irq());

    // Wired to NMI.
    let mut riot = Riot6530::new("K003", 0, Some(InterruptLine::Nmi));
    riot.write(reg::TIMER + reg::ENABLE, 0);
    riot.tick(1);
    assert!(riot.nmi() && !riot.irq());

    // Not wired: the pin goes low, but no interrupt.
    let mut riot = Riot6530::new("K003", 0, None);
    riot.write(reg::TIMER + reg::ENABLE, 0);
    riot.tick(1);
    assert!(!riot.nmi() && !riot.irq());
    assert_eq!(riot.port_b_pins() & 0x80, 0);

    // PB7 is the wire: an output low pulls the interrupt input too.
    let mut riot = chip();
    riot.write(reg::PBDD, 0x80);
    assert!(riot.irq());
}

#[test]
fn chip_selects_are_not_pins_of_the_port() {
    let mut riot = Riot6530::new("K002", 0x40, None);
    assert_eq!(riot.chip_selects(), 0x40);
    assert_eq!(riot.input_pins(), 0xBFFF);
    assert!(!riot.drive_pin(14, false));
    riot.set_port_b_input(0x00);
    riot.write(reg::PBDD, 0xFF);
    riot.write(reg::PB, 0x00);
    assert_eq!(riot.read(reg::PB), 0x40, "reads high");
    assert_eq!(riot.port_b_outputs(), 0xBF);
    assert_eq!(riot.port_b_input() & 0x40, 0x40, "not driven from outside");
}

#[test]
fn power_on_and_reset() {
    let mut riot = chip();
    let timer = riot.timer();
    assert_eq!((timer.count, timer.divider), (0xFF, 1024));
    assert!(!timer.flag && !timer.enabled);
    riot.write(reg::TIMER + 1 + reg::ENABLE, 3);
    riot.tick(100);
    riot.reset();
    let timer = riot.timer();
    assert!(!timer.enabled, "RES disables the interrupt");
    assert_eq!(timer.divider, 8, "the timer runs on");
}

mod in_a_machine {
    use super::*;
    use crate::bus::BusBuilder;
    use crate::cpu::CpuKind;
    use crate::formats::Segment;
    use crate::machine::Machine;
    use crate::test_support::range;

    /// A machine with the I/O part of a 6530 at `$1700` wired to `line`:
    /// the program at `$0200` starts the timer with interrupt and waits,
    /// the handler at `$0300` counts in `$10` and reads the count (which
    /// clears the flag and disables the interrupt).
    fn machine(line: InterruptLine) -> Machine {
        let mut builder = BusBuilder::new();
        builder.add_ram(range(0x0000, 0x16FF));
        builder.add_device(
            range(0x1700, 0x173F),
            Box::new(Riot6530::new("K003", 0, Some(line))),
        );
        builder.add_ram(range(0x1740, 0xFFFF));
        let mut bus = builder.build().unwrap();
        let program = vec![
            0x58, // CLI
            0xA9, 0x05, // LDA #5
            0x8D, 0x0C, 0x17, // STA $170C: divide by 1, interrupt enabled
            0x80, 0xFE, // BRA *
        ];
        let handler = vec![0xE6, 0x10, 0xAD, 0x04, 0x17, 0x40]; // INC $10; LDA $1704; RTI
        bus.load(
            &[
                Segment {
                    start: 0x0200,
                    data: program,
                },
                Segment {
                    start: 0x0300,
                    data: handler,
                },
                Segment {
                    start: 0xFFFA,
                    data: vec![0x00, 0x03, 0x00, 0x02, 0x00, 0x03],
                },
            ],
            None,
        )
        .unwrap();
        Machine::new(CpuKind::Wdc65c02, bus)
    }

    #[test]
    fn the_timer_interrupts_the_cpu_through_pb7() {
        for line in [InterruptLine::Irq, InterruptLine::Nmi] {
            let mut machine = machine(line);
            for _ in 0..40 {
                machine.step();
            }
            assert_eq!(machine.bus().peek(0x0010), 1, "{line:?}: once");
        }
    }

    #[test]
    fn the_nmi_button_does_nothing_while_the_chip_holds_nmi() {
        let mut machine = machine(InterruptLine::Nmi);
        // Without CLI and without the handler reading the count, the
        // flag stays: write the timer and wait for the NMI.
        machine.bus_mut().write(0x0304, 0x10); // LDA $1004: not the timer
        for _ in 0..40 {
            machine.step();
        }
        assert_eq!(machine.bus().peek(0x0010), 1, "one edge");
        machine.trigger_nmi();
        for _ in 0..10 {
            machine.step();
        }
        assert_eq!(machine.bus().peek(0x0010), 1, "the input is held low");
    }
}
