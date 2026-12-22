//! Transcription command for Likhon.
//!
//! Input is a file path, a language code and a model path. Output
//! is timed segments. Progress reports percent from 0 to 100.
//! Cancel is a shared flag the caller can set from another thread,
//! for example from a Stop button. The model file is never bundled
//! in the app and never committed to git. A later ticket downloads
//! it on first run and checks its SHA256 before use.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::{audio, Error};

/// Tiny model, multilingual. About 75 MB on disk. Bangla and
/// Arabic accuracy with tiny is weak. The README states that in
/// plain words and the small model arrives in a later ticket.
pub const TINY_MODEL_FILE: &str = "ggml-tiny.bin";
pub const TINY_MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin";
/// Filled by scripts/download-model.sh after a checked download.
/// The script refuses a file whose hash differs.
pub const TINY_MODEL_SHA256: &str =
    "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21";

#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug)]
pub struct TranscribeRequest {
    pub file_path: PathBuf,
    /// Whisper language code such as "en", "bn" or "ar".
    /// None lets Whisper detect the language.
    pub language: Option<String>,
    pub model_path: PathBuf,
}

impl TranscribeRequest {
    pub fn new(
        file_path: impl Into<PathBuf>,
        language: Option<&str>,
        model_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            file_path: file_path.into(),
            language: language.map(|s| s.to_string()),
            model_path: model_path.into(),
        }
    }
}

/// One timed segment from transcription. Times are milliseconds
/// from the start. Turn segments into numbered subtitle cues
/// with `likhon_core::subtitle::cues_from_segments`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Start time in milliseconds from the start of the media.
    pub start_ms: u64,
    /// End time in milliseconds. Always after the start.
    pub end_ms: u64,
    /// Segment text as the engine returned it, trimmed.
    pub text: String,
}

impl Segment {
    /// Make a segment. Fails when the end is not after the start.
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
}

/// Progress callback. Percent runs 0 to 100. Decode reports the
/// first 5 percent, the model reports the rest, live as it runs.
pub type Progress = Box<dyn FnMut(u8) + Send>;

/// Transcribe a file. Returns timed segments in order.
pub fn transcribe_file(
    request: &TranscribeRequest,
    progress: Progress,
    cancel: &CancelToken,
) -> Result<Vec<Segment>, Error> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    if !request.file_path.exists() {
        return Err(Error::Audio(format!(
            "file not found: {}",
            request.file_path.display()
        )));
    }
    let mut progress = progress;
    let samples = audio::load_16k_mono(&request.file_path)?;
    progress(5);
    transcribe_samples(&samples, request, progress, cancel)
}

/// Transcribe 16 kHz mono samples already in memory.
pub fn transcribe_samples(
    samples: &[f32],
    request: &TranscribeRequest,
    progress: Progress,
    cancel: &CancelToken,
) -> Result<Vec<Segment>, Error> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    if samples.is_empty() {
        return Err(Error::EmptyAudio);
    }
    if !request.model_path.exists() {
        return Err(Error::ModelMissing(request.model_path.clone()));
    }
    run_engine(samples, request, progress, cancel)
}

#[cfg(feature = "whisper")]
fn run_engine(
    samples: &[f32],
    request: &TranscribeRequest,
    progress: Progress,
    cancel: &CancelToken,
) -> Result<Vec<Segment>, Error> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

    whisper_rs::install_logging_hooks();
    let model = request
        .model_path
        .to_str()
        .ok_or_else(|| Error::Audio("model path is not valid UTF-8".into()))?;
    let ctx = WhisperContext::new_with_params(model, WhisperContextParameters::default())
        .map_err(|e| Error::Transcribe(format!("load model: {e}")))?;
    let mut state = ctx
        .create_state()
        .map_err(|e| Error::Transcribe(format!("create state: {e}")))?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(request.language.as_deref());
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_translate(false);
    params.set_no_timestamps(false);

    let progress = Arc::new(std::sync::Mutex::new(progress));
    let progress_cb = progress.clone();
    params.set_progress_callback_safe(move |percent: i32| {
        let mapped = 5 + (percent.clamp(0, 100) as u32 * 95 / 100) as u8;
        if let Ok(mut cb) = progress_cb.lock() {
            cb(mapped);
        }
    });
    let cancel_flag = cancel.0.clone();
    params.set_abort_callback_safe(move || cancel_flag.load(Ordering::SeqCst));

    state
        .full(params, samples)
        .map_err(|e| Error::Transcribe(format!("run model: {e}")))?;

    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }

    let mut segments = Vec::new();
    for segment in state.as_iter() {
        // Timestamps are centiseconds. Times 10 gives milliseconds.
        let start_ms = (segment.start_timestamp().max(0) as u64) * 10;
        let mut end_ms = (segment.end_timestamp().max(0) as u64) * 10;
        if end_ms <= start_ms {
            end_ms = start_ms + 10;
        }
        let text = segment
            .to_str_lossy()
            .map_err(|e| Error::Transcribe(format!("segment text: {e}")))?
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        segments.push(Segment::new(start_ms, end_ms, text)?);
    }
    if let Ok(mut cb) = progress.lock() {
        cb(100);
    }
    Ok(segments)
}

#[cfg(not(feature = "whisper"))]
fn run_engine(
    _samples: &[f32],
    _request: &TranscribeRequest,
    _progress: Progress,
    _cancel: &CancelToken,
) -> Result<Vec<Segment>, Error> {
    Err(Error::Transcribe(
        "whisper engine is not in this build. Build likhon-core with the whisper feature.".into(),
    ))
}

/// Where the model will live after the first run download ticket.
/// Kept here so desktop and mobile agree on the file name.
pub fn model_file_name() -> &'static str {
    TINY_MODEL_FILE
}

pub fn model_path_in(dir: &Path) -> PathBuf {
    dir.join(TINY_MODEL_FILE)
}
