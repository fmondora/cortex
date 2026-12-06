// Niente finestra di console extra su Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--cortex-mcp <socket>`: il relay stdio del server `cortex_*` di un turno di bot (lo avvia
    // Claude Code dal `--mcp-config`). Niente finestra, niente cartella dati.
    let args: Vec<String> = std::env::args().collect();
    if args
        .iter()
        .any(|a| a == cortex_tauri_lib::bots::mcp::RELAY_FLAG)
    {
        std::process::exit(cortex_tauri_lib::bots::mcp::relay_main(&args));
    }
    // `--verifica-dati <cartella>` (T8, passaggio ai dati veri): legge e decodifica ogni file, non
    // scrive nulla, stampa un rapporto JSON. Niente finestra, niente lock.
    if args
        .iter()
        .any(|a| a == cortex_tauri_lib::verify::VERIFY_FLAG)
    {
        std::process::exit(cortex_tauri_lib::verify::cli_main(&args));
    }
    cortex_tauri_lib::run()
}
