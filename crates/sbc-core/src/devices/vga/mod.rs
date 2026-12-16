//! The VGA4 video adapter (specification, section 7.9).
//!
//! VGA4 is not a chip with registers: it only listens to CPU writes into its
//! four areas (text, foreground colours, background colours, font) and keeps
//! a copy of them in its own video RAM. Reads are served by the RAM or ROM
//! under the areas. The bus passes the writes (see
//! [`BusBuilder::add_vga_area`](crate::bus::BusBuilder::add_vga_area)); this
//! module holds the video RAM and draws the picture from it.
//!
//! The picture is 40 × 30 characters of 8 × 8 pixels, 320 × 240 pixels in
//! all. Every character cell has its own foreground and background colour;
//! a colour is one byte `BBGGGRRR`.

use crate::formats::FONT_SIZE;

/// Size of each VGA area in bytes.
pub const AREA_SIZE: usize = 0x800;
/// Characters in a row.
pub const COLUMNS: usize = 40;
/// Rows of characters.
pub const ROWS: usize = 30;
/// Number of character cells. The text and colour areas use their first
/// `CELLS` bytes, row by row; the rest is stored but not shown.
pub const CELLS: usize = COLUMNS * ROWS;
/// Width and height of a character in pixels.
pub const CHARACTER_SIZE: usize = 8;
/// Width of the picture in pixels.
pub const WIDTH: usize = COLUMNS * CHARACTER_SIZE;
/// Height of the picture in pixels.
pub const HEIGHT: usize = ROWS * CHARACTER_SIZE;

// A font file fills the font area exactly.
const _: () = assert!(FONT_SIZE == AREA_SIZE);

/// One of the four areas of VGA4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VgaArea {
    /// Character codes (`VGA_TEXT`).
    Text,
    /// Foreground colour of every character (`VGA_FG`).
    Foreground,
    /// Background colour of every character (`VGA_BG`).
    Background,
    /// 256 characters × 8 bytes; a byte is one pixel row, bit 7 is the
    /// leftmost pixel (`VGA_FONT`).
    Font,
}

impl VgaArea {
    /// All areas.
    pub const ALL: [VgaArea; 4] = [
        VgaArea::Text,
        VgaArea::Foreground,
        VgaArea::Background,
        VgaArea::Font,
    ];

