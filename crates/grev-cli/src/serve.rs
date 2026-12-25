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

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use grev_app::api::{
    Answer, ChartChoice, Command, CurrencyChoice, ErrorReport, FetchReport, FetchSettings,
    FetchSettingsView, Outcome, PriceFetchQuery, Query, Session, SymbolFound,
};
use grev_app::{App, AppError, FolderWatch, Identity, known_charts, known_currencies};
use grev_domain::ErrorCode;
use grev_fetch::{InMemory, Keychain, Recorded};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::output::{complain, say};

/// The largest request accepted: a statement file at the largest size the engine takes,
/// once written as base64, and the rest of its command.
const BODY_LIMIT: usize = 48 * 1024 * 1024;

#[derive(Clone)]
struct Shared {
    app: Arc<Mutex<App>>,
    /// Every change to the book, and every document read, as an event's name and its JSON,
    /// for the screens that are listening.
    changes: broadcast::Sender<(&'static str, String)>,
    /// The folder watched for new documents, if one was given.
    watched: Option<String>,
    /// Fetching prices, where recorded responses were given to answer from.
    fetching: Option<Arc<Fetching>>,
}

/// Fetching prices for the one book, answered from recorded responses.
struct Fetching {
    transport: Recorded,
    /// The key the person typed, held until the server stops.
    keychain: InMemory,
    config_dir: PathBuf,
    book_id: String,
    /// What the last fetch did.
    last_report: Mutex<Option<FetchReport>>,
}

impl Fetching {
    fn settings(&self) -> FetchSettings {
        grev_fetch::settings::load(&self.config_dir, &self.book_id)
    }

    fn view(&self) -> FetchSettingsView {
        let last = self
            .last_report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        grev_fetch::view(self.settings(), &self.keychain, last)
    }

