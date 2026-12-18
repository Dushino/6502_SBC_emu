//! Tests of the configuration: parsing, errors, building the machine.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use super::*;
use crate::serial::NoSerialPorts;
use crate::test_support::range;

/// Files in memory instead of on disk.
#[derive(Default)]
struct MemoryFiles(HashMap<PathBuf, Vec<u8>>);

impl MemoryFiles {
    fn add(&mut self, path: &str, content: impl Into<Vec<u8>>) {
        self.0.insert(PathBuf::from(path), content.into());
    }
}

impl FileSource for MemoryFiles {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "file not found"))
    }
}

const CONFIG_FILE: &str = "/machines/g3.cfg";

fn parse(text: &str) -> Result<Config, ConfigError> {
    parse_config(text, Path::new(CONFIG_FILE))
}

/// The error message of a configuration that must be rejected.
fn error_of(text: &str) -> String {
    parse(text)
        .expect_err("the configuration must be rejected")
        .to_string()
}

// ---------------------------------------------------------------------------
// Parsing

const G3: &str = "\
; Ex65C02SBC_G3 (without the peripherals of later steps)
CPU   65C02
CLOCK 6.125MHz
VGA_SCALE 3

$8200 - $82FF MBANK $07 $0000 - $3FFF       ; 8 banks of 16 KiB
$4000 - $7FFF RAM BANK 0                    ; system process data
$8400 - $FFFF ROM ../bios/bios.0 OFFSET $0400

LABELS ../bios/bios.lbl
LOAD   programs/hello.com BANK 2
";

#[test]
fn reference_configuration() {
    let config = parse(G3).unwrap();
    assert_eq!(config.cpu, crate::cpu::CpuKind::Wdc65c02);
    assert_eq!(config.clock_hz, Some(6_125_000));
    assert_eq!(config.vga_scale, 3);
    assert_eq!(
        config
            .items
            .iter()
            .map(|item| item.line)
            .collect::<Vec<_>>(),
        [6, 7, 8]
    );
    assert_eq!(
        config.items[0].value,
        MapItem::BankSwitch {
            register: range(0x8200, 0x82FF),
            mask: 0x07,
            window: range(0x0000, 0x3FFF)
        }
    );
    assert_eq!(
        config.items[1].value,
        MapItem::RamBank {
            range: range(0x4000, 0x7FFF),
            bank: 0
        }
    );
    let MapItem::Rom { file, offset, .. } = &config.items[2].value else {
        panic!("expected ROM");
    };
    assert_eq!(file.written, "../bios/bios.0");
    assert_eq!(file.resolved, PathBuf::from("/machines/../bios/bios.0"));
    assert_eq!(*offset, 0x400);
    assert_eq!(config.labels[0].line, 10);
    assert_eq!(config.loads[0].value.bank, Some(2));
    assert_eq!(
        config.loads[0].value.file.resolved,
        PathBuf::from("/machines/programs/hello.com")
    );
}

#[test]
fn defaults() {
    let config = parse("CPU 6502").unwrap();
    assert_eq!(config.cpu, crate::cpu::CpuKind::Nmos6502);
    assert_eq!(config.clock_hz, None, "maximum speed");
    assert_eq!(config.vga_scale, DEFAULT_VGA_SCALE);
    assert!(config.items.is_empty());
}

#[test]
fn numbers_and_ranges_in_every_notation() {
    let config = parse(
        "CPU 6502\n\
         $0000-$7FFF RAM\n\
         32768 - 33023 RAM\n\
         %1000000100000000 -%1000000111111111 RAM\n",
    )
    .unwrap();
    let ranges: Vec<AddressRange> = config.items.iter().map(|item| item.value.range()).collect();
    assert_eq!(
        ranges,
        [
            range(0x0000, 0x7FFF),
            range(0x8000, 0x80FF),
            range(0x8100, 0x81FF)
        ]
    );
}

#[test]
fn keywords_are_case_insensitive_and_comments_ignored() {
    let config = parse(
        "  ; a comment line\n\
         \n\
         cpu 65c02 ; the CPU\n\
         $0000 - $00FF ram bank 1\n\
         $8000 - $80FF mbank 1 $0000 - $00FF\n\
         load prog.com bank 1\n",
    )
    .unwrap();
    assert_eq!(config.items.len(), 2);
    assert_eq!(config.loads[0].line, 6);
}

#[test]
fn quoted_paths_may_contain_spaces_and_semicolons() {
    let config = parse("CPU 6502\nLABELS \"my labels; v2.lbl\" ; comment\n").unwrap();
    assert_eq!(config.labels[0].value.written, "my labels; v2.lbl");
    assert_eq!(
        config.labels[0].value.resolved,
        PathBuf::from("/machines/my labels; v2.lbl")
    );
}

#[test]
fn paths_may_contain_dashes() {
    let config =
        parse("CPU 6502\n$8000-$FFFF ROM /dev/rom-images/bios-v2.bin OFFSET $10\n").unwrap();
    let MapItem::Rom { file, offset, .. } = &config.items[0].value else {
        panic!("expected ROM");
    };
    assert_eq!(file.written, "/dev/rom-images/bios-v2.bin");
    assert_eq!(file.resolved, PathBuf::from("/dev/rom-images/bios-v2.bin"));
    assert_eq!(*offset, 0x10);
}

#[test]
fn frequencies() {
    for (text, hz) in [
        ("6.125MHz", 6_125_000),
        ("6.125 MHz", 6_125_000),
        ("1MHz", 1_000_000),
        ("1 mhz", 1_000_000),
        ("500kHz", 500_000),
        ("1.8432 MHz", 1_843_200),
        ("6125000", 6_125_000),
        ("6125000 Hz", 6_125_000),
    ] {
        assert_eq!(parse_frequency(text), Ok(hz), "{text}");
    }
    for (text, message) in [
        ("0", "the frequency must be above 0"),
        ("1.5Hz", "`1.5Hz` is not a whole number of hertz"),
        ("MHz", "invalid frequency `MHz`"),
        ("6.MHz", "invalid frequency `6.MHz`"),
        ("1.2.3MHz", "invalid frequency `1.2.3MHz`"),
        ("1GHz", "unknown unit `ghz`; expected Hz, kHz or MHz"),
        (
            "99999999999999999999MHz",
            "frequency `99999999999999999999MHz` is too high",
        ),
    ] {
        assert_eq!(parse_frequency(text), Err(message.to_string()), "{text}");
    }
}

// ---------------------------------------------------------------------------
// Errors

