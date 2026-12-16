//! Register-level tests of the W65C51N ACIA.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;

/// The reference machine's clock.
const CLOCK: u64 = 6_125_000;
/// One frame of 19200 baud 8N1 at 6.125 MHz.
const FRAME: u32 = 3191;

/// What the fake link saw and what it will deliver.
#[derive(Default)]
struct LinkState {
    sent: Vec<u8>,
    incoming: VecDeque<u8>,
    settings: Vec<LineSettings>,
    /// Answer of `configure`.
    refuse: Option<String>,
    /// Answer of the next `take_error`.
    error: Option<String>,
}

struct FakeLink(Rc<RefCell<LinkState>>);

impl SerialLink for FakeLink {
    fn send(&mut self, byte: u8) {
        self.0.borrow_mut().sent.push(byte);
    }

    fn receive(&mut self) -> Option<u8> {
        self.0.borrow_mut().incoming.pop_front()
    }

    fn configure(&mut self, settings: LineSettings) -> Option<String> {
        let mut state = self.0.borrow_mut();
        state.settings.push(settings);
        state.refuse.clone()
    }

    fn take_error(&mut self) -> Option<String> {
        self.0.borrow_mut().error.take()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn acia() -> (Acia, Rc<RefCell<LinkState>>) {
    let state = Rc::new(RefCell::new(LinkState::default()));
    let acia = Acia::new(CLOCK, Box::new(FakeLink(Rc::clone(&state))));
    (acia, state)
}

/// The initialisation of the reference BIOS's `RESET_HANDLER`.
fn bios_init(acia: &mut Acia) {
    acia.write(reg::STATUS, 0x00); // programmed reset
    acia.write(reg::CONTROL, 0x1F); // 1 stop bit, 8 data bits, 19200 baud
    acia.write(reg::COMMAND, 0x09); // no parity, no echo, RX IRQ on, DTR
    acia.read(reg::DATA);
}

// ---------------------------------------------------------------------------
// Registers and settings

#[test]
fn power_on_status_shows_only_tdre() {
    let (mut acia, _) = acia();
    assert_eq!(acia.read(reg::STATUS), status::TDRE);
    assert!(!acia.irq());
    assert_eq!(acia.name(), "6551 ACIA");
    assert_eq!(acia.register_count(), 4);
}

#[test]
fn bios_initialisation_configures_the_link() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    let settings = acia.settings();
    assert_eq!(settings.to_string(), "19200 baud, 8N1");
    assert_eq!(acia.frame_cycles(), u64::from(FRAME));
    assert_eq!(link.borrow().settings.last(), Some(&settings));
    assert_eq!(acia.read(reg::CONTROL), 0x1F);
    assert_eq!(acia.read(reg::COMMAND), 0x09);
}

#[test]
fn frame_formats_follow_the_registers() {
    let (mut acia, _) = acia();
    let format = |acia: &mut Acia, command: u8, control: u8| {
        acia.write(reg::COMMAND, command);
        acia.write(reg::CONTROL, control);
        acia.settings().to_string()
    };
    assert_eq!(format(&mut acia, 0x00, 0x1E), "9600 baud, 8N1");
    assert_eq!(format(&mut acia, 0x00, 0xA8), "1200 baud, 7N2");
    assert_eq!(format(&mut acia, 0x00, 0xE6), "300 baud, 5N1.5");
    assert_eq!(format(&mut acia, 0x00, 0x86), "300 baud, 8N2");
    assert_eq!(
        format(&mut acia, 0x00, 0x00),
        "115200 baud, 8N1",
        "`0000`: the crystal / 16"
    );
    // The W65C51N has no parity: the command register does not matter.
    assert_eq!(
        format(&mut acia, 0x60, 0xA8),
        "1200 baud, 7N2",
        "even parity asked"
    );
    assert_eq!(
        format(&mut acia, 0xA0, 0x86),
        "300 baud, 8N2",
        "mark parity asked"
    );
    acia.take_warnings();
}

#[test]
fn commands_the_w65c51n_does_not_allow_are_warnings() {
    let (mut acia, link) = acia();
    let warnings = |acia: &mut Acia, command: u8| -> Vec<String> {
        acia.write(reg::COMMAND, command);
        acia.take_warnings()
            .into_iter()
            .map(|warning| {
                assert_eq!(warning.kind, DeviceWarningKind::AciaCommandNotAllowed);
                warning.message
            })
            .collect()
    };
    // As the BIOS sets it: transmitter on (RTS low), receiver interrupt, DTR.
    assert!(warnings(&mut acia, 0x09).is_empty());
    assert!(warnings(&mut acia, 0x0B).is_empty());
    assert!(
        warnings(&mut acia, 0x11).is_empty(),
        "echo with bits 2-3 = 00"
    );
    assert_eq!(
        warnings(&mut acia, 0x05),
        [
            "transmitter interrupt enabled (command $05: bits 2-3 = 01); the W65C51N must not use it (data sheet: \"Do not use\"); no interrupt is emulated"
        ]
    );
    assert_eq!(
        warnings(&mut acia, 0x19),
        [
            "receiver echo mode with bits 2-3 = 10 (command $19); the W65C51N needs bits 2-3 = 00 in echo mode"
        ]
    );
    assert_eq!(
        warnings(&mut acia, 0x65),
        [
            "transmitter interrupt enabled (command $65: bits 2-3 = 01); the W65C51N must not use it (data sheet: \"Do not use\"); no interrupt is emulated",
            "parity enabled (command $65: bit 5 = 1); the W65C51N has no parity: the frames are sent and received without it"
        ]
    );
    // No interrupt of the transmitter: TDRE is 1, but IRQ stays inactive.
    acia.write(reg::DATA, 0x41);
    acia.tick(100_000);
    assert!(!acia.irq());
    assert_eq!(link.borrow().sent, [0x41], "bits 2-3 = 01 transmit");
}

#[test]
fn unsupported_rate_is_a_warning() {
    let (mut acia, link) = acia();
    link.borrow_mut().refuse = Some("7200 baud is not supported".to_string());
    acia.write(reg::CONTROL, 0x1D);
    assert_eq!(
        acia.take_warnings(),
        [DeviceWarning {
            kind: DeviceWarningKind::AciaUnsupportedSettings,
            message: "7200 baud is not supported".to_string()
        }]
    );
    acia.write(reg::CONTROL, 0x1D);
    assert!(
        acia.take_warnings().is_empty(),
        "only when the settings change"
    );
}

// ---------------------------------------------------------------------------
// Transmitter

#[test]
fn transmit_sends_the_byte_and_tdre_stays_set() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    acia.write(reg::DATA, b'A');
    assert_eq!(link.borrow().sent, b"A");
    assert!(acia.transmitting());
    assert_eq!(
        acia.read(reg::STATUS) & status::TDRE,
        status::TDRE,
        "W65C51N: TDRE always 1"
    );
    acia.tick(FRAME - 1);
    assert!(acia.transmitting());
    acia.tick(1);
    assert!(!acia.transmitting());
}

