//! VGA4 on the whole reference machine, built from a configuration file:
//! the BIOS's font copy through ROM, text and colours written by the CPU,
//! and the picture they make.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use sbc_core::config::{FileSource, StartupOptions, power_on};
use sbc_core::cpu::{Halt, Step};
use sbc_core::devices::vga::{AREA_SIZE, HEIGHT, WIDTH, rgba};
use sbc_core::devices::{Vga, VgaArea};
use sbc_core::machine::Machine;
use sbc_core::serial::NoSerialPorts;

/// Files in memory instead of on disk.
#[derive(Default)]
struct MemoryFiles(HashMap<PathBuf, Vec<u8>>);

impl FileSource for MemoryFiles {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "file not found"))
    }
}

/// The reference machine of the specification (section 4.5), with the
/// ACIA connected to the terminal.
const CONFIG: &str = "\
CPU   65C02
CLOCK 6.125MHz
$8200 - $82FF MBANK $07 $0000 - $3FFF
$4000 - $7FFF RAM BANK 0
$8000 - $80FF VIA
$8100 - $81FF ACIA
$8400 - $FFFF ROM bios.bin OFFSET $0400
$6800 - $6FFF VGA_TEXT
$7000 - $77FF VGA_FG
$7800 - $7FFF VGA_BG
$F000 - $F7FF VGA_FONT          ; filled by the program, as by the BIOS
";

/// Glyph of `A`: rows from the top, bit 7 is the leftmost pixel.
const GLYPH_A: [u8; 8] = [0x18, 0x24, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x00];

/// The program at `$8400`. It copies the font with the loop of the BIOS's
/// `cpy_2k_mem($F0, $F0)` (read `$F000-$F7FF`, write the same bytes back),
/// then writes `A` in red on blue into the top left cell and `A` in green
/// into the bottom right cell (1199), and stops.
const PROGRAM: [u8; 57] = [
    0xA2, 0xFF, // 8400 LDX #$FF
    0x9A, // 8402 TXS
    0x64, 0x10, // 8403 STZ tmp1        ; from $F000
    0x64, 0x12, // 8405 STZ tmp2        ; to $F000
    0xA9, 0xF0, // 8407 LDA #$F0
    0x85, 0x11, // 8409 STA tmp1+1
    0x85, 0x13, // 840B STA tmp2+1
    0xA0, 0x00, // 840D LDY #0
    0xA2, 0x07, // 840F LDX #7
    0xB1, 0x10, // 8411 LDA (tmp1),Y    ; loop
    0x91, 0x12, // 8413 STA (tmp2),Y
    0xC8, // 8415 INY
    0xD0, 0xF9, // 8416 BNE loop
    0xE6, 0x11, // 8418 INC tmp1+1
    0xE6, 0x13, // 841A INC tmp2+1
    0xCA, // 841C DEX
    0x10, 0xF2, // 841D BPL loop
    0xA9, 0x41, // 841F LDA #'A'
    0x8D, 0x00, 0x68, // 8421 STA $6800       ; cell 0
    0xA9, 0x07, // 8424 LDA #$07        ; red
    0x8D, 0x00, 0x70, // 8426 STA $7000
    0xA9, 0xC0, // 8429 LDA #$C0        ; blue
    0x8D, 0x00, 0x78, // 842B STA $7800
    0xA9, 0x41, // 842E LDA #'A'
    0x8D, 0xAF, 0x6C, // 8430 STA $6CAF       ; cell 1199
    0xA9, 0x38, // 8433 LDA #$38        ; green
    0x8D, 0xAF, 0x74, // 8435 STA $74AF
    0xDB, // 8438 STP
];

/// The font in ROM: every byte different from its neighbours, `A` drawn.
fn rom_font() -> Vec<u8> {
    let mut font: Vec<u8> = (0..AREA_SIZE).map(|i| (i * 37 + 11) as u8).collect();
    font[0x41 * 8..0x42 * 8].copy_from_slice(&GLYPH_A);
    font
}

/// A 32 KiB image for `$8000-$FFFF`: program at `$8400`, font at `$F000`,
/// reset vector `$8400`.
fn bios_image() -> Vec<u8> {
    let mut image = vec![0xEA; 0x8000];
    image[0x0400..0x0400 + PROGRAM.len()].copy_from_slice(&PROGRAM);
    image[0x7000..0x7800].copy_from_slice(&rom_font());
    image[0x7FFC..0x7FFE].copy_from_slice(&[0x00, 0x84]);
    image
}

