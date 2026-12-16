//! Tests of the serial link over pseudo terminal pairs: the link holds one
//! end, the test plays the device at the other end.

use std::thread::sleep;
use std::time::Instant;

use sbc_core::serial::BaudRate;
use serialport::TTYPort;

use super::*;

/// How long the tests wait for bytes to pass the pseudo terminal.
const PATIENCE: Duration = Duration::from_secs(2);

/// A link on one end of a fresh pseudo terminal pair and the other end.
fn pair(fixed_baud: Option<u32>) -> (PortLink, TTYPort) {
    let (mut device, link_end) = TTYPort::pair().expect("a pseudo terminal pair");
    device.set_timeout(Duration::from_millis(10)).unwrap();
    let link = PortLink::from_port(Box::new(link_end), "pty".to_string(), fixed_baud).unwrap();
    (link, device)
}

/// Reads `count` bytes at the device end.
fn read_device(device: &mut TTYPort, count: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let deadline = Instant::now() + PATIENCE;
    while bytes.len() < count && Instant::now() < deadline {
        let mut buffer = [0; 1024];
        if let Ok(read) = device.read(&mut buffer) {
            bytes.extend_from_slice(&buffer[..read]);
        }
    }
    bytes
}

/// Receives `count` bytes through the link.
fn receive(link: &mut PortLink, count: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let deadline = Instant::now() + PATIENCE;
    while bytes.len() < count && Instant::now() < deadline {
        match link.receive() {
            Some(byte) => bytes.push(byte),
            None => sleep(Duration::from_millis(1)),
        }
    }
    bytes
}

fn line(baud: BaudRate, data_bits: u8, parity: Parity, stop_bits: StopBits) -> LineSettings {
    LineSettings {
        baud,
        data_bits,
        parity,
        stop_bits,
    }
}

/// The generator selection for a rate (control register bits 0-3).
fn rate(bits_per_second: u32) -> BaudRate {
    (1..16)
        .map(BaudRate::from_selection)
        .find(|rate| rate.bits_per_second() == Some(bits_per_second))
        .unwrap()
}

#[test]
fn bytes_are_sent() {
    let (mut link, mut device) = pair(None);
    for byte in b"Hello" {
        link.send(*byte);
    }
    assert_eq!(read_device(&mut device, 5), b"Hello");
    assert_eq!(link.pending_output(), 0);
}

#[test]
fn bytes_are_received_without_waiting() {
    let (mut link, mut device) = pair(None);
    assert_eq!(link.receive(), None, "nothing there, no waiting");
    device.write_all(&[0x00, 0x41, 0xFF]).unwrap();
    assert_eq!(receive(&mut link, 3), [0x00, 0x41, 0xFF]);
    assert_eq!(link.receive(), None);
}

#[test]
fn starts_with_19200_baud_8n1() {
    let (link, _device) = pair(None);
    let expected = PortSettings {
        baud: 19_200,
        data_bits: 8,
        parity: Parity::None,
        stop_bits: StopBits::One,
    };
    assert_eq!(link.settings(), expected);
    assert_eq!(link.device_settings(), Some(expected));
    assert_eq!(expected.to_string(), "19200 baud, 8N1");
    assert_eq!(link.name(), "pty");
    assert!(link.is_connected());
}

#[test]
fn line_settings_are_set_on_the_device() {
    let (mut link, _device) = pair(None);
    let settings = line(rate(9600), 7, Parity::Even, StopBits::Two);
    assert_eq!(link.configure(settings), None);
    let expected = PortSettings {
        baud: 9600,
        data_bits: 7,
        parity: Parity::Even,
        stop_bits: StopBits::Two,
    };
    assert_eq!(link.settings(), expected);
    // A pseudo terminal keeps the rate and the stop bits, but always
    // reports 8 data bits without parity (Linux `pty_set_termios`); the
    // hardware test checks the rest on a real device.
    let device = link.device_settings().unwrap();
    assert_eq!((device.baud, device.stop_bits), (9600, StopBits::Two));
    assert_eq!(expected.to_string(), "9600 baud, 7E2");
}

#[test]
fn unusual_rate_warns_and_keeps_the_previous_rate() {
    let (mut link, _device) = pair(None);
    link.configure(line(rate(2400), 8, Parity::None, StopBits::One));
    let unusual = BaudRate::from_selection(0x03); // 109.92 baud
    let warning = link.configure(line(unusual, 8, Parity::Odd, StopBits::One));
    assert_eq!(
        warning.as_deref(),
        Some("serial device `pty`: 109.92 baud is not a usual rate; the device stays at 2400 baud")
    );
    assert_eq!(link.settings().baud, 2400);
    assert_eq!(link.settings().parity, Parity::Odd, "the rest is set");
    // `0000`: the crystal / 16 on the W65C51N, a usual rate.
    let fastest = link.configure(line(
        BaudRate::from_selection(0x00),
        8,
        Parity::None,
        StopBits::One,
    ));
    assert_eq!(fastest, None);
    assert_eq!(link.settings().baud, 115_200);
}