#[test]
fn writing_too_early_is_a_transmit_overrun() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    acia.write(reg::DATA, b'A');
    acia.tick(1000);
    acia.write(reg::DATA, b'B');
    let warnings = acia.take_warnings();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].kind, DeviceWarningKind::AciaTransmitOverrun);
    assert_eq!(
        warnings[0].message,
        "byte $42 written 2191 cycles before the previous byte was sent; \
         the real W65C51N corrupts it"
    );
    assert_eq!(link.borrow().sent, b"AB", "the byte is still sent");

    acia.tick(FRAME);
    acia.write(reg::DATA, b'C');
    assert!(acia.take_warnings().is_empty(), "in time");
}

#[test]
fn bios_delay_loop_is_long_enough() {
    // ACIA_WrByte waits with LDY #4 / LDX #128 / DEX-BNE / DEY-BNE:
    // (128 + 3 × 256) inner loops of 5 cycles (DEX 2 + BNE 3) plus the
    // outer loop, before writing the byte.
    let wait = (128 + 3 * 256) * 5 + 4 * 5;
    assert!(wait > FRAME, "{wait} cycles");
}

#[test]
fn transmitter_off_sends_nothing() {
    let (mut acia, link) = acia();
    acia.write(reg::COMMAND, 0x01); // DTR, transmitter control 00
    acia.write(reg::DATA, b'X');
    acia.write(reg::COMMAND, 0x0D); // 11: transmit break
    acia.write(reg::DATA, b'Y');
    assert!(link.borrow().sent.is_empty());
    acia.write(reg::COMMAND, 0x05); // 01
    acia.write(reg::DATA, b'Z');
    assert_eq!(link.borrow().sent, b"Z");
}

