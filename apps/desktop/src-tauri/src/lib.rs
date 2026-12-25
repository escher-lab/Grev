//! The desktop shell.
//!
//! A window that shows the interface, and the engine running inside the same process.
//! The shell holds no accounting rules. It keeps track of which book is open, passes the
//! interface's commands and queries to the application service unchanged, and tells
//! every window when the book has changed and when a document has been read.
//!
//! Documents are read by this same program, started again with `--read-documents` as the
//! reading helper: see `main.rs`. A folder can be watched for new documents for each book;
//! which folder is a setting of this computer, kept with the shell's other settings.
//!
//! Prices are fetched from the internet here too, never by the engine, and only for a book
//! whose person turned fetching on. The EODHD key is kept in the system's keychain.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use grev_app::api::{
    Answer, ChartChoice, Command, CommandResult, CurrencyChoice, ErrorReport, FetchReport,
    FetchSettings, FetchSettingsView, ImportOutcome, InvoiceFileQuery, InvoiceFormat,
    NewBookRequest, Outcome, PriceFetchQuery, Query, ReportFileQuery, SaveInvoiceFile,
    SendReminder, Session, StatementLetterQuery, SymbolFound, TemplateKind, TemplateQuery,
};
use grev_app::{
    App, AppError, Deliver, FolderWatch, FoundFile, Identity, NewBook, PrintReports, known_charts,
    known_currencies,
};
use grev_fetch::{InMemory, Keychain, Transport};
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

/// Makes what hands the files found in a watched folder to the open book.
type MakeDeliver = Box<dyn Fn() -> Deliver + Send + Sync>;

/// Starts a fetch in the background, for a book that fetches as it opens.
type FetchOnOpen = Box<dyn Fn() + Send + Sync>;

/// Where the shell notes which book was open, so it can be opened again next time.
const LAST_BOOK_FILE: &str = "last-book.json";

/// Where the shell notes the folder watched for each book, by the book's id.
const WATCHED_FILE: &str = "watched-folders.json";

/// What every command replies with: the answer, or the engine's own report of why not.
type Reply<T> = Result<T, ErrorReport>;

/// The shell's state: the book that is open, if any, and who is using this installation.
struct Desk {
    book: Mutex<Option<App>>,
    identity: Identity,
    config_dir: PathBuf,
    /// Starts reading a book's documents. Tests of the desk go without.
    start_reading: Option<StartReading>,
    /// The folder watched for the open book's new documents, if any.
    watching: Mutex<Option<FolderWatch>>,
    /// Hands what a watched folder holds to the open book. Tests of the desk give their own.
    deliver: Option<MakeDeliver>,
    /// Makes reports into files for whichever book is open. Tests of the desk go without.
    printer: Option<Arc<dyn PrintReports>>,
    /// Where the EODHD key is kept: the system's keychain. Tests of the desk keep it in memory.
    keychain: Arc<dyn Keychain>,
    /// How the price services are reached. Tests of the desk answer from recorded responses,
    /// or go without.
    transport: Option<Arc<dyn Transport>>,
    /// Held while prices are fetched, so that a second fetch plans after the first has stored.
    fetching: Mutex<()>,
    /// What the last fetch did, and for which book.
    last_fetch: Mutex<Option<(String, FetchReport)>>,
    /// Fetches in the background as a book opens, where it is due. Tests of the desk go without.
    fetch_on_open: Option<FetchOnOpen>,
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
            watching: Mutex::new(None),
            deliver: None,
            printer: None,
            keychain: Arc::new(InMemory::default()),
            transport: None,
            fetching: Mutex::new(()),
            last_fetch: Mutex::new(None),
            fetch_on_open: None,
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

    /// Makes `app` the open book, starts reading its documents and watching its folder, and
    /// remembers where it is kept.
    fn adopt(&self, mut app: App, dir: &Path) -> Reply<Session> {
        if let Some(start) = &self.start_reading {
            start(&mut app);
        }
        if let Some(printer) = &self.printer {
            app.set_printer(Arc::clone(printer));
        }
        let watched = app
            .book_view()
            .ok()
            .and_then(|book| self.watched_folders().remove(&book.id));
        self.stop_watching();
        *self.book() = Some(app);
        // A folder that has gone, or cannot be watched now, is left for the person to choose
        // again.
        if let Some(folder) = watched {
            let _ = self.start_watching(&folder);
        }
        // Failing to note the book's place costs only the convenience of reopening it.
        let _ = self.remember(Some(dir));
        if let Some(fetch) = &self.fetch_on_open {
            fetch();
        }
        self.session()
    }

