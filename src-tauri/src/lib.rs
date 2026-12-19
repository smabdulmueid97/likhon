use std::sync::Mutex;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(TranscribeState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            transcribe,
            transcribe_cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running Likhon");
}
