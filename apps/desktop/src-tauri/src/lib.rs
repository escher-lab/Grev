//! The desktop shell.
//!
//! A window that shows the interface, and the engine running inside the same process.
//! The shell holds no accounting rules. It keeps track of which book is open, passes the
//! interface's commands and queries to the application service unchanged, and tells
//! every window when the book has changed and when a document has been read.
//!
//! Documents are read by this same program, started again with `--read-documents` as the
//! reading helper, which is locked in: see `main.rs` and `grev-reader`. A folder can be watched
//! for new documents for each book; which folder is a setting of this computer, kept with the
//! shell's other settings.
//!
//! Prices are fetched from the internet here too, never by the engine, and only for a book
//! whose person turned fetching on. The EODHD key is kept in the system's keychain.
//!
//! What is kept on this computer about a book, such as the folder watched for it, is kept under
//! the book's key and not its id, as two books can have one id: see `grev_app::book_key`.
//!
//! The person chooses files and folders in the system's own windows, which the shell opens. The
//! interface is shown what they chose, and can name nothing else as a place for a book.
//!
//! New versions are looked for only once the person has said that they may be: see `updates`. What
//! goes wrong is written down on this computer, in codes and numbers: see `log`.
//!
//! There is one Grev for each folder of settings. A second start brings the first one's window
//! forward and ends.

use std::collections::BTreeMap;
use std::error::Error;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{env, fs, io};

use grev_app::api::{
    Answer, ChartChoice, Command, CommandResult, CurrencyChoice, ErrorReport, FetchReport,
    FetchSettings, FetchSettingsView, InvoiceFileQuery, InvoiceFormat, Outcome, PriceFetchQuery,
    Query, ReportFileQuery, SaveInvoiceFile, SendReminder, Session, StatementLetterQuery,
    SymbolFound, TemplateKind, TemplateQuery,
};
use grev_app::{
    App, AppError, Chosen, Deliver, FolderWatch, FoundFile, Identity, OpenBook, Prepare,
    PrintReports, ReadingNews, Updates, Version, Word, books_dir, folder_name, known_charts,
    known_currencies, number_in,
};
use grev_fetch::{InMemory, Keychain, Transport};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Config, Emitter, Manager, RunEvent, State, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use cannot_start::Cause;

mod backups;
mod cannot_start;
mod export;
mod log;
mod places;
mod settings;
mod updates;
#[cfg(windows)]
mod web_view;

pub use updates::OnGitHub;

/// The event sent to every window after a command alters the book.
const BOOK_CHANGED: &str = "book-changed";

/// The event sent to every window as each document is read, with its original's hash; or with
/// none, when it turns out that no document can be read, or that they can be after all.
const DOCUMENTS_READ: &str = "documents-read";

/// What the desk does to a book it opens so that its documents are read.
type StartReading = Box<dyn Fn(&mut App) + Send + Sync>;

/// Makes what hands the files found in a watched folder to the open book.
type MakeDeliver = Box<dyn Fn() -> Deliver + Send + Sync>;

/// Starts something in the background for the book that has just opened.
type OnOpen = Box<dyn Fn() + Send + Sync>;

/// Where the shell notes which book was open, so it can be opened again next time.
const LAST_BOOK_FILE: &str = "last-book.json";

/// Where the shell notes the folder watched for each book, by the book's key.
const WATCHED_FILE: &str = "watched-folders.json";

/// What every command replies with: the answer, or the engine's own report of why not.
type Reply<T> = Result<T, ErrorReport>;

/// The shell's state: the book that is open, if any, and who is using this installation.
struct Desk {
    /// The open book, with its copies and the check that is under way.
    open: OpenBook,
    /// What the person chose in the system's windows, and where new books go otherwise. Tests of
    /// the desk suggest no place.
    chosen: Chosen,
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
    /// Fetches prices, where it is due. Tests of the desk go without.
    fetch_on_open: Option<OnOpen>,
    /// Sees to the copies of a book that was there before. Tests of the desk go without.
    tend_on_open: Option<OnOpen>,
    /// What is known of new versions of Grev. Tests of the desk go without.
    updates: Option<Updates>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastBook {
    path: PathBuf,
}

impl Desk {
    fn new(config_dir: PathBuf, identity: Identity) -> Self {
        Self {
            open: OpenBook::new(config_dir.clone(), identity),
            chosen: Chosen::default(),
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
            tend_on_open: None,
            updates: None,
        }
    }

    /// The open book.
    fn book(&self) -> MutexGuard<'_, Option<App>> {
        self.open.app()
    }

    fn session(&self) -> Reply<Session> {
        self.open.session().map_err(refusal)
    }

    /// Starts reading a book's documents, and gives it what makes reports into files.
    fn make_ready(&self, app: &mut App) {
        if let Some(start) = &self.start_reading {
            start(app);
        }
        if let Some(printer) = &self.printer {
            app.set_printer(Arc::clone(printer));
        }
    }

    /// Makes `app` ready to take the place of the book that is open now, whose folder is no
    /// longer watched.
    fn before_opening(&self, app: &mut App) {
        self.make_ready(app);
        self.stop_watching();
    }

