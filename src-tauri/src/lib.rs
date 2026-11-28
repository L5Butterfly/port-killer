mod commands;
mod model;
mod platform;
mod process;
mod risk;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::list_ports,
            commands::resolve_port,
            commands::kill_process,
            commands::process_detail,
            commands::is_elevated,
            commands::relaunch_elevated,
            commands::copy_text,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
