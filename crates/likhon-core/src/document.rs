//! Editor document for Likhon. T7 checkpoint.
//!
//! The document lives in Rust. The UI sends commands and gets
//! back cues and issues, so the tested T5 subtitle code and
//! the T6 text checks are the only place editing rules live.
//! A command that fails changes nothing and adds no undo step.
//! Cues the user did not touch keep their text byte for byte
//! through any edit and any export. Text is never normalised.

use crate::subtitle::{
    merge_cues, parse_srt, parse_timestamp, parse_vtt, renumber, shift_cues, write_srt, write_vtt,
    Cue, Error,
};
use crate::textcheck::{check_cue, CheckOptions, TextIssue};

/// Undo steps kept. The T7 ticket asks for at least 50.
pub const MAX_UNDO_STEPS: usize = 100;

/// Which subtitle format a document was opened from, and the
/// default format it exports to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// SubRip text.
    Srt,
    /// WebVTT text.
    Vtt,
}

/// One T6 issue tied to the cue it was found in. `cue` is the
/// position in the cue list, 0 based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueIssue {
    /// Position of the cue in the list, 0 based.
    pub cue: usize,
    /// The text issue from the T6 checker.
    pub issue: TextIssue,
}

/// One open subtitle document with undo, redo and a dirty flag.
#[derive(Clone, Debug)]
pub struct Document {
    cues: Vec<Cue>,
    format: Format,
    saved: Vec<Cue>,
    undo: Vec<Vec<Cue>>,
    redo: Vec<Vec<Cue>>,
}

fn out_of_range(cue: usize) -> Error {
    Error::InvalidCue(format!("cue {cue} is out of range"))
}

impl Document {
    /// Open subtitle text. A WEBVTT header means VTT, anything
    /// else is read as SRT. Bad input returns an error and no
    /// document.
    pub fn open(text: &str) -> Result<Self, Error> {
        let head = text.strip_prefix('\u{feff}').unwrap_or(text);
        if head.starts_with("WEBVTT") {
            Self::open_vtt(text)
        } else {
            Self::open_srt(text)
        }
    }

    /// Open SRT text.
    pub fn open_srt(text: &str) -> Result<Self, Error> {
        Ok(Self::from_cues(parse_srt(text)?, Format::Srt))
    }

    /// Open VTT text.
    pub fn open_vtt(text: &str) -> Result<Self, Error> {
        Ok(Self::from_cues(parse_vtt(text)?, Format::Vtt))
    }

    /// Make a document from cues already in memory, for
    /// transcription results. The document starts clean.
    pub fn from_cues(cues: Vec<Cue>, format: Format) -> Self {
        Self {
            saved: cues.clone(),
            cues,
            format,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// The cues, in list order.
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    /// The format the document was opened from.
    pub fn format(&self) -> Format {
        self.format
    }

    /// True when the cues differ from the last saved state.
    /// Undoing back to the saved state clears it.
    pub fn is_dirty(&self) -> bool {
        self.cues != self.saved
    }

    /// Mark the current cues as saved, after a file write.
    pub fn mark_saved(&mut self) {
        self.saved = self.cues.clone();
    }

    /// Export as SRT or VTT text. Exporting alone does not
    /// clear the dirty flag, the caller marks saved once the
    /// file write has succeeded.
    pub fn export(&self, format: Format) -> String {
        match format {
            Format::Srt => write_srt(&self.cues),
            Format::Vtt => write_vtt(&self.cues),
        }
    }

    /// Issues for every cue, in cue order, with the default
    /// layout limits. Recomputed on each call, so an edit is
    /// reflected at once.
    pub fn issues(&self) -> Vec<CueIssue> {
        self.issues_with_options(&CheckOptions::default())
    }

    /// Issues for every cue with caller layout limits,
    /// characters per line, lines per cue and characters
    /// per second. Each cue goes through check_cue, the
    /// same entry point a cue list check would call.
    pub fn issues_with_options(&self, options: &CheckOptions) -> Vec<CueIssue> {
        let mut out = Vec::new();
        for (cue, item) in self.cues.iter().enumerate() {
            for issue in check_cue(&item.text, item.start_ms, item.end_ms, options) {
                out.push(CueIssue { cue, issue });
            }
        }
        out
    }

    /// Position of the cue playing at `ms`, if any. The first
    /// matching cue wins when cues overlap.
    pub fn active_cue_at(&self, ms: u64) -> Option<usize> {
        self.cues
            .iter()
            .position(|cue| cue.start_ms <= ms && ms < cue.end_ms)
    }

    /// True when undo can run.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// True when redo can run.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undo steps currently held.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// Step back one edit. Returns false when there is
    /// nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.cues, previous);
        self.redo.push(current);
        true
    }

    /// Step forward one undone edit. A new edit clears redo.
    /// Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.cues, next);
        self.undo.push(current);
        true
    }

    fn commit(&mut self, next: Vec<Cue>) {
        if next == self.cues {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.cues, next));
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn cue_mut_check(&self, cue: usize) -> Result<(), Error> {
        if cue >= self.cues.len() {
            return Err(out_of_range(cue));
        }
        Ok(())
    }

