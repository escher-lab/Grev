//! Taking everything out of the open book, into a new folder where the person chooses, and showing
//! them that folder.

use std::path::Path;

use grev_app::api::ExportedView;
use grev_app::paced;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::{Desk, Reply, away, no_book_open, pick_folder, refusal, shell_failure};

/// The event sent to every window as everything is taken out: how much of the work is done.
const TAKING_OUT: &str = "taking-out";

impl Desk {
    /// Takes everything out of the open book, into a new folder in `into`. None if it was stopped.
    pub(crate) fn take_out(
        &self,
        into: &Path,
        went: &mut (dyn FnMut(u32, u32) + Send),
    ) -> Reply<Option<ExportedView>> {
        let taken = self.open.take_out(into, went).map_err(refusal)?;
        if let Some(taken) = &taken {
            // The interface can ask for the new folder now, as for one that was chosen.
            self.chosen.note(Path::new(&taken.folder));
        }
        Ok(taken)
    }
}

/// Lets the person choose a folder, in a window called `title`, that the new one is to go in. Null
/// if they choose none.
#[tauri::command]
pub(crate) async fn choose_export_place(
    app: AppHandle,
    desk: State<'_, Desk>,
    title: String,
) -> Reply<Option<String>> {
    if desk.book().is_none() {
        return Err(no_book_open());
    }
    Ok(pick_folder(&app, &title)?.map(|folder| {
        desk.chosen.note(&folder);
        folder.display().to_string()
    }))
}

/// Takes everything out of the open book, into a new folder in `folder`, which was chosen before.
/// It is done beside whatever else is done with the book. Null if `stop_export` ended it, or the
/// book was closed.
#[tauri::command]
pub(crate) async fn take_out(app: AppHandle, folder: String) -> Reply<Option<ExportedView>> {
    away(app, move |windows, desk| {
        let mut went = paced(|progress| {
            let _ = windows.emit(TAKING_OUT, progress);
        });
        desk.take_out(&desk.chosen(&folder)?, &mut went)
    })
    .await
}

/// Ends the taking out that is under way. Answers once nothing is left of it.
#[tauri::command]
pub(crate) async fn stop_export(app: AppHandle) -> Reply<()> {
    away(app, |_, desk| {
        desk.open.stop_export();
        Ok(())
    })
    .await
}

/// Shows the folder that everything was taken out into, in the system's own window.
#[tauri::command]
pub(crate) async fn show_export(app: AppHandle, folder: String) -> Reply<()> {
    away(app, move |app, desk| {
        // With a separator at its end, it can be no program of the same name.
        let folder = desk.chosen(&folder)?.join("");
        app.opener()
            .open_path(folder.to_string_lossy(), None::<&str>)
            .map_err(|error| shell_failure("shell.show", error))
    })
    .await
}
