//! Font files of the VGA adapter (specification, section 7.9).

use std::fmt;

/// Size of a font: 256 characters of 8 bytes.
pub const FONT_SIZE: usize = 2048;

/// A font file of the wrong size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontError {
    /// Size of the file.
    pub file_size: usize,
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a font file must have {FONT_SIZE} bytes (256 characters of 8 bytes), this one has {}",
            self.file_size
        )
    }
}

impl std::error::Error for FontError {}

/// Checks a font file: 256 characters × 8 bytes, one byte per pixel row,
/// bit 7 is the leftmost pixel.
pub fn parse_font(file: &[u8]) -> Result<Box<[u8; FONT_SIZE]>, FontError> {
    let font: [u8; FONT_SIZE] = file.try_into().map_err(|_| FontError {
        file_size: file.len(),
    })?;
    Ok(Box::new(font))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_of_2048_bytes_is_accepted() {
        let file: Vec<u8> = (0..FONT_SIZE).map(|i| i as u8).collect();
        let font = parse_font(&file).unwrap();
        assert_eq!(font[8 * 0x41], file[8 * 0x41], "first row of 'A'");
    }

    #[test]
    fn other_sizes_are_rejected() {
        for size in [0, 2047, 2049, 4096] {
            assert_eq!(
                parse_font(&vec![0; size]).unwrap_err(),
                FontError { file_size: size }
            );
        }
        assert_eq!(
            FontError { file_size: 10 }.to_string(),
            "a font file must have 2048 bytes (256 characters of 8 bytes), this one has 10"
        );
    }
}
