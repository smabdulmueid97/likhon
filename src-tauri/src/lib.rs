use serde::Serialize;

#[derive(Serialize)]
struct AppInfo { name: String, version: String, platform: String, core_cues: usize }

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "Likhon".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        platform: std::env::consts::OS.into(),
        core_cues: 0,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("error while running Likhon");
}
