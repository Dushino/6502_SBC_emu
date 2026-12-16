//! Serial lines: the interface between the ACIA and what it is connected to
//! (specification, section 7.6), and the terminal back end.
//!
//! The ACIA talks to the outside world only through [`SerialLink`]. The
//! host crate implements it for real serial ports; [`TerminalLink`]
//! implements it for the terminal window.

use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Rates of the 6551 baud-rate generator that USB serial adapters support
/// ("usual" rates).
pub const USUAL_GENERATOR_RATES: [u32; 11] =
    [50, 75, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200];

/// Rates accepted by `BAUD <n>` in the configuration.
pub const USUAL_PORT_RATES: [u32; 14] = [
    50, 75, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400, 57600, 115200,
];

/// The bit rate selected in the 6551 control register (bits 0-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaudRate {
    /// `0000`: 16 × an external clock on the RxC pin.
    External,
    /// The internal generator: 1.8432 MHz / 16 / `divisor`.
    Generator {
        /// Divisor of the generator, e.g. 6 for 19200 baud.
        divisor: u32,
    },
}

/// Divisors of the 6551 generator for the selections `0001` to `1111`.
const DIVISORS: [u32; 15] = [
    2304, 1536, 1048, 856, 768, 384, 192, 96, 64, 48, 32, 24, 16, 12, 6,
];

/// Bits per second of the generator at divisor 1 (1.8432 MHz / 16).
const GENERATOR_BASE: u32 = 115_200;

impl BaudRate {
    /// The rate selected by the low four bits of the control register.
    pub fn from_selection(bits: u8) -> Self {
        match bits & 0x0F {
            0 => BaudRate::External,
            n => BaudRate::Generator {
                divisor: DIVISORS[usize::from(n) - 1],
            },
        }
    }

    /// The rate in bits per second, rounded, e.g. 110 for 109.92 baud.
    pub fn bits_per_second(self) -> Option<u32> {
        match self {
            BaudRate::External => None,
            BaudRate::Generator { divisor } => Some((GENERATOR_BASE + divisor / 2) / divisor),
        }
    }

    /// The rate, when it is one a USB serial adapter supports.
    pub fn usual(self) -> Option<u32> {
        match self {
            BaudRate::External => None,
            BaudRate::Generator { divisor } => GENERATOR_BASE
                .is_multiple_of(divisor)
                .then_some(GENERATOR_BASE / divisor),
        }
        .filter(|rate| USUAL_GENERATOR_RATES.contains(rate))
    }

    /// CPU cycles of `half_bits` half bit times at a CPU clock of
    /// `clock_hz`, rounded up. The external clock is treated as the fastest
    /// generator rate (divisor 1).
    pub fn cycles_for_half_bits(self, half_bits: u32, clock_hz: u64) -> u64 {
        let divisor = match self {
            BaudRate::External => 1,
            BaudRate::Generator { divisor } => divisor,
        };
        let numerator = u64::from(half_bits) * u64::from(divisor) * clock_hz;
        numerator.div_ceil(2 * u64::from(GENERATOR_BASE))
    }
}

impl fmt::Display for BaudRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BaudRate::External => write!(f, "external clock"),
            BaudRate::Generator { divisor } => {
                // Two decimals for the odd rates (109.92, 134.58).
                let divisor = u64::from(*divisor);
                let hundredths = (u64::from(GENERATOR_BASE) * 100 + divisor / 2) / divisor;
                if hundredths.is_multiple_of(100) {
                    write!(f, "{} baud", hundredths / 100)
                } else {
                    write!(f, "{}.{:02} baud", hundredths / 100, hundredths % 100)
                }
            }
        }
    }
}

/// Parity of a serial frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parity {
    /// No parity bit.
    None,
    /// Odd parity.
    Odd,
    /// Even parity.
    Even,
    /// Parity bit always 1.
    Mark,
    /// Parity bit always 0.
    Space,
}

/// Number of stop bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopBits {
    /// One stop bit.
    One,
    /// One and a half stop bits.
    OneAndHalf,
    /// Two stop bits.
    Two,
}