/// The machine after running the program until `STP`.
fn run_program() -> Machine {
    let mut files = MemoryFiles::default();
    files.0.insert(PathBuf::from("/g3/g3.cfg"), CONFIG.into());
    files.0.insert(PathBuf::from("/g3/bios.bin"), bios_image());
    let options = StartupOptions {
        config: PathBuf::from("/g3/g3.cfg"),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let mut machine = power_on(&options, &files, &NoSerialPorts).unwrap().machine;
    loop {
        match machine.step() {
            Step::Halted {
                halt: Halt::Stopped,
                ..
            } => break,
            Step::Instruction { .. } => {}
            other => panic!("unexpected step {other:?}"),
        }
        assert!(machine.cycles() < 100_000, "the program does not stop");
    }
    machine
}

fn vga(machine: &Machine) -> &Vga {
    machine.bus().vga().expect("the machine has VGA4")
}

#[test]
fn font_copy_through_rom_fills_the_vga_font_without_warnings() {
    let mut machine = run_program();
    assert_eq!(vga(&machine).area(VgaArea::Font)[..], rom_font()[..]);
    assert_eq!(
        machine.take_events(),
        [],
        "no ROM write warnings inside VGA_FONT"
    );
    assert_eq!(machine.bus().peek(0xF000), rom_font()[0], "ROM unchanged");
}

#[test]
fn text_and_colours_reach_video_ram_and_ram() {
    let machine = run_program();
    let vga = vga(&machine);
    assert_eq!(vga.area(VgaArea::Text)[0], b'A');
    assert_eq!(vga.area(VgaArea::Foreground)[0], 0x07);
    assert_eq!(vga.area(VgaArea::Background)[0], 0xC0);
    assert_eq!(vga.area(VgaArea::Text)[1199], b'A');
    assert_eq!(vga.area(VgaArea::Foreground)[1199], 0x38);
    let bus = machine.bus();
    assert_eq!(bus.peek(0x6800), b'A', "the RAM under the area");
    assert_eq!(bus.peek(0x74AF), 0x38);
    assert_eq!(bus.peek_in_bank(0x2800, 0), Some(b'A'), "it is bank 0");
}

#[test]
fn picture_shows_the_characters() {
    let machine = run_program();
    let vga = vga(&machine);

    // Top left cell: `A` in red on blue.
    for (row, &bits) in GLYPH_A.iter().enumerate() {
        for column in 0..8 {
            let expected = if bits & (0x80 >> column) != 0 {
                0x07
            } else {
                0xC0
            };
            assert_eq!(vga.pixel(column, row), expected, "({column}, {row})");
        }
    }
    // Bottom right cell: `A` in green on black.
    for (row, &bits) in GLYPH_A.iter().enumerate() {
        for column in 0..8 {
            let expected = if bits & (0x80 >> column) != 0 {
                0x38
            } else {
                0x00
            };
            let (x, y) = (WIDTH - 8 + column, HEIGHT - 8 + row);
            assert_eq!(vga.pixel(x, y), expected, "({x}, {y})");
        }
    }
    // Every other cell shows character 0 of the font in white on black.
    let font = rom_font();
    for (row, &bits) in font[..8].iter().enumerate() {
        for column in 0..8 {
            let expected = if bits & (0x80 >> column) != 0 {
                0xFF
            } else {
                0x00
            };
            assert_eq!(vga.pixel(8 + column, row), expected);
        }
    }

    let mut frame = vec![0; WIDTH * HEIGHT * 4];
    vga.render(&mut frame);
    assert_eq!(frame[..4], rgba(vga.pixel(0, 0)));
    assert_eq!(frame[3 * 4..4 * 4], rgba(0x07), "pixel (3, 0) is red");
}

#[test]
fn reset_keeps_the_picture() {
    let mut machine = run_program();
    let before = vga(&machine).area(VgaArea::Text).to_vec();
    machine.reset();
    assert_eq!(vga(&machine).area(VgaArea::Text)[..], before[..]);
}
