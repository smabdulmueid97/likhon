//! T5 subtitle model checks that need fixture files, random
//! input or the segment conversion.

use std::path::PathBuf;

use likhon_core::subtitle::{
    cues_from_segments, parse_srt, parse_srt_bytes, parse_vtt, parse_vtt_bytes, write_srt,
    write_vtt, Cue,
};
use likhon_core::transcribe::Segment;
use proptest::prelude::*;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn srt_fixture_reads_bangla_and_arabic() {
    let cues = parse_srt(&fixture("sample.srt")).unwrap();
    assert_eq!(cues.len(), 3);
    // Conjunct with virama and zero width joiner, byte for byte.
    assert!(cues[0]
        .text
        .starts_with("\u{0995}\u{09cd}\u{200d}\u{09b7}\u{09bf}"));
    assert!(cues[1].text.contains("123 hello\u{200f}"));
    assert_eq!(cues[2].text.lines().count(), 2);
    assert_eq!(write_srt(&cues), fixture("sample.srt"));
}

#[test]
fn vtt_fixture_matches_srt_fixture() {
    let from_vtt = parse_vtt(&fixture("sample.vtt")).unwrap();
    let from_srt = parse_srt(&fixture("sample.srt")).unwrap();
    assert_eq!(from_vtt, from_srt);
    assert_eq!(write_vtt(&from_vtt), fixture("sample.vtt"));
    assert_eq!(write_srt(&from_vtt), fixture("sample.srt"));
}

#[test]
fn segments_convert_to_numbered_cues() {
    let segments = vec![
        Segment::new(0, 1500, "আমি বাংলায় কথা বলি।").unwrap(),
        Segment::new(1600, 3200, "أنا أتحدث العربية.").unwrap(),
    ];
    let cues = cues_from_segments(&segments).unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!((cues[0].index, cues[1].index), (1, 2));
    assert_eq!(cues[0].text, segments[0].text);
    assert_eq!(parse_srt(&write_srt(&cues)).unwrap(), cues);
}

#[test]
fn random_bytes_never_panic() {
    // Fixed seed LCG, so a failure repeats on every machine.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u8
    };
    for _ in 0..1000 {
        let len = (next() as usize) % 200;
        let bytes: Vec<u8> = (0..len).map(|_| next()).collect();
        let _ = parse_srt_bytes(&bytes);
        let _ = parse_vtt_bytes(&bytes);
        // Lossy text reaches the text readers too.
        let text = String::from_utf8_lossy(&bytes);
        let _ = parse_srt(&text);
        let _ = parse_vtt(&text);
    }
}

const TEXTS: [&str; 6] = [
    "hello world",
    "\u{0995}\u{09cd}\u{200d}\u{09b7}\u{09bf} \u{09ac}\u{09be}\u{0982}\u{09b2}\u{09be}",
    "\u{0627}\u{0644}\u{0633}\u{0644}\u{0627}\u{0645} 123 hello\u{200f}",
    "two\nlines here",
    "",
    "Mixed \u{09ac}\u{09be}\u{0982}\u{09b2}\u{09be} and \u{0627}\u{0644}\u{0639}\u{0631}\u{0628}\u{064a}\u{0629}",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// 1,000 random cue lists through SRT and VTT round trips.
    /// Starts rise in order and durations stay positive, so the
    /// cues are valid and numbered from 1.
    #[test]
    fn random_cues_round_trip(
        raw in prop::collection::vec((0u64..5000, 1u64..5000, 0usize..TEXTS.len()), 0..9)
    ) {
        let mut cues: Vec<Cue> = Vec::new();
        let mut at = 0u64;
        for (gap, duration, pick) in raw {
            at += gap;
            cues.push(
                Cue::with_index(cues.len() + 1, at, at + duration, TEXTS[pick]).unwrap(),
            );
            at += duration;
        }
        prop_assert_eq!(parse_srt(&write_srt(&cues)).unwrap(), cues.clone());
        prop_assert_eq!(parse_vtt(&write_vtt(&cues)).unwrap(), cues);
    }
}