    /// Replace one cue text. Other cues stay byte for byte.
    pub fn edit_text(&mut self, cue: usize, text: impl Into<String>) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let mut next = self.cues.clone();
        next[cue].text = text.into();
        self.commit(next);
        Ok(())
    }

    /// Apply a checker suggestion to one cue. This is the
    /// only way a suggestion lands, and only when the user
    /// asks for it by an explicit command.
    pub fn apply_suggestion(&mut self, cue: usize, suggestion: &str) -> Result<(), Error> {
        self.edit_text(cue, suggestion.to_string())
    }

    /// Set one cue start from a `hh:mm:ss,mmm` field. Bad
    /// input returns an error and changes nothing.
    pub fn set_start_text(&mut self, cue: usize, value: &str) -> Result<(), Error> {
        let ms = parse_timestamp(value)?;
        self.set_start_ms(cue, ms)
    }

    /// Set one cue end from a `hh:mm:ss,mmm` field. Bad
    /// input returns an error and changes nothing.
    pub fn set_end_text(&mut self, cue: usize, value: &str) -> Result<(), Error> {
        let ms = parse_timestamp(value)?;
        self.set_end_ms(cue, ms)
    }

    /// Set one cue start in milliseconds.
    pub fn set_start_ms(&mut self, cue: usize, ms: u64) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let mut next = self.cues.clone();
        next[cue].set_start(ms)?;
        self.commit(next);
        Ok(())
    }

    /// Set one cue end in milliseconds.
    pub fn set_end_ms(&mut self, cue: usize, ms: u64) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let mut next = self.cues.clone();
        next[cue].set_end(ms)?;
        self.commit(next);
        Ok(())
    }

    /// Nudge one cue start by a signed offset, 100 ms steps
    /// in the UI. Clamps at zero and fails when the result
    /// is not before the end.
    pub fn nudge_start(&mut self, cue: usize, delta_ms: i64) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let start = self.cues[cue].start_ms as i128 + delta_ms as i128;
        self.set_start_ms(cue, start.max(0) as u64)
    }

    /// Nudge one cue end by a signed offset.
    pub fn nudge_end(&mut self, cue: usize, delta_ms: i64) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let end = self.cues[cue].end_ms as i128 + delta_ms as i128;
        self.set_end_ms(cue, end.max(0) as u64)
    }

    /// Split one cue at the playhead. When `text_byte` names
    /// a byte offset on a character boundary, the text
    /// splits there too, trimmed of the split point spaces.
    /// Without it the text stays on the first half.
    pub fn split(&mut self, cue: usize, at_ms: u64, text_byte: Option<usize>) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let old = &self.cues[cue];
        if at_ms <= old.start_ms || at_ms >= old.end_ms {
            return Err(Error::InvalidRange {
                start_ms: old.start_ms,
                end_ms: at_ms,
            });
        }
        let (first_text, second_text) = match text_byte {
            Some(byte) => {
                if byte > old.text.len() || !old.text.is_char_boundary(byte) {
                    return Err(Error::InvalidCue(
                        "split point is not on a character boundary".into(),
                    ));
                }
                (
                    old.text[..byte].trim_end().to_string(),
                    old.text[byte..].trim_start().to_string(),
                )
            }
            None => (old.text.clone(), String::new()),
        };
        let first = Cue::with_index(old.index, old.start_ms, at_ms, first_text)?;
        let second = Cue::with_index(old.index + 1, at_ms, old.end_ms, second_text)?;
        let mut next = self.cues.clone();
        next.splice(cue..=cue, [first, second]);
        renumber(&mut next);
        self.commit(next);
        Ok(())
    }

    /// Merge one cue with the next cue.
    pub fn merge_with_next(&mut self, cue: usize) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        if cue + 1 >= self.cues.len() {
            return Err(out_of_range(cue + 1));
        }
        let merged = merge_cues(&self.cues[cue], &self.cues[cue + 1])?;
        let mut next = self.cues.clone();
        next.splice(cue..=cue + 1, [merged]);
        renumber(&mut next);
        self.commit(next);
        Ok(())
    }

    /// Delete one cue.
    pub fn delete(&mut self, cue: usize) -> Result<(), Error> {
        self.cue_mut_check(cue)?;
        let mut next = self.cues.clone();
        next.remove(cue);
        renumber(&mut next);
        self.commit(next);
        Ok(())
    }

    /// Add an empty cue at the playhead, two seconds long or
    /// up to the next cue start when that is sooner. Returns
    /// the position of the new cue.
    pub fn add_at(&mut self, playhead_ms: u64) -> Result<usize, Error> {
        let position = self
            .cues
            .iter()
            .position(|cue| cue.start_ms > playhead_ms)
            .unwrap_or(self.cues.len());
        let mut end_ms = playhead_ms.saturating_add(2000);
        if let Some(next) = self.cues.get(position) {
            if next.start_ms > playhead_ms && next.start_ms < end_ms {
                end_ms = next.start_ms;
            }
        }
        if end_ms <= playhead_ms {
            end_ms = playhead_ms + 1;
        }
        let mut next = self.cues.clone();
        next.insert(position, Cue::new(playhead_ms, end_ms, "")?);
        renumber(&mut next);
        self.commit(next);
        Ok(position)
    }

    /// Shift every cue by a signed offset. A negative shift
    /// clamps at zero and keeps each cue duration.
    pub fn shift_all(&mut self, delta_ms: i64) {
        let mut next = self.cues.clone();
        shift_cues(&mut next, delta_ms);
        self.commit(next);
    }
}
