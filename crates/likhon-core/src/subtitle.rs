//! Subtitle model for Likhon. T5.
//!
//! Reads, edits and writes SRT and VTT cues with no UI dependency.
//! Cue text is never normalised. Joiners, virama and direction
//! marks come back byte for byte, so Bangla and Arabic lines
//! survive a round trip exactly as written.
//!
//! VTT cue settings after the end time are ignored on read and
//! are not written back. NOTE, STYLE and REGION blocks are
//! skipped on read. Overlapping cues are kept as read and are
//! reported by [`validate`], never fixed silently.

use std::fmt;

use crate::transcribe::Segment;

/// One subtitle cue. Index is 1 based in a file. Index 0 means
/// the cue has not been numbered yet, and writers then use the
/// cue position in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    /// Cue number as written in an SRT file, 1 based. 0 when unset.
    pub index: usize,
    /// Start time in milliseconds from the start of the media.
    pub start_ms: u64,
    /// End time in milliseconds. Must be after the start.
    pub end_ms: u64,
    /// Cue text. May hold several lines joined with `\n`.
    pub text: String,
}

impl Cue {
    /// Make a cue with no index yet. Fails when the end is not
    /// after the start.
    pub fn new(start_ms: u64, end_ms: u64, text: impl Into<String>) -> Result<Self, Error> {
        Self::with_index(0, start_ms, end_ms, text)
    }

    /// Make a cue with a file index. Fails when the end is not
    /// after the start.
    pub fn with_index(
        index: usize,
        start_ms: u64,
        end_ms: u64,
        text: impl Into<String>,
    ) -> Result<Self, Error> {
        if end_ms <= start_ms {
            return Err(Error::InvalidRange { start_ms, end_ms });
        }
        Ok(Self {
            index,
            start_ms,
            end_ms,
            text: text.into(),
        })
    }

    /// Length of the cue in milliseconds.
    pub fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    /// Move the start. Fails and changes nothing when the new
    /// start is not before the end.
    pub fn set_start(&mut self, start_ms: u64) -> Result<(), Error> {
        if start_ms >= self.end_ms {
            return Err(Error::InvalidRange {
                start_ms,
                end_ms: self.end_ms,
            });
        }
        self.start_ms = start_ms;
        Ok(())
    }

    /// Move the end. Fails and changes nothing when the new end
    /// is not after the start.
    pub fn set_end(&mut self, end_ms: u64) -> Result<(), Error> {
        if end_ms <= self.start_ms {
            return Err(Error::InvalidRange {
                start_ms: self.start_ms,
                end_ms,
            });
        }
        self.end_ms = end_ms;
        Ok(())
    }
}

/// Everything that can go wrong in the core crate. Readers and
/// validation return these errors and never panic on bad input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A cue end is not after its start.
    InvalidRange {
        /// Start time in milliseconds.
        start_ms: u64,
        /// End time in milliseconds.
        end_ms: u64,
    },
    /// A timestamp string does not parse.
    InvalidTimestamp(String),
    /// A timestamp on a named line of the input does not parse.
    /// Line numbers are 1 based and count from the file start.
    InvalidTimestampAt {
        /// 1 based line number in the input.
        line: usize,
        /// The timestamp text that failed.
        value: String,
    },
    /// A cue block does not parse. The message names the line.
    InvalidCue(String),
    /// VTT text does not start with the WEBVTT header.
    MissingVttHeader,
    /// Input bytes are not valid UTF-8.
    InvalidUtf8,
    /// Audio decode or file problem.
    Audio(String),
    /// No audio samples were found.
    EmptyAudio,
    /// The model file is not on disk.
    ModelMissing(std::path::PathBuf),
    /// Transcription failed.
    Transcribe(String),
    /// The caller cancelled the work.
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidRange { start_ms, end_ms } => {
                write!(f, "cue end {end_ms}ms is not after start {start_ms}ms")
            }
            Error::InvalidTimestamp(v) => write!(f, "invalid timestamp: {v}"),
            Error::InvalidTimestampAt { line, value } => {
                write!(f, "invalid timestamp at line {line}: {value}")
            }
            Error::InvalidCue(v) => write!(f, "invalid cue: {v}"),
            Error::MissingVttHeader => write!(f, "VTT text must start with WEBVTT"),
            Error::InvalidUtf8 => write!(f, "input is not valid UTF-8"),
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

