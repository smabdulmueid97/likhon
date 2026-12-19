//! Audio decode and resample for Whisper.
//!
//! Symphonia decodes wav, mp3, flac, ogg vorbis, aac in mp4 and a
//! few more formats in pure Rust, so the same code runs on desktop
//! and mobile. Output is always 16 kHz mono f32, the shape Whisper
//! needs. Video containers with a separate audio track work when
//! Symphonia can probe them. Odd formats fall back to the desktop
//! ffmpeg sidecar in a later ticket.

use std::fs::File;
use std::path::Path;

use symphonia::core::audio::{AudioBufferRef, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::Error;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: usize,
    /// Interleaved samples in the range minus 1 to 1.
    pub samples: Vec<f32>,
}

impl DecodedAudio {
    pub fn frames(&self) -> usize {
        self.samples.len().checked_div(self.channels).unwrap_or(0)
    }
    pub fn duration_ms(&self) -> u64 {
        (self.frames() as u64 * 1000)
            .checked_div(self.sample_rate as u64)
            .unwrap_or(0)
    }
}

/// Decode a file to interleaved f32 at its own sample rate.
pub fn decode_file(path: &Path) -> Result<DecodedAudio, Error> {
    let file =
        File::open(path).map_err(|e| Error::Audio(format!("open {}: {e}", path.display())))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    decode_stream(mss, &hint)
}

/// Decode bytes already in memory. Used by tests and later by the
/// mobile file picker, which hands the app bytes, not a path.
pub fn decode_bytes(bytes: Vec<u8>, extension: Option<&str>) -> Result<DecodedAudio, Error> {
    if bytes.is_empty() {
        return Err(Error::EmptyAudio);
    }
    let cursor = std::io::Cursor::new(bytes);
    let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    decode_stream(mss, &hint)
}

fn decode_stream(mss: MediaSourceStream, hint: &Hint) -> Result<DecodedAudio, Error> {
    let probed = symphonia::default::get_probe()
        .format(
            hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| Error::Audio(format!("probe: {e}")))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| Error::Audio("no audio track".into()))?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| Error::Audio(format!("decoder: {e}")))?;

    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(0);
    let mut samples: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(Error::Audio(format!("read packet: {e}"))),
        };
        if packet.track_id() != track.id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buffer) => {
                let spec: SignalSpec = *buffer.spec();
                sample_rate = spec.rate;
                channels = spec.channels.count();
                append_interleaved(&buffer, &mut samples);
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(Error::Audio(format!("decode: {e}"))),
        }
    }

    if samples.is_empty() || sample_rate == 0 || channels == 0 {
        return Err(Error::EmptyAudio);
    }
    Ok(DecodedAudio {
        sample_rate,
        channels,
        samples,
    })
}

fn append_interleaved(buffer: &AudioBufferRef<'_>, out: &mut Vec<f32>) {
    let spec = *buffer.spec();
    let mut converted = SampleBuffer::<f32>::new(buffer.frames() as u64, spec);
    converted.copy_interleaved_ref(buffer.clone());
    out.extend_from_slice(converted.samples());
}

/// Mix interleaved channels down to mono by averaging each frame.
pub fn to_mono(audio: &DecodedAudio) -> Vec<f32> {
    if audio.channels <= 1 {
        return audio.samples.clone();
    }
    audio
        .samples
        .chunks_exact(audio.channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Linear resample. Speech at 16 kHz survives linear interpolation
/// well, and it keeps the core free of a heavy resampler crate.
/// A windowed sinc resampler can replace this behind the same
/// function if a later ticket measures a real quality loss.
pub fn resample(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    if from_rate == to_rate {
        return samples.to_vec();
    }
    let out_len = (samples.len() as u64 * to_rate as u64 / from_rate as u64) as usize;
    if out_len == 0 {
        return Vec::new();
    }
    let step = from_rate as f64 / to_rate as f64;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * step;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = samples[idx.min(samples.len() - 1)];
        let b = samples[(idx + 1).min(samples.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

/// Full path from file to Whisper input: decode, mono, 16 kHz.
pub fn load_16k_mono(path: &Path) -> Result<Vec<f32>, Error> {
    let decoded = decode_file(path)?;
    Ok(resample(
        &to_mono(&decoded),
        decoded.sample_rate,
        TARGET_SAMPLE_RATE,
    ))
}

pub fn load_16k_mono_bytes(bytes: Vec<u8>, extension: Option<&str>) -> Result<Vec<f32>, Error> {
    let decoded = decode_bytes(bytes, extension)?;
    Ok(resample(
        &to_mono(&decoded),
        decoded.sample_rate,
        TARGET_SAMPLE_RATE,
    ))
}