#[test]
fn error_messages_name_the_file_and_line() {
    let cases = [
        (
            "CPU 6502\nFOO 1",
            "/machines/g3.cfg:2: unknown item `FOO`; expected CPU, CLOCK, VGA_SCALE, LABELS, DEBUGINFO, LOAD, STIMULI, KEYPAD, DISPLAY7 or an address range",
        ),
        (
            "CPU 6502\n$0000-$00FF RAMM",
            "/machines/g3.cfg:2: unknown type `RAMM`; types: RAM, ROM, MBANK, MIRROR, PIA, VIA, CIA, RIOT6530, RIOT6532, ACIA, PORT_IN, PORT_OUT, VGA_TEXT, VGA_FG, VGA_BG, VGA_FONT",
        ),
        (
            "CPU 6502\n$8000-$80FF RIOT",
            "/machines/g3.cfg:2: say which RIOT: RIOT6530 (or RIOT6532, deferred)",
        ),
        (
            "CPU 6502\n$6800-$6FFF VGA_TEXT font.bin",
            "/machines/g3.cfg:2: unexpected `font.bin` at the end of the line",
        ),
        (
            "CPU 6502\n$F000-$F7FF VGA_FONT font.bin extra",
            "/machines/g3.cfg:2: unexpected `extra` at the end of the line",
        ),
        (
            "CPU 6502\n$8100-$81FF ACIA BAUD 19200",
            "/machines/g3.cfg:2: BAUD needs a serial device, e.g. `ACIA /dev/ttyUSB0 BAUD 19200`",
        ),
        (
            "CPU 6502\n$8100-$81FF ACIA /dev/ttyUSB0 BAUD 7200",
            "/machines/g3.cfg:2: BAUD 7200 is not a usual rate; use one of 50, 75, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400, 57600, 115200",
        ),
        (
            "CPU 6502\n$8100-$81FF ACIA /dev/ttyUSB0 19200",
            "/machines/g3.cfg:2: expected `BAUD` or the end of the line, found `19200`",
        ),
        (
            "CPU 6502\n$8000-$80FF VIA BANK 1",
            "/machines/g3.cfg:2: unexpected `BANK 1` at the end of the line",
        ),
        (
            "CPU 6502\n$8000-$80FF riot",
            "/machines/g3.cfg:2: say which RIOT: RIOT6530 (or RIOT6532, deferred)",
        ),
        (
            "CPU 6502\n$8000-$80FF",
            "/machines/g3.cfg:2: expected a type after the range; types: RAM, ROM, MBANK, MIRROR, PIA, VIA, CIA, RIOT6530, RIOT6532, ACIA, PORT_IN, PORT_OUT, VGA_TEXT, VGA_FG, VGA_BG, VGA_FONT",
        ),
        (
            "$0000-$00FF RAM",
            "/machines/g3.cfg: CPU is missing; add `CPU 6502` or `CPU 65C02`",
        ),
        (
            "CPU 6502\nCPU 65C02",
            "/machines/g3.cfg:2: CPU given twice (first on line 1)",
        ),
        (
            "CPU 6800",
            "/machines/g3.cfg:1: unknown CPU `6800`; expected 6502 or 65C02",
        ),
        (
            "CPU",
            "/machines/g3.cfg:1: expected 6502 or 65C02 after CPU",
        ),
        (
            "CPU 6502 extra",
            "/machines/g3.cfg:1: unexpected `extra` at the end of the line",
        ),
        (
            "CPU 6502\nCLOCK",
            "/machines/g3.cfg:2: expected a frequency after CLOCK, e.g. 6.125MHz",
        ),
        (
            "CPU 6502\nCLOCK 1MHz\nCLOCK 2MHz",
            "/machines/g3.cfg:3: CLOCK given twice (first on line 2)",
        ),
        (
            "CPU 6502\nVGA_SCALE 9",
            "/machines/g3.cfg:2: VGA_SCALE must be 1 to 8",
        ),
        (
            "CPU 6502\nVGA_SCALE 0",
            "/machines/g3.cfg:2: VGA_SCALE must be 1 to 8",
        ),
        (
            "CPU 6502\n$8000 - $7FFF RAM",
            "/machines/g3.cfg:2: the range $8000 - $7FFF ends before it starts",
        ),
        (
            "CPU 6502\n$8000 $80FF RAM",
            "/machines/g3.cfg:2: expected `-` between the start and the end address",
        ),
        (
            "CPU 6502\n$8000 - $10000 RAM",
            "/machines/g3.cfg:2: address $10000 is too large (at most $FFFF)",
        ),
        (
            "CPU 6502\n$80G0 - $80FF RAM",
            "/machines/g3.cfg:2: invalid number `$80G0`",
        ),
        (
            "CPU 6502\n$8000 - RAM",
            "/machines/g3.cfg:2: invalid number `RAM`",
        ),
        (
            "CPU 6502\n$0000 - $00FF RAM BANK 256",
            "/machines/g3.cfg:2: bank $100 is too large (at most $FF)",
        ),
        (
            "CPU 6502\n$0000 - $00FF RAM SIZE 1",
            "/machines/g3.cfg:2: expected `BANK` or the end of the line, found `SIZE`",
        ),
        (
            "CPU 6502\n$8000 - $80FF MBANK $1FF $0000-$0FFF",
            "/machines/g3.cfg:2: bank mask $1FF is too large (at most $FF)",
        ),
        (
            "CPU 6502\n$8000 - $80FF MBANK $07",
            "/machines/g3.cfg:2: expected a number at the end of the line",
        ),
        (
            "CPU 6502\n$8000 - $FFFF ROM",
            "/machines/g3.cfg:2: expected a file name at the end of the line",
        ),
        (
            "CPU 6502\n$8000 - $FFFF ROM \"bios.0",
            "/machines/g3.cfg:2: missing closing `\"` of the path",
        ),
        (
            "CPU 6502\n$8000 - $FFFF ROM \"\"",
            "/machines/g3.cfg:2: empty path",
        ),
        (
            "CPU 6502\nLOAD prog.com BANK",
            "/machines/g3.cfg:2: expected a number at the end of the line",
        ),
        (
            "CPU 6502\nLOAD prog.com 2",
            "/machines/g3.cfg:2: expected `BANK` or the end of the line, found `2`",
        ),
        (
            "CPU 6502\nLABELS a.lbl b.lbl",
            "/machines/g3.cfg:2: unexpected `b.lbl` at the end of the line",
        ),
    ];
    for (text, message) in cases {
        assert_eq!(error_of(text), message, "configuration:\n{text}");
    }
}

// ---------------------------------------------------------------------------
// Building the machine

/// Files of a reference-like machine: a 32 KiB BIOS image for `$8000` whose
/// reset vector points to `$8400`, a program and two label files.
fn g3_files() -> MemoryFiles {
    let mut bios = vec![0xEA; 0x8000];
    bios[0x7FFC] = 0x00;
    bios[0x7FFD] = 0x84;
    let mut files = MemoryFiles::default();
    files.add(CONFIG_FILE, G3);
    files.add("/machines/../bios/bios.0", bios);
    files.add("/machines/../bios/bios.lbl", "al 008400 .START\n");
    // Two segments: $0300-$0302 and $4000-$4000.
    files.add(
        "/machines/programs/hello.com",
        vec![
            0xFF, 0xFF, 0x00, 0x03, 0x02, 0x03, 0xA9, 0x01, 0x60, 0x00, 0x40, 0x00, 0x40, 0x77,
        ],
    );
    files
}

fn options() -> StartupOptions {
    StartupOptions {
        config: PathBuf::from(CONFIG_FILE),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    }
}