    /// The folders watched, by book.
    fn watched_folders(&self) -> BTreeMap<String, PathBuf> {
        fs::read_to_string(self.config_dir.join(WATCHED_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Notes the folder watched for the open book, or that none is.
    fn note_watched(&self, folder: Option<&Path>) -> std::io::Result<()> {
        let Some(book) = self.book().as_ref().and_then(|app| app.book_view().ok()) else {
            return Ok(());
        };
        let mut folders = self.watched_folders();
        match folder {
            Some(folder) => folders.insert(book.id, folder.to_owned()),
            None => folders.remove(&book.id),
        };
        fs::create_dir_all(&self.config_dir)?;
        fs::write(
            self.config_dir.join(WATCHED_FILE),
            serde_json::to_string_pretty(&folders)?,
        )
    }

    /// Watches `folder` for the open book, in place of any folder watched before.
    fn start_watching(&self, folder: &Path) -> Reply<()> {
        let Some(make) = &self.deliver else {
            return Ok(());
        };
        let watch = FolderWatch::start(folder, make())
            .map_err(|error| shell_failure("shell.watch", error))?;
        self.stop_watching();
        *self.watching.lock().unwrap_or_else(PoisonError::into_inner) = Some(watch);
        Ok(())
    }

    /// Stops watching any folder. The watch is taken out before it is stopped, and the book
    /// is not held meanwhile, since the watch may be handing the book what it found.
    fn stop_watching(&self) {
        let watch = self
            .watching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(watch);
    }

    /// The folder watched for the open book, if any.
    fn watched(&self) -> Option<String> {
        self.watching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|watch| watch.folder().display().to_string())
    }

    /// Watches `folder` for the open book from now on, and next time it is opened.
    fn watch(&self, folder: &Path) -> Reply<Option<String>> {
        if self.book().is_none() {
            return Err(no_book_open());
        }
        self.start_watching(folder)?;
        let _ = self.note_watched(Some(folder));
        Ok(self.watched())
    }

    /// Stops watching the open book's folder, now and next time.
    fn unwatch(&self) -> Reply<()> {
        self.stop_watching();
        let _ = self.note_watched(None);
        Ok(())
    }

    /// Adds what a watched folder holds to the open book, and says what changed.
    fn take_found(&self, files: Vec<FoundFile>) -> Vec<Outcome> {
        let mut book = self.book();
        let Some(app) = book.as_mut() else {
            return Vec::new();
        };
        app.add_from_folder(files).unwrap_or_default()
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
        self.stop_watching();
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

// Prices from the internet
impl Desk {
    /// The open book's id.
    fn open_book_id(&self) -> Reply<String> {
        self.book()
            .as_ref()
            .ok_or_else(no_book_open)?
            .book_id()
            .map_err(refusal)
    }

    /// Does `work` with the open book, if it is still the one with `book_id`: another may have
    /// been opened while prices were being fetched.
    fn with_book<T>(&self, book_id: &str, work: impl FnOnce(&mut App) -> Reply<T>) -> Reply<T> {
        let mut book = self.book();
        let app = book.as_mut().ok_or_else(no_book_open)?;
        if app.book_id().map_err(refusal)? != book_id {
            return Err(shell_failure(
                "fetch.book_changed",
                "Another book was opened while prices were being fetched.",
            ));
        }
        work(app)
    }

    /// How prices are fetched for the open book on this computer, where the key is kept, and
    /// what the last fetch did.
    fn fetch_view(&self) -> Reply<FetchSettingsView> {
        let book_id = self.open_book_id()?;
        let last = self
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(id, _)| *id == book_id)
            .map(|(_, report)| report.clone());
        let settings = grev_fetch::settings::load(&self.config_dir, &book_id);
        Ok(grev_fetch::view(settings, self.keychain.as_ref(), last))
    }

    /// Keeps the open book's choices. The day of the last fetch is kept as it is.
    fn save_fetch_settings(&self, given: FetchSettings) -> Reply<FetchSettingsView> {
        let book_id = self.open_book_id()?;
        let last = grev_fetch::settings::load(&self.config_dir, &book_id).last;
        grev_fetch::settings::save(&self.config_dir, &book_id, &FetchSettings { last, ..given })
            .map_err(|error| shell_failure("fetch.settings", error))?;
        self.fetch_view()
    }

    fn save_price_key(&self, key: &str) -> Reply<FetchSettingsView> {
        self.keychain
            .save(key)
            .map_err(|error| grev_fetch::keychain_refusal(&error))?;
        self.fetch_view()
    }

    fn forget_price_key(&self) -> Reply<FetchSettingsView> {
        self.keychain
            .forget()
            .map_err(|error| grev_fetch::keychain_refusal(&error))?;
        self.fetch_view()
    }

    fn transport(&self) -> Reply<Arc<dyn Transport>> {
        self.transport.clone().ok_or_else(|| {
            shell_failure(
                "fetch.unavailable",
                "Prices cannot be fetched from the internet here.",
            )
        })
    }

    /// Fetches what the open book's plan names, and stores it in one change. The book is held
    /// only to plan and to store, never while the answers are awaited. `told` hears of the
    /// change.
    fn fetch_prices(&self, told: &dyn Fn(&Outcome)) -> Reply<FetchReport> {
        let transport = self.transport()?;
        let _one_at_a_time = self.fetching.lock().unwrap_or_else(PoisonError::into_inner);
        let book_id = self.open_book_id()?;
        let settings = grev_fetch::settings::load(&self.config_dir, &book_id);
        let report = grev_fetch::fetch(
            &settings,
            self.keychain.as_ref(),
            transport.as_ref(),
            &std::thread::sleep,
            || {
                self.with_book(&book_id, |app| {
                    app.price_fetch_plan(&PriceFetchQuery::default())
                        .map_err(refusal)
                })
            },
            |command| {
                let outcome = self.with_book(&book_id, |app| {
                    app.dispatch(Command::AddFetchedPrices(command))
                        .map_err(refusal)
                })?;
                told(&outcome);
                Ok(())
            },
        )?;
        // The prices are stored; failing to note the day only means asking again.
        let _ = grev_fetch::settings::note_fetched(&self.config_dir, &book_id, &report.day);
        *self
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((book_id, report.clone()));
        Ok(report)
    }

    /// Fetches for the open book if it fetches as it opens and has not fetched today.
    fn fetch_if_due(&self, told: &dyn Fn(&Outcome)) -> Reply<Option<FetchReport>> {
        let book_id = self.open_book_id()?;
        let settings = grev_fetch::settings::load(&self.config_dir, &book_id);
        if !grev_fetch::settings::due_on_open(&settings) {
            return Ok(None);
        }
        self.fetch_prices(told).map(Some)
    }

    /// Asks EODHD for the securities a name or an ISIN finds: one call.
    fn search_symbols(&self, words: &str) -> Reply<Vec<SymbolFound>> {
        let transport = self.transport()?;
        grev_fetch::find_symbols(words, self.keychain.as_ref(), transport.as_ref())
    }
}

// What goes out to a contact
impl Desk {
    /// Sends a document or a reminder as a file saved at `place`: `send` records it and keeps
    /// the file with the book, and the copy kept is what is written. Nothing is recorded where
    /// the file could not be written. `told` hears of the change.
    fn send_to(&self, send: Command, place: &Path, told: &dyn Fn(&Outcome)) -> Reply<()> {
        check_place(place)?;
        let (outcome, kept) = {
            let mut book = self.book();
            let app = book.as_mut().ok_or_else(no_book_open)?;
            let outcome = app.dispatch(send).map_err(refusal)?;
            let copy = match &outcome.result {
                CommandResult::InvoiceFileSaved(saved) => &saved.copy,
                CommandResult::ReminderSent(sent) => &sent.copy,
                _ => return Err(shell_failure("shell.save", "no copy was kept")),
            };
            let kept = app.original_path(copy).map_err(refusal)?;
            (outcome, kept)
        };
        told(&outcome);
        hand_over(&kept, place)
    }
}

/// Tells every window what changed.
fn tell(windows: &AppHandle, outcome: &Outcome) {
    if let Some(changed) = outcome.changed() {
        let _ = windows.emit(BOOK_CHANGED, changed);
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

/// Refuses a place whose file cannot be written over, such as one open in another program,
/// before anything is recorded as sent there.
fn check_place(place: &Path) -> Reply<()> {
    match fs::OpenOptions::new().write(true).open(place) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(shell_failure("shell.save", error))
        }
        _ => Ok(()),
    }
}

/// Writes what a copy the book keeps holds to the place the person chose. Copying the file
/// itself would take its read-only mark too, and theirs could then never be saved over.
fn hand_over(kept: &Path, place: &Path) -> Reply<()> {
    fs::read(kept)
        .and_then(|bytes| fs::write(place, bytes))
        .map_err(|error| shell_failure("shell.save", error))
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

/// The charts of accounts a new book can begin with.
#[tauri::command]
fn charts() -> Vec<ChartChoice> {
    known_charts()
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

/// Makes a report into a file and saves it where the person chooses, offering the name the
/// interface suggests, and `label` for the kind of file. Nothing is made if they choose
/// nowhere. Answers where it went.
#[tauri::command]
async fn save_report_file(
    app: AppHandle,
    desk: State<'_, Desk>,
    query: ReportFileQuery,
    name: String,
    label: String,
) -> Reply<Option<String>> {
    if desk.book().is_none() {
        return Err(no_book_open());
    }
    let extension = query.format.extension();
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name(format!("{}.{extension}", folder_name(&name)))
        .add_filter(label, &[extension])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    let bytes = desk
        .book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .report_file(&query)
        .map_err(refusal)?;
    fs::write(&path, bytes).map_err(|error| shell_failure("shell.save", error))?;
    Ok(Some(path.display().to_string()))
}

/// Saves a business document's file where the person chooses, offering `name` and `label`
/// for the kind of file. With `record`, it is an issued invoice's or credit note's file to
/// send: only once a place is chosen is it kept with the book as the copy sent and the send
/// recorded, and the copy kept is what is written. Without, the file is only written: a
/// draft's, an expense claim's, another copy. Nothing is made or recorded if they choose
/// nowhere. An e-invoice is made before a place is asked for, so that one the document cannot
/// be written as is refused at once. Answers where it went.
#[tauri::command]
async fn save_invoice_file(
    app: AppHandle,
    desk: State<'_, Desk>,
    id: String,
    format: InvoiceFormat,
    name: String,
    label: String,
    record: bool,
) -> Reply<Option<String>> {
    if desk.book().is_none() {
        return Err(no_book_open());
    }
    let made = if format == InvoiceFormat::Pdf {
        None
    } else {
        let (_, bytes) = desk
            .book()
            .as_ref()
            .ok_or_else(no_book_open)?
            .invoice_file_bytes(&InvoiceFileQuery {
                id: id.clone(),
                format,
            })
            .map_err(refusal)?;
        Some(bytes)
    };
    let extension = format.extension();
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name(format!("{}.{extension}", folder_name(&name)))
        .add_filter(label, &[extension])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    if record {
        let send = Command::SaveInvoiceFile(SaveInvoiceFile { id, format });
        desk.send_to(send, &path, &|outcome| tell(&app, outcome))?;
    } else {
        let bytes = match made {
            Some(bytes) => bytes,
            None => {
                desk.book()
                    .as_ref()
                    .ok_or_else(no_book_open)?
                    .invoice_file_bytes(&InvoiceFileQuery { id, format })
                    .map_err(refusal)?
                    .1
            }
        };
        fs::write(&path, bytes).map_err(|error| shell_failure("shell.save", error))?;
    }
    Ok(Some(path.display().to_string()))
}

/// Asks where to save a letter, offering the engine's own name for it and `label` for a PDF.
/// Answers the place chosen, or nothing if they chose nowhere.
fn letter_place(app: &AppHandle, file_name: &str, label: String) -> Reply<Option<PathBuf>> {
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name(file_name)
        .add_filter(label, &["pdf"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    file.into_path()
        .map(Some)
        .map_err(|error| shell_failure("shell.path", error))
}

/// Saves a contact's statement of account, a letter to send them, where the person chooses,
/// offering `label` for a PDF. Nothing is recorded. The letter is made before a place is asked
/// for, so that one that cannot be made is refused at once. Answers where it went.
#[tauri::command]
async fn save_statement_letter(
    app: AppHandle,
    desk: State<'_, Desk>,
    query: StatementLetterQuery,
    label: String,
) -> Reply<Option<String>> {
    let (file_name, bytes) = desk
        .book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .statement_letter_bytes(&query)
        .map_err(refusal)?;
    let Some(path) = letter_place(&app, &file_name, label)? else {
        return Ok(None);
    };
    fs::write(&path, bytes).map_err(|error| shell_failure("shell.save", error))?;
    Ok(Some(path.display().to_string()))
}

/// Sends a customer a reminder of what is overdue, saving the letter where the person chooses,
/// offering `label` for a PDF. Only once a place is chosen is the reminder recorded, with the
/// letter kept with the book, and the copy kept is what is written; nothing is recorded if they
/// choose nowhere. The letter is made before a place is asked for, so that a customer with
/// nothing overdue is refused at once. Answers where it went.
#[tauri::command]
async fn send_reminder(
    app: AppHandle,
    desk: State<'_, Desk>,
    request: SendReminder,
    label: String,
) -> Reply<Option<String>> {
    let (file_name, _) = desk
        .book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .reminder_letter_bytes(&request)
        .map_err(refusal)?;
    let Some(path) = letter_place(&app, &file_name, label)? else {
        return Ok(None);
    };
    desk.send_to(Command::SendReminder(request), &path, &|outcome| {
        tell(&app, outcome)
    })?;
    Ok(Some(path.display().to_string()))
}

/// Saves a template where the person chooses, offering `name` and `label` for a Typst file:
/// with `built_in`, the one Grev comes with, to start a book's own from; without, the book's
/// own. Answers where it went, or nothing if they chose nowhere.
#[tauri::command]
async fn save_template_file(
    app: AppHandle,
    desk: State<'_, Desk>,
    kind: TemplateKind,
    built_in: bool,
    name: String,
    label: String,
) -> Reply<Option<String>> {
    let view = desk
        .book()
        .as_ref()
        .ok_or_else(no_book_open)?
        .template_view(&TemplateQuery { kind })
        .map_err(refusal)?;
    let content = if built_in {
        if view.built_in.is_empty() {
            return Err(refusal(AppError::PrinterMissing));
        }
        view.built_in
    } else {
        view.own
            .map(|own| own.content)
            .ok_or_else(|| shell_failure("shell.save", "the book keeps no template of its own"))?
    };
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name(format!("{}.typ", folder_name(&name)))
        .add_filter(label, &["typ"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    fs::write(&path, content).map_err(|error| shell_failure("shell.save", error))?;
    Ok(Some(path.display().to_string()))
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

/// The folder watched for the open book's new documents, if any.
#[tauri::command]
fn watched_folder(desk: State<'_, Desk>) -> Option<String> {
    desk.watched()
}

/// Lets the person pick a folder to watch for the open book's new documents. If they pick
/// nothing, nothing changes.
#[tauri::command]
async fn watch_folder(app: AppHandle, desk: State<'_, Desk>) -> Reply<Option<String>> {
    if desk.book().is_none() {
        return Err(no_book_open());
    }
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(desk.watched());
    };
    let folder = folder
        .into_path()
        .map_err(|error| shell_failure("shell.path", error))?;
    desk.watch(&folder)
}

#[tauri::command]
fn stop_watching(desk: State<'_, Desk>) -> Reply<()> {
    desk.unwatch()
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

/// How prices are fetched for the open book, where the key is kept, and what the last fetch
/// did. Asking the keychain may wait on it, so this runs away from the window's own thread.
#[tauri::command]
async fn fetch_settings(desk: State<'_, Desk>) -> Reply<FetchSettingsView> {
    desk.fetch_view()
}

#[tauri::command]
async fn save_fetch_settings(
    desk: State<'_, Desk>,
    settings: FetchSettings,
) -> Reply<FetchSettingsView> {
    desk.save_fetch_settings(settings)
}

/// Saves the EODHD key in the system's keychain, in place of any saved before.
#[tauri::command]
async fn save_price_key(desk: State<'_, Desk>, key: String) -> Reply<FetchSettingsView> {
    desk.save_price_key(&key)
}

#[tauri::command]
async fn forget_price_key(desk: State<'_, Desk>) -> Reply<FetchSettingsView> {
    desk.forget_price_key()
}

/// Fetches prices and rates for the open book, on a worker: the answers may take a while.
#[tauri::command]
async fn fetch_prices(app: AppHandle) -> Reply<FetchReport> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Desk>()
            .fetch_prices(&|outcome| tell(&app, outcome))
    })
    .await
    .map_err(|_| shell_failure("fetch.stopped", "The fetch stopped before it finished."))?
}

/// Asks EODHD for the securities a name or an ISIN finds.
#[tauri::command]
async fn search_symbols(app: AppHandle, words: String) -> Reply<Vec<SymbolFound>> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Desk>().search_symbols(&words))
        .await
        .map_err(|_| shell_failure("fetch.stopped", "The search stopped before it finished."))?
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
            desk.printer = Some(Arc::new(grev_print::Printer::new()));
            desk.keychain = Arc::new(grev_fetch::System);
            desk.transport = Some(Arc::new(grev_fetch::Https::new()));
            // A book that fetches as it opens does so in the background, and every window
            // hears of the prices stored. What it did shows with the fetching settings.
            let windows = app.handle().clone();
            desk.fetch_on_open = Some(Box::new(move || {
                let windows = windows.clone();
                std::thread::spawn(move || {
                    let _ = windows
                        .state::<Desk>()
                        .fetch_if_due(&|outcome| tell(&windows, outcome));
                });
            }));
            let handle = app.handle().clone();
            desk.start_reading = Some(Box::new(move |book: &mut App| {
                let Ok(program) = std::env::current_exe() else {
                    return;
                };
                let reader =
                    grev_reader::HelperReader::new(program, vec!["--read-documents".to_owned()]);
                let windows = handle.clone();
                // A book whose documents cannot be read still opens: they say so one by one.
                let _ = book.start_reading(
                    Box::new(reader),
                    Box::new(move |hash: &str| {
                        let _ = windows.emit(DOCUMENTS_READ, hash);
                    }),
                );
            }));
            // Files found in a watched folder go to whichever book is open, and every window
            // hears of what changed.
            let windows = app.handle().clone();
            desk.deliver = Some(Box::new(move || {
                let windows = windows.clone();
                Box::new(move |files: Vec<FoundFile>| {
                    let desk = windows.state::<Desk>();
                    for outcome in desk.take_found(files) {
                        if let Some(changed) = outcome.changed() {
                            let _ = windows.emit(BOOK_CHANGED, changed);
                        }
                    }
                })
            }));
            // The desk is in place before the last book opens, since watching its folder may
            // hand it files at once.
            app.manage(desk);
            app.state::<Desk>().reopen_last();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session,
            currencies,
            charts,
            open_book,
            create_book,
            import_book,
            close_book,
            dispatch,
            query,
            open_original,
            save_report_file,
            save_invoice_file,
            save_statement_letter,
            send_reminder,
            save_template_file,
            watched_folder,
            watch_folder,
            stop_watching,
            fetch_settings,
            save_fetch_settings,
            save_price_key,
            forget_price_key,
            fetch_prices,
            search_symbols
        ])
        .run(tauri::generate_context!())
        .expect("the desktop shell could not start");
}

#[cfg(test)]
mod tests {
    use grev_app::{Picture, PrintFailure};

    use super::*;

    fn identity() -> Identity {
        Identity {
            device_id: "device-test".into(),
            actor: "tester".into(),
        }
    }

    #[test]
    fn the_settings_folder_is_named_by_the_apps_own_id() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], Identity::APP_ID);
    }