/// The settings of a serial line, as programmed into the ACIA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSettings {
    /// Bit rate.
    pub baud: BaudRate,
    /// Data bits, 5 to 8.
    pub data_bits: u8,
    /// Parity.
    pub parity: Parity,
    /// Stop bits.
    pub stop_bits: StopBits,
}

impl LineSettings {
    /// Length of one frame (start bit, data, parity, stop bits) in half
    /// bit times.
    pub fn frame_half_bits(&self) -> u32 {
        let parity = u32::from(self.parity != Parity::None);
        let stop = match self.stop_bits {
            StopBits::One => 2,
            StopBits::OneAndHalf => 3,
            StopBits::Two => 4,
        };
        2 * (1 + u32::from(self.data_bits) + parity) + stop
    }

    /// Mask of the data bits of a byte, e.g. `$7F` for 7 bits.
    pub fn data_mask(&self) -> u8 {
        (0xFFu16 >> (8 - self.data_bits)) as u8
    }
}

impl fmt::Display for LineSettings {
    /// E.g. `19200 baud, 8N1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parity = match self.parity {
            Parity::None => 'N',
            Parity::Odd => 'O',
            Parity::Even => 'E',
            Parity::Mark => 'M',
            Parity::Space => 'S',
        };
        let stop = match self.stop_bits {
            StopBits::One => "1",
            StopBits::OneAndHalf => "1.5",
            StopBits::Two => "2",
        };
        write!(f, "{}, {}{parity}{stop}", self.baud, self.data_bits)
    }
}

/// What the ACIA is connected to.
pub trait SerialLink {
    /// Sends a byte the ACIA transmitted.
    fn send(&mut self, byte: u8);

    /// Takes the next received byte, if one is waiting; never blocks.
    fn receive(&mut self) -> Option<u8>;

    /// The program changed the line settings. Returns a warning when the
    /// link cannot follow them (e.g. a rate the serial device does not
    /// support).
    fn configure(&mut self, settings: LineSettings) -> Option<String>;

    /// Returns and clears an error of the link since the last call, e.g. a
    /// serial device that was unplugged. The ACIA asks for it regularly.
    fn take_error(&mut self) -> Option<String> {
        None
    }

    /// The link as [`Any`], to reach the concrete link (e.g. the terminal).
    fn as_any(&self) -> &dyn Any;
}

/// Opens serial devices for the ACIA of the configuration. The host crate
/// implements it for the real serial ports, so the core does not depend on
/// the operating system.
pub trait SerialPorts {
    /// Opens the serial device at `path`; `fixed_baud` is `BAUD <n>` of the
    /// configuration. On failure returns why, for people (e.g. "does not
    /// exist").
    fn open(&self, path: &Path, fixed_baud: Option<u32>) -> Result<Box<dyn SerialLink>, String>;
}

/// No serial devices: every open fails. For tests and for tools that only
/// need the machine without its connections.
pub struct NoSerialPorts;

impl SerialPorts for NoSerialPorts {
    fn open(&self, _path: &Path, _fixed_baud: Option<u32>) -> Result<Box<dyn SerialLink>, String> {
        Err("serial devices are not available here".to_string())
    }
}

/// Serial devices left unconnected: every open succeeds with an
/// [`OfflineLink`]. A power cycle builds the new machine with it first, to
/// check everything else while the old machine still holds the devices
/// (a serial device can be open only once).
pub struct OfflinePorts;

impl SerialPorts for OfflinePorts {
    fn open(&self, path: &Path, _fixed_baud: Option<u32>) -> Result<Box<dyn SerialLink>, String> {
        Ok(Box::new(OfflineLink {
            path: path.to_path_buf(),
        }))
    }
}

/// The link of a serial device that is not connected: what the ACIA sends
/// is lost, nothing is received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineLink {
    path: PathBuf,
}

impl OfflineLink {
    /// The serial device of the configuration.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl SerialLink for OfflineLink {
    fn send(&mut self, _byte: u8) {}

    fn receive(&mut self) -> Option<u8> {
        None
    }

