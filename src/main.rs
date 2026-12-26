// Keep release builds free of the extra console window on Windows. On Linux
// this attribute is ignored, so launching from a terminal keeps stderr visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = altrum::app::run() {
        eprintln!("altrum: {error}");
        std::process::exit(1);
    }
}
