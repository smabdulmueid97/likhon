use std::sync::Mutex;

use likhon_core::document::{Document, Format};
use likhon_core::textcheck::Severity;
use likhon_core::transcribe::{transcribe_file, CancelToken, TranscribeRequest};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
struct AppInfo {
    name: String,
    version: String,
    platform: String,
    core_cues: usize,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "Likhon".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        platform: std::env::consts::OS.into(),
        core_cues: 0,
    }
}

#[derive(Serialize)]
struct SegmentOut {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

#[derive(Default)]
struct TranscribeState {
    cancel: Mutex<CancelToken>,
}

/// Transcribe one file. File path and language in, timed
/// segments out. Progress percent arrives on the
/// transcribe-progress event. The model path points at a model
/// downloaded on first run. No model ships inside the app.
#[tauri::command]
async fn transcribe(
    app: AppHandle,
    state: State<'_, TranscribeState>,
    file_path: String,
    language: Option<String>,
    model_path: String,
) -> Result<Vec<SegmentOut>, String> {
    let cancel = CancelToken::new();
    *state.cancel.lock().map_err(|_| "state locked")? = cancel.clone();
    let request = TranscribeRequest::new(file_path, language.as_deref(), model_path);
    let segments = tauri::async_runtime::spawn_blocking(move || {
        transcribe_file(
            &request,
            Box::new(move |percent| {
                let _ = app.emit("transcribe-progress", percent);
            }),
            &cancel,
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    Ok(segments
        .into_iter()
        .map(|s| SegmentOut {
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            text: s.text,
        })
        .collect())
}

#[tauri::command]
fn transcribe_cancel(state: State<'_, TranscribeState>) {
    if let Ok(cancel) = state.cancel.lock() {
        cancel.cancel();
    }
}

#[derive(Default)]
struct DocumentState {
    document: Mutex<Option<Document>>,
}

#[derive(Serialize)]
struct CueOut {
    index: usize,
    start_ms: u64,
    end_ms: u64,
    text: String,
}

#[derive(Serialize)]
struct IssueOut {
    cue: usize,
    code: &'static str,
    severity: &'static str,
    message: String,
    suggestion: Option<String>,
}

#[derive(Serialize)]
struct SnapshotOut {
    format: &'static str,
    dirty: bool,
    can_undo: bool,
    can_redo: bool,
    cues: Vec<CueOut>,
    issues: Vec<IssueOut>,
}

fn snapshot(document: &Document) -> SnapshotOut {
    SnapshotOut {
        format: match document.format() {
            Format::Srt => "srt",
            Format::Vtt => "vtt",
        },
        dirty: document.is_dirty(),
        can_undo: document.can_undo(),
        can_redo: document.can_redo(),
        cues: document
            .cues()
            .iter()
            .map(|cue| CueOut {
                index: cue.index,
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
                text: cue.text.clone(),
            })
            .collect(),
        issues: document
            .issues()
            .into_iter()
            .map(|item| IssueOut {
                cue: item.cue,
                code: item.issue.code,
                severity: match item.issue.severity {
                    Severity::Warning => "warning",
                    Severity::Error => "error",
                },
                message: item.issue.message,
                suggestion: item.issue.suggestion,
            })
            .collect(),
    }
}

fn with_document<T>(
    state: &State<'_, DocumentState>,
    run: impl FnOnce(&mut Document) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = state.document.lock().map_err(|_| "state locked")?;
    let document = guard.as_mut().ok_or("no document open")?;
    run(document)
}

#[tauri::command]
fn document_open(state: State<'_, DocumentState>, text: String) -> Result<SnapshotOut, String> {
    let document = Document::open(&text).map_err(|e| e.to_string())?;
    let out = snapshot(&document);
    *state.document.lock().map_err(|_| "state locked")? = Some(document);
    Ok(out)
}

#[tauri::command]
fn document_edit_text(
    state: State<'_, DocumentState>,
    cue: usize,
    text: String,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.edit_text(cue, text).map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_set_time(
    state: State<'_, DocumentState>,
    cue: usize,
    field: String,
    value: String,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        match field.as_str() {
            "start" => d.set_start_text(cue, &value),
            "end" => d.set_end_text(cue, &value),
            _ => return Err("field must be start or end".into()),
        }
        .map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_nudge(
    state: State<'_, DocumentState>,
    cue: usize,
    field: String,
    delta_ms: i64,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        match field.as_str() {
            "start" => d.nudge_start(cue, delta_ms),
            "end" => d.nudge_end(cue, delta_ms),
            _ => return Err("field must be start or end".into()),
        }
        .map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_split(
    state: State<'_, DocumentState>,
    cue: usize,
    at_ms: u64,
    text_byte: Option<usize>,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.split(cue, at_ms, text_byte).map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_merge_next(state: State<'_, DocumentState>, cue: usize) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.merge_with_next(cue).map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_delete(state: State<'_, DocumentState>, cue: usize) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.delete(cue).map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_add_at(
    state: State<'_, DocumentState>,
    playhead_ms: u64,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.add_at(playhead_ms).map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_shift_all(
    state: State<'_, DocumentState>,
    delta_ms: i64,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.shift_all(delta_ms);
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_undo(state: State<'_, DocumentState>) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.undo();
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_redo(state: State<'_, DocumentState>) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.redo();
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_apply_suggestion(
    state: State<'_, DocumentState>,
    cue: usize,
    suggestion: String,
) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.apply_suggestion(cue, &suggestion)
            .map_err(|e| e.to_string())?;
        Ok(snapshot(d))
    })
}

#[tauri::command]
fn document_export(state: State<'_, DocumentState>, format: String) -> Result<String, String> {
    with_document(&state, |d| {
        let format = match format.as_str() {
            "srt" => Format::Srt,
            "vtt" => Format::Vtt,
            _ => return Err("format must be srt or vtt".into()),
        };
        Ok(d.export(format))
    })
}

#[tauri::command]
fn document_mark_saved(state: State<'_, DocumentState>) -> Result<SnapshotOut, String> {
    with_document(&state, |d| {
        d.mark_saved();
        Ok(snapshot(d))
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(TranscribeState::default())
        .manage(DocumentState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            transcribe,
            transcribe_cancel,
            document_open,
            document_edit_text,
            document_set_time,
            document_nudge,
            document_split,
            document_merge_next,
            document_delete,
            document_add_at,
            document_shift_all,
            document_undo,
            document_redo,
            document_apply_suggestion,
            document_export,
            document_mark_saved
        ])
        .run(tauri::generate_context!())
        .expect("error while running Likhon");
}
