//! `books serve`: the engine over a local HTTP port.
//!
//! The shipped desktop app talks to the engine inside its own process. This server exists
//! so that the same interface can also run in an ordinary browser: for development with
//! the browser's own tools, and for end-to-end tests in several browser engines.
//!
//! It is for development and tests only. It listens on this machine alone, and refuses
//! any request that a web page on another site could have been tricked into sending.

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use books_app::api::{Answer, Command, CurrencyChoice, Outcome, Query, Session};
use books_app::{App, AppError, FolderWatch, known_currencies};
use books_domain::ErrorCode;
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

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
    reader: Box<dyn books_docs::helper::ReadFiles>,
    watch: Option<&Path>,
) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    // Reports are made into files here, as the desktop app makes them.
    app.set_printer(std::sync::Arc::new(books_print::Printer::new()));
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
                            Err(error) => {
                                eprintln!("Could not add what the watched folder holds: {error}")
                            }
                        }
                    }),
                )?;
                println!("Watching {} for new documents.", folder.display());
                Some(watching)
            }
            None => None,
        };
        let shared = Shared {
            app,
            changes,
            watched: watch.map(|folder| folder.display().to_string()),
        };
        let router = Router::new()
            .route("/api/session", get(session))
            .route("/api/currencies", get(currencies))
            .route("/api/watch", get(watched))
            .route("/api/dispatch", post(dispatch))
            .route("/api/query", post(query))
            .route("/api/events", get(events))
            // A statement file travels inside a command, as base64, so a request may be a
            // good deal larger than the 2 MB a server accepts by default.
            .layer(DefaultBodyLimit::max(BODY_LIMIT))
            .layer(middleware::from_fn(local_requests_only))
            .with_state(shared);

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        println!(
            "Serving the book on http://127.0.0.1:{port} for development. Press Ctrl+C to stop."
        );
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
