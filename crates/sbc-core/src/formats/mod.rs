//! File formats read by the emulator (specification, sections 6.2, 7.9,
//! 9.4, 9.7 and 10).
//!
//! The functions here work on the bytes or the text of a file; reading the
//! file from disk and reporting its name is left to the caller.

pub mod com;
pub mod debug_info;
pub mod font;
pub mod labels;
pub mod rom;
pub mod stimuli;
pub mod zap;

pub use com::{ComError, Segment, parse_com};
pub use debug_info::{DebugInfo, SourceFile, SourceLine, parse_debug_info};
pub use font::{FONT_SIZE, FontError, parse_font};
pub use labels::{LabelError, LabelFile, LabelWarning, Labels, parse_labels};
pub use rom::{RomError, rom_content};
pub use stimuli::{Stimuli, parse_stimuli};
pub use zap::{ZapCall, ZapLine, zap_calls, zap_comment, zap_debug_info, zap_lines};
