//! The desktop shell.
//!
//! A window that shows the interface, and the engine running inside the same process.
//! The shell holds no accounting rules. It keeps track of which book is open, passes the
//! interface's commands and queries to the application service unchanged, and tells
//! every window when the book has changed and when a document has been read.
//!
//! Documents are read by this same program, started again with `--read-documents` as the
//! reading helper: see `main.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use books_app::api::{
    Answer, Command, CurrencyChoice, ErrorReport, ImportOutcome, NewBookRequest, Outcome, Query,
    Session,
};
use books_app::{App, AppError, Identity, NewBook, known_currencies};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// The event sent to every window after a command alters the book.
const BOOK_CHANGED: &str = "book-changed";

/// The event sent to every window as each document is read, with its original's hash.
const DOCUMENTS_READ: &str = "documents-read";

/// What the desk does to a book it opens so that its documents are read.
type StartReading = Box<dyn Fn(&mut App) + Send + Sync>;

/// Where the shell notes which book was open, so it can be opened again next time.
const LAST_BOOK_FILE: &str = "last-book.json";

/// What every command replies with: the answer, or the engine's own report of why not.
type Reply<T> = Result<T, ErrorReport>;

/// The shell's state: the book that is open, if any, and who is using this installation.
struct Desk {
    book: Mutex<Option<App>>,
    identity: Identity,
    config_dir: PathBuf,
    /// Starts reading a book's documents. Tests of the desk go without.
    start_reading: Option<StartReading>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastBook {
    path: PathBuf,
}

impl Desk {
    fn new(config_dir: PathBuf, identity: Identity) -> Self {
        Self {
            book: Mutex::new(None),
            identity,
            config_dir,
            start_reading: None,
        }
    }

    /// The open book. A panic in another command must not lock the book away for good,
    /// so a poisoned lock is taken as it is.
    fn book(&self) -> MutexGuard<'_, Option<App>> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn session(&self) -> Reply<Session> {
        let book = self
            .book()
            .as_ref()
            .map(App::book_view)
            .transpose()
            .map_err(refusal)?;
        Ok(Session { book })
    }

    /// Makes `app` the open book, starts reading its documents, and remembers where it is
    /// kept.
    fn adopt(&self, mut app: App, dir: &Path) -> Reply<Session> {
        if let Some(start) = &self.start_reading {
            start(&mut app);
        }
        *self.book() = Some(app);
        // Failing to note the book's place costs only the convenience of reopening it.
        let _ = self.remember(Some(dir));
        self.session()
    }

    fn open(&self, dir: &Path) -> Reply<Session> {
        let app = App::open(dir, self.identity.clone()).map_err(refusal)?;
        self.adopt(app, dir)
    }

    fn create(&self, dir: &Path, request: &NewBookRequest) -> Reply<Session> {
        let app =
            App::create(dir, &NewBook::from(request), self.identity.clone()).map_err(refusal)?;
        self.adopt(app, dir)
    }

    /// Makes a new book in `dir` from a GnuCash file, and opens it.
    fn import(&self, file: &Path, dir: &Path) -> Reply<ImportOutcome> {
        let (app, report) =
            App::import_gnucash(dir, file, self.identity.clone()).map_err(refusal)?;
        let session = self.adopt(app, dir)?;
        Ok(ImportOutcome {
            session,
            report: Some(report),
        })
    }

    fn close(&self) -> Reply<Session> {
        *self.book() = None;
        let _ = self.remember(None);
        self.session()
    }

