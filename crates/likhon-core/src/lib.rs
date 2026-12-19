//! Shared Rust core for Likhon.
//!
//! Cues and SRT and VTT text, audio decode to 16 kHz mono, and
//! the transcription command. The Whisper engine sits behind the
//! whisper feature so core tests stay fast and mobile builds stay
//! small. The model file is never bundled and never committed.

pub mod audio;
pub mod transcribe;

use std::fmt;

/// One line printed by the smoke command. No window opens.
pub fn smoke_line(version: &str, platform: &str) -> String {
    format!("Likhon {version} {platform}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl Cue {
    pub fn new(start_ms: u64, end_ms: u64, text: impl Into<String>) -> Result<Self, Error> {
        if end_ms <= start_ms {
            return Err(Error::InvalidRange { start_ms, end_ms });
        }
        Ok(Self {
            start_ms,
            end_ms,
            text: text.into(),
        })
    }
    pub fn duration_ms(&self) -> u64 {
        self.end_ms - self.start_ms
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidRange { start_ms: u64, end_ms: u64 },
    InvalidTimestamp(String),
    InvalidCue(String),
    MissingVttHeader,
    Audio(String),
    EmptyAudio,
    ModelMissing(std::path::PathBuf),
    Transcribe(String),
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidRange { start_ms, end_ms } => {
                write!(f, "cue end {end_ms}ms is not after start {start_ms}ms")
            }
            Error::InvalidTimestamp(v) => write!(f, "invalid timestamp: {v}"),
            Error::InvalidCue(v) => write!(f, "invalid cue: {v}"),
            Error::MissingVttHeader => write!(f, "VTT text must start with WEBVTT"),
            Error::Audio(v) => write!(f, "audio: {v}"),
            Error::EmptyAudio => write!(f, "no audio samples found"),
            Error::ModelMissing(path) => {
                write!(f, "model file not found: {}", path.display())
            }
            Error::Transcribe(v) => write!(f, "transcription: {v}"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}
impl std::error::Error for Error {}

pub fn parse_timestamp(value: &str) -> Result<u64, Error> {
    let value = value.trim().replace(',', ".");
    let (hms, millis) = value
        .rsplit_once('.')
        .ok_or_else(|| Error::InvalidTimestamp(value.clone()))?;
    if millis.len() != 3 || !millis.chars().all(|c| c.is_ascii_digit()) {
        return Err(Error::InvalidTimestamp(value));
    }
    let parts: Vec<&str> = hms.split(':').collect();
    let nums: Result<Vec<u64>, _> = parts.iter().map(|p| p.parse::<u64>()).collect();
    let nums = nums.map_err(|_| Error::InvalidTimestamp(value.clone()))?;
    let (h, m, s) = match nums.as_slice() {
        [m, s] => (0, *m, *s),
        [h, m, s] => (*h, *m, *s),
        _ => return Err(Error::InvalidTimestamp(value)),
    };
    if m >= 60 || s >= 60 {
        return Err(Error::InvalidTimestamp(value));
    }
    Ok(((h * 60 + m) * 60 + s) * 1000 + millis.parse::<u64>().unwrap())
}

pub fn format_timestamp(ms: u64, separator: char) -> String {
    let h = ms / 3_600_000;
    let m = (ms / 60_000) % 60;
    let s = (ms / 1000) % 60;
    let milli = ms % 1000;
    format!("{h:02}:{m:02}:{s:02}{separator}{milli:03}")
}

fn parse_timing(line: &str) -> Result<(u64, u64), Error> {
    let (a, b) = line
        .split_once("-->")
        .ok_or_else(|| Error::InvalidCue(line.to_string()))?;
    // VTT cue settings may follow the end time. Keep only the first token.
    let end = b.split_whitespace().next().unwrap_or("");
    Ok((parse_timestamp(a)?, parse_timestamp(end)?))
}

pub fn parse_srt(input: &str) -> Result<Vec<Cue>, Error> {
    let normalised = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in normalised.trim().split("\n\n") {
        if block.trim().is_empty() {
            continue;
        }
        let lines: Vec<&str> = block.lines().collect();
        let timing_at = if lines[0].trim().chars().all(|c| c.is_ascii_digit()) {
            1
        } else {
            0
        };
        if lines.len() <= timing_at {
            return Err(Error::InvalidCue(block.to_string()));
        }
        let (start, end) = parse_timing(lines[timing_at])?;
        cues.push(Cue::new(start, end, lines[timing_at + 1..].join("\n"))?);
    }
    Ok(cues)
}

pub fn write_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            format_timestamp(cue.start_ms, ','),
            format_timestamp(cue.end_ms, ','),
            cue.text
        ));
    }
    out
}