/// One problem found by [`validation_issues`]. Problems are
/// reported, never fixed, so the editor can show them as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationIssue {
    /// A cue end is not after its start. `cue` is the position
    /// in the list, 0 based.
    InvalidRange {
        /// Position in the cue list, 0 based.
        cue: usize,
        /// Start time in milliseconds.
        start_ms: u64,
        /// End time in milliseconds.
        end_ms: u64,
    },
    /// A cue starts before the cue before it ends. Positions
    /// are 0 based in list order.
    Overlap {
        /// Position of the earlier cue, 0 based.
        first: usize,
        /// Position of the later cue, 0 based.
        second: usize,
    },
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidationIssue::InvalidRange {
                cue,
                start_ms,
                end_ms,
            } => write!(
                f,
                "cue {} end {end_ms}ms is not after start {start_ms}ms",
                cue + 1
            ),
            ValidationIssue::Overlap { first, second } => {
                write!(f, "cue {} overlaps cue {}", second + 1, first + 1)
            }
        }
    }
}

/// List every problem in a cue list, in list order. An empty
/// list means the cues are valid and do not overlap. Overlap is
/// checked against the previous cue in list order, so sort first
/// with [`sort_cues`] when the order is unknown.
pub fn validation_issues(cues: &[Cue]) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    for (i, cue) in cues.iter().enumerate() {
        if cue.end_ms <= cue.start_ms {
            issues.push(ValidationIssue::InvalidRange {
                cue: i,
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
            });
        }
        if i > 0 && cue.start_ms < cues[i - 1].end_ms {
            issues.push(ValidationIssue::Overlap {
                first: i - 1,
                second: i,
            });
        }
    }
    issues
}

/// Check a cue list and return the first problem as an error.
/// The cues are not changed.
pub fn validate(cues: &[Cue]) -> Result<(), Error> {
    match validation_issues(cues).into_iter().next() {
        None => Ok(()),
        Some(ValidationIssue::InvalidRange {
            start_ms, end_ms, ..
        }) => Err(Error::InvalidRange { start_ms, end_ms }),
        Some(issue @ ValidationIssue::Overlap { .. }) => Err(Error::InvalidCue(issue.to_string())),
    }
}

/// Parse one timestamp to milliseconds. Accepts `HH:MM:SS,mmm`,
/// `HH:MM:SS.mmm` and the short VTT form `MM:SS.mmm`. Hours may
/// pass 99. Minutes and seconds must stay under 60 and the
/// millisecond part must be exactly 3 digits.
pub fn parse_timestamp(value: &str) -> Result<u64, Error> {
    let bad = || Error::InvalidTimestamp(value.trim().to_string());
    let value = value.trim();
    let (hms, millis) = value.rsplit_once([',', '.']).ok_or_else(bad)?;
    if millis.len() != 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let parts: Vec<&str> = hms.split(':').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(bad());
    }
    let nums: Vec<u64> = parts
        .iter()
        .map(|p| p.parse::<u64>().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    let (h, m, s) = match nums.as_slice() {
        [m, s] => (0, *m, *s),
        [h, m, s] => (*h, *m, *s),
        _ => return Err(bad()),
    };
    if m >= 60 || s >= 60 {
        return Err(bad());
    }
    let millis: u64 = millis.parse().map_err(|_| bad())?;
    h.checked_mul(60)
        .and_then(|v| v.checked_add(m))
        .and_then(|v| v.checked_mul(60))
        .and_then(|v| v.checked_add(s))
        .and_then(|v| v.checked_mul(1000))
        .and_then(|v| v.checked_add(millis))
        .ok_or_else(bad)
}

