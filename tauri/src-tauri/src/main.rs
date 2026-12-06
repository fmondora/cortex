// No extra console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--cortex-mcp <socket>`: the stdio relay of a bot turn's `cortex_*` server (Claude Code starts it
    // from the `--mcp-config`). No window, no data folder.
    let args: Vec<String> = std::env::args().collect();
    if args
        .iter()
        .any(|a| a == cortex_tauri_lib::bots::mcp::RELAY_FLAG)
    {
        std::process::exit(cortex_tauri_lib::bots::mcp::relay_main(&args));
    }
    // `--verifica-dati <folder>` (T8, handover to the real data): reads and decodes every file, writes
    // nothing, prints a JSON report. No window, no lock.
    if args
        .iter()
        .any(|a| a == cortex_tauri_lib::verify::VERIFY_FLAG)
    {
        std::process::exit(cortex_tauri_lib::verify::cli_main(&args));
    }
    cortex_tauri_lib::run()
}