    /// Sees to a book that is open now, besides showing it: watches its folder, remembers where
    /// it is kept, and fetches its prices if they are due.
    fn once_open(&self) {
        let (Some(key), Some(dir)) = (self.open.key(), self.open.dir()) else {
            if let Some(why) = self.open.why_not_open() {
                log::note("book.not_opened", &why);
            }
            return;
        };
        log::note("book.opened", &[]);
        // A folder that has gone, or cannot be watched now, is left for the person to choose
        // again.
        if let Some(folder) = self.watched_folders().remove(&key) {
            let _ = self.start_watching(&folder);
        }
        // Failing to note the book's place costs only the convenience of reopening it.
        let _ = self.remember(Some(&dir));
        if let Some(fetch) = &self.fetch_on_open {
            fetch();
        }
    }

    /// Has the copies of a book that was there before seen to, once its screens are up.
    fn tend_soon(&self) {
        if self.open.key().is_some()
            && let Some(tend) = &self.tend_on_open
        {
            tend();
        }
    }

    /// Makes a book in one of the ways there are, and opens it. It needs no copy yet.
    fn open_new<T>(&self, make: impl FnOnce(Prepare<'_>) -> Result<T, AppError>) -> Reply<T> {
        let made = make(&|app| self.before_opening(app)).map_err(refusal)?;
        self.once_open();
        Ok(made)
    }

    /// Opens a book that was there before, in one of the ways there are.
    fn open_by(
        &self,
        open: impl FnOnce(Prepare<'_>) -> Result<Session, AppError>,
    ) -> Reply<Session> {
        let session = self.open_new(open)?;
        self.tend_soon();
        Ok(session)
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
        let Some(key) = self.open.key() else {
            return Ok(());
        };
        let mut folders = self.watched_folders();
        match folder {
            Some(folder) => folders.insert(key, folder.to_owned()),
            None => folders.remove(&key),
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

    /// Has the open book do what a screen asks of it.
    fn dispatch(&self, command: Command) -> Reply<Outcome> {
        let name = command.name();
        self.book()
            .as_mut()
            .ok_or_else(no_book_open)?
            .dispatch(command)
            .map_err(|error| refusal_of(error, Some(name)))
    }

    /// Asks the open book for what a screen shows.
    fn query(&self, query: Query) -> Reply<Answer> {
        let name = query.name();
        self.book()
            .as_ref()
            .ok_or_else(no_book_open)?
            .query(query)
            .map_err(|error| refusal_of(error, Some(name)))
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

    /// Opens the book in a folder that the person chose.
    fn open(&self, dir: &Path) -> Reply<Session> {
        self.open_by(|prepare| self.open.open(dir, prepare))
    }

    /// Tries once more to open the book that did not.
    fn retry(&self) -> Reply<Session> {
        self.open_by(|prepare| self.open.retry(prepare))
    }

    /// Closes the book, or puts away what was said of one that did not open. Neither is opened
    /// next time.
    fn close(&self) -> Reply<Session> {
        if self.open.key().is_some() {
            log::note("book.closed", &[]);
        }
        self.stop_watching();
        self.open.close();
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

    /// Opens the book that was open last time. If it does not open, the session says which book
    /// it is and why.
    fn reopen_last(&self) {
        let Ok(note) = fs::read_to_string(self.config_dir.join(LAST_BOOK_FILE)) else {
            return;
        };
        if let Ok(last) = serde_json::from_str::<LastBook>(&note) {
            let _ = self.open_by(|prepare| self.open.open_again(&last.path, prepare));
        }
    }
}

// Prices from the internet
impl Desk {
    /// What this computer's settings for the open book are kept under.
    fn open_key(&self) -> Reply<String> {
        self.open.key().ok_or_else(no_book_open)
    }

    /// Does `work` with the open book, if it is still the one with `key`: another may have been
    /// opened while prices were being fetched.
    fn with_book<T>(&self, key: &str, work: impl FnOnce(&mut App) -> Reply<T>) -> Reply<T> {
        let mut book = self.book();
        let app = book.as_mut().ok_or_else(no_book_open)?;
        if self.open.key().as_deref() != Some(key) {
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
        let key = self.open_key()?;
        let last = self
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(of, _)| *of == key)
            .map(|(_, report)| report.clone());
        let settings = grev_fetch::settings::load(&self.config_dir, &key);
        Ok(grev_fetch::view(settings, self.keychain.as_ref(), last))
    }

    /// Keeps the open book's choices. The day of the last fetch is kept as it is.
    fn save_fetch_settings(&self, given: FetchSettings) -> Reply<FetchSettingsView> {
        let key = self.open_key()?;
        let last = grev_fetch::settings::load(&self.config_dir, &key).last;
        grev_fetch::settings::save(&self.config_dir, &key, &FetchSettings { last, ..given })
            .map_err(|error| shell_failure("fetch.settings", error))?;
        self.fetch_view()
    }

    fn save_price_key(&self, key: &str) -> Reply<FetchSettingsView> {
        self.keychain
            .save(key)
            .map_err(|error| not_fetched(grev_fetch::keychain_refusal(&error)))?;
        self.fetch_view()
    }

    fn forget_price_key(&self) -> Reply<FetchSettingsView> {
        self.keychain
            .forget()
            .map_err(|error| not_fetched(grev_fetch::keychain_refusal(&error)))?;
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
        let key = self.open_key()?;
        let settings = grev_fetch::settings::load(&self.config_dir, &key);
        let report = grev_fetch::fetch(
            &settings,
            self.keychain.as_ref(),
            transport.as_ref(),
            &std::thread::sleep,
            || {
                self.with_book(&key, |app| {
                    app.price_fetch_plan(&PriceFetchQuery::default())
                        .map_err(refusal)
                })
            },
            |command| {
                let outcome = self.with_book(&key, |app| {
                    app.dispatch(Command::AddFetchedPrices(command))
                        .map_err(refusal)
                })?;
                told(&outcome);
                Ok(())
            },
        )
        .map_err(not_fetched)?;
        for problem in &report.problems {
            log::note_fetching(&problem.code);
        }
        // The prices are stored; failing to note the day only means asking again.
        let _ = grev_fetch::settings::note_fetched(&self.config_dir, &key, &report.day);
        *self
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((key, report.clone()));
        Ok(report)
    }

    /// Fetches for the open book if it fetches as it opens and has not fetched today.
    fn fetch_if_due(&self, told: &dyn Fn(&Outcome)) -> Reply<Option<FetchReport>> {
        let settings = grev_fetch::settings::load(&self.config_dir, &self.open_key()?);
        if !grev_fetch::settings::due_on_open(&settings) {
            return Ok(None);
        }
        self.fetch_prices(told).map(Some)
    }

    /// Asks EODHD for the securities a name or an ISIN finds: one call.
    fn search_symbols(&self, words: &str) -> Reply<Vec<SymbolFound>> {
        let transport = self.transport()?;
        grev_fetch::find_symbols(words, self.keychain.as_ref(), transport.as_ref())
            .map_err(not_fetched)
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
    refusal_of(error, None)
}

/// The same for one of the engine's own commands or queries, which `name` is the name of.
fn refusal_of(error: AppError, name: Option<&'static str>) -> ErrorReport {
    // That no book is open, or that somebody stopped something, is nothing that went wrong.
    if !matches!(error, AppError::NoBookOpen | AppError::Stopped) {
        let mut words = error.words();
        words.extend(name.map(Word::Own));
        log::note("refused", &words);
    }
    error.report()
}

/// A failure of the shell's own, in the same form as the engine's.
fn shell_failure(code: &'static str, message: impl std::fmt::Display) -> ErrorReport {
    let message = message.to_string();
    let mut words = vec![Word::Own(code)];
    words.extend(number_in(&message).map(Word::Number));
    log::note("failed", &words);
    ErrorReport {
        code: code.to_owned(),
        message,
        details: Default::default(),
    }
}

/// Why no prices were fetched, as the interface receives it.
fn not_fetched(report: ErrorReport) -> ErrorReport {
    log::note_fetching(&report.code);
    report
}

fn no_book_open() -> ErrorReport {
    refusal(AppError::NoBookOpen)
}

/// Does something that may take a while on a worker, away from the window's own thread.
async fn away<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &Desk) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(move || work(&app, &app.state::<Desk>()))
        .await
        .map_err(|_| shell_failure("shell.stopped", "This stopped before it was finished."))?
}

/// Lets the person choose a folder, in a window that `title` says the purpose of. None if they
/// choose none. The window opens where the last one was left.
fn pick_folder(app: &AppHandle, title: &str) -> Reply<Option<PathBuf>> {
    pick_folder_from(app, title, None)
}

/// The same, in a window that opens at `start`, if there is one.
fn pick_folder_from(
    app: &AppHandle,
    title: &str,
    start: Option<PathBuf>,
) -> Reply<Option<PathBuf>> {
    let mut window = app.dialog().file().set_title(title);
    if let Some(start) = start {
        window = window.set_directory(start);
    }
    window
        .blocking_pick_folder()
        .map(|folder| {
            folder
                .into_path()
                .map_err(|error| shell_failure("shell.path", error))
        })
        .transpose()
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

/// Tries once more to open the book that did not.
#[tauri::command]
async fn retry_book(app: AppHandle) -> Reply<Session> {
    away(app, |_, desk| desk.retry()).await
}

#[tauri::command]
fn dispatch(app: AppHandle, desk: State<'_, Desk>, command: Command) -> Reply<Outcome> {
    let outcome = desk.dispatch(command)?;
    if let Some(changed) = outcome.changed() {
        // Every window showing the book asks again for what it shows.
        let _ = app.emit(BOOK_CHANGED, changed);
    }
    Ok(outcome)
}

#[tauri::command]
fn query(desk: State<'_, Desk>, query: Query) -> Reply<Answer> {
    desk.query(query)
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

/// Grev was started once more, and what was started has ended by now. The window that is there comes
/// forward.
fn come_forward(app: &AppHandle) {
    log::note("started.again", &[]);
    for window in app.webview_windows().values() {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Makes this a Grev of its own, which keeps its settings in a folder of its own. Otherwise it would
/// bring the person's own window forward and end. Answers where its pages keep what they have to
/// keep then.
fn stand_apart(config: &mut Config, config_dir: &Path) -> PathBuf {
    let folder = std::path::absolute(config_dir).unwrap_or_else(|_| config_dir.to_owned());
    let mut hasher = DefaultHasher::new();
    folder.hash(&mut hasher);
    // What keeps Grev to one window goes by this name.
    config
        .identifier
        .push_str(&format!(".{:016x}", hasher.finish()));
    folder.join("pages")
}

/// Opens the window, as `tauri.conf.json` has it. `pages` is where its pages keep what they have to
/// keep, if that is not the usual place.
fn open_window(app: &AppHandle, pages: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let folder = match pages {
        Some(folder) => folder,
        None => app.path().app_local_data_dir()?,
    };
    fs::create_dir_all(&folder)?;
    let window = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
    #[cfg(windows)]
    let window = window.with_environment(web_view::environment(&folder)?);
    window.data_directory(folder).build()?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    cannot_start::watch();
    let mut context = tauri::generate_context!();
    // The same settings folder the command line uses, so both record changes under the same device.
    let Some(config_dir) = Identity::config_dir() else {
        cannot_start::say(&Cause::NoPlace)
    };
    let version = Version::parse(&context.package_info().version.to_string())
        .unwrap_or_else(Version::of_this);
    log::begin(&config_dir, version);
    // Every trial is told where to keep its settings.
    let pages = env::var_os(Identity::CONFIG_DIR_VARIABLE)
        .map(|_| stand_apart(context.config_mut(), &config_dir));
    let app = tauri::Builder::default()
        // Before all others, so that a second Grev ends before it has done anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            come_forward(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let identity = Identity::load_or_create(&config_dir).unwrap_or_else(|error| {
                cannot_start::say(&match error.kind() {
                    io::ErrorKind::InvalidData => Cause::Damaged(Identity::file_in(&config_dir)),
                    _ => Cause::Settings(config_dir.clone(), error),
                })
            });
            let releases = Box::new(updates::OnGitHub(app.handle().clone()));
            let updates = Updates::new(&config_dir, version, releases);
            let mut desk = Desk::new(config_dir, identity);
            desk.updates = Some(updates);
            desk.chosen = Chosen::new(books_dir());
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
            // The copies of a book are made in the background too, and brought to its second
            // place.
            desk.tend_on_open = Some(backups::tend_on_open(app.handle().clone()));
            let handle = app.handle().clone();
            desk.start_reading = Some(Box::new(move |book: &mut App| {
                let Ok(program) = env::current_exe() else {
                    return;
                };
                let reader =
                    grev_reader::HelperReader::new(program, vec!["--read-documents".to_owned()]);
                let windows = handle.clone();
                // A book whose documents cannot be read still opens: they say so one by one.
                let _ = book.start_reading(
                    Box::new(reader),
                    Box::new(move |news: ReadingNews<'_>| {
                        match news {
                            ReadingNews::Read(_) => {}
                            ReadingNews::Off(why) => {
                                let number = number_in(why).map(Word::Number);
                                log::note("reading.off", number.as_slice());
                            }
                            ReadingNews::On => log::note("reading.on", &[]),
                        }
                        let _ = windows.emit(DOCUMENTS_READ, news.hash());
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
            // The desk is in place before the window, whose pages ask it things at once, and before
            // the last book opens, since watching its folder may hand it files at once.
            app.manage(desk);
            // Tauri would say this in a window of its own first, and in other words.
            if tauri::webview_version().is_err() {
                cannot_start::say(&Cause::NoPages);
            }
            if let Err(error) = open_window(app.handle(), pages) {
                cannot_start::say(&Cause::Other(error.to_string()));
            }
            cannot_start::is_over();
            log::note("started", &[]);
            settings::enlarge(app.handle());
            // A fault that a book brings out must not keep Grev from starting, or it would never
            // start again.
            let desk = app.state::<Desk>();
            let _ = catch_unwind(AssertUnwindSafe(|| desk.reopen_last()));
            backups::tend_every_hour(app.handle().clone());
            updates::tend_every_hour(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session,
            currencies,
            charts,
            open_book,
            close_book,
            retry_book,
            places::books_place,
            places::choose_books_place,
            places::create_book,
            places::choose_import_file,
            places::import_book,
            places::recent_books,
            places::open_recent_book,
            places::book_whereabouts,
            places::keep_book_here,
            places::move_book,
            places::stop_move,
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
            search_symbols,
            backups::backups,
            backups::make_backup,
            backups::go_back,
            backups::choose_second_place,
            backups::leave_second_place,
            backups::bring_to_second_place,
            backups::find_backups,
            backups::bring_back_book,
            settings::book_place,
            settings::check_book,
            settings::stop_check,
            export::choose_export_place,
            export::take_out,
            export::stop_export,
            export::show_export,
            settings::interface_settings,
            settings::save_text_size,
            updates::updates,
            updates::allow_updates,
            updates::look_for_update,
            updates::put_off_update,
            updates::install_update,
            updates::stop_update,
            updates::report_details
        ])
        .build(context)
        .unwrap_or_else(|error| cannot_start::say(&Cause::Other(error.to_string())));
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // What is being taken out as the app is closed would be left half done.
            if let Some(desk) = app.try_state::<Desk>() {
                desk.open.stop_export();
            }
            log::note("ended", &[]);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::{OnceLock, Weak};
    use std::time::{Duration, Instant};

    use grev_app::api::{BringBackRequest, NewBookRequest};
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
    fn a_grev_with_settings_of_its_own_never_meets_the_window_of_another() {
        let configured = include_str!("../tauri.conf.json");
        let name_in = |folder: &str| {
            let folder = env::temp_dir().join(folder);
            let mut config: Config = serde_json::from_str(configured).unwrap();
            let pages = stand_apart(&mut config, &folder);
            assert_eq!(pages, folder.join("pages"));
            config.identifier
        };
        let (one, other) = (name_in("Trial one"), name_in("Trial two"));
        assert!(one.starts_with(&format!("{}.", Identity::APP_ID)), "{one}");
        assert_ne!(one, other);
        assert_eq!(one, name_in("Trial one"));
    }

    #[test]
    fn the_uninstaller_clears_what_windows_keeps_by_the_names_it_has() {
        let uninstaller = include_str!("../installer/hooks.nsh");
        let name_in = |code: &'static str, called: &str| {
            let (_, rest) = code
                .split_once(&format!("const {called}: &str = \""))
                .unwrap();
            rest.split_once('"').unwrap().0
        };
        let reader = include_str!("../../../../crates/grev-reader/src/parent.rs");
        let container = name_in(reader, "CONTAINER");
        let profile = format!("userenv::DeleteAppContainerProfile(w \"{container}\")");
        assert!(uninstaller.contains(&profile), "{profile}");

        // Windows lists a password by its account and then its service.
        let keychain = include_str!("../../../../crates/grev-fetch/src/keychain.rs");
        let (account, service) = (name_in(keychain, "ACCOUNT"), name_in(keychain, "SERVICE"));
        let key = format!("advapi32::CredDeleteW(w \"{account}.{service}\", i 1, i 0)");
        assert!(uninstaller.contains(&key), "{key}");
    }

    #[test]
    fn an_imported_book_is_open_and_is_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/grev-import/tests/fixtures/household.gnucash");
        let dir = books.path().join("household");

        let desk = Desk::new(settings.path().to_owned(), identity());
        let outcome = desk.import(&file, books.path()).unwrap();

        let book = outcome.session.book.expect("the imported book is open");
        assert_eq!(book.name, "household");
        assert_eq!(book.path, Some(dir.display().to_string()));
        assert_eq!(outcome.report.transactions, 11);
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
        desk.create(&request("Household"), books.path()).unwrap();
        let notes = books.path().join("notes.txt");
        fs::write(&notes, "eggs").unwrap();

        let error = desk.import(&notes, books.path()).unwrap_err();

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
    fn a_watched_folder_feeds_the_open_book_and_is_watched_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let scans = tempfile::tempdir().unwrap();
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
        desk.create(&request("Household"), books.path()).unwrap();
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
    fn priced_book(desk: &Desk, parent: &Path) {
        use grev_app::api::{CreateAccount, SecurityInput, SetPrice};
        desk.create(&request("Household"), parent).unwrap();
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
        priced_book(&desk, books.path());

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
        assert_eq!(desk.session().unwrap(), Session::with(None));
    }

    #[test]
    fn a_created_book_is_open_and_is_opened_again_next_time() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();

        let desk = Desk::new(settings.path().to_owned(), identity());
        let session = desk.create(&request("Household"), books.path()).unwrap();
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
        desk.create(&request("Household"), books.path()).unwrap();
        assert_eq!(desk.close().unwrap(), Session::with(None));
        drop(desk);

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.reopen_last();
        assert_eq!(desk.session().unwrap(), Session::with(None));
    }

    #[test]
    fn a_remembered_book_that_does_not_open_is_named_until_it_does_or_is_put_away() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let dir = books.path().join("Household");
        let away = books.path().join("In a drawer");
        let started = || {
            let desk = Desk::new(settings.path().to_owned(), identity());
            desk.reopen_last();
            desk
        };

        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&request("Household"), books.path()).unwrap();
        drop(desk);
        fs::rename(&dir, &away).unwrap();

        // It says so each time the app is started, and opens the book once it is there again.
        for _ in 0..2 {
            let session = started().session().unwrap();
            let trouble = session.trouble.expect("the book is named");
            assert_eq!((trouble.name.as_str(), trouble.gone), ("Household", true));
            assert_eq!(trouble.folder, dir.display().to_string());
            assert!(session.book.is_none());
        }
        let desk = started();
        assert!(desk.retry().unwrap().trouble.is_some());
        fs::rename(&away, &dir).unwrap();
        assert!(desk.retry().unwrap().book.is_some());
        drop(desk);
        fs::rename(&dir, &away).unwrap();

        // Put away, it is not spoken of again.
        assert_eq!(started().close().unwrap(), Session::with(None));
        assert_eq!(started().session().unwrap(), Session::with(None));
    }

    /// A desk whose watched folder hands what it finds to the book that is open, as the app's
    /// own does.
    fn desk_that_watches(settings: &Path) -> Arc<Desk> {
        let itself: Arc<OnceLock<Weak<Desk>>> = Arc::default();
        let mut desk = Desk::new(settings.to_owned(), identity());
        let handed_to = Arc::clone(&itself);
        desk.deliver = Some(Box::new(move || {
            let handed_to = Arc::clone(&handed_to);
            Box::new(move |files| {
                if let Some(desk) = handed_to.get().and_then(Weak::upgrade) {
                    desk.take_found(files);
                }
            })
        }));
        let desk = Arc::new(desk);
        itself.set(Arc::downgrade(&desk)).unwrap();
        desk
    }

    fn documents(desk: &Desk) -> u32 {
        let place = desk.book().as_ref().unwrap().place_view().unwrap();
        place.unwrap().documents
    }

    #[test]
    fn a_book_is_taken_back_and_its_folder_is_watched_again() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let scans = tempfile::tempdir().unwrap();
        let desk = desk_that_watches(settings.path());
        assert_eq!(desk.backups_view().unwrap_err().code, "shell.no_book");
        assert_eq!(desk.go_back("any").unwrap_err().code, "shell.no_book");
        desk.create(&request("Household"), books.path()).unwrap();
        desk.watch(scans.path()).unwrap();
        let mut name = desk.make_backup().unwrap().copies[0].name.clone();

        // Files come in while the book is taken back again and again. A watch that waits for the
        // book, and a book that waits for its watch, would wait for ever.
        let until = Instant::now() + Duration::from_secs(4);
        let mut file = 0;
        while Instant::now() < until {
            file += 1;
            let content = format!("%PDF-1.4 made up, number {file}");
            fs::write(scans.path().join(format!("{file}.pdf")), content).unwrap();
            let back = desk.go_back(&name).unwrap();
            assert!(back.session.book.is_some());
            assert_eq!(desk.watched(), Some(scans.path().display().to_string()));
            name = back.kept.unwrap().name;
        }
        // One that could not be done leaves the folder watched too.
        assert_eq!(
            desk.go_back("yesterday's").unwrap_err().code,
            "backup.not_found"
        );
        let last = Instant::now() + Duration::from_secs(20);
        while documents(&desk) < file && Instant::now() < last {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(documents(&desk), file);
    }

    #[test]
    fn a_book_brought_back_beside_the_first_shares_none_of_its_settings() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let scans = tempfile::tempdir().unwrap();
        let first = books.path().join("Household");
        let desk = desk_that_watches(settings.path());
        desk.create(&request("Household"), books.path()).unwrap();
        desk.watch(scans.path()).unwrap();
        desk.save_fetch_settings(FetchSettings {
            on: true,
            ..FetchSettings::default()
        })
        .unwrap();

        // The app sees to its copies by itself: one is made, and both places have it.
        let view = desk.choose_second_place(place.path()).unwrap();
        assert!(view.copies.is_empty() && view.second_place.is_some());
        assert!(desk.tend());
        let view = desk.backups_view().unwrap();
        assert_eq!(view.copies.len(), 1);
        let second = view.second_place.unwrap();
        assert!(second.reached_at.is_some() && second.trouble.is_none());

        desk.close().unwrap();
        let wanted = BringBackRequest {
            folder: second.book_folder,
            name: view.copies[0].name.clone(),
        };
        let brought = desk
            .bring_back(&wanted, books.path(), &mut |_, _| {})
            .unwrap();
        assert!(brought.session.book.is_some());
        let beside = books.path().join("Household 2");
        assert_eq!(brought.folder, beside.display().to_string());
        assert_eq!(desk.watched(), None);
        assert!(!desk.fetch_view().unwrap().settings.on);
        assert_eq!(desk.backups_view().unwrap().second_place, None);

        // The first has its own still, whichever of the two is open next time.
        desk.open(&first).unwrap();
        assert_eq!(desk.watched(), Some(scans.path().display().to_string()));
        assert!(desk.fetch_view().unwrap().settings.on);
        desk.leave_second_place().unwrap();
        assert_eq!(desk.backups_view().unwrap().second_place, None);
    }

    #[test]
    fn opening_a_folder_that_is_not_a_book_reports_the_engine_s_reason() {
        let settings = tempfile::tempdir().unwrap();
        let empty = tempfile::tempdir().unwrap();
        let desk = Desk::new(settings.path().to_owned(), identity());

        let error = desk.open(empty.path()).unwrap_err();

        assert_eq!(error.code, "store.not_a_book");
        assert_eq!(desk.session().unwrap(), Session::with(None));
    }

    #[test]
    fn a_book_that_cannot_be_made_is_reported_and_the_open_one_stays() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let desk = Desk::new(settings.path().to_owned(), identity());
        desk.create(&request("Household"), books.path()).unwrap();

        let error = desk.create(&request(" "), books.path()).unwrap_err();

        assert_eq!(error.code, "book.name_required");
        assert_eq!(
            desk.session().unwrap().book.map(|book| book.name),
            Some("Household".to_owned())
        );
    }

    #[test]
    fn a_moved_book_is_watched_for_and_opened_again_where_it_went() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let scans = tempfile::tempdir().unwrap();
        let (first, second) = (books.path().join("Cloud"), books.path().join("Grev"));
        let desk = desk_that_watches(settings.path());
        assert_eq!(
            desk.move_book(&second, &mut |_, _| {}).unwrap_err().code,
            "shell.no_book"
        );
        desk.create(&request("Household"), &first).unwrap();
        desk.watch(scans.path()).unwrap();

        // Files come in while it is moved to and fro. None is lost, and nothing waits for ever.
        let mut file = 0;
        for parent in [&second, &first, &second] {
            file += 1;
            let content = format!("%PDF-1.4 made up, number {file}");
            fs::write(scans.path().join(format!("{file}.pdf")), content).unwrap();
            let moved = desk.move_book(parent, &mut |_, _| {}).unwrap().unwrap();
            assert_eq!(moved.folder, parent.join("Household").display().to_string());
            assert_eq!(desk.watched(), Some(scans.path().display().to_string()));
        }
        // One that could not be done leaves the folder watched too.
        let error = desk.move_book(&second, &mut |_, _| {}).unwrap_err();
        assert_eq!(error.details["reason"], "here");
        let last = Instant::now() + Duration::from_secs(20);
        while documents(&desk) < file && Instant::now() < last {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(documents(&desk), file);
        drop(desk);

        let desk = desk_that_watches(settings.path());
        desk.reopen_last();
        assert_eq!(desk.open.dir(), Some(second.join("Household")));
        assert_eq!(desk.watched(), Some(scans.path().display().to_string()));
        assert_eq!(documents(&desk), file);
    }

    #[test]
    fn everything_is_taken_out_into_a_folder_that_can_be_asked_for_from_then_on() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let mut desk = Desk::new(settings.path().to_owned(), identity());
        assert_eq!(
            desk.take_out(out.path(), &mut |_, _| {}).unwrap_err().code,
            "shell.no_book"
        );
        desk.printer = Some(Arc::new(grev_print::Printer::new()));
        desk.create(&request("Household"), books.path()).unwrap();

        let mut last = (0, 0);
        let taken = desk
            .take_out(out.path(), &mut |done, all| last = (done, all))
            .unwrap()
            .unwrap();

        assert!(last.0 == last.1 && last.1 > 0);
        let folder = desk.chosen(&taken.folder).unwrap();
        assert_eq!(folder.parent(), Some(out.path()));
        assert!(folder.join("Household.xlsx").is_file());
        // The folder it is in was not chosen here, so it cannot be asked for.
        let error = desk.chosen(&out.path().display().to_string()).unwrap_err();
        assert_eq!(error.code, "place.not_chosen");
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
        desk.create(&request("Studio"), books.path()).unwrap();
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

    /// Where new versions come from in a test: there is always one, and its installer never runs.
    struct NeverStarts {
        desk: Arc<OnceLock<Weak<Desk>>>,
        /// Whether a book was open when the installer was to run.
        was_open: Arc<Mutex<Option<bool>>>,
    }

    impl grev_app::Releases for NeverStarts {
        fn look(&self) -> Result<Option<grev_app::Release>, AppError> {
            Ok(Some(grev_app::Release {
                version: "99.0.0".to_owned(),
                came_out: None,
                notes: String::new(),
                list: serde_json::Value::Null,
            }))
        }

        fn fetch(
            &self,
            _: &grev_app::Release,
            _: &mut dyn FnMut(u32, u32),
            _: &dyn Fn() -> Result<(), AppError>,
        ) -> Result<Vec<u8>, AppError> {
            Ok(b"an installer".to_vec())
        }

        fn install(&self, _: &grev_app::Release, _: &[u8]) -> AppError {
            let desk = self.desk.get().and_then(Weak::upgrade);
            let is_open = desk.map(|desk| desk.open.key().is_some());
            *self.was_open.lock().unwrap() = is_open;
            AppError::UpdateNotStarted { why: String::new() }
        }
    }

    #[test]
    fn a_book_is_closed_for_an_update_and_open_again_if_that_does_not_start() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        let (itself, was_open) = (Arc::default(), Arc::default());
        let mut desk = Desk::new(settings.path().to_owned(), identity());
        desk.updates = Some(Updates::new(
            settings.path(),
            Version::of_this(),
            Box::new(NeverStarts {
                desk: Arc::clone(&itself),
                was_open: Arc::clone(&was_open),
            }),
        ));
        let desk = Arc::new(desk);
        itself.set(Arc::downgrade(&desk)).unwrap();
        desk.create(&request("Household"), books.path()).unwrap();
        let updates = desk.updates.as_ref().unwrap();
        updates.look(&grev_app::Moment::now()).unwrap();

        let error = desk.install_update(&mut |_, _| {}).unwrap_err();

        assert_eq!(error.code, "update.not_started");
        assert_eq!(*was_open.lock().unwrap(), Some(false));
        let open = desk.session().unwrap().book.map(|book| book.name);
        assert_eq!(open.as_deref(), Some("Household"));
    }

    /// Whether a line of the log is a time, a version, and then only words of Grev's own, numbers
    /// and lines of its code.
    fn says_no_more_than_it_may(line: &str) -> bool {
        let is_word = |part: &str| {
            part.bytes()
                .all(|byte| byte.is_ascii_alphabetic() || b"._".contains(&byte))
        };
        let is_number = |part: &str| {
            let digits = part.strip_prefix('-').unwrap_or(part);
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        };
        let is_place = |part: &str| {
            part.rsplit_once(".rs:").is_some_and(|(file, line)| {
                is_number(line)
                    && !file.contains(':')
                    && !file.starts_with('/')
                    && !file.to_lowercase().contains("users")
            })
        };
        let mut parts = line.split(' ');
        let time: String = parts
            .next()
            .unwrap_or_default()
            .chars()
            .map(|sign| if sign.is_ascii_digit() { '0' } else { sign })
            .collect();
        time == "0000-00-00T00:00:00Z"
            && parts
                .next()
                .is_some_and(|part| Version::parse(part).is_some())
            && parts.next().is_some_and(is_word)
            && parts.all(|part| {
                is_word(part) || is_number(part) || Version::parse(part).is_some() || is_place(part)
            })
    }

    #[test]
    fn nothing_of_a_book_or_of_whose_it_is_gets_into_the_log() {
        let settings = tempfile::tempdir().unwrap();
        let books = tempfile::tempdir().unwrap();
        log::begin(settings.path(), Version::of_this());
        // From here on, whatever another test does is written down as well, which can only help.
        cannot_start::is_over();
        cannot_start::watch();

        let desk = Desk::new(settings.path().to_owned(), identity());
        let quill = books.path().join("Quill family");
        fs::create_dir(&quill).unwrap();
        let letter = quill.join("Letter to Rosalind.txt");
        fs::write(&letter, "Dear Rosalind, 4711.23 is due.").unwrap();

        // Books that are not there, or are none, and files that are no accounts.
        desk.open(&quill).unwrap_err();
        desk.open(&quill.join("Gone")).unwrap_err();
        desk.import(&letter, &quill).unwrap_err();
        desk.create(&request("Quill household"), &quill).unwrap();
        desk.create(&request(" "), &quill).unwrap_err();

        // What a book refuses, with names and amounts in it.
        for command in [
            serde_json::json!({
                "type": "postTransaction", "date": "2026-12-01", "description": "Rosalind's rent",
                "splits": [
                    { "account": "Expenses:Quill rent", "quantity": "4711.23" },
                    { "account": "Assets:Rosalind", "quantity": "-4711.23" }
                ]
            }),
            serde_json::json!({ "type": "deleteSecurity", "id": "Quill Holdings" }),
        ] {
            let command: Command = serde_json::from_value(command).unwrap();
            desk.dispatch(command).unwrap_err();
        }
        let register = serde_json::json!({
            "type": "register", "account": "Assets:Rosalind", "offset": 0, "limit": 10
        });
        desk.query(serde_json::from_value(register).unwrap())
            .unwrap_err();

        // Folders that will not do, and prices from nowhere.
        desk.move_book(&quill.join("Quill household"), &mut |_, _| {})
            .unwrap_err();
        desk.choose_second_place(&quill.join("Quill household").join("inside"))
            .unwrap_err();
        desk.watch(&quill.join("Scans of Rosalind")).ok();
        desk.fetch_prices(&|_| {}).unwrap_err();
        shell_failure(
            "shell.watch",
            format!("{}: refused (os error 5)", letter.display()),
        );
        log::note_fetching("fetch.network");
        log::note_fetching(&format!("{} was not found", letter.display()));
        desk.close().unwrap();

        // A fault of the code, whose words can hold anything.
        let words = format!("cannot read {}", letter.display());
        std::thread::spawn(move || panic!("{words}"))
            .join()
            .unwrap_err();

        let log = fs::read_to_string(settings.path().join("log.txt")).unwrap();
        for code in [
            "store.not_a_book",
            "import.not_gnucash",
            "book.name_required",
            "book.opened",
            "account.not_found postTransaction",
            "account.not_found register",
            "move.failed",
            "refused backup.place",
            "failed shell.watch 5",
            "failed fetch.network",
            "panicked apps/desktop/src-tauri/src/lib.rs:",
        ] {
            assert!(log.contains(code), "{code} is not in\n{log}");
        }
        for line in log.lines() {
            assert!(says_no_more_than_it_may(line), "{line}");
        }
        let report = log::details();
        for named in [
            "Quill",
            "Rosalind",
            "4711",
            "QUILL",
            "Letter",
            "refused (",
            "household",
        ] {
            assert!(!log.contains(named), "{named} is in\n{log}");
            assert!(!report.contains(named), "{named} is in\n{report}");
        }
        for folder in [settings.path(), books.path()] {
            let folder = folder.file_name().unwrap().to_str().unwrap();
            assert!(!report.contains(folder), "{folder} is in\n{report}");
        }
        assert!(report.contains("panicked"), "{report}");
    }
}
