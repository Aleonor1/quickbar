//! Thin Tauri shell: window, hotkey, and OS glue. All logic lives in
//! `quickbar-core`.

#[tauri::command]
fn core_version() -> String {
    quickbar_core::version().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![core_version])
        .run(tauri::generate_context!())
        .expect("error while running quickbar");
}
