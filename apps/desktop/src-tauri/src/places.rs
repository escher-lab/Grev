//! Where books are: a place for a new one, the books opened lately, and moving the open one.
//!
//! The person chooses files and folders in the system's own windows. What they chose is shown to
//! the interface, which asks for it by what it was shown: see `grev_app::Chosen`.

use std::path::{Path, PathBuf};

use grev_app::api::{
    BookWhereaboutsView, ImportFileView, ImportOutcome, MovedBookView, NewBookRequest, PlaceView,
    RecentBookView, Session,
};
use grev_app::{MoveSteps, paced};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

use crate::{Desk, Reply, away, pick_folder_from, refusal, shell_failure};

/// The event sent to every window as the book is moved: how many kilobytes are done.
const MOVING_BOOK: &str = "moving-book";

impl Desk {
    /// Makes a new book in a folder of its own in `parent`, and opens it.
    pub(crate) fn create(&self, request: &NewBookRequest, parent: &Path) -> Reply<Session> {
        self.open_new(|prepare| self.open.create(request, parent, prepare))
    }

    /// Makes a new book in `parent` from a GnuCash file, and opens it.
    pub(crate) fn import(&self, file: &Path, parent: &Path) -> Reply<ImportOutcome> {
        self.open_new(|prepare| self.open.import(file, parent, prepare))
    }

    /// Moves the open book to a folder of its own in `parent`. None if it was stopped.
    pub(crate) fn move_book(
        &self,
        parent: &Path,
        went: &mut dyn FnMut(u32, u32),
    ) -> Reply<Option<MovedBookView>> {
        // The watch waits for the book to hand over what it found, so that nothing that has the
        // book may wait for the watch.
        self.stop_watching();
        let steps = MoveSteps {
            went,
            switch: &|dir| self.remember(Some(dir)),
            prepare: &|app| self.make_ready(app),
        };
        let moved = self.open.move_book(parent, steps).map_err(refusal);
        // The book is open either way, unless there was none.
        self.once_open();
        self.tend_soon();
        moved
    }

    /// Something that the person chose, by what the interface was shown of it.
    pub(crate) fn chosen(&self, shown: &str) -> Reply<PathBuf> {
        self.chosen.find(shown).map_err(refusal)
    }
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// Where a new book goes, or the open one if it is to be moved, unless the person chooses another
/// place. Null if it cannot go there: then they have to choose.
#[tauri::command]
pub(crate) async fn books_place(app: AppHandle, moving: bool) -> Reply<Option<PlaceView>> {
    away(app, move |_, desk| {
        let judge = |folder: &Path| desk.open.judge_place(moving, folder);
        Ok(desk.chosen.suggested(judge))
    })
    .await
}

/// Lets the person choose a folder for a book, in a window called `title` that opens at the place
/// `from`. Null if they choose none. Refused if the book cannot go there.
#[tauri::command]
pub(crate) async fn choose_books_place(
    app: AppHandle,
    desk: State<'_, Desk>,
    title: String,
    moving: bool,
    from: Option<String>,
) -> Reply<Option<PlaceView>> {
    // The place that is suggested may not be there yet. The window opens as near to it as it can.
    let start = from
        .and_then(|from| desk.chosen(&from).ok())
        .and_then(|from| Some(from.ancestors().find(|dir| dir.is_dir())?.to_owned()));
    let Some(folder) = pick_folder_from(&app, &title, start)? else {
        return Ok(None);
    };
    away(app, move |_, desk| {
        let judge = |folder: &Path| desk.open.judge_place(moving, folder);
        desk.chosen.place(&folder, judge).map_err(refusal)
    })
    .await
    .map(Some)
}

/// Makes a new book in a folder of its own in `folder`, which was chosen or suggested before.
#[tauri::command]
pub(crate) async fn create_book(
    app: AppHandle,
    request: NewBookRequest,
    folder: String,
) -> Reply<Session> {
    away(app, move |_, desk| {
        desk.create(&request, &desk.chosen(&folder)?)
    })
    .await
}

/// Lets the person choose a GnuCash file, in a window called `title`. Null if they choose none.
#[tauri::command]
pub(crate) async fn choose_import_file(
    app: AppHandle,
    desk: State<'_, Desk>,
    title: String,
) -> Reply<Option<ImportFileView>> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(
            "GnuCash books",
            &["gnucash", "gnc", "xac", "sqlite", "sqlite3"],
        )
        .add_filter("All files", &["*"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let file = file
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    desk.chosen.note(&file);
    Ok(Some(ImportFileView::of(&file)))
}

/// Makes a book from a GnuCash file in a folder of its own in `folder`. Both were chosen before.
#[tauri::command]
pub(crate) async fn import_book(
    app: AppHandle,
    file: String,
    folder: String,
) -> Reply<ImportOutcome> {
    away(app, move |_, desk| {
        desk.import(&desk.chosen(&file)?, &desk.chosen(&folder)?)
    })
    .await
}

/// The books that were opened on this computer last, the latest first.
#[tauri::command]
pub(crate) async fn recent_books(app: AppHandle) -> Reply<Vec<RecentBookView>> {
    away(app, |_, desk| Ok(desk.open.recent())).await
}

/// Opens one of the books opened lately. If it does not open, the session says why.
#[tauri::command]
pub(crate) async fn open_recent_book(app: AppHandle, key: String) -> Reply<Session> {
    away(app, move |_, desk| {
        desk.open_by(|prepare| desk.open.open_recent(&key, prepare))
    })
    .await
}

/// Whether the open book is in a good place.
#[tauri::command]
pub(crate) async fn book_whereabouts(app: AppHandle) -> Reply<BookWhereaboutsView> {
    away(app, |_, desk| desk.open.whereabouts().map_err(refusal)).await
}

/// Has the open book stay where it is, although that is no good place for it.
#[tauri::command]
pub(crate) async fn keep_book_here(app: AppHandle) -> Reply<()> {
    away(app, |_, desk| desk.open.have_stay().map_err(refusal)).await
}

/// Moves the open book to a folder of its own in `folder`, which was chosen or suggested before.
/// Null if `stop_move` ended it.
#[tauri::command]
pub(crate) async fn move_book(app: AppHandle, folder: String) -> Reply<Option<MovedBookView>> {
    away(app, move |windows, desk| {
        let mut went = paced(|progress| {
            let _ = windows.emit(MOVING_BOOK, progress);
        });
        desk.move_book(&desk.chosen(&folder)?, &mut went)
    })
    .await
}

/// Ends the move that is under way. The book stays where it was.
#[tauri::command]
pub(crate) async fn stop_move(desk: State<'_, Desk>) -> Reply<()> {
    desk.open.stop_move();
    Ok(())
}