    #[test]
    fn an_imported_book_is_open_and_is_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/grev-import/tests/fixtures/household.gnucash");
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
            chart: Some("household".to_owned()),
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
    fn a_watched_folder_feeds_the_open_book_and_is_watched_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let scans = tempfile::tempdir().unwrap();
        let dir = books.path().join("Household");
        let (found, hear) = std::sync::mpsc::channel();
        let desk_for = |found: std::sync::mpsc::Sender<Vec<FoundFile>>| {
            let mut desk = Desk::new(settings.path().to_owned(), identity());
            desk.deliver = Some(Box::new(move || {
                let found = found.clone();
                Box::new(move |files| {
                    let _ = found.send(files);
                })
            }));
            desk
        };

        let desk = desk_for(found.clone());
        assert_eq!(desk.watch(scans.path()).unwrap_err().code, "shell.no_book");
        desk.create(&dir, &request("Household")).unwrap();
        assert_eq!(
            desk.watch(scans.path()).unwrap(),
            Some(scans.path().display().to_string())
        );
        fs::write(scans.path().join("scan.pdf"), b"%PDF-1.4 a scan").unwrap();
        let files = hear
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        assert_eq!(files[0].file_name, "scan.pdf");
        let added = desk.take_found(files);
        assert_eq!(added.len(), 1);
        drop(desk);

