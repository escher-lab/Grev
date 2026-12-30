//! `grev serve`: the engine over a local HTTP port.
//!
//! The shipped desktop app talks to the engine inside its own process. This server exists
//! so that the same interface can also run in an ordinary browser: for development with
//! the browser's own tools, and for end-to-end tests in several browser engines.
//!
//! It is for development and tests only. It listens on this machine alone, and refuses
//! any request that a web page on another site could have been tricked into sending.
//!
//! It fetches prices only from recorded responses (`--fetch-fixtures`), never from the
//! services themselves, and keeps the key it is given in memory, never in the keychain.
//!
//! Where the desktop app would ask the person for a file or a folder, this server takes the next
//! of those it was started with (`--pick`). New books go where the desktop app puts them, so set
//! `GREV_HOME` to have them go elsewhere. It makes no copies of a book by itself.
//!
//! It never looks for new versions of Grev. A file can tell of one (`--update`), which is then
//! offered as the desktop app would offer it, and is not installed.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use grev_app::api::{
    Answer, BackupsView, BookCheckView, BookPlaceView, BookWhereaboutsView, BringBackRequest,
    BroughtBackView, ChartChoice, Command, CurrencyChoice, ErrorReport, ExportedView, FetchReport,
    FetchSettings, FetchSettingsView, FoundBackups, GoneBackView, ImportFileView, ImportOutcome,
    InterfaceSettings, MovedBookView, NewBookRequest, Outcome, PlaceView, PriceFetchQuery, Query,
    RecentBookView, Session, SymbolFound, UpdatesView,
};
use grev_app::{
    AboutThisComputer, App, AppError, Backups, Chosen, CopyReason, FolderWatch, Identity, Log,
    Moment, MoveSteps, OpenBook, ReadingNews, Release, Releases, Updates, Version, books_dir,
    find_backups, keep_text_size, known_charts, known_currencies, paced, text_size,
};
use grev_docs::helper::{self, ReadFiles, Refusal};
use grev_docs::reading::{Reading, codes};
use grev_fetch::{InMemory, Keychain, Recorded};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::Failure;
use crate::output::{complain, say};

/// The largest request accepted: a statement file at the largest size the engine takes,
/// once written as base64, and the rest of its command.
const BODY_LIMIT: usize = 48 * 1024 * 1024;

/// Makes what reads documents, once for each time the book is opened.
pub type MakeReader = Box<dyn Fn() -> Option<Box<dyn ReadFiles>> + Send + Sync>;

/// Stands in for a reading helper that cannot be locked in (`--reading-off`).
pub struct ReadsNothing;

impl ReadsNothing {
    fn refusal() -> Refusal {
        let why = "this server was started with --reading-off";
        Refusal::new(codes::NOT_LOCKED, Some(why.to_owned()))
    }
}

impl ReadFiles for ReadsNothing {
    fn check(&mut self) -> Result<(), Refusal> {
        Err(Self::refusal())
    }

    fn read(&mut self, _: &helper::Request, _: &[u8]) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        Err(Self::refusal())
    }
}

/// What the server is started with, besides the book.
pub struct Start<'a> {
    pub port: u16,
    pub reader: MakeReader,
    /// A folder to watch for new documents.
    pub watch: Option<&'a Path>,
    /// Recorded responses to answer from where prices are fetched.
    pub fetch_fixtures: Option<&'a Path>,
    /// The files and folders that a person would choose in the desktop app, in turn. The last of
    /// them is chosen again and again.
    pub pick: &'a [PathBuf],
    /// The file that tells of a new version.
    pub update: Option<&'a Path>,
}

/// What the server holds: the book that is open or in trouble, which is the one it was started
/// with until another is opened.
struct Served {
    open: OpenBook,
    /// What was chosen already, and where new books go otherwise.
    chosen: Chosen,
    config_dir: PathBuf,
    reader: MakeReader,
    /// Every change to the book, every document read, and how far something long has got, as an
    /// event's name and its JSON, for the screens that are listening.
    changes: broadcast::Sender<(&'static str, String)>,
    /// The folder watched for new documents, if one was given.
    watched: Option<String>,
    /// Fetching prices, where recorded responses were given to answer from.
    fetching: Option<Fetching>,
    picks: Mutex<VecDeque<PathBuf>>,
    /// What is known of new versions, where a file was given that tells of one.
    updates: Option<Updates>,
}

type Shared = State<Arc<Served>>;

/// Fetching prices, answered from recorded responses.
struct Fetching {
    transport: Recorded,
    /// The key the person typed, held until the server stops.
    keychain: InMemory,
    config_dir: PathBuf,
    /// What the last fetch did.
    last_report: Mutex<Option<FetchReport>>,
}

impl Fetching {
    /// The settings of the book whose key is `book`.
    fn settings(&self, book: &str) -> FetchSettings {
        grev_fetch::settings::load(&self.config_dir, book)
    }