    fn configure(&mut self, _settings: LineSettings) -> Option<String> {
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Bytes exchanged between the ACIA and the terminal window.
#[derive(Debug, Default)]
pub struct TerminalBuffer {
    /// Bytes the ACIA transmitted, oldest first; at most
    /// [`TerminalBuffer::OUTPUT_LIMIT`] are kept.
    output: VecDeque<u8>,
    /// Keys typed in the terminal, waiting to be received by the ACIA.
    input: VecDeque<u8>,
    /// Number of transmitted bytes ever, also those no longer kept.
    total_output: u64,
}

impl TerminalBuffer {
    /// How many transmitted bytes are kept for the window.
    pub const OUTPUT_LIMIT: usize = 64 * 1024;

    /// Queues bytes typed by the user.
    pub fn type_bytes(&mut self, bytes: &[u8]) {
        self.input.extend(bytes);
    }

    /// Bytes transmitted by the ACIA that are still kept, oldest first.
    pub fn output(&self) -> impl Iterator<Item = u8> + '_ {
        self.output.iter().copied()
    }

    /// Number of bytes transmitted since power-on.
    pub fn total_output(&self) -> u64 {
        self.total_output
    }

    /// Number of typed bytes not yet received by the ACIA.
    pub fn pending_input(&self) -> usize {
        self.input.len()
    }

    /// Forgets the transmitted bytes (the window's "clear").
    pub fn clear_output(&mut self) {
        self.output.clear();
    }
}

/// The terminal: the ACIA is connected to a window instead of a serial
/// device. The buffer is shared with the window.
pub struct TerminalLink {
    buffer: Rc<RefCell<TerminalBuffer>>,
}

impl TerminalLink {
    /// A terminal link and the buffer the window uses.
    pub fn new() -> (Self, Rc<RefCell<TerminalBuffer>>) {
        let buffer = Rc::new(RefCell::new(TerminalBuffer::default()));
        (
            Self {
                buffer: Rc::clone(&buffer),
            },
            buffer,
        )
    }

    /// The buffer shared with the window.
    pub fn buffer(&self) -> Rc<RefCell<TerminalBuffer>> {
        Rc::clone(&self.buffer)
    }
}

impl SerialLink for TerminalLink {
    fn send(&mut self, byte: u8) {
        let mut buffer = self.buffer.borrow_mut();
        if buffer.output.len() == TerminalBuffer::OUTPUT_LIMIT {
            buffer.output.pop_front();
        }
        buffer.output.push_back(byte);
        buffer.total_output += 1;
    }

    fn receive(&mut self) -> Option<u8> {
        self.buffer.borrow_mut().input.pop_front()
    }

