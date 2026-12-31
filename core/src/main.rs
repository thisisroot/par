#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--par-mcp-bridge") {
        let code = par_core_lib::ai::mcp_bridge::run_stdio_bridge();
        std::process::exit(code);
    }
    par_core_lib::run();
}