    fn view(&self, book: &str) -> FetchSettingsView {
        let last = held(&self.last_report).clone();
        grev_fetch::view(self.settings(book), &self.keychain, last)
    }

    fn keep(&self, book: &str, settings: &FetchSettings) -> Result<(), Refused> {
        grev_fetch::settings::save(&self.config_dir, book, settings).map_err(|error| {
            let mut report = grev_fetch::refused("fetch.settings", &error.to_string());
            report.details.insert("why".to_owned(), error.to_string());
            Refused(report)
        })
    }
}

/// A new version as a file tells of it. The file is read anew at each step, so that it can say
/// something else at the next.
struct ToldByFile(PathBuf);

/// What the file holds: what a release's `latest.json` does, and which way it goes wrong, if it is
/// to.
#[derive(serde::Deserialize)]
struct ToldVersion {
    version: String,
    #[serde(default)]
    notes: String,
    pub_date: Option<String>,
    /// `offline`, `missing` or `refused`.
    fails: Option<String>,
}

impl ToldByFile {
    fn read(&self) -> Result<ToldVersion, AppError> {
        let unreachable = |reason| AppError::UpdateUnreachable {
            reason,
            number: None,
        };
        let told: ToldVersion = fs::read_to_string(&self.0)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .ok_or_else(|| unreachable(AppError::NO_FILE))?;
        match told.fails.as_deref() {
            Some("offline") => Err(unreachable(AppError::OFFLINE)),
            Some("missing") => Err(unreachable(AppError::NO_FILE)),
            _ => Ok(told),
        }
    }
}

impl Releases for ToldByFile {
    fn look(&self) -> Result<Option<Release>, AppError> {
        let told = self.read()?;
        Ok(Some(Release {
            version: told.version,
            came_out: told.pub_date,
            notes: told.notes,
            list: serde_json::Value::Null,
        }))
    }

    /// Takes four seconds over 64 MB, and fetches nothing.
    fn fetch(
        &self,
        _: &Release,
        went: &mut dyn FnMut(u32, u32),
        go_on: &dyn Fn() -> Result<(), AppError>,
    ) -> Result<Vec<u8>, AppError> {
        const STEPS: u32 = 40;
        for step in 1..=STEPS {
            thread::sleep(Duration::from_millis(100));
            go_on()?;
            went(step * 64 * 1024 / STEPS, 64 * 1024);
        }
        match self.read()?.fails.as_deref() {
            Some("refused") => Err(AppError::UpdateRefused),
            _ => Ok(Vec::new()),
        }
    }

    fn install(&self, _: &Release, _: &[u8]) -> AppError {
        AppError::UpdateNotStarted {
            why: "this server installs nothing".to_owned(),
        }
    }
}

/// The folder watched for new documents, as the interface asks about it.
#[derive(serde::Serialize)]
struct Watched {
    folder: Option<String>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Served {
    /// Tells the screens something. Nobody listening is not an error.
    fn tell(&self, name: &'static str, what: &impl serde::Serialize) {
        if let Ok(json) = serde_json::to_string(what) {
            let _ = self.changes.send((name, json));
        }
    }

    /// Tells the screens that the book changed, if it did.
    fn tell_changed(&self, outcome: &Outcome) {
        if let Some(changed) = outcome.changed() {
            self.tell("changed", &changed);
        }
    }

    /// Gives a book that is being opened what makes reports into files, as the desktop app does,
    /// and starts reading its documents: the screens hear as each is done, and with no hash when
    /// it turns out that none can be read.
    fn make_ready(&self, app: &mut App) {
        app.set_printer(Arc::new(grev_print::Printer::new()));
        let changes = self.changes.clone();
        let told = move |news: ReadingNews<'_>| {
            let news = serde_json::json!({ "hash": news.hash() });
            let _ = changes.send(("read", news.to_string()));
        };
        // A book whose documents cannot be read still opens: they say so one by one.
        if let Some(reader) = (self.reader)() {
            let _ = app.start_reading(reader, Box::new(told));
        }
    }

    fn with_book<T>(&self, work: impl FnOnce(&mut App) -> Result<T, AppError>) -> Reply<T> {
        let mut book = self.open.app();
        Ok(work(book.as_mut().ok_or(AppError::NoBookOpen)?)?)
    }