fn power_on_error(options: &StartupOptions, files: &MemoryFiles) -> String {
    match power_on(options, files, &NoSerialPorts) {
        Ok(_) => panic!("power-on must fail"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn machine_is_built_from_the_configuration() {
    let setup = power_on(&options(), &g3_files(), &NoSerialPorts).unwrap();
    let machine = &setup.machine;
    assert_eq!(machine.cpu().kind(), crate::cpu::CpuKind::Wdc65c02);
    assert_eq!(
        machine.cpu().registers().pc,
        0x8400,
        "reset vector from ROM"
    );
    assert_eq!(machine.bus().bank_count(), 8);
    assert_eq!(machine.bus().peek_in_bank(0x0300, 2), Some(0xA9));
    assert_eq!(machine.bus().peek(0x4000), 0x77, "the mirror shows bank 0");
    assert_eq!(setup.labels.address_of("START"), Some(0x8400));
    assert_eq!(
        setup.programs,
        [LoadedProgram {
            file: "programs/hello.com".to_string(),
            bank: Some(2),
            segments: 2,
            bytes: 4
        }]
    );
}

#[test]
fn command_line_loads_come_after_the_configuration() {
    let mut files = g3_files();
    // Overwrites $0300 in bank 2 with $EE.
    files.add(
        "/tmp/patch.com",
        vec![0xFF, 0xFF, 0x00, 0x03, 0x00, 0x03, 0xEE],
    );
    files.add("/tmp/extra.lbl", "al 000300 .PATCH\n");
    let mut options = options();
    options.loads.push(CommandLineLoad {
        file: PathBuf::from("/tmp/patch.com"),
        bank: Some(2),
        argument: "--load /tmp/patch.com:2".to_string(),
    });
    options.labels.push(PathBuf::from("/tmp/extra.lbl"));
    let setup = power_on(&options, &files, &NoSerialPorts).unwrap();
    assert_eq!(setup.machine.bus().peek_in_bank(0x0300, 2), Some(0xEE));
    assert_eq!(setup.programs.len(), 2);
    assert_eq!(setup.programs[1].file, "/tmp/patch.com");
    assert_eq!(setup.labels.len(), 2);
}

#[test]
fn power_cycle_reads_everything_again() {
    let mut files = g3_files();
    let first = power_on(&options(), &files, &NoSerialPorts).unwrap();
    assert_eq!(first.machine.cpu().registers().pc, 0x8400);

    let mut bios = vec![0xEA; 0x8000];
    bios[0x7FFC] = 0x00;
    bios[0x7FFD] = 0x90;
    files.add("/machines/../bios/bios.0", bios);
    let second = power_on(&options(), &files, &NoSerialPorts).unwrap();
    assert_eq!(second.machine.cpu().registers().pc, 0x9000, "the new BIOS");
}

#[test]
fn build_errors_name_the_line() {
    let cases: [(&str, &str); 8] = [
        // A device not aligned to its size.
        (
            "CPU 6502\n$8008-$8017 VIA",
            "/machines/g3.cfg:2: start address $8008 is not aligned to the device size $0010",
        ),
        // A device range that is not a multiple of its size.
        (
            "CPU 6502\n$8000-$8017 VIA",
            "/machines/g3.cfg:2: range size $0018 is not a multiple of the device size $0010",
        ),
        // The configuration file itself.
        ("", "/machines/g3.cfg: file not found"),
        // A ROM file that does not exist.
        (
            "CPU 6502\n$8000-$FFFF ROM missing.bin",
            "/machines/g3.cfg:2: ROM file `missing.bin`: file not found",
        ),
        // A ROM image of the wrong size.
        (
            "CPU 6502\n$C000-$FFFF ROM ../bios/bios.0",
            "/machines/g3.cfg:2: ROM file `../bios/bios.0`: the file has $8000 bytes from the offset, but the range has $4000 bytes",
        ),
        // A layout error of the bus, at the later item.
        (
            "CPU 6502\n$0000-$7FFF RAM\n; comment\n$7000-$7FFF RAM",
            "/machines/g3.cfg:4: overlaps RAM $0000-$7FFF",
        ),
        // A program that hits ROM.
        (
            "CPU 6502\n$0000-$03FF RAM\n$8000-$FFFF ROM ../bios/bios.0\nLOAD programs/hello.com",
            "/machines/g3.cfg:4: program `programs/hello.com`: segment $4000-$4000: address $4000 is unmapped, not RAM",
        ),
        // A label file with an error.
        (
            "CPU 6502\nLABELS bad.lbl",
            "/machines/g3.cfg:2: label file `bad.lbl`: line 2: unknown command `x`, expected `al`",
        ),
    ];
    for (text, message) in cases {
        let mut files = g3_files();
        files.add("/machines/bad.lbl", "al 000001 .A\nx 1 .B\n");
        if text.is_empty() {
            files.0.remove(Path::new(CONFIG_FILE));
        } else {
            files.add(CONFIG_FILE, text);
        }
        assert_eq!(power_on_error(&options(), &files), message);
    }
}

#[test]
fn bank_must_match_the_machine() {
    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        G3.replace(
            "LOAD   programs/hello.com BANK 2",
            "LOAD programs/hello.com",
        ),
    );
    assert_eq!(
        power_on_error(&options(), &files),
        "/machines/g3.cfg:11: program `programs/hello.com`: the machine has MBANK: the RAM bank to load into must be given"
    );
}

#[test]
fn command_line_errors_name_the_argument() {
    let files = g3_files();
    let mut options = options();
    options.loads.push(CommandLineLoad {
        file: PathBuf::from("/tmp/none.com"),
        bank: Some(9),
        argument: "--load /tmp/none.com:9".to_string(),
    });
    assert_eq!(
        power_on_error(&options, &files),
        "command line `--load /tmp/none.com:9`: file not found"
    );

    let mut options = self::options();
    options.labels.push(PathBuf::from("/tmp/none.lbl"));
    assert_eq!(
        power_on_error(&options, &files),
        "command line `--labels /tmp/none.lbl`: file not found"
    );
}

#[test]
fn not_utf8_configuration_is_rejected() {
    let mut files = g3_files();
    files.add(CONFIG_FILE, vec![0xFF, 0xFE, 0x00]);
    assert_eq!(
        power_on_error(&options(), &files),
        "/machines/g3.cfg: the file is not UTF-8 text"
    );
}

#[test]
fn summary_describes_the_machine() {
    let setup = power_on(&options(), &g3_files(), &NoSerialPorts).unwrap();
    let text = summary(&setup);
    assert_eq!(
        text,
        "Configuration: /machines/g3.cfg\n\
         CPU:           WDC 65C02, 6.125 MHz\n\
         Memory map:\n\
         \x20 $0000-$3FFF  MBANK window, 8 banks\n\
         \x20 $4000-$7FFF  RAM BANK 0\n\
         \x20 $8200-$82FF  MBANK register\n\
         \x20 $8400-$FFFF  ROM ../bios/bios.0 from offset $0400\n\
         Program:       programs/hello.com into bank 2: 2 segments, 4 bytes\n\
         Labels:        1\n\
         Reset vector:  $8400\n"
    );
}

#[test]
fn frequencies_are_formatted_for_people() {
    use super::build::format_frequency;
    assert_eq!(format_frequency(6_125_000), "6.125 MHz");
    assert_eq!(format_frequency(1_000_000), "1 MHz");
    assert_eq!(format_frequency(1_843_200), "1.8432 MHz");
    assert_eq!(format_frequency(500_000), "500 kHz");
    assert_eq!(format_frequency(999), "999 Hz");
}

#[test]
fn via_is_built_and_described() {
    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        "CPU 65C02\n$0000-$7FFF RAM\n$8000 - $80FF VIA ; system timer\n$8400-$FFFF ROM ../bios/bios.0 OFFSET $400\n",
    );
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let devices: Vec<_> = setup.machine.bus().devices().collect();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].range, range(0x8000, 0x80FF));
    assert!(
        devices[0]
            .device
            .as_any()
            .downcast_ref::<crate::devices::Via>()
            .is_some()
    );
    assert!(summary(&setup).contains("  $8000-$80FF  6522 VIA\n"));
}

