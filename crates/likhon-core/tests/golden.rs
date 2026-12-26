//! Golden command cases, shared with the TypeScript mock.
//!
//! tests/golden/commands.json at the repo root holds input
//! and output cases. This runner drives the Rust document
//! through the same methods the Tauri commands call. The
//! Vitest suite drives the browser preview mock through the
//! same file. Both assert the same expect block, so the mock
//! cannot drift from Rust without a test going red.

use likhon_core::document::{Document, Format};
use serde_json::Value;

fn golden() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/commands.json"
    );
    let text = std::fs::read_to_string(path).expect("golden file readable");
    serde_json::from_str(&text).expect("golden file is json")
}

fn text_arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key]
        .as_str()
        .unwrap_or_else(|| panic!("arg {key} text"))
}

fn usize_arg(args: &Value, key: &str) -> usize {
    args[key]
        .as_u64()
        .unwrap_or_else(|| panic!("arg {key} number")) as usize
}

fn run_step(document: &mut Document, step: &Value) -> Result<Option<String>, String> {
    let command = step["command"].as_str().expect("step command");
    let args = &step["args"];
    let done =
        |result: Result<(), likhon_core::Error>| result.map(|_| None).map_err(|e| e.to_string());
    match command {
        "document_edit_text" => {
            done(document.edit_text(usize_arg(args, "cue"), text_arg(args, "text").to_string()))
        }
        "document_set_time" => {
            let cue = usize_arg(args, "cue");
            match text_arg(args, "field") {
                "start" => done(document.set_start_text(cue, text_arg(args, "value"))),
                "end" => done(document.set_end_text(cue, text_arg(args, "value"))),
                other => Err(format!("field must be start or end, got {other}")),
            }
        }
        "document_nudge" => {
            let cue = usize_arg(args, "cue");
            let delta = args["deltaMs"].as_i64().expect("deltaMs");
            match text_arg(args, "field") {
                "start" => done(document.nudge_start(cue, delta)),
                "end" => done(document.nudge_end(cue, delta)),
                other => Err(format!("field must be start or end, got {other}")),
            }
        }
        "document_split" => done(document.split(
            usize_arg(args, "cue"),
            args["atMs"].as_u64().expect("atMs"),
            args["textByte"].as_u64().map(|v| v as usize),
        )),
        "document_merge_next" => done(document.merge_with_next(usize_arg(args, "cue"))),
        "document_delete" => done(document.delete(usize_arg(args, "cue"))),
        "document_add_at" => document
            .add_at(args["playheadMs"].as_u64().expect("playheadMs"))
            .map(|_| None)
            .map_err(|e| e.to_string()),
        "document_shift_all" => {
            document.shift_all(args["deltaMs"].as_i64().expect("deltaMs"));
            Ok(None)
        }
        "document_undo" => {
            document.undo();
            Ok(None)
        }
        "document_redo" => {
            document.redo();
            Ok(None)
        }
        "document_apply_suggestion" => {
            done(document.apply_suggestion(usize_arg(args, "cue"), text_arg(args, "suggestion")))
        }
        "document_export" => {
            let format = match text_arg(args, "format") {
                "srt" => Format::Srt,
                "vtt" => Format::Vtt,
                other => return Err(format!("format must be srt or vtt, got {other}")),
            };
            Ok(Some(document.export(format)))
        }
        "document_mark_saved" => {
            document.mark_saved();
            Ok(None)
        }
        other => Err(format!("unknown golden command {other}")),
    }
}

#[test]
fn golden_cases_match_rust_document() {
    let golden = golden();
    let cases = golden["cases"].as_array().expect("cases list");
    assert!(cases.len() >= 10, "at least 10 golden cases");
    for case in cases {
        let name = case["name"].as_str().expect("case name");
        let mut document = Document::open(case["open"].as_str().expect("open text")).expect(name);
        let mut exported: Option<String> = None;
        for step in case["steps"].as_array().expect("steps list") {
            let result = run_step(&mut document, step);
            if step["expect_error"].as_bool() == Some(true) {
                assert!(result.is_err(), "{name}: step should error");
            } else {
                exported = result
                    .unwrap_or_else(|e| panic!("{name}: {e}"))
                    .or(exported);
            }
        }
        let expect = &case["expect"];
        let cues: Vec<Value> = document
            .cues()
            .iter()
            .map(|cue| {
                serde_json::json!({
                    "index": cue.index,
                    "start_ms": cue.start_ms,
                    "end_ms": cue.end_ms,
                    "text": cue.text,
                })
            })
            .collect();
        assert_eq!(Value::Array(cues), expect["cues"], "{name}: cues");
        assert_eq!(document.is_dirty(), expect["dirty"], "{name}: dirty");
        assert_eq!(document.can_undo(), expect["can_undo"], "{name}: undo");
        assert_eq!(document.can_redo(), expect["can_redo"], "{name}: redo");
        let codes: Vec<&str> = document
            .issues()
            .iter()
            .map(|item| item.issue.code)
            .collect();
        let want: Vec<&str> = expect["issue_codes"]
            .as_array()
            .expect("issue codes")
            .iter()
            .map(|code| code.as_str().expect("code text"))
            .collect();
        assert_eq!(codes, want, "{name}: issue codes");
        if let Some(want_export) = expect["export"].as_str() {
            assert_eq!(exported.as_deref(), Some(want_export), "{name}: export");
        }
    }
}