/// Format milliseconds as `HH:MM:SS` plus the separator and 3
/// millisecond digits. Hours grow past 2 digits when needed, so
/// 100 hours prints as `100:00:00,000` with a comma separator.
pub fn format_timestamp(ms: u64, separator: char) -> String {
    let h = ms / 3_600_000;
    let m = (ms / 60_000) % 60;
    let s = (ms / 1000) % 60;
    let milli = ms % 1000;
    format!("{h:02}:{m:02}:{s:02}{separator}{milli:03}")
}

/// One block of input lines with 1 based line numbers.
struct Block {
    lines: Vec<(usize, String)>,
}

/// Split input into blank line separated blocks. A leading BOM
/// is dropped. CRLF and LF endings both work. Line numbers stay
/// true to the original input so errors can name the line.
fn blocks(input: &str) -> Vec<Block> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut out: Vec<Block> = Vec::new();
    let mut current: Vec<(usize, String)> = Vec::new();
    for (i, raw) in input.split('\n').enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim().is_empty() {
            if !current.is_empty() {
                out.push(Block {
                    lines: std::mem::take(&mut current),
                });
            }
        } else {
            current.push((i + 1, line.to_string()));
        }
    }
    if !current.is_empty() {
        out.push(Block { lines: current });
    }
    out
}

/// Parse a timing line such as `00:00:01,000 --> 00:00:02,500`.
/// Anything after the end time, VTT cue settings or SRT
/// coordinates, is ignored.
fn parse_timing(line_no: usize, line: &str) -> Result<(u64, u64), Error> {
    let (a, b) = line
        .split_once("-->")
        .ok_or_else(|| Error::InvalidCue(format!("line {line_no}: {line}")))?;
    let end = b.split_whitespace().next().unwrap_or("");
    let start = parse_timestamp(a).map_err(|_| Error::InvalidTimestampAt {
        line: line_no,
        value: a.trim().to_string(),
    })?;
    let end = parse_timestamp(end).map_err(|_| Error::InvalidTimestampAt {
        line: line_no,
        value: end.to_string(),
    })?;
    Ok((start, end))
}

fn is_index_line(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit())
}

/// Read SRT text into cues. Handles a BOM, CRLF or LF endings,
/// multi line text, a missing index line and the comma before
/// milliseconds. A written index is kept. A missing index takes
/// the cue position. Text is kept byte for byte. Overlapping
/// cues are kept and left for [`validate`] to report.
pub fn parse_srt(input: &str) -> Result<Vec<Cue>, Error> {
    let mut cues = Vec::new();
    for block in blocks(input) {
        let first = &block.lines[0];
        let (index, timing_at) = if is_index_line(&first.1) {
            (first.1.trim().parse::<usize>().unwrap_or(0), 1)
        } else {
            (cues.len() + 1, 0)
        };
        let Some((line_no, timing)) = block.lines.get(timing_at) else {
            return Err(Error::InvalidCue(format!(
                "line {}: index with no timing line",
                first.0
            )));
        };
        let (start, end) = parse_timing(*line_no, timing)?;
        let text = block.lines[timing_at + 1..]
            .iter()
            .map(|(_, l)| l.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        cues.push(Cue::with_index(index, start, end, text)?);
    }
    Ok(cues)
}

/// Read SRT bytes into cues. Bytes that are not valid UTF-8
/// return [`Error::InvalidUtf8`]. Random bytes never panic.
pub fn parse_srt_bytes(input: &[u8]) -> Result<Vec<Cue>, Error> {
    let text = std::str::from_utf8(input).map_err(|_| Error::InvalidUtf8)?;
    parse_srt(text)
}

/// Write cues as SRT text. UTF-8, no BOM, LF endings. A cue
/// with index 0 is written with its position in the list.
pub fn write_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        let index = if cue.index == 0 { i + 1 } else { cue.index };
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index,
            format_timestamp(cue.start_ms, ','),
            format_timestamp(cue.end_ms, ','),
            cue.text
        ));
    }
    out
}