#[test]
fn ports_pia_and_cia_are_built_and_described() {
    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        "CPU 65C02\n$0000-$7FFF RAM\n$8300-$8300 PORT_IN\n$8301-$8301 port_out ; LEDs\n\
         $8304-$8307 PIA\n$8310-$831F CIA\n\
         $8400-$FFFF ROM ../bios/bios.0 OFFSET $400\n",
    );
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let names: Vec<&str> = setup
        .machine
        .bus()
        .devices()
        .map(|entry| entry.device.name())
        .collect();
    assert_eq!(names, ["PORT_IN", "PORT_OUT", "6520 PIA", "6526 CIA"]);
    let text = summary(&setup);
    assert!(text.contains("  $8300-$8300  PORT_IN\n"), "{text}");
    assert!(text.contains("  $8301-$8301  PORT_OUT\n"), "{text}");
    assert!(text.contains("  $8304-$8307  6520 PIA\n"), "{text}");
    assert!(text.contains("  $8310-$831F  6526 CIA\n"), "{text}");
}

#[test]
fn acia_parameters() {
    let config = parse(
        "CPU 65C02\n\
         $8100 - $81FF ACIA\n\
         $8200 - $82FF ACIA /dev/serial/by-id/usb-1a86_USB_Serial-if00-port0\n\
         $8300 - $83FF ACIA \"/dev/my port\" baud 19200\n",
    )
    .unwrap();
    let kinds: Vec<&DeviceKind> = config
        .items
        .iter()
        .map(|item| match &item.value {
            MapItem::Device { kind, .. } => kind,
            other => panic!("expected a device, got {other:?}"),
        })
        .collect();
    assert_eq!(
        kinds[0],
        &DeviceKind::Acia {
            device: None,
            baud: None
        }
    );
    let DeviceKind::Acia { device, baud } = kinds[1] else {
        panic!()
    };
    assert_eq!(
        device.as_ref().unwrap().written,
        "/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0"
    );
    assert_eq!(*baud, None);
    let DeviceKind::Acia { device, baud } = kinds[2] else {
        panic!()
    };
    assert_eq!(device.as_ref().unwrap().written, "/dev/my port");
    assert_eq!(*baud, Some(19200));
}

#[test]
fn acia_with_terminal_is_built() {
    use crate::devices::Acia;
    use crate::serial::TerminalLink;

    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        "CPU 65C02\nCLOCK 6.125MHz\n$0000-$7FFF RAM\n$8100 - $81FF ACIA\n$8400-$FFFF ROM ../bios/bios.0 OFFSET $400\n",
    );
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let entry = setup.machine.bus().devices().next().unwrap();
    let acia = entry.device.as_any().downcast_ref::<Acia>().unwrap();
    assert!(
        acia.link()
            .as_any()
            .downcast_ref::<TerminalLink>()
            .is_some()
    );
    assert!(summary(&setup).contains("  $8100-$81FF  6551 ACIA, terminal\n"));
}

#[test]
fn acia_clock_defaults_to_1_mhz() {
    use crate::devices::Acia;
    use crate::devices::acia::reg;

    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        "CPU 65C02\n$8100 - $81FF ACIA\n$8400-$FFFF ROM ../bios/bios.0 OFFSET $400\n",
    );
    let mut setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let item = setup.machine.bus().devices().next().unwrap().item;
    let device = setup.machine.bus_mut().device_mut(item).unwrap();
    device.write(reg::CONTROL, 0x1E); // 9600 baud, 8N1
    let acia = device.as_any().downcast_ref::<Acia>().unwrap();
    assert_eq!(acia.frame_cycles(), 1042, "10 bits at 9600 baud and 1 MHz");
}

/// Serial devices for the tests: records what was opened; `/dev/missing`
/// does not exist.
#[derive(Default)]
struct FakePorts(RefCell<Vec<(PathBuf, Option<u32>)>>);

/// The link of a fake serial device.
struct FakePortLink;

impl crate::serial::SerialLink for FakePortLink {
    fn send(&mut self, _byte: u8) {}

    fn receive(&mut self) -> Option<u8> {
        None
    }

