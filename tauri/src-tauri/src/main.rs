// Niente finestra di console extra su Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cortex_tauri_lib::run()
}