#[test]
fn seven_bit_frames_send_seven_bits() {
    let (mut acia, link) = acia();
    acia.write(reg::CONTROL, 0x3F); // 7 data bits
    acia.write(reg::COMMAND, 0x09);
    acia.write(reg::DATA, 0xC1);
    assert_eq!(link.borrow().sent, [0x41]);
}

// ---------------------------------------------------------------------------
// Receiver

#[test]
fn bytes_arrive_at_the_pace_of_the_baud_rate() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    link.borrow_mut().incoming.extend(b"AB");
    acia.tick(FRAME - 1);
    assert_eq!(acia.read(reg::STATUS) & status::RDRF, 0, "still receiving");
    acia.tick(1);
    assert!(acia.irq());
    let first_status = acia.read(reg::STATUS);
    assert_eq!(first_status, status::IRQ | status::TDRE | status::RDRF);
    assert!(!acia.irq(), "reading the status clears IRQ");
    assert_eq!(acia.read(reg::DATA), b'A');
    assert_eq!(acia.read(reg::STATUS) & status::RDRF, 0);

    acia.tick(FRAME);
    assert!(acia.irq());
    // As the BIOS IRQ handler: status first (clears IRQ), then data.
    assert_ne!(acia.read(reg::STATUS) & status::RDRF, 0);
    assert_eq!(acia.read(reg::DATA), b'B');
    acia.tick(10 * FRAME);
    assert_eq!(acia.read(reg::STATUS), status::TDRE, "nothing more");
}

#[test]
fn unread_byte_causes_overrun_and_the_new_byte_is_lost() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    link.borrow_mut().incoming.extend(b"12");
    acia.tick(2 * FRAME);
    let value = acia.read(reg::STATUS);
    assert_eq!(value & status::OVERRUN, status::OVERRUN);
    assert_eq!(acia.read(reg::DATA), b'1', "the first byte is kept");
    assert_eq!(
        acia.read(reg::STATUS) & status::OVERRUN,
        0,
        "cleared by reading data"
    );
}

#[test]
fn receiver_interrupt_can_be_disabled() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    acia.write(reg::COMMAND, 0x0B); // IRQ disabled
    link.borrow_mut().incoming.push_back(b'x');
    acia.tick(FRAME);
    assert!(!acia.irq());
    assert_eq!(acia.read(reg::STATUS) & status::RDRF, status::RDRF);
}

#[test]
fn without_dtr_nothing_is_received() {
    let (mut acia, link) = acia();
    acia.write(reg::CONTROL, 0x1F);
    acia.write(reg::COMMAND, 0x08); // DTR off
    link.borrow_mut().incoming.push_back(b'x');
    acia.tick(10 * FRAME);
    assert_eq!(acia.read(reg::STATUS) & status::RDRF, 0);
    assert_eq!(link.borrow().incoming.len(), 1, "the byte waits");
    acia.write(reg::COMMAND, 0x09);
    acia.tick(FRAME);
    assert_eq!(acia.read(reg::DATA), b'x');
}