    fn configure(&mut self, _settings: crate::serial::LineSettings) -> Option<String> {
        None
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl crate::serial::SerialPorts for FakePorts {
    fn open(
        &self,
        path: &Path,
        fixed_baud: Option<u32>,
    ) -> Result<Box<dyn crate::serial::SerialLink>, String> {
        if path == Path::new("/dev/missing") {
            return Err("does not exist".to_string());
        }
        self.0.borrow_mut().push((path.to_path_buf(), fixed_baud));
        Ok(Box::new(FakePortLink))
    }
}

#[test]
fn acia_opens_its_serial_device() {
    use crate::devices::Acia;

    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        "CPU 65C02\n\
         $8100 - $81FF ACIA /dev/serial/by-id/usb-FTDI-if00-port0\n\
         $8200 - $82FF ACIA ../dev/fake BAUD 115200\n",
    );
    let ports = FakePorts::default();
    let setup = power_on(&options(), &files, &ports).unwrap();
    assert_eq!(
        *ports.0.borrow(),
        [
            (PathBuf::from("/dev/serial/by-id/usb-FTDI-if00-port0"), None),
            (PathBuf::from("/machines/../dev/fake"), Some(115_200)),
        ]
    );
    let entry = setup.machine.bus().devices().next().unwrap();
    let acia = entry.device.as_any().downcast_ref::<Acia>().unwrap();
    assert!(
        acia.link()
            .as_any()
            .downcast_ref::<FakePortLink>()
            .is_some()
    );
    let text = summary(&setup);
    assert!(
        text.contains("  $8100-$81FF  6551 ACIA, /dev/serial/by-id/usb-FTDI-if00-port0\n"),
        "{text}"
    );
    assert!(
        text.contains("  $8200-$82FF  6551 ACIA, ../dev/fake at 115200 baud\n"),
        "{text}"
    );
}

#[test]
fn serial_device_errors_name_the_line() {
    let mut files = g3_files();
    files.add(CONFIG_FILE, "CPU 65C02\n$8100 - $81FF ACIA /dev/missing\n");
    let error = match power_on(&options(), &files, &FakePorts::default()) {
        Ok(_) => panic!("power-on must fail"),
        Err(error) => error.to_string(),
    };
    assert_eq!(
        error,
        "/machines/g3.cfg:2: serial device `/dev/missing`: does not exist"
    );
    assert_eq!(
        power_on_error(&options(), &files),
        "/machines/g3.cfg:2: serial device `/dev/missing`: serial devices are not available here",
        "NoSerialPorts"
    );
}

// ---------------------------------------------------------------------------
// VGA areas

/// A 2048-byte font where every byte is its offset times 3.
fn font_file() -> Vec<u8> {
    (0..2048).map(|i| (i * 3) as u8).collect()
}

/// The reference machine with the VGA areas (specification, section 4.5).
const G3_VGA: &str = "\
CPU 65C02
$8200 - $82FF MBANK $07 $0000 - $3FFF
$4000 - $7FFF RAM BANK 0
$8400 - $FFFF ROM ../bios/bios.0 OFFSET $0400
$6800 - $6FFF VGA_TEXT
$7000 - $77FF vga_fg
$7800 - $7FFF VGA_BG
$F000 - $F7FF VGA_FONT \"fonts/8x8 font.bin\" ; quoted, with a space
";

#[test]
fn vga_areas_are_parsed() {
    use crate::devices::VgaArea;

    let config = parse(G3_VGA).unwrap();
    let vga: Vec<(AddressRange, VgaArea, Option<String>)> = config
        .items
        .iter()
        .filter_map(|item| match &item.value {
            MapItem::Vga { range, area, font } => Some((
                *range,
                *area,
                font.as_ref().map(|file| file.written.clone()),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        vga,
        [
            (range(0x6800, 0x6FFF), VgaArea::Text, None),
            (range(0x7000, 0x77FF), VgaArea::Foreground, None),
            (range(0x7800, 0x7FFF), VgaArea::Background, None),
            (
                range(0xF000, 0xF7FF),
                VgaArea::Font,
                Some("fonts/8x8 font.bin".to_string())
            ),
        ]
    );
    assert_eq!(
        parse("CPU 6502\n$F000-$F7FF VGA_FONT").unwrap().items[0].value,
        MapItem::Vga {
            range: range(0xF000, 0xF7FF),
            area: VgaArea::Font,
            font: None
        },
        "the font file is optional"
    );
}

/// [`g3_files`] with the configuration [`G3_VGA`], using `font_line` as the
/// `VGA_FONT` line.
fn g3_vga_files(font_line: &str) -> MemoryFiles {
    let mut files = g3_files();
    let text: String = G3_VGA
        .lines()
        .map(|line| {
            if line.contains("VGA_FONT") {
                font_line
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    files.add(CONFIG_FILE, text);
    files.add("/machines/fonts/font.bin", font_file());
    files
}

#[test]
fn vga_font_file_is_the_power_on_font() {
    use crate::devices::VgaArea;

    let files = g3_vga_files("$F000 - $F7FF VGA_FONT fonts/font.bin");
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let vga = setup.machine.bus().vga().unwrap();
    assert_eq!(vga.area(VgaArea::Font)[..], font_file()[..]);
    assert_eq!(vga.area(VgaArea::Foreground)[0], 0xFF);
    let text = summary(&setup);
    assert!(text.contains("  $6800-$6FFF  VGA_TEXT\n"), "{text}");
    assert!(text.contains("  $7000-$77FF  VGA_FG\n"), "{text}");
    assert!(text.contains("  $7800-$7FFF  VGA_BG\n"), "{text}");
    assert!(
        text.contains("  $F000-$F7FF  VGA_FONT, font fonts/font.bin\n"),
        "{text}"
    );
}

#[test]
fn vga_font_without_a_file_starts_empty() {
    use crate::devices::VgaArea;

    let files = g3_vga_files("$F000 - $F7FF VGA_FONT");
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let vga = setup.machine.bus().vga().unwrap();
    assert!(vga.area(VgaArea::Font).iter().all(|&byte| byte == 0));
    assert!(summary(&setup).contains("  $F000-$F7FF  VGA_FONT\n"));
}

#[test]
fn vga_errors_name_the_line() {
    let cases = [
        (
            "$F000 - $F7FF VGA_FONT fonts/none.bin",
            "/machines/g3.cfg:8: font file `fonts/none.bin`: file not found",
        ),
        (
            "$F000 - $F7FF VGA_FONT ../bios/bios.0",
            "/machines/g3.cfg:8: font file `../bios/bios.0`: a font file must have 2048 bytes (256 characters of 8 bytes), this one has 32768",
        ),
        (
            "$F800 - $FFFF VGA_TEXT",
            "/machines/g3.cfg:8: only one VGA_TEXT is allowed",
        ),
        (
            "$F400 - $FBFF VGA_FONT",
            "/machines/g3.cfg:8: start address $F400 is not aligned to the device size $0800",
        ),
        (
            "$8000 - $87FF VGA_FONT",
            "/machines/g3.cfg:8: overlaps MBANK $8200-$82FF",
        ),
    ];
    for (font_line, message) in cases {
        let files = g3_vga_files(font_line);
        assert_eq!(
            power_on_error(&options(), &files),
            message,
            "line: {font_line}"
        );
    }
}

#[test]
fn program_loaded_into_a_vga_area_reaches_video_ram() {
    use crate::devices::VgaArea;

    let mut files = g3_vga_files("$F000 - $F7FF VGA_FONT");
    // One segment "HI" at $6800-$6801.
    files.add(
        "/tmp/hello.com",
        vec![0xFF, 0xFF, 0x00, 0x68, 0x01, 0x68, b'H', b'I'],
    );
    let mut options = options();
    options.loads.push(CommandLineLoad {
        file: PathBuf::from("/tmp/hello.com"),
        bank: Some(0),
        argument: "--load /tmp/hello.com:0".to_string(),
    });
    let setup = power_on(&options, &files, &NoSerialPorts).unwrap();
    let bus = setup.machine.bus();
    assert_eq!(&bus.vga().unwrap().area(VgaArea::Text)[..2], b"HI");
    assert_eq!(bus.peek(0x6800), b'H');
}

// ---------------------------------------------------------------------------
// STIMULI

/// The reference-like machine with a VIA at `$8000` and `STIMULI kbd.stim`.
fn files_with_stimuli(stimuli: &str) -> MemoryFiles {
    let mut files = g3_files();
    files.add(
        CONFIG_FILE,
        format!("{G3}$8000 - $80FF VIA\nSTIMULI stimuli/kbd.stim\n"),
    );
    files.add("/machines/stimuli/kbd.stim", stimuli);
    files
}

#[test]
fn stimuli_are_started_at_power_on() {
    let config = parse("CPU 6502\nstimuli \"my kbd.stim\"\n").unwrap();
    let stimuli = config.stimuli.unwrap();
    assert_eq!(
        (stimuli.line, stimuli.value.written.as_str()),
        (2, "my kbd.stim")
    );
    assert_eq!(
        error_of("CPU 6502\nSTIMULI a.stim\nSTIMULI b.stim"),
        "/machines/g3.cfg:3: STIMULI given twice (first on line 2)"
    );

    let files = files_with_stimuli("$device $8000\nPA = 0x41\n#1000\nPA = 0\n");
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let generator = setup.machine.generator().expect("a generator");
    assert!(generator.is_running());
    assert_eq!(generator.path(), Path::new("/machines/stimuli/kbd.stim"));
    let via = setup
        .machine
        .bus()
        .devices()
        .find(|entry| entry.device.name() == "6522 VIA")
        .unwrap();
    // The first line runs with the first instruction.
    assert_eq!(via.device.pin_levels() & 0xFF, 0xFF, "not yet");
    assert!(summary(&setup).contains("Stimuli:       stimuli/kbd.stim (started at power-on)\n"));
}

#[test]
fn mistakes_in_the_stimuli_file_stop_the_power_on() {
    let files = files_with_stimuli("$device $8000\nPZ = 1\n#x\n");
    assert_eq!(
        power_on_error(&options(), &files),
        "/machines/g3.cfg:13: stimuli file `stimuli/kbd.stim`: kbd.stim, line 3: `#x` is not a delay: `#20` (cycles) or `#20us`"
    );
    let files = files_with_stimuli("$device $8000\nPZ = 1\n");
    assert_eq!(
        power_on_error(&options(), &files),
        "/machines/g3.cfg:13: stimuli file `stimuli/kbd.stim`: kbd.stim, line 2: 6522 VIA ($8000-$80FF) has no pin or port `PZ`"
    );
}

#[test]
fn labels_above_ffff_are_left_out_with_a_warning() {
    let mut files = g3_files();
    files.add(
        "/machines/../bios/bios.lbl",
        "al 008400 .START\nal 5D75C8 .CPU_FREQ\n",
    );
    files.add("/extra.lbl", "al 010000 .BIG\n");
    let mut options = options();
    options.labels.push(PathBuf::from("/extra.lbl"));
    let setup = power_on(&options, &files, &NoSerialPorts).unwrap();
    assert_eq!(setup.labels.address_of("START"), Some(0x8400));
    assert_eq!(setup.labels.address_of("CPU_FREQ"), None);
    assert_eq!(
        setup.warnings,
        [
            "label file `../bios/bios.lbl`, line 2: `CPU_FREQ` = $5D75C8 exceeds $FFFF: a constant, not an address; left out",
            "label file `/extra.lbl`, line 1: `BIG` = $10000 exceeds $FFFF: a constant, not an address; left out"
        ]
    );
}

// ---------------------------------------------------------------------------
// KEYPAD

/// The reference-like machine with a VIA at `$8000` and `more` lines.
fn files_with(more: &str) -> MemoryFiles {
    let mut files = g3_files();
    files.add(CONFIG_FILE, format!("{G3}$8000 - $80FF VIA\n{more}"));
    files
}

const HEX_KEYPAD: &str = "KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW \\\n\
    ; the columns \n\
    COLUMNS $8000 PB4-PB7 LOW \\\n\
    KEYS \"1 2 3 A\" \"4 5 6 B\" \"7 8 9 C\" \"E 0 F D\"\n";

#[test]
fn a_keypad_on_continued_lines() {
    let setup = power_on(&options(), &files_with(HEX_KEYPAD), &NoSerialPorts).unwrap();
    let keypads = setup.machine.keypads();
    assert_eq!(keypads.len(), 1);
    assert_eq!(keypads[0].setup().keys.len(), 16);
    assert!(summary(&setup).contains(
        "Keypad:        4x4, 16 keys, 0 extra: a row is active while its pin (PB0, PB1, PB2, PB3) of 6522 VIA ($8000-$80FF) is low;"
    ));
}

#[test]
fn keypad_mistakes_name_the_first_line_of_the_item() {
    let line = G3.lines().count() + 2;
    let text = HEX_KEYPAD.replace("PB4-PB7", "PB4-PB6");
    assert_eq!(
        power_on_error(&options(), &files_with(&text)),
        format!("/machines/g3.cfg:{line}: `COLUMNS` has 3 pins for 4 columns")
    );
    let text = HEX_KEYPAD.replace("PB4-PB7", "PB4-PB6 IRQ");
    assert_eq!(
        power_on_error(&options(), &files_with(&text)),
        format!(
            "/machines/g3.cfg:{line}: KEYPAD: `IRQ` of 6522 VIA ($8000-$80FF) cannot be driven: the device drives it itself"
        )
    );
    let twice = format!("{HEX_KEYPAD}{}", HEX_KEYPAD.replace("PB0-PB3", "PA0-PA3"));
    assert_eq!(
        power_on_error(&options(), &files_with(&twice)),
        format!(
            "/machines/g3.cfg:{}: KEYPAD: a column pin belongs to another keypad already",
            line + 4
        )
    );
    assert_eq!(
        power_on_error(&options(), &files_with("KEYPAD 4x4 \\\n")),
        format!(
            "/machines/g3.cfg:{line}: the item goes on with `\\` at the end of a line, but the file ends"
        )
    );
}

// ---------------------------------------------------------------------------
// DISPLAY7

const DISPLAY: &str = "DISPLAY7 8 SEGMENTS $8000 PA0-PA7 LOW \\\n\
    DIGITS $8000 PB0-PB2 DECODER 7-0 GROUPS 4 4\n";

#[test]
fn a_display_shares_its_pins_with_a_keypad() {
    let both = format!("{HEX_KEYPAD}{DISPLAY}");
    let setup = power_on(&options(), &files_with(&both), &NoSerialPorts).unwrap();
    let displays = setup.machine.displays();
    assert_eq!(displays.len(), 1);
    assert_eq!(displays[0].setup().groups, [4, 4]);
    assert!(summary(&setup).contains(
        "Display:       8 digits, 8 segments: digit d is selected while PB0, PB1, PB2 of 6522 VIA ($8000-$80FF) (bit 0 first) hold 7 - d;"
    ));
}

#[test]
fn display_mistakes_name_the_first_line_of_the_item() {
    let line = G3.lines().count() + 2;
    assert_eq!(
        power_on_error(
            &options(),
            &files_with(&DISPLAY.replace("PA0-PA7", "PA0-PA5"))
        ),
        format!("/machines/g3.cfg:{line}: `SEGMENTS` has 6 pins: 7 (a-g) or 8 (a-g, dp)")
    );
    assert_eq!(
        power_on_error(
            &options(),
            &files_with(&DISPLAY.replace("PB0-PB2", "PB0 PB1 PX2"))
        ),
        format!("/machines/g3.cfg:{line}: DISPLAY7: 6522 VIA ($8000-$80FF) has no pin `PX2`")
    );
}

// ---------------------------------------------------------------------------
// RIOT6530 and MIRROR

/// The core of a KIM-1: two 6530s, RAM and the mirror of the 8 KB.
const KIM: &str = "CPU 6502\nCLOCK 1MHz\n\
    $0000 - $03FF RAM\n\
    $1700 - $173F RIOT6530 K003 IO CS PB6 IRQ\n\
    $1740 - $177F riot6530 K002 io cs pb6\n\
    $1780 - $17BF RIOT6530 K003 RAM\n\
    $17C0 - $17FF RIOT6530 K002 RAM\n\
    $1800 - $1BFF RIOT6530 K003 ROM 003.bin\n\
    $1C00 - $1FFF RIOT6530 K002 ROM 002.bin\n\
    $2000 - $FFFF MIRROR $0000 - $1FFF\n";

fn kim_files(config: &str) -> MemoryFiles {
    let mut files = MemoryFiles::default();
    files.add(CONFIG_FILE, config);
    let rom = |fill: u8| {
        let mut rom = vec![fill; 0x400];
        rom[0x3FC] = 0x22; // RST vector of the 002: $1C22
        rom[0x3FD] = 0x1C;
        rom
    };
    files.add("/machines/002.bin", rom(0x02));
    files.add("/machines/003.bin", rom(0x03));
    files
}

#[test]
fn a_6530_by_its_parts_and_the_vectors_through_the_mirror() {
    let setup = power_on(&options(), &kim_files(KIM), &NoSerialPorts).unwrap();
    let bus = setup.machine.bus();
    assert_eq!(bus.peek(0x1C00), 0x02);
    assert_eq!(bus.peek(0x1800), 0x03);
    // The vectors at $FFFA-$FFFF come from $1FFA-$1FFF.
    assert_eq!(bus.peek(0xFFFC), 0x22);
    assert_eq!(bus.peek(0xFFFD), 0x1C);
    assert_eq!(setup.machine.cpu().registers().pc, 0x1C22);
    let names: Vec<&str> = bus.devices().map(|entry| entry.device.name()).collect();
    assert_eq!(names, ["6530 RRIOT K003", "6530 RRIOT K002"]);
    let summary = summary(&setup);
    for line in [
        "$1700-$173F  6530 RRIOT K003: ports and timer, PB6 chip select, PB7 to IRQ",
        "$1740-$177F  6530 RRIOT K002: ports and timer, PB6 chip select",
        "$1780-$17BF  6530 RRIOT K003: RAM, 64 bytes",
        "$1C00-$1FFF  6530 RRIOT K002: ROM 002.bin",
        "$2000-$FFFF  MIRROR of $0000-$1FFF",
    ] {
        assert!(summary.contains(line), "{line}\n{summary}");
    }
}

#[test]
fn the_parts_repeat_over_larger_ranges() {
    let config = KIM
        .replace(
            "$17C0 - $17FF RIOT6530 K002 RAM",
            "$1600 - $16FF RIOT6530 K002 RAM",
        )
        .replace("$1800 - $1BFF RIOT6530 K003 ROM 003.bin\n", "")
        .replace(
            "$1C00 - $1FFF RIOT6530 K002 ROM",
            "$1800 - $1FFF RIOT6530 K002 ROM",
        );
    let mut setup = power_on(&options(), &kim_files(&config), &NoSerialPorts).unwrap();
    let bus = setup.machine.bus_mut();
    assert_eq!(bus.peek(0x1BFC), 0x22, "1 KB of ROM repeats");
    assert_eq!(bus.peek(0x1FFC), 0x22);
    bus.write(0x1600, 0x42);
    assert_eq!(bus.peek(0x1640), 0x42, "64 bytes of RAM repeat");
    assert_eq!(bus.peek(0x16C0), 0x42);
    assert_eq!(bus.peek(0x3640), 0x42, "and through the mirror");
    // The 16 registers repeat over the 64 bytes of the I/O part.
    bus.write(0x1741, 0xFF); // PADD of the 002
    assert_eq!(bus.peek(0x1751), 0xFF);
    assert_eq!(bus.peek(0xF751), 0xFF);
}

#[test]
fn mistakes_in_6530_parts_and_mirrors() {
    let line_of = |text: &str| KIM.lines().position(|line| line.contains(text)).unwrap() + 1;
    let error = |config: String| power_on_error(&options(), &kim_files(&config));
    assert_eq!(
        error(KIM.replace("K003 RAM", "K002 RAM")),
        format!(
            "/machines/g3.cfg:{}: the RAM of RIOT6530 `K002` is given twice (first on line {})",
            line_of("$17C0"),
            line_of("$1780")
        )
    );
    assert!(error(KIM.replace("CS PB6 IRQ", "CS PB7")).ends_with("`CS` is followed by PB5 or PB6"));
    assert!(
        error(KIM.replace("CS PB6 IRQ", "IRQ NMI"))
            .ends_with("PB7 is wired to IRQ or to NMI, not both")
    );
    assert!(
        error(KIM.replace("K003 ROM 003.bin", "K003 EPROM"))
            .contains("RIOT6530 needs the name of the chip and its part")
    );
    assert_eq!(
        error(KIM.replace(
            "$1780 - $17BF RIOT6530 K003 RAM",
            "$1790 - $17BF RIOT6530 K003 RAM"
        )),
        format!(
            "/machines/g3.cfg:{}: start address $1790 is not aligned to the device size $0040",
            line_of("$1780")
        )
    );
    assert_eq!(
        error(KIM.replace("MIRROR $0000 - $1FFF", "MIRROR $0000 - $2FFF")),
        format!(
            "/machines/g3.cfg:{}: the mirrored addresses lie in the range of the MIRROR",
            line_of("MIRROR")
        )
    );
    assert_eq!(
        error(KIM.replace(
            "$2000 - $FFFF MIRROR $0000 - $1FFF",
            "$2000 - $3FFF MIRROR $0000 - $1FFF\n$4000 - $5FFF MIRROR $2000 - $3FFF"
        )),
        format!(
            "/machines/g3.cfg:{}: the mirrored addresses lie in the MIRROR $2000-$3FFF; mirror the item itself",
            line_of("MIRROR") + 1
        )
    );
    assert_eq!(
        error(KIM.replace("$2000 - $FFFF MIRROR", "$1F00 - $FFFF MIRROR")),
        format!(
            "/machines/g3.cfg:{}: the mirrored addresses lie in the range of the MIRROR",
            line_of("MIRROR")
        )
    );
    assert_eq!(
        error_of("$0000 - $03FF RIOT6532 A RAM"),
        "/machines/g3.cfg:1: RIOT6532 is not implemented yet (deferred, see todo.md)"
    );
}

/// The configuration files of the repository (not the linker's `.ld.cfg`).
fn repository_configurations() -> Vec<PathBuf> {
    fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() && name != "target" && !name.starts_with('.') {
                walk(&path, files);
            } else if name.ends_with(".cfg") && !name.ends_with(".ld.cfg") {
                files.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    walk(&root.join("machines"), &mut files);
    walk(&root.join("crates"), &mut files);
    files.sort();
    files
}

#[test]
fn every_configuration_is_kept_by_the_document_and_its_items_read_alone() {
    let files = repository_configurations();
    assert!(files.len() >= 10, "{files:?}");
    for file in files {
        let name = file.display();
        let text = std::fs::read_to_string(&file).unwrap();
        let document = document::ConfigDocument::new(&text);
        assert_eq!(document.text(), text, "{name}");
        let Ok(config) = parse_config(&text, &file) else {
            continue;
        };
        let mut items = Vec::new();
        let mut labels = Vec::new();
        let mut debug_infos = Vec::new();
        let mut loads = Vec::new();
        let mut keypads = Vec::new();
        let mut displays = Vec::new();
        for entry in document.entries() {
            match parse_item(&entry.text, &file).unwrap_or_else(|error| panic!("{name}: {error}")) {
                ParsedItem::Cpu(cpu) => assert_eq!(cpu, config.cpu, "{name}"),
                ParsedItem::Clock(hz) => assert_eq!(Some(hz), config.clock_hz, "{name}"),
                ParsedItem::VgaScale(scale) => assert_eq!(scale, config.vga_scale, "{name}"),
                ParsedItem::Stimuli(path) => {
                    assert_eq!(Some(path), config.stimuli.clone().map(|s| s.value));
                }
                ParsedItem::Labels(path) => labels.push(path),
                ParsedItem::DebugInfo(path) => debug_infos.push(path),
                ParsedItem::Load(load) => loads.push(load),
                ParsedItem::Keypad(keypad) => keypads.push(keypad),
                ParsedItem::Display7(display) => displays.push(display),
                ParsedItem::Map(item) => items.push(item),
            }
        }
        let values = |located: &[Located<MapItem>]| {
            located
                .iter()
                .map(|item| item.value.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(items, values(&config.items), "{name}");
        let labels_of: Vec<ConfigPath> = config.labels.iter().map(|l| l.value.clone()).collect();
        assert_eq!(labels, labels_of, "{name}");
        let debug_of: Vec<ConfigPath> =
            config.debug_infos.iter().map(|d| d.value.clone()).collect();
        assert_eq!(debug_infos, debug_of, "{name}");
        let loads_of: Vec<LoadItem> = config.loads.iter().map(|l| l.value.clone()).collect();
        assert_eq!(loads, loads_of, "{name}");
        let keypads_of: Vec<KeypadConfig> =
            config.keypads.iter().map(|k| k.value.clone()).collect();
        assert_eq!(keypads, keypads_of, "{name}");
        let displays_of: Vec<Display7Config> =
            config.displays.iter().map(|d| d.value.clone()).collect();
        assert_eq!(displays, displays_of, "{name}");
    }
}

#[test]
fn an_item_read_alone() {
    let file = Path::new("/m/machine.cfg");
    assert_eq!(
        parse_item("CPU 65C02", file),
        Ok(ParsedItem::Cpu(CpuKind::Wdc65c02))
    );
    assert_eq!(
        parse_item("clock 1MHz", file),
        Ok(ParsedItem::Clock(1_000_000))
    );
    assert_eq!(
        parse_item("$8000 - $80FF VIA", file),
        Ok(ParsedItem::Map(MapItem::Device {
            range: range(0x8000, 0x80FF),
            kind: DeviceKind::Via
        }))
    );
    match parse_item("LOAD \"a b.com\" BANK 2", file) {
        Ok(ParsedItem::Load(load)) => {
            assert_eq!(load.file.resolved, Path::new("/m/a b.com"));
            assert_eq!(load.bank, Some(2));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        parse_item("$8000 - $7FFF RAM", file),
        Err("the range $8000 - $7FFF ends before it starts".to_string())
    );
    assert_eq!(parse_item("  ", file), Err("the item is empty".to_string()));
    assert!(
        parse_item("SPEED 2", file)
            .unwrap_err()
            .starts_with("unknown item `SPEED`")
    );
}

/// A debug file of ld65 with one source line at `$8400` and the label
/// `main` there.
const DEBUG_FILE: &str = "\
version\tmajor=2,minor=0
file\tid=0,name=\"main.s\",size=10,mtime=0x1,mod=0
line\tid=0,file=0,line=4,span=0
seg\tid=0,name=\"CODE\",start=0x008400,size=0x0003,addrsize=absolute,type=ro
span\tid=0,seg=0,start=0,size=3
sym\tid=0,name=\"main\",addrsize=absolute,scope=0,def=1,val=0x8400,seg=0,type=lab
";

#[test]
fn debug_files_of_the_configuration_and_the_command_line() {
    let mut files = g3_files();
    let config = G3.replace(
        "LABELS ../bios/bios.lbl",
        "LABELS ../bios/bios.lbl\nDEBUGINFO ../bios/bios.dbg",
    );
    files.add(CONFIG_FILE, config.as_str());
    files.add("/machines/../bios/bios.dbg", DEBUG_FILE);
    files.add(
        "/work/other.dbg",
        DEBUG_FILE.replace("main", "other").as_str(),
    );
    let mut startup = options();
    startup.debug_infos.push(PathBuf::from("/work/other.dbg"));
    let setup = power_on(&startup, &files, &NoSerialPorts).unwrap();
    assert_eq!(setup.config.debug_infos.len(), 1);
    let written: Vec<&str> = setup
        .debug_infos
        .iter()
        .map(|debug| debug.written.as_str())
        .collect();
    assert_eq!(written, ["../bios/bios.dbg", "/work/other.dbg"]);
    assert_eq!(
        setup.debug_infos[0].path,
        Path::new("/machines/../bios/bios.dbg")
    );
    assert_eq!(
        setup.debug_infos[0]
            .info
            .line_at(0x8401)
            .map(|line| line.line),
        Some(4)
    );
    // Their labels join those of the label file.
    assert_eq!(setup.labels.address_of("START"), Some(0x8400));
    assert_eq!(setup.labels.address_of("main"), Some(0x8400));
    assert_eq!(setup.labels.address_of("other"), Some(0x8400));
    assert!(summary(&setup).contains("Debug file:    ../bios/bios.dbg (1 source files, 1 lines)"));

    // A debug file that cannot be read: the error names it and its line.
    files.add("/machines/../bios/bios.dbg", "al 008400 .START\n");
    let Err(error) = power_on(&options(), &files, &NoSerialPorts) else {
        panic!("the debug file must be rejected");
    };
    assert_eq!(
        error.to_string(),
        "/machines/g3.cfg:11: debug file `../bios/bios.dbg`: not a debug file of ld65 (no `version`)"
    );
    files.add("/machines/../bios/bios.dbg", DEBUG_FILE);
    let mut startup = options();
    startup.debug_infos.push(PathBuf::from("/nowhere.dbg"));
    let Err(error) = power_on(&startup, &files, &NoSerialPorts) else {
        panic!("the missing debug file must be rejected");
    };
    assert!(
        error
            .to_string()
            .starts_with("command line `--dbg /nowhere.dbg`: "),
        "{error}"
    );
    assert_eq!(
        parse_item("DEBUGINFO a.dbg", Path::new("/m/x.cfg"))
            .map(|item| matches!(item, ParsedItem::DebugInfo(_))),
        Ok(true)
    );
}

#[test]
fn the_symbols_of_a_machine_give_source_lines() {
    use crate::debugger::{Location, Resolve};
    let mut files = g3_files();
    let config = G3.replace(
        "LABELS ../bios/bios.lbl",
        "LABELS ../bios/bios.lbl\nDEBUGINFO ../bios/bios.dbg",
    );
    files.add(CONFIG_FILE, config.as_str());
    // Line 4 at $8400, line 9 in two places.
    let debug = DEBUG_FILE.replace(
        "line\tid=0,file=0,line=4,span=0\n",
        "line\tid=0,file=0,line=4,span=0\nline\tid=1,file=0,line=9,span=1+2\n",
    ) + "span\tid=1,seg=0,start=1,size=1\nspan\tid=2,seg=0,start=2,size=1\n";
    files.add("/machines/../bios/bios.dbg", debug.as_str());
    let setup = power_on(&options(), &files, &NoSerialPorts).unwrap();
    let symbols = setup.symbols();
    assert_eq!(symbols.label("main"), Some(0x8400));
    assert_eq!(symbols.line("main.s", 4), [0x8400]);
    assert_eq!(symbols.line("main.s", 9), [0x8401, 0x8402]);
    assert_eq!(symbols.line("main.s", 5), Vec::<u16>::new());
    assert_eq!(
        symbols.line_with_code("main.s", 5),
        Some(("main.s".to_string(), 9))
    );
    assert_eq!(symbols.line_with_code("main.s", 10), None);
    assert_eq!(symbols.line_with_code("other.s", 1), None);
    let source = Location::Source {
        file: "main.s".to_string(),
        line: 9,
    };
    assert_eq!(source.addresses(&symbols), [0x8401, 0x8402]);
    let starts = line_starts(&setup.debug_infos);
    assert!(starts.contains(0x8400) && starts.contains(0x8402) && !starts.contains(0x8403));
}

#[test]
fn stepping_by_lines_stops_at_their_starts_and_in_code_without_lines() {
    let debug = LoadedDebugInfo {
        written: "bios.dbg".to_string(),
        path: PathBuf::from("/bios.dbg"),
        info: crate::formats::parse_debug_info(DEBUG_FILE).unwrap(),
    };
    // Line 4: $8400-$8402.
    let stops = line_stops(std::slice::from_ref(&debug));
    assert!(stops.contains(0x8400), "the start of the line");
    assert!(
        !stops.contains(0x8401) && !stops.contains(0x8402),
        "inside it"
    );
    assert!(stops.contains(0x8403) && stops.contains(0x0000) && stops.contains(0xFFFF));
    let none = line_stops(&[]);
    assert!(none.contains(0x8401), "without lines every instruction");
}