#[test]
fn mark_parity_and_one_and_a_half_stop_bits_warn() {
    let (mut link, _device) = pair(None);
    let warning = link.configure(line(rate(19200), 5, Parity::Mark, StopBits::OneAndHalf));
    assert_eq!(
        warning.as_deref(),
        Some(
            "serial device `pty`: mark parity is not supported; the device keeps no parity; \
             1.5 stop bits are not supported; the device keeps 1 stop bits"
        )
    );
    assert_eq!(link.settings().data_bits, 5);
    assert_eq!(link.settings().parity, Parity::None);
}

#[test]
fn fixed_rate_is_kept() {
    let (mut link, _device) = pair(Some(115_200));
    assert_eq!(link.settings().baud, 115_200);
    assert_eq!(
        link.configure(line(rate(9600), 8, Parity::None, StopBits::One)),
        None,
        "no warning: the rate is fixed"
    );
    assert_eq!(link.device_settings().unwrap().baud, 115_200);
    let unusual = BaudRate::from_selection(0x03);
    assert_eq!(
        link.configure(line(unusual, 8, Parity::None, StopBits::One)),
        None
    );
}

#[test]
fn a_device_that_goes_away_is_reported_once() {
    let (mut link, device) = pair(None);
    drop(device); // the adapter is unplugged
    assert_eq!(link.receive(), None);
    let error = link.take_error().expect("an error");
    assert!(error.starts_with("serial device `pty`: "), "{error}");
    assert!(
        error.ends_with("; the ACIA is disconnected until a power cycle"),
        "{error}"
    );
    assert!(!link.is_connected());
    assert_eq!(link.take_error(), None, "reported once");
    link.send(b'A');
    assert_eq!(link.receive(), None);
    assert_eq!(
        link.configure(line(rate(9600), 8, Parity::None, StopBits::One)),
        None
    );
    assert_eq!(link.device_settings(), None);
    assert_eq!(link.take_error(), None);
}

#[test]
fn sending_never_blocks_and_an_overflow_is_reported() {
    let (mut link, mut device) = pair(None);
    let start = Instant::now();
    for index in 0..(4 * OUTPUT_LIMIT) {
        link.send(index as u8);
    }
    assert!(start.elapsed() < PATIENCE, "sending did not wait");
    assert!(link.pending_output() <= OUTPUT_LIMIT);
    let error = link.take_error().expect("the overflow is reported");
    assert!(error.contains("does not take the bytes"), "{error}");
    assert_eq!(link.take_error(), None, "once");

    // The device reads; the queue empties.
    let deadline = Instant::now() + PATIENCE;
    while link.pending_output() > 0 && Instant::now() < deadline {
        let _ = read_device(&mut device, 1);
        link.take_error();
    }
    assert_eq!(link.pending_output(), 0);
    assert!(link.is_connected());
}

#[test]
fn opening_by_path_and_errors() {
    // A pseudo terminal opened by its name, as from the configuration.
    let (mut device, link_end) = TTYPort::pair().unwrap();
    device.set_timeout(Duration::from_millis(10)).unwrap();
    let path = PathBuf::from(link_end.name().unwrap());
    let mut link = PortLink::open(&path, None).unwrap();
    link.send(b'Z');
    assert_eq!(read_device(&mut device, 1), b"Z");
    assert_eq!(link.name(), path.display().to_string());

    let busy = PortLink::open(&path, None).err().unwrap();
    assert_eq!(busy, "is in use by another program");

    let missing = PortLink::open(Path::new("/dev/sbc-emu-test-no-such-device"), None)
        .err()
        .unwrap();
    assert!(
        missing.starts_with("does not exist; is the USB serial adapter plugged in? "),
        "{missing}"
    );

    let file = std::env::temp_dir().join(format!("sbc-host-not-a-tty-{}", std::process::id()));
    std::fs::write(&file, b"").unwrap();
    let not_a_tty = PortLink::open(&file, None).err().unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(
        not_a_tty.starts_with("is not a serial device or cannot be set up"),
        "{not_a_tty}"
    );
}

#[test]
fn host_serial_ports_open_links() {
    let (_device, link_end) = TTYPort::pair().unwrap();
    let path = PathBuf::from(link_end.name().unwrap());
    let link = HostSerialPorts.open(&path, Some(9600)).unwrap();
    let port = link.as_any().downcast_ref::<PortLink>().unwrap();
    assert_eq!(port.settings().baud, 9600);
}
