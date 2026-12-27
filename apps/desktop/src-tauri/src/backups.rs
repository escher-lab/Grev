//! The open book's copies as the interface asks for them, the second place they go to, and a book
//! brought back from one of them.
//!
//! What each of these does is the engine's. The shell lets the person choose the folders, sees to
//! the copies by itself in the background, and tells every window when there is something new.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use grev_app::api::{BackupsView, BringBackRequest, BroughtBackView, FoundBackups, GoneBackView};
use grev_app::{Backups, CopyReason, Moment, paced};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{Desk, OnOpen, Reply, away, no_book_open, pick_folder, pick_folder_from, refusal};

/// The event sent to every window when there is something new to show about the copies.
const BACKUPS_CHANGED: &str = "backups-changed";

/// The event sent to every window as a book is brought back: how many of its documents are done.
const BRINGING_BACK: &str = "bringing-back";

/// How long after a book has opened its copies are seen to, as its screens come first; and how
/// often after that, for an app that is left open.
const SOON: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(60 * 60);

impl Desk {
    fn open_backups(&self) -> Reply<Arc<Backups>> {
        self.open.backups().ok_or_else(no_book_open)
    }

    pub(crate) fn backups_view(&self) -> Reply<BackupsView> {
        self.open_backups()?.view(&Moment::now()).map_err(refusal)
    }

    pub(crate) fn make_backup(&self) -> Reply<BackupsView> {
        let backups = self.open_backups()?;
        backups
            .make(CopyReason::Asked, &Moment::now())
            .map_err(refusal)?;
        self.backups_view()
    }

    /// Takes the open book back to one of its copies, or the one that did not open.
    pub(crate) fn go_back(&self, name: &str) -> Reply<GoneBackView> {
        // The watch waits for the book to hand over what it found, so that nothing that has the
        // book may wait for the watch.
        self.stop_watching();
        let gone = self
            .open
            .go_back(name, &Moment::now(), &|app| self.make_ready(app))
            .map_err(refusal);
        // The book is open either way, unless there was none.
        self.once_open();
        self.tend_soon();
        gone
    }

    pub(crate) fn choose_second_place(&self, folder: &Path) -> Reply<BackupsView> {
        self.open_backups()?
            .choose_second_place(folder, &Moment::now())
            .map_err(refusal)?;
        self.backups_view()
    }

    pub(crate) fn leave_second_place(&self) -> Reply<BackupsView> {
        self.open_backups()?.leave_second_place().map_err(refusal)?;
        self.backups_view()
    }

    fn bring_to_second_place(&self) -> Reply<BackupsView> {
        self.open_backups()?
            .bring_to_second_place(&Moment::now())
            .map_err(refusal)?;
        self.backups_view()
    }

    /// Makes a book from a copy, in a new folder in `parent`, and opens it.
    pub(crate) fn bring_back(
        &self,
        wanted: &BringBackRequest,
        parent: &Path,
        went: &mut dyn FnMut(u32, u32),
    ) -> Reply<BroughtBackView> {
        let brought = self
            .open
            .bring_back(wanted, parent, went, &|app| self.before_opening(app))
            .map_err(refusal)?;
        self.once_open();
        Ok(brought)
    }

    /// Does what the app does by itself for the open book's copies. True if there is something
    /// new to show.
    pub(crate) fn tend(&self) -> bool {
        self.open
            .backups()
            .is_some_and(|backups| backups.tend(&Moment::now()))
    }
}

fn tend(windows: &AppHandle) {
    if windows.state::<Desk>().tend() {
        let _ = windows.emit(BACKUPS_CHANGED, ());
    }
}

/// Sees to the copies of a book in the background, soon after it has opened.
pub(crate) fn tend_on_open(windows: AppHandle) -> OnOpen {
    Box::new(move || {
        let windows = windows.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SOON);
            tend(&windows);
        });
    })
}

/// Sees to the copies of whichever book is open for as long as the app is.
pub(crate) fn tend_every_hour(windows: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(EVERY);
            tend(&windows);
        }
    });
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// The open book's copies, and its second place.
#[tauri::command]
pub(crate) async fn backups(app: AppHandle) -> Reply<BackupsView> {
    away(app, |_, desk| desk.backups_view()).await
}

/// Makes a copy of the open book now.
#[tauri::command]
pub(crate) async fn make_backup(app: AppHandle) -> Reply<BackupsView> {
    away(app, |_, desk| desk.make_backup()).await
}

/// Takes the open book back to a copy, or the one that did not open. The book as it is now
/// becomes a copy first.
#[tauri::command]
pub(crate) async fn go_back(app: AppHandle, name: String) -> Reply<GoneBackView> {
    away(app, move |_, desk| desk.go_back(&name)).await
}

/// Lets the person choose a folder, in a window called `title`, that the open book's copies and
/// documents go to from now on as well. Null if they choose none. What there is to bring is
/// brought by `bring_to_second_place`, which may take a while.
#[tauri::command]
pub(crate) async fn choose_second_place(
    app: AppHandle,
    desk: State<'_, Desk>,
    title: String,
) -> Reply<Option<BackupsView>> {
    desk.open_backups()?;
    match pick_folder(&app, &title)? {
        Some(folder) => away(app, move |_, desk| desk.choose_second_place(&folder))
            .await
            .map(Some),
        None => Ok(None),
    }
}

/// Has the copies stay in the book's own folder. What the second place holds is left there.
#[tauri::command]
pub(crate) async fn leave_second_place(app: AppHandle) -> Reply<BackupsView> {
    away(app, |_, desk| desk.leave_second_place()).await
}

/// Brings the second place every copy and document it does not have yet.
#[tauri::command]
pub(crate) async fn bring_to_second_place(app: AppHandle) -> Reply<BackupsView> {
    away(app, |_, desk| desk.bring_to_second_place()).await
}

/// Looks for copies of books in `folder`, or in one that the person chooses in a window called
/// `title`. Null if they choose none.
#[tauri::command]
pub(crate) async fn find_backups(
    app: AppHandle,
    folder: Option<String>,
    title: String,
) -> Reply<Option<FoundBackups>> {
    let folder = match folder {
        Some(folder) => Some(folder.into()),
        None => pick_folder(&app, &title)?,
    };
    match folder {
        Some(folder) => away(app, move |_, _| {
            grev_app::find_backups(&folder).map_err(refusal)
        })
        .await
        .map(Some),
        None => Ok(None),
    }
}

/// Makes a book from a copy and opens it. It goes into a new folder in the one that the person
/// chooses in a window called `title`. If they choose none, nothing changes.
#[tauri::command]
pub(crate) async fn bring_back_book(
    app: AppHandle,
    desk: State<'_, Desk>,
    request: BringBackRequest,
    title: String,
) -> Reply<BroughtBackView> {
    // The last window was left where the copies are. A book in use has no place on a memory stick,
    // or in a folder that something else keeps in the cloud, so this one does not open there.
    let home = app.path().home_dir().ok();
    let Some(parent) = pick_folder_from(&app, &title, home)? else {
        return Ok(BroughtBackView {
            session: desk.session()?,
            folder: None,
            documents: 0,
            missing: Vec::new(),
        });
    };
    away(app, move |windows, desk| {
        let mut went = paced(|progress| {
            let _ = windows.emit(BRINGING_BACK, progress);
        });
        desk.bring_back(&request, &parent, &mut went)
    })
    .await
}
