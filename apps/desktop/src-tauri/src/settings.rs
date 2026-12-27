//! What the Settings page asks for besides the copies: where the book is, a check of it, and how
//! large everything on the screen is.
//!
//! The window is enlarged as a browser enlarges a page: everything in it grows together, and the
//! page lays itself out for the room that leaves.

use grev_app::api::{BookCheckView, BookPlaceView, InterfaceSettings};
use grev_app::{AppError, keep_text_size, paced, text_size};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{Desk, Reply, away, no_book_open, refusal};

/// The event sent to every window as a book is checked: how many of its documents are done.
const CHECK_PROGRESS: &str = "check-progress";

/// Shows every window at the size that was chosen on this computer.
pub(crate) fn enlarge(app: &AppHandle) {
    let size = text_size(&app.state::<Desk>().config_dir);
    for window in app.webview_windows().values() {
        // One that cannot be enlarged is still a window.
        let _ = window.set_zoom(f64::from(size) / 100.0);
    }
}

/// Where the open book is, and how much room it takes.
#[tauri::command]
pub(crate) async fn book_place(app: AppHandle) -> Reply<Option<BookPlaceView>> {
    away(app, |_, desk| {
        desk.book()
            .as_ref()
            .ok_or_else(no_book_open)?
            .place_view()
            .map_err(refusal)
    })
    .await
}

/// Checks the open book, beside whatever else is done with it.
#[tauri::command]
pub(crate) async fn check_book(app: AppHandle) -> Reply<BookCheckView> {
    away(app, |windows, desk| {
        let mut went = paced(|progress| {
            let _ = windows.emit(CHECK_PROGRESS, progress);
        });
        desk.open.check(&mut went).map_err(refusal)
    })
    .await
}

/// Stops the check that is under way, which then fails with `check.stopped`.
#[tauri::command]
pub(crate) async fn stop_check(app: AppHandle) -> Reply<()> {
    away(app, |_, desk| {
        desk.open.stop_check();
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn interface_settings(desk: State<'_, Desk>) -> Reply<InterfaceSettings> {
    Ok(InterfaceSettings {
        text_size: text_size(&desk.config_dir),
    })
}

/// Keeps how large everything is to be on this computer, and shows it so.
#[tauri::command]
pub(crate) async fn save_text_size(app: AppHandle, text_size: u32) -> Reply<InterfaceSettings> {
    let kept = keep_text_size(&app.state::<Desk>().config_dir, text_size).map_err(|error| {
        refusal(AppError::SettingsNotKept {
            why: error.to_string(),
        })
    })?;
    enlarge(&app);
    Ok(InterfaceSettings { text_size: kept })
}
