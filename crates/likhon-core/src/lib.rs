//! Shared Rust core for Likhon.
//!
//! Subtitle cues and SRT and VTT text live in [`subtitle`]. Audio
//! decode to 16 kHz mono lives in [`audio`] and the transcription
//! command lives in [`transcribe`]. Bangla and Arabic text
//! checks live in [`textcheck`]. The editor document and
//! its commands live in [`document`]. The Whisper engine sits
//! behind the whisper feature so core tests stay fast and mobile
//! builds stay small. The model file is never bundled and never
//! committed.

pub mod audio;
pub mod document;
pub mod subtitle;
pub mod textcheck;
pub mod transcribe;

pub use subtitle::{
    cues_from_segments, format_timestamp, merge_cues, parse_srt, parse_srt_bytes, parse_timestamp,
    parse_vtt, parse_vtt_bytes, renumber, shift_cues, sort_cues, split_cue, validate,
    validation_issues, write_srt, write_vtt, Cue, Error, ValidationIssue,
};

/// One line printed by the smoke command. No window opens.
pub fn smoke_line(version: &str, platform: &str) -> String {
    format!("Likhon {version} {platform}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_line_names_app_version_platform() {
        assert_eq!(smoke_line("0.1.0", "linux"), "Likhon 0.1.0 linux");
    }
}