    fn keep(&self, settings: &FetchSettings) -> Result<(), Refused> {
        grev_fetch::settings::save(&self.config_dir, &self.book_id, settings).map_err(|error| {
            let mut report = grev_fetch::refused("fetch.settings", &error.to_string());
            report.details.insert("why".to_owned(), error.to_string());
            Refused(report)
        })
    }
}

/// The folder watched for new documents, as the interface asks about it.
#[derive(serde::Serialize)]
struct Watched {
    folder: Option<String>,
}

/// Tells the screens that the book changed.
fn tell(changes: &broadcast::Sender<(&'static str, String)>, outcome: &Outcome) {
    if let Some(changed) = outcome.changed()
        && let Ok(json) = serde_json::to_string(&changed)
    {
        // Nobody listening is not an error.
        let _ = changes.send(("changed", json));
    }
}

pub fn serve(
    mut app: App,
    port: u16,
    reader: Box<dyn grev_docs::helper::ReadFiles>,
    watch: Option<&Path>,
    fetch_fixtures: Option<&Path>,
) -> io::Result<()> {
    let fetching = match fetch_fixtures {
        Some(folder) => {
            let config_dir = Identity::config_dir().ok_or_else(|| {
                io::Error::other("this system has no folder for application settings")
            })?;
            say(&format!(
                "Fetching prices from the recorded responses in {}.\n",
                folder.display()
            ));
            Some(Arc::new(Fetching {
                transport: Recorded::open(folder)?,
                keychain: InMemory::default(),
                config_dir,
                book_id: app.book_id().map_err(io::Error::other)?,
                last_report: Mutex::new(None),
            }))
        }
        None => None,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    // Reports are made into files here, as the desktop app makes them.
    app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
    runtime.block_on(async move {
        let (changes, _) = broadcast::channel(64);
        // Documents are read in the background, and the screens told as each is done.
        let read = changes.clone();
        app.start_reading(
            reader,
            Box::new(move |hash: &str| {
                let _ = read.send(("read", serde_json::json!({ "hash": hash }).to_string()));
            }),
        )
        .map_err(io::Error::other)?;
        let app = Arc::new(Mutex::new(app));
        // New files in the watched folder are added as they settle, and the screens told.
        let _watching = match watch {
            Some(folder) => {
                let (book, told) = (app.clone(), changes.clone());
                let watching = FolderWatch::start(
                    folder,
                    Box::new(move |files| {
                        let added = book
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .add_from_folder(files);
                        match added {
                            Ok(outcomes) => {
                                outcomes.iter().for_each(|outcome| tell(&told, outcome))
                            }
                            Err(error) => complain(&format!(
                                "Could not add what the watched folder holds: {error}\n"
                            )),
                        }
                    }),
                )?;
                say(&format!(
                    "Watching {} for new documents.\n",
                    folder.display()
                ));
                Some(watching)
            }
            None => None,
        };
        let shared = Shared {
            app,
            changes,
            watched: watch.map(|folder| folder.display().to_string()),
            fetching,
        };
        let router = Router::new()
            .route("/api/session", get(session))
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
            // A statement file travels inside a command, as base64, so a request may be a
            // good deal larger than the 2 MB a server accepts by default.
            .layer(DefaultBodyLimit::max(BODY_LIMIT))
            .layer(middleware::from_fn(local_requests_only))
            .with_state(shared);

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        say(&format!(
            "Serving the book on http://127.0.0.1:{port} for development. Press Ctrl+C to stop.\n"
        ));
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
    })
}

/// The one book this server was started with. Unlike the desktop app, it cannot open or
/// create another.
async fn session(State(shared): State<Shared>) -> Result<Json<Session>, Refusal> {
    let book = shared
        .app
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .book_view()?;
    Ok(Json(Session { book: Some(book) }))
}

async fn currencies() -> Json<Vec<CurrencyChoice>> {
    Json(known_currencies())
}

async fn charts() -> Json<Vec<ChartChoice>> {
    Json(known_charts())
}

/// The folder watched for new documents. Only the command that started the server can
/// change it.
async fn watched(State(shared): State<Shared>) -> Json<Watched> {
    Json(Watched {
        folder: shared.watched.clone(),
    })
}

async fn dispatch(
    State(shared): State<Shared>,
    Json(command): Json<Command>,
) -> Result<Json<Outcome>, Refusal> {
    let outcome = shared
        .app
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .dispatch(command)?;
    tell(&shared.changes, &outcome);
    Ok(Json(outcome))
}

async fn query(
    State(shared): State<Shared>,
    Json(query): Json<Query>,
) -> Result<Json<Answer>, Refusal> {
    let answer = shared
        .app
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .query(query)?;
    Ok(Json(answer))
}

/// A stream of events: `changed` for every command that alters the book, and `read` for every
/// document read.
async fn events(
    State(shared): State<Shared>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(shared.changes.subscribe())
        // A listener that falls behind misses events rather than stalling the others.
        .filter_map(|message| message.ok())
        .map(|(name, json)| Ok(Event::default().event(name).data(json)));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// How prices are fetched for the book, or null where the server was started without
/// recorded responses to answer from: then the interface offers no fetching.
async fn fetch_settings(State(shared): State<Shared>) -> Json<Option<FetchSettingsView>> {
    Json(shared.fetching.as_ref().map(|fetching| fetching.view()))
}

fn fetching(shared: &Shared) -> Result<Arc<Fetching>, Refused> {
    shared.fetching.clone().ok_or_else(|| {
        Refused(grev_fetch::refused(
            "fetch.unavailable",
            "This server fetches only from recorded responses: start it with --fetch-fixtures.",
        ))
    })
}

/// Turns fetching on or off, and its choices. The day of the last fetch is kept as it is.
async fn save_fetch_settings(
    State(shared): State<Shared>,
    Json(given): Json<FetchSettings>,
) -> Result<Json<FetchSettingsView>, Refused> {
    let fetching = fetching(&shared)?;
    let settings = FetchSettings {
        last: fetching.settings().last,
        ..given
    };
    fetching.keep(&settings)?;
    Ok(Json(fetching.view()))
}

/// A key, as the interface sends it to be saved.
#[derive(serde::Deserialize)]
struct KeyGiven {
    key: String,
}

async fn save_price_key(
    State(shared): State<Shared>,
    Json(given): Json<KeyGiven>,
) -> Result<Json<FetchSettingsView>, Refused> {
    let fetching = fetching(&shared)?;
    fetching
        .keychain
        .save(&given.key)
        .map_err(|error| Refused(grev_fetch::keychain_refusal(&error)))?;
    Ok(Json(fetching.view()))
}

async fn forget_price_key(
    State(shared): State<Shared>,
) -> Result<Json<FetchSettingsView>, Refused> {
    let fetching = fetching(&shared)?;
    fetching
        .keychain
        .forget()
        .map_err(|error| Refused(grev_fetch::keychain_refusal(&error)))?;
    Ok(Json(fetching.view()))
}

/// Fetches what the book's plan names. The book is held only to plan and to store, never while
/// the answers are awaited, and the screens hear of the prices stored.
async fn fetch_prices(State(shared): State<Shared>) -> Result<Json<FetchReport>, Refused> {
    let fetching = fetching(&shared)?;
    let (app, changes) = (shared.app.clone(), shared.changes.clone());
    let report = tokio::task::spawn_blocking(move || -> Result<FetchReport, ErrorReport> {
        let settings = fetching.settings();
        let report = grev_fetch::fetch(
            &settings,
            &fetching.keychain,
            &fetching.transport,
            &std::thread::sleep,
            || {
                app.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .price_fetch_plan(&PriceFetchQuery::default())
                    .map_err(|error| error.report())
            },
            |command| {
                let outcome = app
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .dispatch(Command::AddFetchedPrices(command))
                    .map_err(|error| error.report())?;
                tell(&changes, &outcome);
                Ok(())
            },
        )?;
        // The prices are stored; failing to note the day only means asking again.
        let _ = grev_fetch::settings::note_fetched(
            &fetching.config_dir,
            &fetching.book_id,
            &report.day,
        );
        *fetching
            .last_report
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(report.clone());
        Ok(report)
    })
    .await
    .map_err(|_| {
        Refused(grev_fetch::refused(
            "fetch.stopped",
            "The fetch stopped before it finished.",
        ))
    })?
    .map_err(Refused)?;
    Ok(Json(report))
}

/// Words to search EODHD by: a name or an ISIN.
#[derive(serde::Deserialize)]
struct SearchGiven {
    words: String,
}

async fn search_symbols(
    State(shared): State<Shared>,
    Json(given): Json<SearchGiven>,
) -> Result<Json<Vec<SymbolFound>>, Refused> {
    let fetching = fetching(&shared)?;
    grev_fetch::find_symbols(&given.words, &fetching.keychain, &fetching.transport)
        .map(Json)
        .map_err(Refused)
}

/// Fetching said no, in the same form as the engine's refusals.
struct Refused(ErrorReport);

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        (StatusCode::UNPROCESSABLE_ENTITY, Json(self.0)).into_response()
    }
}

/// The engine said no. The interface gets the code and the English, as it does in the
/// desktop app.
struct Refusal(AppError);

impl From<AppError> for Refusal {
    fn from(error: AppError) -> Self {
        Refusal(error)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let report = self.0.report();
        // A fault in the book or the disk is the server's; anything else is the request's.
        let status = match self.0.code() {
            "store.database" | "store.io" | "store.corrupt" => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        (status, Json(report)).into_response()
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