    fn backups(&self) -> Reply<Arc<Backups>> {
        Ok(self.open.backups().ok_or(AppError::NoBookOpen)?)
    }

    fn fetching(&self) -> Reply<(&Fetching, String)> {
        let fetching = self.fetching.as_ref().ok_or_else(|| {
            Refused(grev_fetch::refused(
                "fetch.unavailable",
                "This server fetches only from recorded responses: start it with --fetch-fixtures.",
            ))
        })?;
        Ok((fetching, self.open.key().ok_or(AppError::NoBookOpen)?))
    }

    /// The file or folder that a person would have chosen in the desktop app. None if they would
    /// have closed the window without choosing.
    fn pick(&self) -> Option<PathBuf> {
        let mut picks = held(&self.picks);
        if picks.len() > 1 {
            picks.pop_front()
        } else {
            picks.front().cloned()
        }
    }

    /// Does something with what is known of new versions, and answers what is known then: null
    /// where the server was started without a file that tells of one, and then the interface says
    /// nothing of new versions.
    fn with_updates(
        &self,
        work: impl FnOnce(&Updates, &Moment) -> Result<(), AppError>,
    ) -> Reply<Option<UpdatesView>> {
        let Some(updates) = &self.updates else {
            return Ok(None);
        };
        let now = Moment::now();
        work(updates, &now)?;
        Ok(Some(updates.view(&now)))
    }

    /// Looks for a new version, if that is allowed and due, and tells the screens.
    fn tend_updates(&self) {
        if let Some(updates) = &self.updates
            && let Ok(true) = updates.tend(&Moment::now())
        {
            self.tell("updates", &());
        }
    }
}

pub fn serve(
    dir: &Path,
    identity: Identity,
    config_dir: PathBuf,
    start: Start<'_>,
) -> Result<(), Failure> {
    let failed = |source| Failure::io(format!("could not serve on port {}", start.port))(source);
    let fetching = match start.fetch_fixtures {
        Some(folder) => {
            say(&format!(
                "Fetching prices from the recorded responses in {}.\n",
                folder.display()
            ));
            Some(Fetching {
                transport: Recorded::open(folder).map_err(failed)?,
                keychain: InMemory::default(),
                config_dir: config_dir.clone(),
                last_report: Mutex::new(None),
            })
        }
        None => None,
    };
    let updates = start.update.map(|file| {
        say(&format!(
            "Offering the new version that {} tells of.\n",
            file.display()
        ));
        let releases = Box::new(ToldByFile(file.to_owned()));
        Updates::new(&config_dir, Version::of_this(), releases)
    });
    let served = Arc::new(Served {
        open: OpenBook::new(config_dir.clone(), identity),
        chosen: Chosen::new(books_dir()),
        config_dir,
        reader: start.reader,
        changes: broadcast::channel(64).0,
        watched: start.watch.map(|folder| folder.display().to_string()),
        fetching,
        picks: Mutex::new(start.pick.iter().cloned().collect()),
        updates,
    });
    served.tend_updates();
    let session = served
        .open
        .open(dir, &|app| served.make_ready(app))
        .map_err(Failure::from)?;
    if let Some(trouble) = &session.trouble {
        say(&format!(
            "The book does not open: {}.\n",
            trouble.error.message
        ));
    }

    // New files in the watched folder are added as they settle, and the screens told.
    let _watching = match start.watch {
        Some(folder) => {
            let to = Arc::clone(&served);
            let deliver = Box::new(move |files| {
                let added = match &mut *to.open.app() {
                    Some(app) => app.add_from_folder(files),
                    None => return,
                };
                match added {
                    Ok(outcomes) => outcomes.iter().for_each(|outcome| to.tell_changed(outcome)),
                    Err(error) => complain(&format!(
                        "Could not add what the watched folder holds: {error}\n"
                    )),
                }
            });
            let watching = FolderWatch::start(folder, deliver).map_err(failed)?;
            say(&format!(
                "Watching {} for new documents.\n",
                folder.display()
            ));
            Some(watching)
        }
        None => None,
    };
    let router = Router::new()
        .route("/api/session", get(session_view))
        .route("/api/open", post(open))
        .route("/api/close", post(close))
        .route("/api/retry", post(retry))
        .route("/api/recent", get(recent).post(open_recent))
        .route("/api/new", post(create))
        .route("/api/new/place", post(books_place))
        .route("/api/new/choose", post(choose_books_place))
        .route("/api/import", post(import))
        .route("/api/import/file", post(choose_import_file))
        .route("/api/move", post(move_book))
        .route("/api/move/stop", post(stop_move))
        .route("/api/whereabouts", get(whereabouts))
        .route("/api/whereabouts/stay", post(have_stay))
        .route("/api/currencies", get(currencies))
        .route("/api/charts", get(charts))
        .route("/api/watch", get(watched))
        .route("/api/dispatch", post(dispatch))
        .route("/api/query", post(query))
        .route("/api/events", get(events))
        .route("/api/fetch", get(fetch_settings))
        .route("/api/fetch/settings", post(save_fetch_settings))
        .route("/api/fetch/key", post(save_price_key))
        .route("/api/fetch/forget", post(forget_price_key))
        .route("/api/fetch/run", post(fetch_prices))
        .route("/api/fetch/search", post(search_symbols))
        .route("/api/place", get(book_place))
        .route("/api/check", post(check_book))
        .route("/api/check/stop", post(stop_check))
        .route("/api/export", post(take_out))
        .route("/api/export/choose", post(choose_export_place))
        .route("/api/export/stop", post(stop_export))
        .route("/api/export/show", post(show_export))
        .route(
            "/api/interface",
            get(interface_settings).post(save_text_size),
        )
        .route("/api/backups", get(backups))
        .route("/api/backups/make", post(make_backup))
        .route("/api/backups/go-back", post(go_back))
        .route("/api/backups/place", post(choose_second_place))
        .route("/api/backups/leave", post(leave_second_place))
        .route("/api/backups/bring", post(bring_to_second_place))
        .route("/api/backups/find", post(find))
        .route("/api/backups/bring-back", post(bring_back))
        .route("/api/updates", get(updates_view))
        .route("/api/updates/allow", post(allow_updates))
        .route("/api/updates/look", post(look_for_update))
        .route("/api/updates/put-off", post(put_off_update))
        .route("/api/updates/install", post(install_update))
        .route("/api/updates/stop", post(stop_update))
        .route("/api/report", get(report_details))
        // A statement file travels inside a command, as base64, so a request may be a
        // good deal larger than the 2 MB a server accepts by default.
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(local_requests_only))
        .with_state(served);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(failed)?;
    runtime
        .block_on(async move {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, start.port)).await?;
            say(&format!(
                "Serving the book on http://127.0.0.1:{} for development. Press Ctrl+C to stop.\n",
                start.port
            ));
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await
        })
        .map_err(failed)
}

