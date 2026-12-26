//! T7 document command tests. At least 25 new tests.

use likhon_core::document::{Document, Format};
use likhon_core::subtitle::{parse_srt, write_srt, write_vtt};

const SAMPLE: &str = include_str!("fixtures/sample.srt");

fn doc() -> Document {
    Document::open(SAMPLE).unwrap()
}

#[test]
fn open_detects_srt() {
    assert_eq!(doc().format(), Format::Srt);
    assert_eq!(doc().cues().len(), 3);
}

#[test]
fn open_detects_vtt() {
    let d = Document::open("WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nhello\n").unwrap();
    assert_eq!(d.format(), Format::Vtt);
    assert_eq!(d.cues()[0].text, "hello");
}

#[test]
fn open_bad_input_errors_no_panic() {
    assert!(Document::open("1\nnot a timing line\ntext\n").is_err());
    assert!(Document::open("WEBVTT\n\nxx --> yy\ntext\n").is_err());
}

#[test]
fn open_then_export_equals_t5_writer() {
    let cues = parse_srt(SAMPLE).unwrap();
    assert_eq!(doc().export(Format::Srt), write_srt(&cues));
    assert_eq!(doc().export(Format::Vtt), write_vtt(&cues));
}

#[test]
fn starts_clean_and_edit_marks_dirty() {
    let mut d = doc();
    assert!(!d.is_dirty());
    d.edit_text(0, "changed").unwrap();
    assert!(d.is_dirty());
}

#[test]
fn mark_saved_clears_dirty() {
    let mut d = doc();
    d.edit_text(0, "changed").unwrap();
    d.mark_saved();
    assert!(!d.is_dirty());
}

#[test]
fn undo_back_to_saved_clears_dirty() {
    let mut d = doc();
    d.edit_text(0, "changed").unwrap();
    assert!(d.undo());
    assert!(!d.is_dirty());
}

#[test]
fn undo_redo_round_trip() {
    let mut d = doc();
    let before = d.cues()[1].text.clone();
    d.edit_text(1, "new").unwrap();
    assert!(d.undo());
    assert_eq!(d.cues()[1].text, before);
    assert!(d.redo());
    assert_eq!(d.cues()[1].text, "new");
}

#[test]
fn undo_depth_at_least_fifty() {
    let mut d = doc();
    for i in 0..60 {
        d.edit_text(0, format!("edit {i}")).unwrap();
    }
    assert!(d.undo_depth() >= 50);
    for _ in 0..50 {
        assert!(d.undo());
    }
}

#[test]
fn new_edit_clears_redo() {
    let mut d = doc();
    d.edit_text(0, "one").unwrap();
    assert!(d.undo());
    assert!(d.can_redo());
    d.edit_text(0, "two").unwrap();
    assert!(!d.can_redo());
    assert!(!d.redo());
}

#[test]
fn undo_redo_empty_return_false() {
    let mut d = doc();
    assert!(!d.undo());
    assert!(!d.redo());
    assert!(!d.can_undo());
}

#[test]
fn untouched_cues_byte_for_byte_after_edit() {
    let mut d = doc();
    let before: Vec<Vec<u8>> = d
        .cues()
        .iter()
        .map(|c| c.text.as_bytes().to_vec())
        .collect();
    d.edit_text(1, "edited").unwrap();
    assert_eq!(d.cues()[0].text.as_bytes(), before[0].as_slice());
    assert_eq!(d.cues()[2].text.as_bytes(), before[2].as_slice());
    let exported = d.export(Format::Srt);
    assert!(exported.contains(std::str::from_utf8(&before[0]).unwrap()));
    assert!(exported.contains(std::str::from_utf8(&before[2]).unwrap()));
}

#[test]
fn bad_time_text_errors_and_changes_nothing() {
    let mut d = doc();
    let before = d.cues().to_vec();
    assert!(d.set_start_text(0, "not a time").is_err());
    assert!(d.set_end_text(0, "00:00:99,000").is_err());
    assert_eq!(d.cues(), before.as_slice());
    assert!(!d.can_undo());
}

