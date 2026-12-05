#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = stockpilot_lib::run() {
        eprintln!("Fatal application error: {err}");
        std::process::exit(1);
    }
}
