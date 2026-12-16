//! Real serial ports for the ACIA (specification, section 7.6; decision D4:
//! the `serialport` crate).
//!
//! [`PortLink`] connects the ACIA to a serial device, e.g. a USB serial
//! adapter. The emulation must never wait for the device, so nothing
//! blocks: received bytes are read when they are there, bytes to send wait
//! in a queue when the device does not take them at once. The line settings
//! the program gives the ACIA are set on the device as far as it can follow
//! them; a failing device is reported once and then left alone.

use std::any::Any;
use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sbc_core::serial::{LineSettings, Parity, SerialLink, SerialPorts, StopBits};
use serialport::{DataBits, ErrorKind, SerialPort};

/// Baud rate of the device until the program sets the ACIA, unless
/// `BAUD <n>` fixes it (the rate of the reference machine).
pub const INITIAL_BAUD: u32 = 19_200;

/// Most bytes waiting to be sent; further bytes are dropped (and reported)
/// while the device does not take them, e.g. when the emulation runs at
/// maximum speed and the program sends all the time.
pub const OUTPUT_LIMIT: usize = 64 * 1024;

/// Where Linux lists the serial devices by stable names.
const BY_ID: &str = "/dev/serial/by-id";

/// Opens the real serial ports for the configuration.
pub struct HostSerialPorts;

impl SerialPorts for HostSerialPorts {
    fn open(&self, path: &Path, fixed_baud: Option<u32>) -> Result<Box<dyn SerialLink>, String> {
        Ok(Box::new(PortLink::open(path, fixed_baud)?))
    }
}

/// The settings of a serial device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortSettings {
    /// Bits per second.
    pub baud: u32,
    /// Data bits, 5 to 8.
    pub data_bits: u8,
    /// Parity: none, odd or even.
    pub parity: Parity,
    /// Stop bits: one or two.
    pub stop_bits: StopBits,
}

impl PortSettings {
    fn initial(fixed_baud: Option<u32>) -> Self {
        Self {
            baud: fixed_baud.unwrap_or(INITIAL_BAUD),
            data_bits: 8,
            parity: Parity::None,
            stop_bits: StopBits::One,
        }
    }
}

impl fmt::Display for PortSettings {
    /// E.g. `19200 baud, 8N1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parity = match self.parity {
            Parity::Odd => 'O',
            Parity::Even => 'E',
            _ => 'N',
        };
        let stop = if self.stop_bits == StopBits::Two {
            2
        } else {
            1
        };
        write!(f, "{} baud, {}{parity}{stop}", self.baud, self.data_bits)
    }
}

/// The ACIA's connection to a serial device.
pub struct PortLink {
    /// The device as given, for messages.
    name: String,
    /// `None` after the device failed.
    port: Option<Box<dyn SerialPort>>,
    /// `BAUD <n>` of the configuration.
    fixed_baud: Option<u32>,
    /// What was set on the device.
    settings: PortSettings,
    input: VecDeque<u8>,
    output: VecDeque<u8>,
    /// Bytes are being dropped because the output queue is full.
    overflowing: bool,
    /// Errors not yet taken by the ACIA.
    errors: VecDeque<String>,
}

impl PortLink {
    /// Opens the serial device at `path` with 8N1 and [`INITIAL_BAUD`] or
    /// the fixed rate. On failure returns why, for people.
    pub fn open(path: &Path, fixed_baud: Option<u32>) -> Result<Self, String> {
        let name = path.display().to_string();
        let settings = PortSettings::initial(fixed_baud);
        let port = serialport::new(path.to_string_lossy(), settings.baud)
            .open()
            .map_err(|error| open_error(&error))?;
        Self::from_port(port, name, fixed_baud)
    }