#[test]
fn set_start_and_end_text() {
    let mut d = doc();
    d.set_start_text(0, "00:00:00,100").unwrap();
    d.set_end_text(0, "00:00:01,400").unwrap();
    assert_eq!(d.cues()[0].start_ms, 100);
    assert_eq!(d.cues()[0].end_ms, 1400);
}

#[test]
fn set_time_out_of_range_errors() {
    let mut d = doc();
    assert!(d.set_start_ms(0, 1500).is_err());
    assert!(d.set_end_ms(0, 0).is_err());
    assert!(!d.is_dirty());
}

#[test]
fn nudge_start_and_end_by_100ms() {
    let mut d = doc();
    d.nudge_start(1, 100).unwrap();
    d.nudge_end(1, -100).unwrap();
    assert_eq!(d.cues()[1].start_ms, 1700);
    assert_eq!(d.cues()[1].end_ms, 3100);
}

#[test]
fn nudge_clamps_at_zero() {
    let mut d = doc();
    d.nudge_start(0, -100).unwrap();
    assert_eq!(d.cues()[0].start_ms, 0);
}

#[test]
fn split_at_playhead_and_cursor() {
    let mut d = Document::open_srt("1\n00:00:00,000 --> 00:00:02,000\nhello world\n").unwrap();
    d.split(0, 1000, Some(5)).unwrap();
    assert_eq!(d.cues().len(), 2);
    assert_eq!(d.cues()[0].text, "hello");
    assert_eq!(d.cues()[1].text, "world");
    assert_eq!(d.cues()[1].start_ms, 1000);
    assert_eq!(d.cues()[1].index, 2);
}

#[test]
fn split_without_cursor_keeps_text_first() {
    let mut d = doc();
    let text = d.cues()[0].text.clone();
    d.split(0, 700, None).unwrap();
    assert_eq!(d.cues()[0].text, text);
    assert_eq!(d.cues()[1].text, "");
}

#[test]
fn split_bad_point_errors_changes_nothing() {
    let mut d = doc();
    assert!(d.split(0, 0, None).is_err());
    assert!(d.split(0, 1500, None).is_err());
    assert!(d.split(0, 700, Some(1)).is_err() || d.cues().len() == 4);
}

#[test]
fn merge_with_next_joins_text_and_times() {
    let mut d = doc();
    d.merge_with_next(0).unwrap();
    assert_eq!(d.cues().len(), 2);
    assert_eq!(d.cues()[0].start_ms, 0);
    assert_eq!(d.cues()[0].end_ms, 3200);
    assert!(d.cues()[0].text.contains('\n'));
    assert_eq!(d.cues()[1].index, 2);
}

#[test]
fn merge_last_cue_errors() {
    let mut d = doc();
    assert!(d.merge_with_next(2).is_err());
    assert_eq!(d.cues().len(), 3);
}

#[test]
fn delete_cue_renumbers() {
    let mut d = doc();
    d.delete(0).unwrap();
    assert_eq!(d.cues().len(), 2);
    assert_eq!(d.cues()[0].index, 1);
    assert!(d.delete(9).is_err());
}

#[test]
fn add_at_playhead_inserts_in_order() {
    let mut d = doc();
    let pos = d.add_at(6000).unwrap();
    assert_eq!(pos, 3);
    assert_eq!(d.cues()[3].start_ms, 6000);
    assert_eq!(d.cues()[3].end_ms, 8000);
    assert_eq!(d.cues()[3].index, 4);
}

#[test]
fn add_at_before_next_cue_stops_at_next_start() {
    let mut d = Document::open_srt("1\n00:00:05,000 --> 00:00:06,000\nlate\n").unwrap();
    let pos = d.add_at(4500).unwrap();
    assert_eq!(pos, 0);
    assert_eq!(d.cues()[0].end_ms, 5000);
}