/// Read VTT text into cues. The WEBVTT header is required and
/// may follow a BOM. Timestamps take a dot before milliseconds
/// and may drop the hours. Cue identifiers are accepted and the
/// cue index becomes its position, since VTT identifiers are
/// free text. NOTE, STYLE and REGION blocks are skipped. Cue
/// settings after the end time are ignored. Text is kept byte
/// for byte.
pub fn parse_vtt(input: &str) -> Result<Vec<Cue>, Error> {
    let mut blocks = blocks(input).into_iter();
    let header = blocks.next().ok_or(Error::MissingVttHeader)?;
    let first = header.lines.first().map(|(_, l)| l.as_str()).unwrap_or("");
    if !(first == "WEBVTT" || first.starts_with("WEBVTT ") || first.starts_with("WEBVTT\t")) {
        return Err(Error::MissingVttHeader);
    }
    let mut cues = Vec::new();
    for block in blocks {
        let first = &block.lines[0].1;
        if first == "NOTE"
            || first.starts_with("NOTE ")
            || first.starts_with("NOTE\t")
            || first == "STYLE"
            || first == "REGION"
        {
            continue;
        }
        let timing_at = if first.contains("-->") { 0 } else { 1 };
        let Some((line_no, timing)) = block.lines.get(timing_at) else {
            return Err(Error::InvalidCue(format!(
                "line {}: identifier with no timing line",
                block.lines[0].0
            )));
        };
        let (start, end) = parse_timing(*line_no, timing)?;
        let text = block.lines[timing_at + 1..]
            .iter()
            .map(|(_, l)| l.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        cues.push(Cue::with_index(cues.len() + 1, start, end, text)?);
    }
    Ok(cues)
}

/// Read VTT bytes into cues. Bytes that are not valid UTF-8
/// return [`Error::InvalidUtf8`]. Random bytes never panic.
pub fn parse_vtt_bytes(input: &[u8]) -> Result<Vec<Cue>, Error> {
    let text = std::str::from_utf8(input).map_err(|_| Error::InvalidUtf8)?;
    parse_vtt(text)
}

/// Write cues as VTT text. UTF-8, no BOM, LF endings, WEBVTT
/// header first. Cue settings and identifiers are not written,
/// so a VTT round trip keeps times and text only.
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

/// Number cues from 1 in list order.
pub fn renumber(cues: &mut [Cue]) {
    for (i, cue) in cues.iter_mut().enumerate() {
        cue.index = i + 1;
    }
}

/// Sort cues by start, then end, and renumber from 1. Text and
/// times are not changed.
pub fn sort_cues(cues: &mut [Cue]) {
    cues.sort_by_key(|c| (c.start_ms, c.end_ms));
    renumber(cues);
}

/// Shift every cue by a signed millisecond offset. A negative
/// shift clamps at zero and keeps each cue duration, so no cue
/// is pushed before the start of the media.
pub fn shift_cues(cues: &mut [Cue], delta_ms: i64) {
    for cue in cues.iter_mut() {
        let applied = delta_ms.max(-(cue.start_ms.min(i64::MAX as u64) as i64));
        cue.start_ms = (cue.start_ms as i128 + applied as i128).max(0) as u64;
        cue.end_ms = (cue.end_ms as i128 + applied as i128).max(0) as u64;
    }
}

/// Split one cue at a time inside it. The text stays on the
/// first half and the second half starts empty for the editor
/// to fill. The second half takes the next index.
pub fn split_cue(cue: &Cue, at_ms: u64) -> Result<(Cue, Cue), Error> {
    if at_ms <= cue.start_ms || at_ms >= cue.end_ms {
        return Err(Error::InvalidRange {
            start_ms: cue.start_ms,
            end_ms: at_ms,
        });
    }
    Ok((
        Cue::with_index(cue.index, cue.start_ms, at_ms, cue.text.clone())?,
        Cue::with_index(cue.index + 1, at_ms, cue.end_ms, "")?,
    ))
}

/// Merge two cues into one. The result spans both times, keeps
/// the first index and joins the texts with a newline. An empty
/// text adds no blank line.
pub fn merge_cues(first: &Cue, second: &Cue) -> Result<Cue, Error> {
    let text = match (first.text.is_empty(), second.text.is_empty()) {
        (true, _) => second.text.clone(),
        (_, true) => first.text.clone(),
        _ => format!("{}\n{}", first.text, second.text),
    };
    Cue::with_index(
        first.index,
        first.start_ms.min(second.start_ms),
        first.end_ms.max(second.end_ms),
        text,
    )
}

/// Turn transcription segments from T4 into numbered cues, in
/// segment order. Segment text is kept as returned.
pub fn cues_from_segments(segments: &[Segment]) -> Result<Vec<Cue>, Error> {
    segments
        .iter()
        .enumerate()
        .map(|(i, s)| Cue::with_index(i + 1, s.start_ms, s.end_ms, s.text.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Bangla conjunct with virama and a zero width joiner, then a
    // vowel sign. Escapes keep the exact code points in the test.
    const BANGLA_JOINER: &str = "\u{0995}\u{09cd}\u{200d}\u{09b7}\u{09bf}";
    // Arabic line with a right to left mark, a number and an
    // English word.
    const ARABIC_MIXED: &str = "\u{0627}\u{0644}\u{0633}\u{0644}\u{0627}\u{0645} 123 hello\u{200f}";

    fn sample() -> Vec<Cue> {
        vec![
            Cue::with_index(1, 0, 1500, "আমি বাংলায় কথা বলি।").unwrap(),
            Cue::with_index(2, 1600, 3200, "أنا أتحدث العربية.").unwrap(),
            Cue::with_index(3, 3_661_250, 3_663_000, "Mixed বাংলা and English line").unwrap(),
        ]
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
        let cue = Cue::with_index(4, 1000, 3000, "hello").unwrap();
        let (a, b) = split_cue(&cue, 2000).unwrap();
        assert_eq!(
            (a.index, a.start_ms, a.end_ms, b.index, b.start_ms, b.end_ms),
            (4, 1000, 2000, 5, 2000, 3000)
        );
        assert!(split_cue(&cue, 3000).is_err());
        assert!(split_cue(&cue, 1000).is_err());
    }

    #[test]
    fn srt_bom_crlf_and_multiline_text() {
        let input = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\nfirst line\r\nsecond line\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nnext\r\n";
        let cues = parse_srt(input).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "first line\nsecond line");
        assert_eq!((cues[1].index, cues[1].start_ms), (2, 3000));
    }

    #[test]
    fn srt_missing_index_takes_position() {
        let input = "00:00:01,000 --> 00:00:02,000\none\n\n00:00:03,000 --> 00:00:04,000\ntwo\n";
        let cues = parse_srt(input).unwrap();
        assert_eq!((cues[0].index, cues[1].index), (1, 2));
    }

    #[test]
    fn srt_keeps_written_index() {
        let input = "7\n00:00:01,000 --> 00:00:02,000\none\n";
        assert_eq!(parse_srt(input).unwrap()[0].index, 7);
        assert!(write_srt(&parse_srt(input).unwrap()).starts_with("7\n"));
    }

    #[test]
    fn srt_comma_before_milliseconds() {
        let cues = parse_srt("1\n00:00:01,250 --> 00:00:02,750\nhi\n").unwrap();
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (1250, 2750));
        assert!(write_srt(&cues).contains("00:00:01,250 --> 00:00:02,750"));
    }

    #[test]
    fn vtt_dot_before_milliseconds() {
        let cues = parse_vtt("WEBVTT\n\n00:01.250 --> 00:02.750\nhi\n").unwrap();
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (1250, 2750));
        assert!(write_vtt(&cues).contains("00:00:01.250 --> 00:00:02.750"));
    }

    #[test]
    fn srt_empty_input_is_no_cues() {
        assert_eq!(parse_srt("").unwrap(), Vec::new());
        assert_eq!(parse_srt("\n\n").unwrap(), Vec::new());
    }

    #[test]
    fn vtt_identifier_note_and_settings() {
        let input = "WEBVTT - title\n\nNOTE\nmade by hand\n\ncue one\n00:01.000 --> 00:02.500 align:start position:0%\nhello\n\n00:03.000 --> 00:04.000\nworld\n";
        let cues = parse_vtt(input).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(
            (cues[0].index, cues[0].start_ms, cues[0].end_ms),
            (1, 1000, 2500)
        );
        assert_eq!(cues[1].text, "world");
    }

    #[test]
    fn vtt_style_and_region_blocks_are_skipped() {
        let input = "WEBVTT\n\nSTYLE\n::cue { color: lime }\n\nREGION\nid:fred\n\n00:01.000 --> 00:02.000\nhi\n";
        let cues = parse_vtt(input).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "hi");
    }

    #[test]
    fn vtt_bom_and_hours_optional() {
        let input = "\u{feff}WEBVTT\n\n01:02:03.004 --> 01:02:04.005\nwith hours\n\n02:03.004 --> 02:04.005\nwithout\n";
        let cues = parse_vtt(input).unwrap();
        assert_eq!(cues[0].start_ms, 3_723_004);
        assert_eq!(cues[1].start_ms, 123_004);
    }

    #[test]
    fn writers_use_lf_and_no_bom() {
        let cues = sample();
        for text in [write_srt(&cues), write_vtt(&cues)] {
            assert!(!text.starts_with('\u{feff}'));
            assert!(!text.contains('\r'));
        }
    }

    #[test]
    fn srt_to_vtt_to_srt_is_unchanged() {
        let cues = sample();
        let back = parse_vtt(&write_vtt(&parse_srt(&write_srt(&cues)).unwrap())).unwrap();
        assert_eq!(write_srt(&back), write_srt(&cues));
    }

    #[test]
    fn bangla_joiner_text_is_byte_for_byte() {
        let cues = vec![Cue::with_index(1, 0, 1000, BANGLA_JOINER).unwrap()];
        for back in [
            parse_srt(&write_srt(&cues)).unwrap(),
            parse_vtt(&write_vtt(&cues)).unwrap(),
        ] {
            assert_eq!(back[0].text.as_bytes(), BANGLA_JOINER.as_bytes());
        }
    }

    #[test]
    fn arabic_number_english_is_byte_for_byte() {
        let cues = vec![Cue::with_index(1, 0, 1000, ARABIC_MIXED).unwrap()];
        for back in [
            parse_srt(&write_srt(&cues)).unwrap(),
            parse_vtt(&write_vtt(&cues)).unwrap(),
        ] {
            assert_eq!(back[0].text.as_bytes(), ARABIC_MIXED.as_bytes());
        }
    }

    #[test]
    fn timestamp_59_59_plus_one_ms() {
        assert_eq!(parse_timestamp("00:59:59,999").unwrap() + 1, 3_600_000);
        assert_eq!(format_timestamp(3_600_000, ','), "01:00:00,000");
    }

    #[test]
    fn timestamp_over_100_hours() {
        let ms = parse_timestamp("100:00:00,000").unwrap();
        assert_eq!(ms, 360_000_000);
        assert_eq!(format_timestamp(ms, '.'), "100:00:00.000");
        let cues = vec![Cue::with_index(1, ms, ms + 1000, "late").unwrap()];
        assert_eq!(parse_srt(&write_srt(&cues)).unwrap(), cues);
    }

    #[test]
    fn bad_timestamps_are_errors_not_panics() {
        for bad in [
            "",
            "abc",
            "00:00:60,000",
            "00:60:00,000",
            "00:00:01,00",
            "00:00:01,0000",
            "-00:00:01,000",
            "00:00:01",
            "1:2:3:4,000",
            "99999999999999999999:00:00,000",
        ] {
            assert!(parse_timestamp(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn bad_timestamp_names_the_line() {
        let input =
            "1\n00:00:01,000 --> 00:00:02,000\nok\n\n2\n00:00:99,000 --> 00:01:00,000\nbad\n";
        match parse_srt(input) {
            Err(Error::InvalidTimestampAt { line, value }) => {
                assert_eq!(line, 6);
                assert_eq!(value, "00:00:99,000");
            }
            other => panic!("expected line error, got {other:?}"),
        }
    }

    #[test]
    fn merge_cues_spans_both_and_joins_text() {
        let a = Cue::with_index(1, 1000, 2000, "one").unwrap();
        let b = Cue::with_index(2, 2000, 3500, "two").unwrap();
        let merged = merge_cues(&a, &b).unwrap();
        assert_eq!(
            (
                merged.index,
                merged.start_ms,
                merged.end_ms,
                merged.text.as_str()
            ),
            (1, 1000, 3500, "one\ntwo")
        );
        let empty = Cue::with_index(3, 3500, 4000, "").unwrap();
        assert_eq!(merge_cues(&merged, &empty).unwrap().text, "one\ntwo");
    }

    #[test]
    fn shift_forward_and_negative_clamped_to_zero() {
        let mut cues = vec![
            Cue::with_index(1, 500, 1500, "a").unwrap(),
            Cue::with_index(2, 2000, 3000, "b").unwrap(),
        ];
        shift_cues(&mut cues, -1000);
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (0, 1000));
        assert_eq!((cues[1].start_ms, cues[1].end_ms), (1000, 2000));
        shift_cues(&mut cues, 250);
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (250, 1250));
    }

    #[test]
    fn set_start_and_end_validate() {
        let mut cue = Cue::new(1000, 2000, "x").unwrap();
        cue.set_start(500).unwrap();
        cue.set_end(2500).unwrap();
        assert_eq!((cue.start_ms, cue.end_ms), (500, 2500));
        assert!(cue.set_start(2500).is_err());
        assert!(cue.set_end(500).is_err());
        assert_eq!((cue.start_ms, cue.end_ms), (500, 2500));
    }

    #[test]
    fn sort_cues_orders_and_renumbers() {
        let mut cues = vec![
            Cue::with_index(9, 3000, 4000, "c").unwrap(),
            Cue::with_index(7, 0, 1000, "a").unwrap(),
            Cue::with_index(8, 1000, 2000, "b").unwrap(),
        ];
        sort_cues(&mut cues);
        let seen: Vec<(usize, &str)> = cues.iter().map(|c| (c.index, c.text.as_str())).collect();
        assert_eq!(seen, vec![(1, "a"), (2, "b"), (3, "c")]);
    }

    #[test]
    fn validation_reports_overlap_without_fixing() {
        let cues = vec![
            Cue::with_index(1, 0, 2000, "a").unwrap(),
            Cue::with_index(2, 1500, 3000, "b").unwrap(),
        ];
        assert_eq!(
            validation_issues(&cues),
            vec![ValidationIssue::Overlap {
                first: 0,
                second: 1
            }]
        );
        assert!(validate(&cues).is_err());
        assert_eq!(cues[1].start_ms, 1500);
    }

    #[test]
    fn validation_reports_bad_range_and_passes_clean_list() {
        let bad = Cue {
            index: 1,
            start_ms: 2000,
            end_ms: 2000,
            text: "x".into(),
        };
        assert_eq!(
            validation_issues(&[bad]),
            vec![ValidationIssue::InvalidRange {
                cue: 0,
                start_ms: 2000,
                end_ms: 2000
            }]
        );
        assert!(validate(&sample()).is_ok());
        assert!(validation_issues(&sample()).is_empty());
    }

    #[test]
    fn overlapping_file_is_read_as_written() {
        let input = "1\n00:00:00,000 --> 00:00:02,000\na\n\n2\n00:00:01,500 --> 00:00:03,000\nb\n";
        let cues = parse_srt(input).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(validation_issues(&cues).len(), 1);
    }

    #[test]
    fn invalid_utf8_bytes_are_an_error() {
        assert_eq!(
            parse_srt_bytes(&[0xff, 0xfe, 0x00]),
            Err(Error::InvalidUtf8)
        );
        assert_eq!(
            parse_vtt_bytes(&[0xff, 0xfe, 0x00]),
            Err(Error::InvalidUtf8)
        );
    }
}