    /// Name of the area in the configuration file, e.g. `"VGA_TEXT"`.
    pub fn name(self) -> &'static str {
        match self {
            VgaArea::Text => "VGA_TEXT",
            VgaArea::Foreground => "VGA_FG",
            VgaArea::Background => "VGA_BG",
            VgaArea::Font => "VGA_FONT",
        }
    }

    /// Content of the area at power-on: text `$00`, foreground `$FF`
    /// (white), background `$00` (black), font `$00`.
    pub fn power_on_value(self) -> u8 {
        match self {
            VgaArea::Foreground => 0xFF,
            VgaArea::Text | VgaArea::Background | VgaArea::Font => 0x00,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Converts a colour byte `BBGGGRRR` to RGBA with full opacity. The levels
/// of each component are spread evenly from 0 to 255, as by the resistor
/// ladder of the adapter.
pub const fn rgba(color: u8) -> [u8; 4] {
    let red = (color & 0b111) as u16;
    let green = ((color >> 3) & 0b111) as u16;
    let blue = (color >> 6) as u16;
    [
        (red * 255 / 7) as u8,
        (green * 255 / 7) as u8,
        (blue * 255 / 3) as u8,
        255,
    ]
}

/// RGBA of every colour byte.
const PALETTE: [[u8; 4]; 256] = {
    let mut palette = [[0; 4]; 256];
    let mut color = 0;
    while color < 256 {
        palette[color] = rgba(color as u8);
        color += 1;
    }
    palette
};

/// The video RAM of VGA4 and the picture drawn from it.
#[derive(Clone)]
pub struct Vga {
    /// The four areas, in the order of [`VgaArea::ALL`].
    memory: Box<[[u8; AREA_SIZE]; 4]>,
    /// How many times the content changed.
    changes: u64,
}

impl Default for Vga {
    fn default() -> Self {
        Self::new()
    }
}

impl Vga {
    /// Video RAM with the power-on content (see [`VgaArea::power_on_value`]).
    pub fn new() -> Self {
        let mut memory = Box::new([[0; AREA_SIZE]; 4]);
        for area in VgaArea::ALL {
            memory[area.index()] = [area.power_on_value(); AREA_SIZE];
        }
        Self { memory, changes: 0 }
    }

    /// How many times the video RAM changed since power-on: the picture
    /// has to be drawn again only when this number is different. Writing
    /// the value a byte already has is no change.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The content of an area.
    pub fn area(&self, area: VgaArea) -> &[u8; AREA_SIZE] {
        &self.memory[area.index()]
    }

    /// Replaces the content of an area, e.g. with a font file.
    pub fn set_area(&mut self, area: VgaArea, content: &[u8; AREA_SIZE]) {
        let memory = &mut self.memory[area.index()];
        if memory != content {
            *memory = *content;
            self.changes += 1;
        }
    }

    /// Writes a byte of an area. The offset is taken modulo the area size,
    /// so an address of an area repeated over a larger range can be passed
    /// directly.
    pub fn write(&mut self, area: VgaArea, offset: usize, value: u8) {
        let byte = &mut self.memory[area.index()][offset % AREA_SIZE];
        if *byte != value {
            *byte = value;
            self.changes += 1;
        }
    }

    /// Colour byte (`BBGGGRRR`) of the pixel at column `x` (0 to 319) and
    /// row `y` (0 to 239).
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        assert!(x < WIDTH && y < HEIGHT, "pixel ({x}, {y}) is outside");
        let cell = (y / CHARACTER_SIZE) * COLUMNS + x / CHARACTER_SIZE;
        let bits = self.glyph_row(cell, y % CHARACTER_SIZE);
        if bits & (0x80 >> (x % CHARACTER_SIZE)) != 0 {
            self.area(VgaArea::Foreground)[cell]
        } else {
            self.area(VgaArea::Background)[cell]
        }
    }

    /// The font byte of row `row` of the character in cell `cell`.
    fn glyph_row(&self, cell: usize, row: usize) -> u8 {
        let code = usize::from(self.area(VgaArea::Text)[cell]);
        self.area(VgaArea::Font)[code * CHARACTER_SIZE + row]
    }

    /// Draws the picture as RGBA, row by row from the top left corner, four
    /// bytes per pixel.
    ///
    /// # Panics
    ///
    /// If `frame` does not have `WIDTH * HEIGHT * 4` bytes.
    pub fn render(&self, frame: &mut [u8]) {
        assert_eq!(
            frame.len(),
            WIDTH * HEIGHT * 4,
            "the frame must have room for {WIDTH} x {HEIGHT} RGBA pixels"
        );
        let foreground = self.area(VgaArea::Foreground);
        let background = self.area(VgaArea::Background);
        let (pixels, _) = frame.as_chunks_mut::<4>();
        let (lines, _) = pixels.as_chunks_mut::<WIDTH>();
        for (y, line) in lines.iter_mut().enumerate() {
            let first_cell = (y / CHARACTER_SIZE) * COLUMNS;
            let (cells, _) = line.as_chunks_mut::<CHARACTER_SIZE>();
            for (column, cell_pixels) in cells.iter_mut().enumerate() {
                let cell = first_cell + column;
                let fg = PALETTE[usize::from(foreground[cell])];
                let bg = PALETTE[usize::from(background[cell])];
                let mut bits = self.glyph_row(cell, y % CHARACTER_SIZE);
                for pixel in cell_pixels {
                    *pixel = if bits & 0x80 != 0 { fg } else { bg };
                    bits <<= 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