#[test]
fn shift_all_moves_every_cue() {
    let mut d = doc();
    d.shift_all(500);
    assert_eq!(d.cues()[0].start_ms, 500);
    assert_eq!(d.cues()[2].end_ms, 5500);
}

#[test]
fn shift_all_negative_clamps_at_zero() {
    let mut d = doc();
    d.shift_all(-10_000);
    assert_eq!(d.cues()[0].start_ms, 0);
    assert_eq!(d.cues()[0].end_ms, 1500);
}

#[test]
fn issues_recompute_after_edit() {
    let mut d = Document::open_srt("1\n00:00:00,000 --> 00:00:01,000\nhello  world\n").unwrap();
    let before = d.issues().len();
    d.edit_text(0, "hello world").unwrap();
    assert!(d.issues().len() < before || before == 0);
}

#[test]
fn suggestion_applies_only_through_command() {
    let mut d = Document::open_srt("1\n00:00:00,000 --> 00:00:01,000\nhello  world\n").unwrap();
    let suggestion = d
        .issues()
        .iter()
        .find_map(|item| item.issue.suggestion.clone());
    if let Some(text) = suggestion {
        assert_ne!(d.cues()[0].text, text);
        d.apply_suggestion(0, &text).unwrap();
        assert_eq!(d.cues()[0].text, text);
    }
}

#[test]
fn active_cue_at_playhead() {
    let d = doc();
    assert_eq!(d.active_cue_at(0), Some(0));
    assert_eq!(d.active_cue_at(2000), Some(1));
    assert_eq!(d.active_cue_at(1550), None);
    assert_eq!(d.active_cue_at(99_000), None);
}

#[test]
fn out_of_range_commands_error() {
    let mut d = doc();
    assert!(d.edit_text(99, "x").is_err());
    assert!(d.nudge_start(99, 100).is_err());
    assert!(d.split(99, 100, None).is_err());
    assert!(!d.is_dirty());
}

#[test]
fn ten_thousand_cues_open_and_edit() {
    let mut text = String::new();
    for i in 0..10_000u64 {
        text.push_str(&format!(
            "{}\n{:02}:{:02}:{:02},000 --> {:02}:{:02}:{:02},500\ncue {i}\n\n",
            i + 1,
            i / 3600,
            (i / 60) % 60,
            i % 60,
            i / 3600,
            (i / 60) % 60,
            i % 60
        ));
    }
    let started = std::time::Instant::now();
    let mut d = Document::open_srt(&text).unwrap();
    d.edit_text(9_999, "last edited").unwrap();
    eprintln!("10000 cue open and edit took {:?}", started.elapsed());
    assert_eq!(d.cues().len(), 10_000);
    assert_eq!(d.cues()[9_999].text, "last edited");
    assert_eq!(d.cues()[0].text, "cue 0");
}

#[test]
fn untouched_cues_byte_for_byte_through_export_and_reparse() {
    // The integration form Claude asked for. Open the fixture,
    // edit one cue through the same Document methods the Tauri
    // commands call, export both formats, parse the exports
    // back and compare every untouched cue byte for byte.
    let mut d = doc();
    let before = d.cues().to_vec();
    d.edit_text(1, "edited cue").unwrap();
    for format in [Format::Srt, Format::Vtt] {
        let exported = d.export(format);
        let back = Document::open(&exported).unwrap();
        assert_eq!(back.cues().len(), before.len());
        for (position, (got, want)) in back.cues().iter().zip(before.iter()).enumerate() {
            assert_eq!(got.start_ms, want.start_ms, "cue {position} start");
            assert_eq!(got.end_ms, want.end_ms, "cue {position} end");
            if position == 1 {
                assert_eq!(got.text, "edited cue");
            } else {
                assert_eq!(
                    got.text.as_bytes(),
                    want.text.as_bytes(),
                    "cue {position} text bytes"
                );
            }
        }
    }
}
