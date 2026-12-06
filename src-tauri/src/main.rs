// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod transform;
mod io;
mod audio;

fn main() {
    env_logger::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            analysis::analyze_file,
            analysis::get_analysis_info,
            io::import_legacy_file,
            io::export_analysis,
            transform::transform_frequency,
            transform::freq_to_midi,
            transform::midi_to_freq,
            transform::freq_to_note_name,
            transform::scale_frequency_log,
            audio::start_playback,
            audio::stop_playback,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