/// Does something that may take a while away from the threads that answer the screens.
async fn away<T: Send + 'static>(
    served: Arc<Served>,
    work: impl FnOnce(&Served) -> Reply<T> + Send + 'static,
) -> Reply<Json<T>> {
    tokio::task::spawn_blocking(move || work(&served))
        .await
        .map_err(|_| {
            Refused(grev_fetch::refused(
                "shell.stopped",
                "This stopped before it was finished.",
            ))
        })?
        .map(Json)
}

async fn session_view(State(served): Shared) -> Reply<Json<Session>> {
    Ok(Json(served.open.session()?))
}

async fn open(State(served): Shared) -> Reply<Json<Session>> {
    away(served, |served| {
        Ok(match served.pick() {
            Some(dir) => served.open.open(&dir, &|app| served.make_ready(app))?,
            None => served.open.session()?,
        })
    })
    .await
}

async fn close(State(served): Shared) -> Reply<Json<Session>> {
    away(served, |served| {
        served.open.close();
        Ok(served.open.session()?)
    })
    .await
}

async fn retry(State(served): Shared) -> Reply<Json<Session>> {
    away(served, |served| {
        Ok(served.open.retry(&|app| served.make_ready(app))?)
    })
    .await
}

async fn currencies() -> Json<Vec<CurrencyChoice>> {
    Json(known_currencies())
}

async fn charts() -> Json<Vec<ChartChoice>> {
    Json(known_charts())
}

/// The folder watched for new documents. Only the command that started the server can
/// change it.
async fn watched(State(served): Shared) -> Json<Watched> {
    Json(Watched {
        folder: served.watched.clone(),
    })
}

async fn dispatch(State(served): Shared, Json(command): Json<Command>) -> Reply<Json<Outcome>> {
    let outcome = served.with_book(|app| app.dispatch(command))?;
    served.tell_changed(&outcome);
    Ok(Json(outcome))
}

async fn query(State(served): Shared, Json(query): Json<Query>) -> Reply<Json<Answer>> {
    served.with_book(|app| app.query(query)).map(Json)
}

