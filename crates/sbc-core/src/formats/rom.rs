//! ROM images (specification, section 6.2).

use std::fmt;

/// Why a ROM image does not fit its range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomError {
    /// The offset lies beyond the end of the file.
    OffsetBeyondFile {
        /// The offset.
        offset: usize,
        /// Size of the file.
        file_size: usize,
    },
    /// The part of the file from the offset does not have the size of the
    /// range.
    SizeMismatch {
        /// Size of the range.
        range_size: u32,
        /// Bytes of the file from the offset.
        available: usize,
    },
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RomError::OffsetBeyondFile { offset, file_size } => write!(
                f,
                "offset ${offset:04X} lies beyond the end of the file (${file_size:04X} bytes)"
            ),
            RomError::SizeMismatch {
                range_size,
                available,
            } => write!(
                f,
                "the file has ${available:04X} bytes from the offset, but the range has ${range_size:04X} bytes"
            ),
        }
    }
}

impl std::error::Error for RomError {}

/// The ROM content for a range of `range_size` bytes: the bytes of `file`
/// from `offset` on, which must fill the range exactly.
///
/// Example: `bios.0` of the reference machine is a 32 KiB image of
/// `$8000-$FFFF`; with offset `$0400` it fills the ROM range `$8400-$FFFF`.
pub fn rom_content(file: &[u8], offset: usize, range_size: u32) -> Result<Vec<u8>, RomError> {
    let Some(rest) = file.get(offset..) else {
        return Err(RomError::OffsetBeyondFile {
            offset,
            file_size: file.len(),
        });
    };
    if rest.len() != range_size as usize {
        return Err(RomError::SizeMismatch {
            range_size,
            available: rest.len(),
        });
    }
    Ok(rest.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_file_without_offset() {
        let file: Vec<u8> = (0..=255).collect();
        assert_eq!(rom_content(&file, 0, 256), Ok(file.clone()));
    }

    #[test]
    fn offset_skips_the_start_of_the_file() {
        // The G3 case: a 32 KiB image, ROM range $8400-$FFFF.
        let mut file = vec![0xFF; 0x8000];
        file[0x0400] = 0x12;
        let content = rom_content(&file, 0x0400, 0x7C00).unwrap();
        assert_eq!(content.len(), 0x7C00);
        assert_eq!(content[0], 0x12);
    }

    #[test]
    fn size_must_match_exactly() {
        let file = vec![0; 0x1000];
        assert_eq!(
            rom_content(&file, 0, 0x2000),
            Err(RomError::SizeMismatch {
                range_size: 0x2000,
                available: 0x1000
            })
        );
        assert_eq!(
            rom_content(&file, 0x10, 0x1000).unwrap_err().to_string(),
            "the file has $0FF0 bytes from the offset, but the range has $1000 bytes"
        );
    }

    #[test]
    fn offset_must_lie_in_the_file() {
        let file = vec![0; 0x100];
        assert!(rom_content(&file, 0x100, 0).is_ok(), "offset at the end");
        assert_eq!(
            rom_content(&file, 0x101, 0),
            Err(RomError::OffsetBeyondFile {
                offset: 0x101,
                file_size: 0x100
            })
        );
    }
}
