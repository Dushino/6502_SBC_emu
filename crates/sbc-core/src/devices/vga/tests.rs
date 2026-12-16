//! Tests of VGA4: video RAM, picture and colours.

use super::*;

/// Glyph of `A`: rows from the top, bit 7 is the leftmost pixel.
const GLYPH_A: [u8; 8] = [0x18, 0x24, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x00];

/// A font where every character is blank except `A`.
fn font_with_a() -> [u8; AREA_SIZE] {
    let mut font = [0; AREA_SIZE];
    font[0x41 * 8..0x42 * 8].copy_from_slice(&GLYPH_A);
    font
}

/// The colours of the 8 pixels of one row of a cell, left to right.
fn cell_row(vga: &Vga, column: usize, row: usize, line: usize) -> [u8; 8] {
    std::array::from_fn(|x| vga.pixel(column * 8 + x, row * 8 + line))
}

// ---------------------------------------------------------------------------
// Video RAM

#[test]
fn power_on_content() {
    let vga = Vga::new();
    assert_eq!(vga.area(VgaArea::Text), &[0x00; AREA_SIZE]);
    assert_eq!(vga.area(VgaArea::Foreground), &[0xFF; AREA_SIZE]);
    assert_eq!(vga.area(VgaArea::Background), &[0x00; AREA_SIZE]);
    assert_eq!(vga.area(VgaArea::Font), &[0x00; AREA_SIZE]);
}

#[test]
fn power_on_picture_is_black() {
    let vga = Vga::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            assert_eq!(vga.pixel(x, y), 0x00, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn writes_reach_their_area_only() {
    let mut vga = Vga::new();
    vga.write(VgaArea::Text, 0x123, 0x41);
    vga.write(VgaArea::Font, 0x7FF, 0x99);
    assert_eq!(vga.area(VgaArea::Text)[0x123], 0x41);
    assert_eq!(vga.area(VgaArea::Font)[0x7FF], 0x99);
    assert_eq!(vga.area(VgaArea::Foreground)[0x123], 0xFF);
    assert_eq!(vga.area(VgaArea::Background)[0x123], 0x00);
}

#[test]
fn write_offset_wraps_at_the_area_size() {
    let mut vga = Vga::new();
    vga.write(VgaArea::Text, 0x0805, 0x11);
    vga.write(VgaArea::Background, 0x6FFF, 0x22); // e.g. an address of $6800-$6FFF
    assert_eq!(vga.area(VgaArea::Text)[0x005], 0x11);
    assert_eq!(vga.area(VgaArea::Background)[0x7FF], 0x22);
}

#[test]
fn set_area_replaces_the_content() {
    let mut vga = Vga::new();
    vga.set_area(VgaArea::Font, &font_with_a());
    assert_eq!(vga.area(VgaArea::Font), &font_with_a());
}

#[test]
fn area_names_and_power_on_values() {
    let names: Vec<&str> = VgaArea::ALL.iter().map(|area| area.name()).collect();
    assert_eq!(names, ["VGA_TEXT", "VGA_FG", "VGA_BG", "VGA_FONT"]);
    let values: Vec<u8> = VgaArea::ALL
        .iter()
        .map(|area| area.power_on_value())
        .collect();
    assert_eq!(values, [0x00, 0xFF, 0x00, 0x00]);
}

// ---------------------------------------------------------------------------
// Picture

#[test]
fn picture_size() {
    assert_eq!((WIDTH, HEIGHT), (320, 240));
    assert_eq!(CELLS, 1200);
}

#[test]
fn glyph_is_drawn_in_its_colours_with_bit_7_left() {
    let mut vga = Vga::new();
    vga.set_area(VgaArea::Font, &font_with_a());
    vga.write(VgaArea::Text, 0, 0x41);
    vga.write(VgaArea::Foreground, 0, 0x07); // red
    vga.write(VgaArea::Background, 0, 0xC0); // blue
    let (f, b) = (0x07, 0xC0);
    assert_eq!(cell_row(&vga, 0, 0, 0), [b, b, b, f, f, b, b, b]); // $18
    assert_eq!(cell_row(&vga, 0, 0, 1), [b, b, f, b, b, f, b, b]); // $24
    assert_eq!(cell_row(&vga, 0, 0, 3), [b, f, f, f, f, f, f, b]); // $7E
    assert_eq!(cell_row(&vga, 0, 0, 7), [b; 8]); // $00
}

#[test]
fn cells_are_laid_out_row_by_row() {
    let mut vga = Vga::new();
    vga.set_area(VgaArea::Font, &[0xFF; AREA_SIZE]); // every glyph solid
    // Cell 41 is row 1, column 1; cell 1199 is the bottom right corner.
    vga.write(VgaArea::Foreground, 41, 0x38);
    vga.write(VgaArea::Foreground, CELLS - 1, 0x05);
    assert_eq!(vga.pixel(8, 8), 0x38);
    assert_eq!(vga.pixel(15, 15), 0x38);
    assert_eq!(vga.pixel(7, 8), 0xFF, "cell 40 keeps white");
    assert_eq!(vga.pixel(16, 8), 0xFF, "cell 42 keeps white");
    assert_eq!(vga.pixel(312, 232), 0x05);
    assert_eq!(vga.pixel(319, 239), 0x05);
}

#[test]
fn bytes_after_the_last_cell_are_not_shown() {
    let mut vga = Vga::new();
    vga.set_area(VgaArea::Font, &[0xFF; AREA_SIZE]);
    for offset in CELLS..AREA_SIZE {
        vga.write(VgaArea::Foreground, offset, 0x12);
    }
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            assert_eq!(vga.pixel(x, y), 0xFF);
        }
    }
}

