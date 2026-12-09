// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod audio;
mod io;
mod transform;
mod ui;

fn main() {
    env_logger::init();

    tauri::Builder::default()
        .manage(ui::UiState::default())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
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
            ui::open_audio,
            ui::open_session,
            ui::reload_session,
            ui::save_session_as,
            ui::get_material_view,
            ui::extract_region,
            ui::extract_frame,
            ui::apply_region_operation,
            ui::freeze_material,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
