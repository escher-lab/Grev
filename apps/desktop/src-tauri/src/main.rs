// In a release build on Windows, do not open a console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // Started again as the reading helper, this program reads documents and shows no window.
    if std::env::args().nth(1).as_deref() == Some("--read-documents") {
        return books_reader::helper::run();
    }
    books_desktop_lib::run();
    ExitCode::SUCCESS
}