    fn configure(&mut self, _settings: LineSettings) -> Option<String> {
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(baud: u8, data_bits: u8, parity: Parity, stop_bits: StopBits) -> LineSettings {
        LineSettings {
            baud: BaudRate::from_selection(baud),
            data_bits,
            parity,
            stop_bits,
        }
    }

    #[test]
    fn generator_rates() {
        let rates: Vec<String> = (0..16)
            .map(|bits| BaudRate::from_selection(bits).to_string())
            .collect();
        assert_eq!(
            rates,
            [
                "external clock",
                "50 baud",
                "75 baud",
                "109.92 baud",
                "134.58 baud",
                "150 baud",
                "300 baud",
                "600 baud",
                "1200 baud",
                "1800 baud",
                "2400 baud",
                "3600 baud",
                "4800 baud",
                "7200 baud",
                "9600 baud",
                "19200 baud"
            ]
        );
        assert_eq!(
            BaudRate::from_selection(0x1F),
            BaudRate::from_selection(0x0F)
        );
        assert_eq!(BaudRate::from_selection(3).bits_per_second(), Some(110));
    }

    #[test]
    fn usual_rates_exclude_the_odd_ones() {
        let usual: Vec<Option<u32>> = (0..16)
            .map(|bits| BaudRate::from_selection(bits).usual())
            .collect();
        assert_eq!(
            usual,
            [
                None,
                Some(50),
                Some(75),
                None,
                None,
                Some(150),
                Some(300),
                Some(600),
                Some(1200),
                Some(1800),
                Some(2400),
                None,
                Some(4800),
                None,
                Some(9600),
                Some(19200)
            ]
        );
    }

    #[test]
    fn frame_lengths() {
        let frame = |s: LineSettings| s.frame_half_bits();
        assert_eq!(
            frame(settings(15, 8, Parity::None, StopBits::One)),
            20,
            "8N1"
        );
        assert_eq!(
            frame(settings(15, 7, Parity::Even, StopBits::Two)),
            22,
            "7E2"
        );
        assert_eq!(
            frame(settings(15, 5, Parity::None, StopBits::OneAndHalf)),
            15
        );
    }

    #[test]
    fn frame_time_in_cpu_cycles() {
        // 19200 baud, 8N1 at 6.125 MHz: 10 bits of 319.01 cycles.
        let s = settings(15, 8, Parity::None, StopBits::One);
        assert_eq!(
            s.baud.cycles_for_half_bits(s.frame_half_bits(), 6_125_000),
            3191
        );
        // 9600 baud at 1 MHz: 10 bits of 104.17 cycles.
        let s = settings(14, 8, Parity::None, StopBits::One);
        assert_eq!(s.baud.cycles_for_half_bits(20, 1_000_000), 1042);
    }

    #[test]
    fn data_masks() {
        for (bits, mask) in [(8, 0xFF), (7, 0x7F), (6, 0x3F), (5, 0x1F)] {
            assert_eq!(
                settings(15, bits, Parity::None, StopBits::One).data_mask(),
                mask
            );
        }
    }

    #[test]
    fn settings_are_shown_like_a_terminal_program() {
        assert_eq!(
            settings(15, 8, Parity::None, StopBits::One).to_string(),
            "19200 baud, 8N1"
        );
        assert_eq!(
            settings(4, 7, Parity::Mark, StopBits::OneAndHalf).to_string(),
            "134.58 baud, 7M1.5"
        );
    }

    #[test]
    fn terminal_exchanges_bytes() {
        let (mut link, buffer) = TerminalLink::new();
        link.send(b'O');
        link.send(b'K');
        assert_eq!(buffer.borrow().output().collect::<Vec<u8>>(), b"OK");
        assert_eq!(link.receive(), None);
        buffer.borrow_mut().type_bytes(b"ab");
        assert_eq!(buffer.borrow().pending_input(), 2);
        assert_eq!(link.receive(), Some(b'a'));
        assert_eq!(link.receive(), Some(b'b'));
        assert_eq!(link.receive(), None);
        assert_eq!(
            link.configure(settings(3, 8, Parity::None, StopBits::One)),
            None
        );
        assert!(link.as_any().downcast_ref::<TerminalLink>().is_some());
    }

    #[test]
    fn terminal_keeps_a_limited_output() {
        let (mut link, buffer) = TerminalLink::new();
        for i in 0..TerminalBuffer::OUTPUT_LIMIT + 10 {
            link.send(i as u8);
        }
        let buffer = buffer.borrow();
        assert_eq!(buffer.output().count(), TerminalBuffer::OUTPUT_LIMIT);
        assert_eq!(buffer.output().next(), Some(10));
        assert_eq!(
            buffer.total_output(),
            TerminalBuffer::OUTPUT_LIMIT as u64 + 10
        );
    }

    #[test]
    fn offline_ports_connect_nothing() {
        let mut link = OfflinePorts
            .open(Path::new("/dev/ttyUSB7"), Some(9600))
            .expect("always opens");
        link.send(b'A');
        assert_eq!(link.receive(), None);
        assert_eq!(
            link.configure(settings(0x0F, 8, Parity::None, StopBits::One)),
            None
        );
        assert_eq!(link.take_error(), None);
        let offline = link.as_any().downcast_ref::<OfflineLink>().unwrap();
        assert_eq!(offline.path(), Path::new("/dev/ttyUSB7"));
    }
}
