use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use likhon_core::audio::{decode_bytes, load_16k_mono_bytes, resample, to_mono, DecodedAudio};
use likhon_core::transcribe::{transcribe_file, CancelToken, TranscribeRequest};
use likhon_core::Error;

/// Build a 16 bit PCM wav in memory. No fixture file needed.
fn wav_bytes(sample_rate: u32, channels: u16, frames: usize) -> Vec<u8> {
    let data_len = frames * channels as usize * 2;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for i in 0..frames {
        let t = i as f32 / sample_rate as f32;
        let v = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
        for _ in 0..channels {
            out.extend_from_slice(&((v * i16::MAX as f32) as i16).to_le_bytes());
        }
    }
    out
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn decode_stereo_wav_keeps_rate_and_channels() {
    let decoded = decode_bytes(wav_bytes(44_100, 2, 44_100), Some("wav")).unwrap();
    assert_eq!(decoded.sample_rate, 44_100);
    assert_eq!(decoded.channels, 2);
    assert_eq!(decoded.frames(), 44_100);
    assert_eq!(decoded.duration_ms(), 1000);
}

#[test]
fn decode_mp3_fixture() {
    let bytes = std::fs::read(fixture("en.mp3")).unwrap();
    let decoded = decode_bytes(bytes, Some("mp3")).unwrap();
    assert!(decoded.sample_rate >= 16_000);
    assert!(decoded.duration_ms() > 3_000);
}

#[test]
fn mono_mix_averages_channels() {
    let audio = DecodedAudio {
        sample_rate: 16_000,
        channels: 2,
        samples: vec![1.0, -1.0, 0.5, 0.5],
    };
    assert_eq!(to_mono(&audio), vec![0.0, 0.5]);
}

#[test]
fn resample_down_to_16k() {
    let input = vec![0.0f32; 48_000];
    let out = resample(&input, 48_000, 16_000);
    assert_eq!(out.len(), 16_000);
}

#[test]
fn resample_up_to_16k() {
    let input = vec![0.25f32; 8_000];
    let out = resample(&input, 8_000, 16_000);
    assert_eq!(out.len(), 16_000);
    assert!(out.iter().all(|v| (*v - 0.25).abs() < 0.001));
}

#[test]
fn load_16k_mono_from_stereo_wav() {
    let out = load_16k_mono_bytes(wav_bytes(44_100, 2, 44_100), Some("wav")).unwrap();
    assert_eq!(out.len(), 16_000);
}

#[test]
fn empty_bytes_are_empty_audio() {
    assert_eq!(
        decode_bytes(Vec::new(), Some("wav")),
        Err(Error::EmptyAudio)
    );
}

#[test]
fn corrupt_bytes_fail_to_decode() {
    let junk = vec![0xAB_u8; 512];
    assert!(decode_bytes(junk, Some("wav")).is_err());
}

#[test]
fn silent_wav_decodes_but_has_no_speech_energy() {
    let mut bytes = wav_bytes(16_000, 1, 16_000);
    for b in bytes.iter_mut().skip(44) {
        *b = 0;
    }
    let out = load_16k_mono_bytes(bytes, Some("wav")).unwrap();
    assert_eq!(out.len(), 16_000);
    assert!(out.iter().all(|v| *v == 0.0));
}

#[test]
fn missing_file_is_an_error() {
    let request = TranscribeRequest::new("/no/such/file.mp3", Some("en"), "/no/model.bin");
    let result = transcribe_file(&request, Box::new(|_| {}), &CancelToken::new());
    assert!(matches!(result, Err(Error::Audio(_))));
}

#[test]
fn missing_model_is_reported_before_engine_runs() {
    let request = TranscribeRequest::new(fixture("en.mp3"), Some("en"), "/no/model.bin");
    let result = transcribe_file(&request, Box::new(|_| {}), &CancelToken::new());
    assert!(matches!(result, Err(Error::ModelMissing(_))));
}

#[test]
fn cancel_before_start_returns_cancelled() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let request = TranscribeRequest::new(fixture("en.mp3"), Some("en"), "/no/model.bin");
    let result = transcribe_file(&request, Box::new(|_| {}), &cancel);
    assert_eq!(result.unwrap_err(), Error::Cancelled);
}

/// Real model run. CI sets LIKHON_TEST_MODEL after downloading the
/// tiny model with scripts/download-model.sh. Local runs without
/// the variable skip in plain sight, they do not fake a pass.
fn run_real_clip(clip: &str, language: &str) -> Option<Vec<likhon_core::transcribe::Segment>> {
    let model = std::env::var("LIKHON_TEST_MODEL").ok()?;
    let percents = Arc::new(Mutex::new(Vec::<u8>::new()));
    let seen = percents.clone();
    let request = TranscribeRequest::new(fixture(clip), Some(language), model);
    let segments = transcribe_file(
        &request,
        Box::new(move |p| seen.lock().unwrap().push(p)),
        &CancelToken::new(),
    )
    .expect("transcription should succeed with a real model");
    let percents = percents.lock().unwrap();
    assert_eq!(percents.first(), Some(&5));
    assert_eq!(percents.last(), Some(&100));
    for segment in &segments {
        println!(
            "[{} - {}] {}",
            segment.start_ms, segment.end_ms, segment.text
        );
        assert!(segment.end_ms > segment.start_ms);
    }
    Some(segments)
}

#[test]
fn english_clip_transcript_with_real_model() {
    let Some(segments) = run_real_clip("en.mp3", "en") else {
        println!("skip: LIKHON_TEST_MODEL not set");
        return;
    };
    assert!(!segments.is_empty(), "english clip gave no segments");
    let text = segments
        .iter()
        .map(|s| s.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("hello") || text.contains("world") || text.contains("subtitle"),
        "unexpected english transcript: {text}"
    );
}

#[test]
fn bangla_clip_transcript_with_real_model() {
    let Some(segments) = run_real_clip("bn.mp3", "bn") else {
        println!("skip: LIKHON_TEST_MODEL not set");
        return;
    };
    // Tiny model Bangla is weak. The honest check is timed
    // segments out, not correct words. The printed transcript
    // above is the record, right or wrong.
    assert!(!segments.is_empty(), "bangla clip gave no segments");
}