    /// Connects to a port that is already open (e.g. one end of a pseudo
    /// terminal pair in the tests) and gives it the initial settings.
    pub fn from_port(
        mut port: Box<dyn SerialPort>,
        name: String,
        fixed_baud: Option<u32>,
    ) -> Result<Self, String> {
        let settings = PortSettings::initial(fixed_baud);
        apply(port.as_mut(), settings)
            .and_then(|()| port.set_timeout(Duration::ZERO))
            .map_err(|error| format!("cannot be set up: {error}"))?;
        Ok(Self {
            name,
            port: Some(port),
            fixed_baud,
            settings,
            input: VecDeque::new(),
            output: VecDeque::new(),
            overflowing: false,
            errors: VecDeque::new(),
        })
    }

    /// The device as given in the configuration.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the device works; false after it failed (until a power
    /// cycle opens it again).
    pub fn is_connected(&self) -> bool {
        self.port.is_some()
    }

    /// The settings given to the device.
    pub fn settings(&self) -> PortSettings {
        self.settings
    }

    /// The settings as the device reports them; `None` if it cannot.
    pub fn device_settings(&self) -> Option<PortSettings> {
        let port = self.port.as_ref()?;
        Some(PortSettings {
            baud: port.baud_rate().ok()?,
            data_bits: match port.data_bits().ok()? {
                DataBits::Five => 5,
                DataBits::Six => 6,
                DataBits::Seven => 7,
                DataBits::Eight => 8,
            },
            parity: match port.parity().ok()? {
                serialport::Parity::None => Parity::None,
                serialport::Parity::Odd => Parity::Odd,
                serialport::Parity::Even => Parity::Even,
            },
            stop_bits: match port.stop_bits().ok()? {
                serialport::StopBits::One => StopBits::One,
                serialport::StopBits::Two => StopBits::Two,
            },
        })
    }

    /// Number of bytes waiting to be sent.
    pub fn pending_output(&self) -> usize {
        self.output.len()
    }

    /// The device failed: report it once and stop using it.
    fn fail(&mut self, error: impl fmt::Display) {
        self.port = None;
        self.input.clear();
        self.output.clear();
        self.errors.push_back(format!(
            "serial device `{}`: {error}; the ACIA is disconnected until a power cycle",
            self.name
        ));
    }

    /// Sends as much of the output queue as the device takes now. A write
    /// to a terminal device waits until all its bytes are taken, while the
    /// readiness check before it only promises room for one byte; so the
    /// bytes are written one at a time.
    fn flush(&mut self) {
        while let Some(port) = &mut self.port {
            let Some(&byte) = self.output.front() else {
                break;
            };
            let result = port.write(&[byte]);
            match result {
                Ok(0) => break,
                Ok(count) => {
                    self.output.drain(..count);
                }
                Err(error) if would_block(&error) => break,
                Err(error) => self.fail(error),
            }
        }
        if self.output.len() < OUTPUT_LIMIT {
            self.overflowing = false;
        }
    }

    /// Reads what the device has received, without waiting.
    fn fill(&mut self) {
        let Some(port) = &mut self.port else {
            return;
        };
        let mut buffer = [0; 256];
        let result = port.read(&mut buffer);
        match result {
            Ok(count) => self.input.extend(&buffer[..count]),
            Err(error) if would_block(&error) => {}
            Err(error) => self.fail(error),
        }
    }
}

impl SerialLink for PortLink {
    fn send(&mut self, byte: u8) {
        if self.port.is_none() {
            return;
        }
        if self.output.len() < OUTPUT_LIMIT {
            self.output.push_back(byte);
        } else if !self.overflowing {
            self.overflowing = true;
            self.errors.push_back(format!(
                "serial device `{}` does not take the bytes as fast as the program sends \
                 them; bytes are dropped",
                self.name
            ));
        }
        self.flush();
    }

    fn receive(&mut self) -> Option<u8> {
        self.flush();
        if self.input.is_empty() {
            self.fill();
        }
        self.input.pop_front()
    }