#[test]
fn echo_mode_sends_received_bytes_back() {
    let (mut acia, link) = acia();
    acia.write(reg::CONTROL, 0x1F);
    acia.write(reg::COMMAND, 0x13); // echo, transmitter control 00, IRQ off, DTR
    link.borrow_mut().incoming.extend(b"hi");
    acia.tick(2 * FRAME);
    assert_eq!(link.borrow().sent, b"hi");
}

#[test]
fn received_bytes_are_masked_to_the_data_bits() {
    let (mut acia, link) = acia();
    acia.write(reg::CONTROL, 0x3F); // 7 bits
    acia.write(reg::COMMAND, 0x09);
    link.borrow_mut().incoming.push_back(0xFF);
    acia.tick(acia.frame_cycles() as u32);
    assert_eq!(acia.read(reg::DATA), 0x7F);
}

// ---------------------------------------------------------------------------
// Resets and peek

#[test]
fn programmed_reset_clears_low_command_bits_and_overrun() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    acia.write(reg::COMMAND, 0xEB);
    link.borrow_mut().incoming.extend(b"12");
    acia.tick(2 * FRAME);
    acia.write(reg::STATUS, 0x55);
    assert_eq!(acia.peek(reg::COMMAND), 0xE0);
    assert_eq!(acia.peek(reg::CONTROL), 0x1F, "control unchanged");
    assert_eq!(acia.peek(reg::STATUS) & status::OVERRUN, 0);
}

#[test]
fn hardware_reset_clears_the_registers() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    link.borrow_mut().incoming.push_back(b'x');
    acia.tick(FRAME);
    acia.write(reg::DATA, b'y');
    acia.reset();
    assert_eq!(acia.peek(reg::COMMAND), 0);
    assert_eq!(acia.peek(reg::CONTROL), 0);
    assert_eq!(acia.peek(reg::STATUS), status::TDRE);
    assert!(!acia.transmitting());
    assert!(!acia.irq());
}

#[test]
fn peek_does_not_clear_anything() {
    let (mut acia, link) = acia();
    bios_init(&mut acia);
    link.borrow_mut().incoming.push_back(b'x');
    acia.tick(FRAME);
    assert_eq!(
        acia.peek(reg::STATUS),
        status::IRQ | status::TDRE | status::RDRF
    );
    assert_eq!(acia.peek(reg::DATA), b'x');
    assert_eq!(
        acia.registers().status,
        status::IRQ | status::TDRE | status::RDRF
    );
    assert!(acia.irq());
}

#[test]
fn errors_of_the_link_become_warnings() {
    let (mut acia, link) = acia();
    acia.tick(10);
    assert!(acia.take_warnings().is_empty());
    link.borrow_mut().error = Some("serial device `/dev/ttyUSB0`: unplugged".to_string());
    acia.tick(10);
    let warnings = acia.take_warnings();
    assert_eq!(
        warnings,
        [DeviceWarning {
            kind: DeviceWarningKind::SerialDeviceError,
            message: "serial device `/dev/ttyUSB0`: unplugged".to_string()
        }]
    );
    acia.tick(10);
    assert!(acia.take_warnings().is_empty(), "reported once");
}

#[test]
fn the_irq_pin_is_active_low() {
    let (mut acia, link) = acia();
    assert_eq!(acia.pin_names(), ["IRQ"]);
    assert_eq!(acia.pin_levels(), 1);
    bios_init(&mut acia);
    link.borrow_mut().incoming.push_back(b'A');
    acia.tick(FRAME);
    assert!(acia.irq());
    assert_eq!(acia.pin_levels(), 0);
}

#[test]
fn the_irq_pin_cannot_be_driven() {
    let (mut acia, _link) = acia();
    assert_eq!(acia.input_pins(), 0);
    assert_eq!(acia.output_pins(), 1);
    assert!(!acia.drive_pin(0, false));
}