#[test]
fn each_character_code_selects_its_own_glyph() {
    let mut vga = Vga::new();
    let mut font = [0; AREA_SIZE];
    // Glyph of code c: row r has the single pixel (c + r) % 8 set.
    for code in 0..256 {
        for row in 0..8 {
            font[code * 8 + row] = 0x80 >> ((code + row) % 8);
        }
    }
    vga.set_area(VgaArea::Font, &font);
    for cell in 0..256 {
        vga.write(VgaArea::Text, cell, cell as u8);
    }
    for cell in 0..256 {
        let (column, row) = (cell % COLUMNS, cell / COLUMNS);
        for line in 0..8 {
            let lit = (cell + line) % 8;
            let mut expected = [0x00; 8];
            expected[lit] = 0xFF;
            assert_eq!(
                cell_row(&vga, column, row, line),
                expected,
                "code {cell}, row {line}"
            );
        }
    }
}

#[test]
#[should_panic(expected = "outside")]
fn pixel_outside_the_picture_panics() {
    Vga::new().pixel(320, 0);
}

// ---------------------------------------------------------------------------
// RGBA

#[test]
fn palette_extremes() {
    assert_eq!(rgba(0x00), [0, 0, 0, 255]);
    assert_eq!(rgba(0xFF), [255, 255, 255, 255]);
}

#[test]
fn palette_components() {
    assert_eq!(rgba(0b00_000_111), [255, 0, 0, 255]);
    assert_eq!(rgba(0b00_111_000), [0, 255, 0, 255]);
    assert_eq!(rgba(0b11_000_000), [0, 0, 255, 255]);
    // Middle values: red 3 of 7, green 4 of 7, blue 1 of 3.
    assert_eq!(rgba(0b01_100_011), [109, 145, 85, 255]);
}

#[test]
fn palette_table_matches_the_conversion() {
    for color in 0..=255u8 {
        assert_eq!(PALETTE[usize::from(color)], rgba(color), "colour {color}");
    }
}

#[test]
fn render_matches_the_pixels() {
    let mut vga = Vga::new();
    let mut font = [0; AREA_SIZE];
    for (index, byte) in font.iter_mut().enumerate() {
        *byte = (index * 37 + 11) as u8;
    }
    vga.set_area(VgaArea::Font, &font);
    for cell in 0..AREA_SIZE {
        vga.write(VgaArea::Text, cell, (cell * 7) as u8);
        vga.write(VgaArea::Foreground, cell, (cell * 13) as u8);
        vga.write(VgaArea::Background, cell, (cell * 29 + 5) as u8);
    }
    let mut frame = vec![0; WIDTH * HEIGHT * 4];
    vga.render(&mut frame);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let offset = (y * WIDTH + x) * 4;
            assert_eq!(
                frame[offset..offset + 4],
                rgba(vga.pixel(x, y)),
                "pixel ({x}, {y})"
            );
        }
    }
}

#[test]
#[should_panic(expected = "room for 320 x 240")]
fn render_needs_a_frame_of_the_right_size() {
    Vga::new().render(&mut [0; 16]);
}

#[test]
fn only_real_changes_are_counted() {
    let mut vga = Vga::new();
    assert_eq!(vga.changes(), 0);
    vga.write(VgaArea::Text, 5, 0x41);
    assert_eq!(vga.changes(), 1);
    vga.write(VgaArea::Text, 5, 0x41);
    assert_eq!(vga.changes(), 1, "the same value again");
    vga.write(VgaArea::Foreground, 0, VgaArea::Foreground.power_on_value());
    assert_eq!(vga.changes(), 1, "the power-on value");
    vga.set_area(VgaArea::Font, &font_with_a());
    assert_eq!(vga.changes(), 2);
    vga.set_area(VgaArea::Font, &font_with_a());
    assert_eq!(vga.changes(), 2, "the same font again");
}

#[test]
fn a_change_of_the_font_changes_the_picture() {
    let mut vga = Vga::new();
    // `A` in the first cell, the font still empty: the cell is all background.
    vga.write(VgaArea::Text, 0, 0x41);
    let mut before = vec![0; WIDTH * HEIGHT * 4];
    vga.render(&mut before);
    let changes = vga.changes();
    // A row of the glyph of `A` changes.
    vga.write(VgaArea::Font, 0x41 * 8 + 3, 0x7E);
    assert_eq!(vga.changes(), changes + 1, "a font byte is a change");
    let mut after = vec![0; WIDTH * HEIGHT * 4];
    vga.render(&mut after);
    assert_ne!(before, after, "the picture shows the new glyph");
}