    fn remember(&self, dir: Option<&Path>) -> std::io::Result<()> {
        let file = self.config_dir.join(LAST_BOOK_FILE);
        match dir {
            Some(dir) => {
                fs::create_dir_all(&self.config_dir)?;
                let note = serde_json::to_string_pretty(&LastBook {
                    path: dir.to_owned(),
                })?;
                fs::write(file, note)
            }
            None => match fs::remove_file(file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        }
    }

    /// Opens the book that was open last time, if it is still there. Any failure simply
    /// leaves no book open, and the interface offers to open or create one.
    fn reopen_last(&self) {
        let Ok(note) = fs::read_to_string(self.config_dir.join(LAST_BOOK_FILE)) else {
            return;
        };
        if let Ok(last) = serde_json::from_str::<LastBook>(&note) {
            let _ = self.open(&last.path);
        }
    }
}

/// The engine's refusal, as the interface receives it.
fn refusal(error: AppError) -> ErrorReport {
    error.report()
}

/// A failure of the shell's own, in the same form as the engine's.
fn shell_failure(code: &str, message: impl std::fmt::Display) -> ErrorReport {
    ErrorReport {
        code: code.to_owned(),
        message: message.to_string(),
        details: Default::default(),
    }
}

fn no_book_open() -> ErrorReport {
    shell_failure("shell.no_book", "No book is open.")
}

/// A folder name for a book, made from the book's name.
///
/// Windows forbids some characters and some whole names in a path, and a name that is
/// fine on one system should not stop the book being copied to another. Whatever the
/// book is called, this is safe everywhere.
fn folder_name(book_name: &str) -> String {
    const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    let replaced: String = book_name
        .chars()
        .map(|c| {
            if FORBIDDEN.contains(&c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let tidy = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let tidy = tidy.trim_end_matches(['.', ' ']).trim_start_matches(' ');

    let stem = tidy.split('.').next().unwrap_or_default();
    if tidy.is_empty()
        || RESERVED
            .iter()
            .any(|reserved| reserved.eq_ignore_ascii_case(stem))
    {
        "Book".to_owned()
    } else {
        tidy.to_owned()
    }
}

// ---------------------------------------------------------------------------------------
// Commands: what the interface can ask of the shell
// ---------------------------------------------------------------------------------------

#[tauri::command]
fn session(desk: State<'_, Desk>) -> Reply<Session> {
    desk.session()
}

#[tauri::command]
fn currencies() -> Vec<CurrencyChoice> {
    known_currencies()
}

/// Lets the person pick a book's folder and opens it. If they pick nothing, nothing changes.
#[tauri::command]
async fn open_book(app: AppHandle, desk: State<'_, Desk>) -> Reply<Session> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return desk.session();
    };
    let dir = folder
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    desk.open(&dir)
}

/// Lets the person pick where a new book goes, and creates it there in a folder named
/// after the book. If they pick nothing, nothing changes.
#[tauri::command]
async fn create_book(
    app: AppHandle,
    desk: State<'_, Desk>,
    request: NewBookRequest,
) -> Reply<Session> {
    // Refuse a nameless book before asking where to put it.
    if request.name.trim().is_empty() {
        return Err(refusal(AppError::BookNameRequired));
    }
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return desk.session();
    };
    let parent = folder
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    desk.create(&parent.join(folder_name(&request.name)), &request)
}

/// Lets the person pick a GnuCash file and where the new book goes, then imports it
/// into a folder named after the file. If they pick nothing, nothing changes.
#[tauri::command]
async fn import_book(app: AppHandle, desk: State<'_, Desk>) -> Reply<ImportOutcome> {
    let unchanged = || -> Reply<ImportOutcome> {
        Ok(ImportOutcome {
            session: desk.session()?,
            report: None,
        })
    };
    let Some(file) = app
        .dialog()
        .file()
        .add_filter(
            "GnuCash books",
            &["gnucash", "gnc", "xac", "sqlite", "sqlite3"],
        )
        .add_filter("All files", &["*"])
        .blocking_pick_file()
    else {
        return unchanged();
    };
    let file = file
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return unchanged();
    };
    let parent = folder
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    let name = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    desk.import(&file, &parent.join(folder_name(&name)))
}

#[tauri::command]
fn close_book(desk: State<'_, Desk>) -> Reply<Session> {
    desk.close()
}

#[tauri::command]
fn dispatch(app: AppHandle, desk: State<'_, Desk>, command: Command) -> Reply<Outcome> {
    let outcome = desk
        .book()
        .as_mut()
        .ok_or_else(no_book_open)?
        .dispatch(command)
        .map_err(refusal)?;
    if let Some(changed) = outcome.changed() {
        // Every window showing the book asks again for what it shows.
        let _ = app.emit(BOOK_CHANGED, changed);
    }
    Ok(outcome)
}

#[tauri::command]
fn query(desk: State<'_, Desk>, query: Query) -> Reply<Answer> {
    desk.book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .query(query)
        .map_err(refusal)
}

/// Opens a document's original in the system's own app for its kind of file. The original
/// itself is never changed; the app it opens in may offer to save a copy elsewhere.
#[tauri::command]
fn open_original(app: AppHandle, desk: State<'_, Desk>, id: String) -> Reply<()> {
    let path = desk
        .book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .original_path(&id)
        .map_err(refusal)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|error| shell_failure("shell.open", error))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // The same settings folder the command line uses, so both record changes
            // under the same device.
            let config_dir = Identity::config_dir()
                .ok_or("this system has no folder for application settings")?;
            let identity = Identity::load_or_create(&config_dir)?;
            let mut desk = Desk::new(config_dir, identity);
            let handle = app.handle().clone();
            desk.start_reading = Some(Box::new(move |book: &mut App| {
                let Ok(program) = std::env::current_exe() else {
                    return;
                };
                let reader =
                    books_reader::HelperReader::new(program, vec!["--read-documents".to_owned()]);
                let windows = handle.clone();
                // A book whose documents cannot be read still opens: they say so one by one.
                let _ = book.start_reading(
                    Box::new(reader),
                    Box::new(move |hash: &str| {
                        let _ = windows.emit(DOCUMENTS_READ, hash);
                    }),
                );
            }));
            desk.reopen_last();
            app.manage(desk);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session,
            currencies,
            open_book,
            create_book,
            import_book,
            close_book,
            dispatch,
            query,
            open_original
        ])
        .run(tauri::generate_context!())
        .expect("the desktop shell could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> Identity {
        Identity {
            device_id: "device-test".into(),
            actor: "tester".into(),
        }
    }

    #[test]
    fn an_imported_book_is_open_and_is_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/books-import/tests/fixtures/household.gnucash");
        let dir = books.path().join("household");

        let desk = Desk::new(settings.path().to_owned(), identity());
        let outcome = desk.import(&file, &dir).unwrap();

        let book = outcome.session.book.expect("the imported book is open");
        assert_eq!(book.name, "household");
        assert_eq!(outcome.report.map(|report| report.transactions), Some(11));
        drop(desk);

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        assert_eq!(
            desk.session().unwrap().book.map(|book| book.name),
            Some("household".to_owned())
        );
    }

    #[test]
    fn importing_something_that_is_not_gnucash_keeps_the_book_that_was_open() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&books.path().join("Household"), &request("Household"))
            .unwrap();
        let notes = books.path().join("notes.txt");
        fs::write(&notes, "eggs").unwrap();

        let error = desk
            .import(&notes, &books.path().join("notes"))
            .unwrap_err();

        assert_eq!(error.code, "import.not_gnucash");
        assert_eq!(
            desk.session().unwrap().book.map(|book| book.name),
            Some("Household".to_owned())
        );
    }

    fn request(name: &str) -> NewBookRequest {
        NewBookRequest {
            name: name.into(),
            currency: "USD".into(),
            starter_accounts: true,
        }
    }

    #[test]
    fn a_book_name_becomes_a_folder_name_that_is_safe_everywhere() {
        assert_eq!(folder_name("Household"), "Household");
        assert_eq!(folder_name("  Smith & Sons  "), "Smith & Sons");
        assert_eq!(folder_name("Books: 2026/27"), "Books 2026 27");
        assert_eq!(folder_name("What?*"), "What");
        assert_eq!(folder_name("Trailing dots..."), "Trailing dots");
        assert_eq!(folder_name("Tab\there"), "Tab here");
    }

    #[test]
    fn a_name_with_nothing_usable_or_reserved_by_windows_falls_back() {
        for name in ["", "   ", "???", "...", "CON", "con", "nul.txt", "LPT1"] {
            assert_eq!(folder_name(name), "Book", "{name:?}");
        }
        // Reserved only as a whole name, not as part of one.
        assert_eq!(folder_name("Console"), "Console");
    }

    #[test]
    fn with_no_book_open_the_session_is_empty() {
        let settings = tempfile::tempdir().unwrap();
        let desk = Desk::new(settings.path().to_owned(), identity());
        assert_eq!(desk.session().unwrap(), Session { book: None });
    }

    #[test]
    fn a_created_book_is_open_and_is_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let dir = books.path().join("Household");

        let desk = Desk::new(settings.path().to_owned(), identity());
        let session = desk.create(&dir, &request("Household")).unwrap();
        assert_eq!(
            session.book.as_ref().map(|book| book.name.as_str()),
            Some("Household")
        );
        drop(desk);

        // The app is started again.
        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        let session = desk.session().unwrap();
        assert_eq!(
            session.book.map(|book| book.name),
            Some("Household".to_owned())
        );
    }

    #[test]
    fn a_closed_book_is_not_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&books.path().join("Household"), &request("Household"))
            .unwrap();
        assert_eq!(desk.close().unwrap(), Session { book: None });
        drop(desk);

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        assert_eq!(desk.session().unwrap(), Session { book: None });
    }

    #[test]
    fn a_remembered_book_that_has_gone_leaves_no_book_open() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let dir = books.path().join("Household");

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&dir, &request("Household")).unwrap();
        drop(desk);
        fs::remove_dir_all(&dir).unwrap();

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        assert_eq!(desk.session().unwrap(), Session { book: None });
    }

    #[test]
    fn opening_a_folder_that_is_not_a_book_reports_the_engine_s_reason() {
        let settings = tempfile::tempdir().unwrap();
        let empty = tempfile::tempdir().unwrap();
        let desk = Desk::new(settings.path().to_owned(), identity());

        let error = desk.open(empty.path()).unwrap_err();

        assert_eq!(error.code, "store.not_a_book");
        assert_eq!(desk.session().unwrap(), Session { book: None });
    }

    #[test]
    fn creating_where_a_book_already_is_reports_it_and_keeps_the_open_book() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let dir = books.path().join("Household");
        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&dir, &request("Household")).unwrap();

        let error = desk.create(&dir, &request("Another")).unwrap_err();

        assert_eq!(error.code, "store.already_exists");
        assert_eq!(
            desk.session().unwrap().book.map(|book| book.name),
            Some("Household".to_owned())
        );
    }
}