    fn configure(&mut self, line: LineSettings) -> Option<String> {
        let current = self.settings;
        let mut wanted = current;
        let mut problems = Vec::new();
        if self.fixed_baud.is_none() {
            match line.baud.usual() {
                Some(rate) => wanted.baud = rate,
                None => problems.push(format!(
                    "{} is not a usual rate; the device stays at {} baud",
                    line.baud, current.baud
                )),
            }
        }
        wanted.data_bits = line.data_bits;
        match line.parity {
            Parity::None | Parity::Odd | Parity::Even => wanted.parity = line.parity,
            Parity::Mark | Parity::Space => problems.push(format!(
                "{} parity is not supported; the device keeps {} parity",
                parity_name(line.parity),
                parity_name(current.parity)
            )),
        }
        match line.stop_bits {
            StopBits::One | StopBits::Two => wanted.stop_bits = line.stop_bits,
            StopBits::OneAndHalf => problems.push(format!(
                "1.5 stop bits are not supported; the device keeps {} stop bits",
                if current.stop_bits == StopBits::Two {
                    2
                } else {
                    1
                }
            )),
        }
        let port = self.port.as_mut()?;
        if let Err(error) = apply(port.as_mut(), wanted) {
            self.fail(error);
            return None;
        }
        self.settings = wanted;
        (!problems.is_empty())
            .then(|| format!("serial device `{}`: {}", self.name, problems.join("; ")))
    }

    fn take_error(&mut self) -> Option<String> {
        if !self.output.is_empty() {
            self.flush();
        }
        self.errors.pop_front()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Whether an I/O error only means "not now".
fn would_block(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn parity_name(parity: Parity) -> &'static str {
    match parity {
        Parity::None => "no",
        Parity::Odd => "odd",
        Parity::Even => "even",
        Parity::Mark => "mark",
        Parity::Space => "space",
    }
}

/// Sets the settings on the device.
fn apply(port: &mut dyn SerialPort, settings: PortSettings) -> serialport::Result<()> {
    port.set_baud_rate(settings.baud)?;
    port.set_data_bits(match settings.data_bits {
        5 => DataBits::Five,
        6 => DataBits::Six,
        7 => DataBits::Seven,
        _ => DataBits::Eight,
    })?;
    port.set_parity(match settings.parity {
        Parity::Odd => serialport::Parity::Odd,
        Parity::Even => serialport::Parity::Even,
        _ => serialport::Parity::None,
    })?;
    port.set_stop_bits(match settings.stop_bits {
        StopBits::Two => serialport::StopBits::Two,
        _ => serialport::StopBits::One,
    })
}

/// The serial devices connected now, by their stable names.
pub fn connected_devices() -> Vec<PathBuf> {
    let mut devices: Vec<PathBuf> = std::fs::read_dir(BY_ID)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .collect()
        })
        .unwrap_or_default();
    devices.sort();
    devices
}

/// Why a device could not be opened, for people.
fn open_error(error: &serialport::Error) -> String {
    match error.kind() {
        ErrorKind::Io(io::ErrorKind::NotFound) => {
            let devices = connected_devices();
            let now = if devices.is_empty() {
                format!("No serial device is connected now ({BY_ID} is empty or missing).")
            } else {
                let list: Vec<String> = devices
                    .iter()
                    .map(|device| device.display().to_string())
                    .collect();
                format!("Connected now: {}.", list.join(", "))
            };
            format!("does not exist; is the USB serial adapter plugged in? {now}")
        }
        ErrorKind::Io(io::ErrorKind::PermissionDenied) => "permission denied; the user must be \
            in the `dialout` group (docs/development-setup.md, section 9)"
            .to_string(),
        ErrorKind::NoDevice => "is in use by another program".to_string(),
        ErrorKind::InvalidInput => format!("is not a valid device name ({error})"),
        _ => format!("is not a serial device or cannot be set up ({error})"),
    }
}

#[cfg(test)]
mod tests;