        // Started again, the book opens with its folder watched.
        let desk = desk_for(found);
        desk.reopen_last();
        assert_eq!(desk.watched(), Some(scans.path().display().to_string()));
        desk.unwatch().unwrap();
        assert_eq!(desk.watched(), None);
        drop(desk);
        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        assert_eq!(desk.watched(), None);
    }

    /// A household in dollars with a euro account and a made-up share set to be fetched,
    /// each last priced on 20 November 2026.
    fn priced_book(desk: &Desk, dir: &Path) {
        use grev_app::api::{CreateAccount, SecurityInput, SetPrice};
        desk.create(dir, &request("Household")).unwrap();
        let mut book = desk.book();
        let app = book.as_mut().unwrap();
        app.dispatch(Command::CreateAccount(CreateAccount {
            name: "Euro account".into(),
            parent: Some("Assets".into()),
            kind: None,
            commodity: Some("EUR".into()),
            code: None,
            placeholder: false,
            ..Default::default()
        }))
        .unwrap();
        app.dispatch(Command::CreateSecurity(SecurityInput {
            code: "NWT".into(),
            name: "Northwind Tools (made up)".into(),
            exchange: "NYSE".into(),
            places: 0,
            identifier: String::new(),
            quote_symbol: String::new(),
            quote_currency: None,
            fetch: true,
        }))
        .unwrap();
        for (commodity, price) in [("NWT", "100"), ("EUR", "1.08")] {
            app.dispatch(Command::SetPrice(SetPrice {
                commodity: commodity.into(),
                currency: None,
                date: "2026-11-20".into(),
                price: price.into(),
                replaces: None,
            }))
            .unwrap();
        }
    }

    #[test]
    fn prices_are_fetched_only_once_turned_on_and_the_key_stays_in_the_keychain() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let mut desk = Desk::new(settings.path().to_owned(), identity());
        let told = std::sync::atomic::AtomicUsize::new(0);
        let tell = |_: &Outcome| {
            told.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        };
        assert_eq!(desk.fetch_view().unwrap_err().code, "shell.no_book");
        priced_book(&desk, &books.path().join("Household"));

        // Off, with no key saved, until the person says otherwise.
        let view = desk.fetch_view().unwrap();
        assert!(!view.settings.on && view.settings.rates && !view.settings.on_open);
        assert!(!view.key_saved && view.last_report.is_none());
        assert_eq!(
            desk.fetch_prices(&tell).unwrap_err().code,
            "fetch.unavailable"
        );
        let responses = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/grev-fetch/tests/responses");
        desk.transport = Some(Arc::new(grev_fetch::Recorded::open(&responses).unwrap()));
        assert_eq!(desk.fetch_prices(&tell).unwrap_err().code, "fetch.off");
        assert_eq!(told.load(std::sync::atomic::Ordering::Relaxed), 0);

        let on = FetchSettings {
            on: true,
            ..FetchSettings::default()
        };
        assert!(desk.save_fetch_settings(on.clone()).unwrap().settings.on);
        // Without a key, the rates still come from the bank, and the share says why it did not.
        let report = desk.fetch_prices(&tell).unwrap();
        assert_eq!((report.prices, report.problems.len()), (0, 1));
        assert_eq!(report.problems[0].code, "fetch.no_key");
        assert!(report.rates > 0, "{report:?}");
        assert_eq!(told.load(std::sync::atomic::Ordering::Relaxed), 1);

        let key = "made-up-key-for-tests";
        assert_eq!(
            desk.save_price_key("two words").unwrap_err().code,
            "fetch.bad_key"
        );
        assert!(desk.save_price_key(key).unwrap().key_saved);
        let report = desk.fetch_prices(&tell).unwrap();
        assert!(
            report.prices > 0 && report.problems.is_empty(),
            "{report:?}"
        );
        assert_eq!(told.load(std::sync::atomic::Ordering::Relaxed), 2);
        let view = desk.fetch_view().unwrap();
        assert_eq!(view.last_report.as_ref(), Some(&report));
        assert_eq!(view.settings.last.as_deref(), Some(report.day.as_str()));

        // Fetched today already, so opening the book fetches nothing more.
        assert_eq!(desk.fetch_if_due(&tell).unwrap(), None);
        let on_open = FetchSettings {
            on_open: true,
            ..on
        };
        let view = desk.save_fetch_settings(on_open).unwrap();
        assert_eq!(view.settings.last.as_deref(), Some(report.day.as_str()));
        assert_eq!(desk.fetch_if_due(&tell).unwrap(), None);

        assert!(!desk.forget_price_key().unwrap().key_saved);
        let kept = fs::read_to_string(settings.path().join(grev_fetch::settings::FILE)).unwrap();
        assert!(!kept.contains(key), "the key is never in the settings");
        let found = desk.search_symbols("Northwind").unwrap_err();
        assert_eq!(found.code, "fetch.no_key");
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

    /// Sets each document and letter as a few bytes naming it.
    struct StandIn;

    impl PrintReports for StandIn {
        fn print(
            &self,
            _report: &grev_app::api::PrintedReport,
            _format: grev_app::api::FileFormat,
        ) -> Result<Vec<u8>, PrintFailure> {
            Err(PrintFailure::new("reports are not printed here"))
        }

        fn document(
            &self,
            print: &grev_app::api::InvoicePrint,
            _template: Option<&str>,
            _logo: Option<&Picture>,
        ) -> Result<Vec<u8>, PrintFailure> {
            Ok(format!("%PDF-stand-in {}", print.id).into_bytes())
        }

        fn letter(
            &self,
            print: &grev_app::api::LetterPrint,
            _logo: Option<&Picture>,
        ) -> Result<Vec<u8>, PrintFailure> {
            Ok(format!("%PDF-stand-in {} {}", print.kind, print.id).into_bytes())
        }
    }

    /// Does what the interface asks for, as it asks for it.
    fn ask(desk: &Desk, command: serde_json::Value) -> CommandResult {
        let command: Command = serde_json::from_value(command).unwrap();
        let mut book = desk.book();
        book.as_mut().unwrap().dispatch(command).unwrap().result
    }

    #[test]
    fn a_file_sent_can_be_saved_over_and_only_one_that_can_be_written_is_recorded() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let mut desk = Desk::new(settings.path().to_owned(), identity());
        desk.printer = Some(Arc::new(StandIn));
        desk.create(&books.path().join("Studio"), &request("Studio"))
            .unwrap();
        // A made-up studio, owed for one invoice since February.
        ask(
            &desk,
            serde_json::json!({
                "type": "setBusinessDetails",
                "name": "Harbor Lane Studio (made up)",
                "receivable": "Assets:Accounts receivable",
                "payable": "Liabilities:Accounts payable",
            }),
        );
        let customer = "Harbor Lane Bakery (made up)";
        ask(
            &desk,
            serde_json::json!({ "type": "createContact", "name": customer, "customer": true }),
        );
        let CommandResult::InvoiceSaved(invoice) = ask(
            &desk,
            serde_json::json!({
                "type": "saveInvoice",
                "kind": "invoice",
                "contact": customer,
                "date": "2026-01-10",
                "dueDate": "2026-02-09",
                "lines": [{
                    "description": "Design work",
                    "price": "100",
                    "account": "Income:Other income",
                }],
            }),
        ) else {
            panic!("expected a draft");
        };
        ask(
            &desk,
            serde_json::json!({ "type": "issueInvoice", "id": invoice.id }),
        );

        let sends = [
            Command::SaveInvoiceFile(SaveInvoiceFile {
                id: invoice.id,
                format: InvoiceFormat::Pdf,
            }),
            Command::SendReminder(SendReminder {
                contact: customer.into(),
                currency: None,
                on: None,
            }),
        ];
        let digest = || desk.book().as_ref().unwrap().content_digest().unwrap();
        for (place, send) in sends.into_iter().enumerate() {
            let place = books.path().join(format!("sent-{place}.pdf"));
            let told = std::cell::Cell::new(0);
            let tell = |_: &Outcome| told.set(told.get() + 1);

            // Though the book's own copy is marked read-only, the one handed over is theirs: it
            // can be saved over, by them or by sending again.
            for _ in 0..2 {
                desk.send_to(send.clone(), &place, &tell).unwrap();
                assert!(fs::read(&place).unwrap().starts_with(b"%PDF-stand-in"));
                fs::write(&place, "written over").unwrap();
            }
            assert_eq!(told.get(), 2);

            // With a folder in the way, no file can be written, and nothing is recorded.
            fs::remove_file(&place).unwrap();
            fs::create_dir(&place).unwrap();
            let before = digest();
            let refused = desk.send_to(send, &place, &tell).unwrap_err();
            assert_eq!(refused.code, "shell.save");
            assert_eq!((digest(), told.get()), (before, 2));
        }
    }
}
