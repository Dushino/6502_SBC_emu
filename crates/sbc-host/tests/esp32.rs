//! The serial link on the whole machine. A test ROM (`tests/data/esp32/`)
//! sends two read-only queries of the ESP32 peripheral's system plane
//! through the emulated ACIA and a serial device, and stores the answers.
//!
//! - `fake_esp32_over_a_pseudo_terminal`: the test plays the ESP32 at the
//!   other end of a pseudo terminal; runs with every `cargo test`.
//! - `real_esp32_*` (ignored): the real peripheral on a USB serial adapter.
//!   Run them with the device in `SBC_ESP32`:
//!
//!   ```text
//!   SBC_ESP32=/dev/serial/by-id/usb-...-port0 \
//!       cargo test -p sbc-host --test esp32 -- --ignored --nocapture --test-threads=1
//!   ```
//!
//!   One test at a time: the device can be open only once.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sbc_core::config::{DiskFiles, MachineSetup, StartupOptions, power_on};
use sbc_core::debugger::{Command, Debugger};
use sbc_core::machine::Machine;
use sbc_core::serial::SerialLink;
use sbc_host::{HostSerialPorts, PortLink};
use serialport::{SerialPort, TTYPort};

/// How long a test waits for the answers, in real time.
const PATIENCE: Duration = Duration::from_secs(5);

/// Cycles run between two looks at the answers.
const SLICE: u64 = 20_000;

/// A directory of its own for the configuration of one test.
struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sbc-host-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Builds the test machine with its ACIA on `device`.
fn machine(dir: &TestDir, device: &Path) -> MachineSetup {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/esp32");
    let config = dir.0.join("esp32.cfg");
    let text = format!(
        "CPU 65C02\n\
         CLOCK 6.125MHz\n\
         $0000 - $7FFF RAM\n\
         $8100 - $81FF ACIA \"{}\"\n\
         $F000 - $FFFF ROM \"{}\"\n\
         LABELS \"{}\"\n",
        device.display(),
        data.join("esp32test.bin").display(),
        data.join("esp32test.lbl").display(),
    );
    std::fs::write(&config, text).unwrap();
    let options = StartupOptions {
        config,
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    power_on(&options, &DiskFiles, &HostSerialPorts).expect("the machine builds")
}

/// The bytes the test ROM has received so far.
fn answer(setup: &MachineSetup, machine: &Machine) -> Vec<u8> {
    let count = setup.labels.address_of("COUNT").unwrap();
    let answer = setup.labels.address_of("ANSWER").unwrap();
    let bus = machine.bus();
    (0..bus.peek(count))
        .map(|offset| bus.peek(answer + u16::from(offset)))
        .collect()
}

/// Runs the machine until `done` holds for the received bytes, calling
/// `between` after every slice; returns the bytes.
fn run_until(
    setup: &mut MachineSetup,
    mut done: impl FnMut(&[u8]) -> bool,
    mut between: impl FnMut(),
) -> Vec<u8> {
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &setup.machine);
    let deadline = Instant::now() + PATIENCE;
    loop {
        let report = debugger.run(&mut setup.machine, SLICE);
        assert_eq!(report.stop, None);
        between();
        let bytes = answer(setup, &setup.machine);
        if done(&bytes) || Instant::now() > deadline {
            let messages: Vec<String> = debugger.messages().iter().map(|m| m.to_string()).collect();
            assert_eq!(messages, Vec::<String>::new(), "no warnings");
            return bytes;
        }
    }
}

/// Whether the answers to both queries are complete: `SR`, then
/// `Xv<len><version>`.
fn complete(bytes: &[u8]) -> bool {
    bytes.len() >= 6
        && std::str::from_utf8(&bytes[4..6])
            .ok()
            .and_then(|hex| usize::from_str_radix(hex, 16).ok())
            .is_some_and(|length| bytes.len() >= 6 + length)
}

#[test]
fn fake_esp32_over_a_pseudo_terminal() {
    let (mut esp32, pty) = TTYPort::pair().unwrap();
    esp32.set_timeout(Duration::from_millis(1)).unwrap();
    let device = PathBuf::from(pty.name().unwrap());
    let dir = TestDir::new("fake-esp32");
    let mut setup = machine(&dir, &device);

    let mut heard = Vec::new();
    let bytes = run_until(&mut setup, complete, || {
        let mut buffer = [0; 64];
        if let Ok(count) = esp32.read(&mut buffer) {
            heard.extend_from_slice(&buffer[..count]);
        }
        if heard.ends_with(b"1??S") {
            esp32.write_all(b"SR").unwrap();
            heard.clear();
        } else if heard.ends_with(b"1??XRv") {
            esp32.write_all(b"Xv0Cesp32_if 0.1").unwrap();
            heard.clear();
        }
    });
    assert_eq!(bytes, b"SRXv0Cesp32_if 0.1");
}

/// The device of the real ESP32 peripheral.
fn esp32_device() -> PathBuf {
    PathBuf::from(
        std::env::var_os("SBC_ESP32").expect("set SBC_ESP32 to the serial device of the ESP32"),
    )
}

#[test]
#[ignore = "needs the ESP32 peripheral; set SBC_ESP32"]
fn real_esp32_answers_on_the_serial_device() {
    let device = esp32_device();
    let mut link = PortLink::open(&device, None).unwrap();
    assert_eq!(link.settings().to_string(), "19200 baud, 8N1");
    for byte in b"1??S" {
        link.send(*byte);
    }
    let mut answer = Vec::new();
    let deadline = Instant::now() + PATIENCE;
    while answer.len() < 2 && Instant::now() < deadline {
        match link.receive() {
            Some(byte) => answer.push(byte),
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    assert_eq!(answer, b"SR", "the alive answer");
    assert_eq!(link.take_error(), None);
}

#[test]
#[ignore = "needs the ESP32 peripheral; set SBC_ESP32"]
fn real_esp32_answers_the_emulated_machine() {
    let dir = TestDir::new("real-esp32");
    let mut setup = machine(&dir, &esp32_device());
    let bytes = run_until(&mut setup, complete, || {});
    assert!(complete(&bytes), "incomplete answer {bytes:?}");
    assert_eq!(&bytes[..4], b"SRXv");
    let version = String::from_utf8_lossy(&bytes[6..]);
    println!("ESP32 firmware version: {version}");
}

#[test]
fn the_test_rom_is_quiet_without_answers() {
    // Nothing answers at the other end: the ROM waits, nothing fails.
    let (mut other_end, pty) = TTYPort::pair().unwrap();
    other_end.set_timeout(Duration::from_millis(1)).unwrap();
    let dir = TestDir::new("no-answer");
    let mut setup = machine(&dir, Path::new(&pty.name().unwrap()));
    let mut debugger = Debugger::new();
    debugger.start(Command::Run, &setup.machine);
    for _ in 0..50 {
        assert_eq!(debugger.run(&mut setup.machine, SLICE).stop, None);
    }
    assert!(answer(&setup, &setup.machine).is_empty());
    let mut query = [0; 4];
    other_end.read_exact(&mut query).unwrap();
    assert_eq!(&query, b"1??S", "the first query was sent");
}