/// A stream of events: `changed` for every command that alters the book, `read` for every
/// document read, `updates` for something new about new versions, and `check`, `export`,
/// `bringing`, `moving` and `update` for how far a check, or taking everything out of a book,
/// bringing one back, moving it or fetching a new version, has got.
async fn events(
    State(served): Shared,
) -> Sse<impl Stream<Item = Result<Event, Infallible>> + use<>> {
    let stream = BroadcastStream::new(served.changes.subscribe())
        // A listener that falls behind misses events rather than stalling the others.
        .filter_map(|message| message.ok())
        .map(|(name, json)| Ok(Event::default().event(name).data(json)));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// ---------------------------------------------------------------------------------------
// Prices
// ---------------------------------------------------------------------------------------

/// How prices are fetched for the book, or null where the server was started without
/// recorded responses to answer from: then the interface offers no fetching.
async fn fetch_settings(State(served): Shared) -> Json<Option<FetchSettingsView>> {
    let view = served.fetching.as_ref().zip(served.open.key());
    Json(view.map(|(fetching, book)| fetching.view(&book)))
}

/// Turns fetching on or off, and its choices. The day of the last fetch is kept as it is.
async fn save_fetch_settings(
    State(served): Shared,
    Json(given): Json<FetchSettings>,
) -> Reply<Json<FetchSettingsView>> {
    let (fetching, book) = served.fetching()?;
    let settings = FetchSettings {
        last: fetching.settings(&book).last,
        ..given
    };
    fetching.keep(&book, &settings)?;
    Ok(Json(fetching.view(&book)))
}

/// A key, as the interface sends it to be saved.
#[derive(serde::Deserialize)]
struct KeyGiven {
    key: String,
}

async fn save_price_key(
    State(served): Shared,
    Json(given): Json<KeyGiven>,
) -> Reply<Json<FetchSettingsView>> {
    let (fetching, book) = served.fetching()?;
    fetching
        .keychain
        .save(&given.key)
        .map_err(|error| Refused(grev_fetch::keychain_refusal(&error)))?;
    Ok(Json(fetching.view(&book)))
}

async fn forget_price_key(State(served): Shared) -> Reply<Json<FetchSettingsView>> {
    let (fetching, book) = served.fetching()?;
    fetching
        .keychain
        .forget()
        .map_err(|error| Refused(grev_fetch::keychain_refusal(&error)))?;
    Ok(Json(fetching.view(&book)))
}

/// Fetches what the book's plan names. The book is held only to plan and to store, never while
/// the answers are awaited, and the screens hear of the prices stored.
async fn fetch_prices(State(served): Shared) -> Reply<Json<FetchReport>> {
    away(served, |served| {
        let (fetching, book) = served.fetching()?;
        let report = grev_fetch::fetch(
            &fetching.settings(&book),
            &fetching.keychain,
            &fetching.transport,
            &std::thread::sleep,
            || {
                served
                    .with_book(|app| app.price_fetch_plan(&PriceFetchQuery::default()))
                    .map_err(|Refused(report)| report)
            },
            |command| {
                let outcome = served
                    .with_book(|app| app.dispatch(Command::AddFetchedPrices(command)))
                    .map_err(|Refused(report)| report)?;
                served.tell_changed(&outcome);
                Ok(())
            },
        )
        .map_err(Refused)?;
        // The prices are stored; failing to note the day only means asking again.
        let _ = grev_fetch::settings::note_fetched(&fetching.config_dir, &book, &report.day);
        *held(&fetching.last_report) = Some(report.clone());
        Ok(report)
    })
    .await
}

/// Words to search EODHD by: a name or an ISIN.
#[derive(serde::Deserialize)]
struct SearchGiven {
    words: String,
}

async fn search_symbols(
    State(served): Shared,
    Json(given): Json<SearchGiven>,
) -> Reply<Json<Vec<SymbolFound>>> {
    let (fetching, _) = served.fetching()?;
    grev_fetch::find_symbols(&given.words, &fetching.keychain, &fetching.transport)
        .map(Json)
        .map_err(Refused)
}

// ---------------------------------------------------------------------------------------
// Where books are
// ---------------------------------------------------------------------------------------

/// A book opened lately, by its key.
#[derive(serde::Deserialize)]
struct KeyOfBook {
    key: String,
}

async fn recent(State(served): Shared) -> Reply<Json<Vec<RecentBookView>>> {
    away(served, |served| Ok(served.open.recent())).await
}

async fn open_recent(State(served): Shared, Json(given): Json<KeyOfBook>) -> Reply<Json<Session>> {
    away(served, move |served| {
        Ok(served
            .open
            .open_recent(&given.key, &|app| served.make_ready(app))?)
    })
    .await
}

/// Whether the place is for the open book, which is to be moved, or for a new one.
#[derive(serde::Deserialize)]
struct PlaceWanted {
    moving: bool,
}

async fn books_place(
    State(served): Shared,
    Json(wanted): Json<PlaceWanted>,
) -> Reply<Json<Option<PlaceView>>> {
    away(served, move |served| {
        let judge = |folder: &Path| served.open.judge_place(wanted.moving, folder);
        Ok(served.chosen.suggested(judge))
    })
    .await
}

async fn choose_books_place(
    State(served): Shared,
    Json(wanted): Json<PlaceWanted>,
) -> Reply<Json<Option<PlaceView>>> {
    away(served, move |served| {
        let judge = |folder: &Path| served.open.judge_place(wanted.moving, folder);
        Ok(match served.pick() {
            Some(folder) => Some(served.chosen.place(&folder, judge)?),
            None => None,
        })
    })
    .await
}

/// A new book, and the folder it goes in.
#[derive(serde::Deserialize)]
struct NewBookGiven {
    request: NewBookRequest,
    folder: String,
}

async fn create(State(served): Shared, Json(given): Json<NewBookGiven>) -> Reply<Json<Session>> {
    away(served, move |served| {
        let parent = served.chosen.find(&given.folder)?;
        Ok(served
            .open
            .create(&given.request, &parent, &|app| served.make_ready(app))?)
    })
    .await
}

async fn choose_import_file(State(served): Shared) -> Json<Option<ImportFileView>> {
    Json(served.pick().map(|file| {
        served.chosen.note(&file);
        ImportFileView::of(&file)
    }))
}

/// A file to make a book from, and the folder that one goes in.
#[derive(serde::Deserialize)]
struct ImportGiven {
    file: String,
    folder: String,
}

async fn import(
    State(served): Shared,
    Json(given): Json<ImportGiven>,
) -> Reply<Json<ImportOutcome>> {
    away(served, move |served| {
        let file = served.chosen.find(&given.file)?;
        let parent = served.chosen.find(&given.folder)?;
        Ok(served
            .open
            .import(&file, &parent, &|app| served.make_ready(app))?)
    })
    .await
}

/// A folder that was chosen or suggested before.
#[derive(serde::Deserialize)]
struct PlaceGiven {
    folder: String,
}

async fn move_book(
    State(served): Shared,
    Json(given): Json<PlaceGiven>,
) -> Reply<Json<Option<MovedBookView>>> {
    away(served, move |served| {
        let parent = served.chosen.find(&given.folder)?;
        let steps = MoveSteps {
            went: &mut paced(|progress| served.tell("moving", &progress)),
            // This server keeps no note of the book to open next time.
            switch: &|_| Ok(()),
            prepare: &|app| served.make_ready(app),
        };
        Ok(served.open.move_book(&parent, steps)?)
    })
    .await
}

async fn stop_move(State(served): Shared) -> Json<()> {
    served.open.stop_move();
    Json(())
}

async fn whereabouts(State(served): Shared) -> Reply<Json<BookWhereaboutsView>> {
    away(served, |served| Ok(served.open.whereabouts()?)).await
}

async fn have_stay(State(served): Shared) -> Reply<Json<()>> {
    away(served, |served| Ok(served.open.have_stay()?)).await
}

// ---------------------------------------------------------------------------------------
// Settings, a check of the book, and taking everything out of it
// ---------------------------------------------------------------------------------------

async fn book_place(State(served): Shared) -> Reply<Json<Option<BookPlaceView>>> {
    away(served, |served| served.with_book(|app| app.place_view())).await
}

async fn check_book(State(served): Shared) -> Reply<Json<BookCheckView>> {
    away(served, |served| {
        let mut went = paced(|progress| served.tell("check", &progress));
        Ok(served.open.check(&mut went)?)
    })
    .await
}

async fn stop_check(State(served): Shared) -> Reply<Json<()>> {
    away(served, |served| {
        served.open.stop_check();
        Ok(())
    })
    .await
}

async fn choose_export_place(State(served): Shared) -> Json<Option<String>> {
    Json(served.pick().map(|folder| {
        served.chosen.note(&folder);
        folder.display().to_string()
    }))
}

async fn take_out(
    State(served): Shared,
    Json(given): Json<PlaceGiven>,
) -> Reply<Json<Option<ExportedView>>> {
    away(served, move |served| {
        let into = served.chosen.find(&given.folder)?;
        let mut went = paced(|progress| served.tell("export", &progress));
        let taken = served.open.take_out(&into, &mut went)?;
        if let Some(taken) = &taken {
            served.chosen.note(Path::new(&taken.folder));
        }
        Ok(taken)
    })
    .await
}

async fn stop_export(State(served): Shared) -> Reply<Json<()>> {
    away(served, |served| {
        served.open.stop_export();
        Ok(())
    })
    .await
}

/// Where the desktop app would show a folder, this only sees that it is one to be shown.
async fn show_export(State(served): Shared, Json(given): Json<PlaceGiven>) -> Reply<Json<()>> {
    served.chosen.find(&given.folder)?;
    Ok(Json(()))
}

async fn interface_settings(State(served): Shared) -> Json<InterfaceSettings> {
    Json(InterfaceSettings {
        text_size: text_size(&served.config_dir),
    })
}

/// Keeps how large everything is to be. Unlike in the desktop app, nothing grows: a browser has
/// its own way of doing that.
async fn save_text_size(
    State(served): Shared,
    Json(given): Json<InterfaceSettings>,
) -> Reply<Json<InterfaceSettings>> {
    let text_size = keep_text_size(&served.config_dir, given.text_size).map_err(|error| {
        AppError::SettingsNotKept {
            why: error.to_string(),
        }
    })?;
    Ok(Json(InterfaceSettings { text_size }))
}

// ---------------------------------------------------------------------------------------
// Copies of the book
// ---------------------------------------------------------------------------------------

async fn backups(State(served): Shared) -> Reply<Json<BackupsView>> {
    away(served, |served| {
        Ok(served.backups()?.view(&Moment::now())?)
    })
    .await
}

async fn make_backup(State(served): Shared) -> Reply<Json<BackupsView>> {
    away(served, |served| {
        let backups = served.backups()?;
        backups.make(CopyReason::Asked, &Moment::now())?;
        Ok(backups.view(&Moment::now())?)
    })
    .await
}

/// One of the book's copies, by name.
#[derive(serde::Deserialize)]
struct CopyGiven {
    name: String,
}

async fn go_back(State(served): Shared, Json(given): Json<CopyGiven>) -> Reply<Json<GoneBackView>> {
    away(served, move |served| {
        Ok(served
            .open
            .go_back(&given.name, &Moment::now(), &|app| served.make_ready(app))?)
    })
    .await
}

async fn choose_second_place(State(served): Shared) -> Reply<Json<Option<BackupsView>>> {
    away(served, |served| {
        let backups = served.backups()?;
        let Some(folder) = served.pick() else {
            return Ok(None);
        };
        backups.choose_second_place(&folder, &Moment::now())?;
        Ok(Some(backups.view(&Moment::now())?))
    })
    .await
}

async fn leave_second_place(State(served): Shared) -> Reply<Json<BackupsView>> {
    away(served, |served| {
        let backups = served.backups()?;
        backups.leave_second_place()?;
        Ok(backups.view(&Moment::now())?)
    })
    .await
}

async fn bring_to_second_place(State(served): Shared) -> Reply<Json<BackupsView>> {
    away(served, |served| {
        let backups = served.backups()?;
        backups.bring_to_second_place(&Moment::now())?;
        Ok(backups.view(&Moment::now())?)
    })
    .await
}

/// Where to look for copies. Left out, a person would choose.
#[derive(serde::Deserialize)]
struct FolderGiven {
    folder: Option<PathBuf>,
}

async fn find(
    State(served): Shared,
    Json(given): Json<FolderGiven>,
) -> Reply<Json<Option<FoundBackups>>> {
    away(served, move |served| {
        Ok(match given.folder.or_else(|| served.pick()) {
            Some(folder) => Some(find_backups(&folder)?),
            None => None,
        })
    })
    .await
}

/// The copy to make a book from, and the folder that one goes in.
#[derive(serde::Deserialize)]
struct BringBackGiven {
    request: BringBackRequest,
    folder: String,
}

async fn bring_back(
    State(served): Shared,
    Json(given): Json<BringBackGiven>,
) -> Reply<Json<BroughtBackView>> {
    away(served, move |served| {
        let parent = served.chosen.find(&given.folder)?;
        let mut went = paced(|progress| served.tell("bringing", &progress));
        let prepare = |app: &mut App| served.make_ready(app);
        Ok(served
            .open
            .bring_back(&given.request, &parent, &mut went, &prepare)?)
    })
    .await
}

// ---------------------------------------------------------------------------------------
// New versions, and the details for a report
// ---------------------------------------------------------------------------------------

async fn updates_view(State(served): Shared) -> Reply<Json<Option<UpdatesView>>> {
    away(served, |served| served.with_updates(|_, _| Ok(()))).await
}

/// Whether Grev may look for new versions by itself.
#[derive(serde::Deserialize)]
struct AllowedGiven {
    allowed: bool,
}

async fn allow_updates(
    State(served): Shared,
    Json(given): Json<AllowedGiven>,
) -> Reply<Json<Option<UpdatesView>>> {
    let to = Arc::clone(&served);
    let view = away(served, move |served| {
        served.with_updates(|updates, _| updates.allow(given.allowed))
    })
    .await?;
    // With a yes it looks at once, as the desktop app does.
    tokio::task::spawn_blocking(move || to.tend_updates());
    Ok(view)
}

async fn look_for_update(State(served): Shared) -> Reply<Json<Option<UpdatesView>>> {
    away(served, |served| {
        served.with_updates(|updates, now| updates.look(now))
    })
    .await
}

async fn put_off_update(State(served): Shared) -> Reply<Json<Option<UpdatesView>>> {
    away(served, |served| {
        served.with_updates(|updates, now| updates.put_off(now))
    })
    .await
}

/// Goes as far as the desktop app would, but for running an installer.
async fn install_update(State(served): Shared) -> Reply<Json<()>> {
    away(served, |served| {
        let Some(updates) = &served.updates else {
            return Ok(());
        };
        served.open.nothing_goes_on()?;
        let mut went = paced(|progress| served.tell("update", &progress));
        match updates.fetch(&mut went) {
            Err(AppError::Stopped) => return Ok(()),
            fetched => fetched?,
        }
        served.open.nothing_goes_on()?;
        Err(updates.install().into())
    })
    .await
}

async fn stop_update(State(served): Shared) -> Reply<Json<()>> {
    away(served, |served| {
        if let Some(updates) = &served.updates {
            updates.stop();
        }
        Ok(())
    })
    .await
}

/// The details for a report. This server writes nothing down, but it shows what the settings'
/// folder already holds.
async fn report_details(State(served): Shared) -> Json<String> {
    let about = AboutThisComputer {
        system_name: "Windows",
        system: None,
        pages: None,
    };
    Json(Log::new(&served.config_dir, Version::of_this()).report(&about))
}

// ---------------------------------------------------------------------------------------
// Refusals
// ---------------------------------------------------------------------------------------

type Reply<T> = Result<T, Refused>;

/// Something was refused. The interface gets the code and the English, as it does in the desktop
/// app.
struct Refused(ErrorReport);

impl From<AppError> for Refused {
    fn from(error: AppError) -> Self {
        Refused(error.report())
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        // A fault in the book or the disk is the server's; anything else is the request's.
        let status = match self.0.code.as_str() {
            "store.database" | "store.io" | "store.corrupt" => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        (status, Json(self.0)).into_response()
    }
}

/// Refuses any request not addressed to this machine by a local name.
///
/// Binding to 127.0.0.1 keeps other machines out. This keeps out a web page that points
/// a domain name it controls at 127.0.0.1 and then asks the browser to fetch it. Requests
/// from other sites that do use a local name are stopped by the browser itself, because
/// this server sends JSON only and grants no cross-origin access.
async fn local_requests_only(request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if is_local_host(host) {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            "This server answers local requests only.",
        )
            .into_response()
    }
}

/// Whether a `Host` header names this machine: `127.0.0.1`, `localhost` or `[::1]`, with
/// or without a port.
fn is_local_host(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        // An IPv6 address is bracketed, and its own colons are not a port separator.
        Some(rest) => match rest.split_once(']') {
            Some((address, _port)) => address,
            None => return false,
        },
        None => host.split_once(':').map_or(host, |(name, _port)| name),
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

#[cfg(test)]
mod tests {
    use super::is_local_host;

    #[test]
    fn local_names_are_accepted_with_or_without_a_port() {
        for host in [
            "127.0.0.1",
            "127.0.0.1:4319",
            "localhost",
            "localhost:5173",
            "[::1]",
            "[::1]:4319",
        ] {
            assert!(is_local_host(host), "{host}");
        }
    }

    #[test]
    fn every_other_name_is_refused() {
        for host in [
            "",
            "example.com",
            "example.com:4319",
            "127.0.0.1.example.com",
            "localhost.example.com:80",
            "[::2]:4319",
            "[::1",
            "192.168.1.5:4319",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }
}