pub fn parse_vtt(input: &str) -> Result<Vec<Cue>, Error> {
    let normalised = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut split = normalised.trim_start().splitn(2, "\n\n");
    let header = split.next().unwrap_or("");
    if !header.starts_with("WEBVTT") {
        return Err(Error::MissingVttHeader);
    }
    let body = split.next().unwrap_or("");
    let mut cues = Vec::new();
    for block in body.trim().split("\n\n") {
        if block.trim().is_empty() || block.starts_with("NOTE") {
            continue;
        }
        let lines: Vec<&str> = block.lines().collect();
        let timing_at = if lines[0].contains("-->") { 0 } else { 1 };
        if lines.len() <= timing_at {
            return Err(Error::InvalidCue(block.to_string()));
        }
        let (start, end) = parse_timing(lines[timing_at])?;
        cues.push(Cue::new(start, end, lines[timing_at + 1..].join("\n"))?);
    }
    Ok(cues)
}

pub fn write_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_timestamp(cue.start_ms, '.'),
            format_timestamp(cue.end_ms, '.'),
            cue.text
        ));
    }
    out
}

/// Split one cue at a time inside it. Text goes to the first half unless
/// the caller supplies second text through a later editor ticket.
pub fn split_cue(cue: &Cue, at_ms: u64) -> Result<(Cue, Cue), Error> {
    if at_ms <= cue.start_ms || at_ms >= cue.end_ms {
        return Err(Error::InvalidRange {
            start_ms: cue.start_ms,
            end_ms: at_ms,
        });
    }
    Ok((
        Cue::new(cue.start_ms, at_ms, cue.text.clone())?,
        Cue::new(at_ms, cue.end_ms, "")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<Cue> {
        vec![
            Cue::new(0, 1500, "আমি বাংলায় কথা বলি।").unwrap(),
            Cue::new(1600, 3200, "أنا أتحدث العربية.").unwrap(),
            Cue::new(3_661_250, 3_663_000, "Mixed বাংলা and English line").unwrap(),
        ]
    }
    #[test]
    fn smoke_line_names_app_version_platform() {
        assert_eq!(smoke_line("0.1.0", "linux"), "Likhon 0.1.0 linux");
    }

    #[test]
    fn timestamp_round_trip() {
        assert_eq!(parse_timestamp("01:01:01,250").unwrap(), 3_661_250);
        assert_eq!(parse_timestamp("00:01.500").unwrap(), 1500);
        assert_eq!(format_timestamp(3_661_250, ','), "01:01:01,250");
        assert!(parse_timestamp("00:99:00.000").is_err());
    }
    #[test]
    fn srt_round_trip_keeps_bangla_and_arabic() {
        let cues = sample();
        assert_eq!(parse_srt(&write_srt(&cues)).unwrap(), cues);
    }
    #[test]
    fn vtt_round_trip_keeps_bangla_and_arabic() {
        let cues = sample();
        let text = write_vtt(&cues);
        assert!(text.starts_with("WEBVTT"));
        assert_eq!(parse_vtt(&text).unwrap(), cues);
    }
    #[test]
    fn vtt_needs_header() {
        assert_eq!(
            parse_vtt("00:00.000 --> 00:01.000\nhi"),
            Err(Error::MissingVttHeader)
        );
    }
    #[test]
    fn bad_range_is_rejected() {
        assert!(Cue::new(2000, 2000, "x").is_err());
    }
    #[test]
    fn split_cue_keeps_bounds() {
        let cue = Cue::new(1000, 3000, "hello").unwrap();
        let (a, b) = split_cue(&cue, 2000).unwrap();
        assert_eq!(
            (a.start_ms, a.end_ms, b.start_ms, b.end_ms),
            (1000, 2000, 2000, 3000)
        );
        assert!(split_cue(&cue, 3000).is_err());
    }
}
