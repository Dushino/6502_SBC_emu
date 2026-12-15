//! Atari DOS binary files, `.com` / `.xex` (specification, section 10).
//!
//! Layout: the header `$FF $FF`, then segments of start address and end
//! address (both little-endian, inclusive) followed by the data. The header
//! may appear again before any segment. Run and init addresses
//! (`$02E0-$02E3`) have no special meaning here: such segments are ordinary
//! data, because programs are never started by the emulator.

use std::fmt;

use crate::address::AddressRange;

/// One segment of a binary file: data for consecutive addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Address of the first byte.
    pub start: u16,
    /// The bytes; never empty.
    pub data: Vec<u8>,
}

impl Segment {
    /// Addresses the segment covers.
    pub fn range(&self) -> AddressRange {
        let end = self.start + (self.data.len() - 1) as u16;
        AddressRange::new(self.start, end).expect("a segment is never empty")
    }
}

/// What is wrong with a binary file. Offsets are positions in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComError {
    /// The file does not start with `$FF $FF`.
    MissingHeader,
    /// The file has no segment.
    NoSegments,
    /// The file ends inside a segment header.
    TruncatedHeader {
        /// Where the segment header starts.
        offset: usize,
    },
    /// The end address of a segment is lower than its start address.
    EndBeforeStart {
        /// Where the segment header starts.
        offset: usize,
        /// Start address.
        start: u16,
        /// End address.
        end: u16,
    },
    /// The file ends before the data of a segment.
    TruncatedData {
        /// Where the segment header starts.
        offset: usize,
        /// Bytes the segment needs.
        expected: usize,
        /// Bytes left in the file.
        available: usize,
    },
}

impl fmt::Display for ComError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComError::MissingHeader => write!(
                f,
                "not an Atari binary file: it does not start with $FF $FF"
            ),
            ComError::NoSegments => write!(f, "the file contains no segment"),
            ComError::TruncatedHeader { offset } => write!(
                f,
                "the file ends inside the segment header at offset {offset}"
            ),
            ComError::EndBeforeStart { offset, start, end } => write!(
                f,
                "the segment at offset {offset} ends at ${end:04X}, before its start ${start:04X}"
            ),
            ComError::TruncatedData {
                offset,
                expected,
                available,
            } => write!(
                f,
                "the segment at offset {offset} needs {expected} bytes of data, but only {available} remain"
            ),
        }
    }
}

impl std::error::Error for ComError {}

/// Reads a 16-bit little-endian value at `offset`, if the file has it.
fn word(file: &[u8], offset: usize) -> Option<u16> {
    let bytes = file.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// Splits an Atari binary file into its segments.
pub fn parse_com(file: &[u8]) -> Result<Vec<Segment>, ComError> {
    if word(file, 0) != Some(0xFFFF) {
        return Err(ComError::MissingHeader);
    }
    let mut segments = Vec::new();
    let mut offset = 2;
    while offset < file.len() {
        let header_offset = offset;
        let mut start = word(file, offset).ok_or(ComError::TruncatedHeader {
            offset: header_offset,
        })?;
        offset += 2;
        if start == 0xFFFF {
            // A repeated header before the segment.
            start = word(file, offset).ok_or(ComError::TruncatedHeader {
                offset: header_offset,
            })?;
            offset += 2;
        }
        let end = word(file, offset).ok_or(ComError::TruncatedHeader {
            offset: header_offset,
        })?;
        offset += 2;
        if end < start {
            return Err(ComError::EndBeforeStart {
                offset: header_offset,
                start,
                end,
            });
        }
        let length = usize::from(end - start) + 1;
        let data = file
            .get(offset..offset + length)
            .ok_or(ComError::TruncatedData {
                offset: header_offset,
                expected: length,
                available: file.len() - offset,
            })?;
        segments.push(Segment {
            start,
            data: data.to_vec(),
        });
        offset += length;
    }
    if segments.is_empty() {
        return Err(ComError::NoSegments);
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_segment() {
        let file = [0xFF, 0xFF, 0x00, 0x20, 0x02, 0x20, 0xA9, 0x01, 0x60];
        assert_eq!(
            parse_com(&file),
            Ok(vec![Segment {
                start: 0x2000,
                data: vec![0xA9, 0x01, 0x60]
            }])
        );
    }

    #[test]
    fn several_segments_with_repeated_header() {
        let file = [
            0xFF, 0xFF, 0x00, 0x20, 0x00, 0x20, 0xEA, // $2000: 1 byte
            0xFF, 0xFF, 0x00, 0x30, 0x01, 0x30, 0x11, 0x22, // header again, $3000: 2 bytes
            0xE0, 0x02, 0xE1, 0x02, 0x00, 0x20, // run address segment
        ];
        let segments = parse_com(&file).unwrap();
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[1].start, 0x3000);
        assert_eq!(segments[1].data, vec![0x11, 0x22]);
        assert_eq!(
            segments[2],
            Segment {
                start: 0x02E0,
                data: vec![0x00, 0x20]
            },
            "the run address is ordinary data"
        );
        assert_eq!(segments[1].range().to_string(), "$3000-$3001");
    }

    #[test]
    fn segment_may_reach_ffff() {
        let file = [0xFF, 0xFF, 0xFE, 0xFF, 0xFF, 0xFF, 0x01, 0x02];
        let segments = parse_com(&file).unwrap();
        assert_eq!(segments[0].range().to_string(), "$FFFE-$FFFF");
    }

    #[test]
    fn header_is_required() {
        assert_eq!(parse_com(&[]), Err(ComError::MissingHeader));
        assert_eq!(parse_com(&[0xFF]), Err(ComError::MissingHeader));
        assert_eq!(
            parse_com(&[0x00, 0x20, 0x00, 0x20, 0xEA]),
            Err(ComError::MissingHeader)
        );
    }

    #[test]
    fn file_without_segments_is_rejected() {
        assert_eq!(parse_com(&[0xFF, 0xFF]), Err(ComError::NoSegments));
    }

    #[test]
    fn truncated_files_are_rejected() {
        assert_eq!(
            parse_com(&[0xFF, 0xFF, 0x00, 0x20, 0x01]),
            Err(ComError::TruncatedHeader { offset: 2 })
        );
        assert_eq!(
            parse_com(&[0xFF, 0xFF, 0xFF, 0xFF, 0x00]),
            Err(ComError::TruncatedHeader { offset: 2 })
        );
        assert_eq!(
            parse_com(&[0xFF, 0xFF, 0x00, 0x20, 0x03, 0x20, 0xEA, 0xEA]),
            Err(ComError::TruncatedData {
                offset: 2,
                expected: 4,
                available: 2
            })
        );
    }

    #[test]
    fn end_before_start_is_rejected() {
        let error = parse_com(&[0xFF, 0xFF, 0x10, 0x20, 0x0F, 0x20]).unwrap_err();
        assert_eq!(
            error,
            ComError::EndBeforeStart {
                offset: 2,
                start: 0x2010,
                end: 0x200F
            }
        );
        assert_eq!(
            error.to_string(),
            "the segment at offset 2 ends at $200F, before its start $2010"
        );
    }
}
