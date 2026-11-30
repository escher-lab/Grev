//! How a request reaches a service: over HTTPS, or answered from recorded responses.
//!
//! Over HTTPS, the connection is made with rustls, and the server's certificate is checked
//! against this computer's own trusted certificates. A proxy named in `HTTPS_PROXY` (or
//! `ALL_PROXY`, `HTTP_PROXY`) is used, and `NO_PROXY` honoured.
//!
//! Recorded responses stand in for the services in tests and in development, so neither ever
//! reaches them. A folder of them holds `index.json`, which lists each address answered, by its
//! path and any parts of its query that must match, with the status and the file to answer
//! with.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;

/// What a service answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reply {
    pub status: u16,
    /// How many seconds to wait before asking again, where the service said.
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// Why a service could not be reached. Never holds the address asked for, which may hold the
/// key.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum TransportError {
    #[error("no connection: {0}")]
    Connection(&'static str),
    #[error("the answer could not be read: {0}")]
    Unreadable(&'static str),
}

/// Asks a service for an address.
pub trait Transport: Send + Sync {
    /// Gets `url`. A status of any kind is an answer; only failing to reach the service is an
    /// error.
    fn get(&self, url: &str) -> Result<Reply, TransportError>;
}

/// The largest answer read: the European Central Bank's whole history is under 1 MB.
const MOST_BYTES: u64 = 32 * 1024 * 1024;

/// Requests over HTTPS.
pub struct Https {
    agent: ureq::Agent,
}

impl Https {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("Books")
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn get(&self, url: &str) -> Result<Reply, TransportError> {
        let mut response = self.agent.get(url).call().map_err(|error| {
            // In words of the kind of failure only: the error's own text may hold the address.
            TransportError::Connection(match error {
                ureq::Error::HostNotFound => "the service's name was not found",
                ureq::Error::Timeout(_) => "the service did not answer in time",
                ureq::Error::Tls(_) | ureq::Error::Rustls(_) => {
                    "a secure connection could not be made"
                }
                ureq::Error::ConnectionFailed => "the service could not be reached",
                ureq::Error::Io(_) => "the connection failed",
                _ => "the request failed",
            })
        })?;
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse().ok());
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|_| TransportError::Unreadable("it ended early or was too large"))?;
        Ok(Reply {
            status,
            retry_after,
            body,
        })
    }
}

/// One address recorded, as `index.json` lists it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Entry {
    /// The address without its query, such as `https://eodhd.com/api/eod/NWT.US`. One ending
    /// in `*` answers every address that begins with what comes before it.
    url: String,
    /// Parts of the query that must match, by name.
    #[serde(default)]
    query: BTreeMap<String, String>,
    status: u16,
    /// The file to answer with, from the folder.
    #[serde(default)]
    file: Option<String>,
    /// A file from the folder to answer with zipped, as the only file in the archive.
    #[serde(default)]
    zipped: Option<String>,
    #[serde(default)]
    retry_after: Option<u64>,
}

/// Answers from a folder of recorded responses. An address it does not hold is answered 404.
pub struct Recorded {
    root: PathBuf,
    entries: Vec<Entry>,
    /// Every address asked for, with any key replaced by `…`.
    asked: Mutex<Vec<String>>,
}

impl Recorded {
    /// The responses recorded in `root`, as its `index.json` lists them.
    pub fn open(root: &Path) -> io::Result<Self> {
        let index = fs::read_to_string(root.join("index.json"))?;
        let entries: Vec<Entry> = serde_json::from_str(&index)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Self {
            root: root.to_owned(),
            entries,
            asked: Mutex::new(Vec::new()),
        })
    }

    /// Every address asked for, in order, with any key replaced by `…`.
    pub fn asked(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn body(&self, entry: &Entry) -> Result<Vec<u8>, TransportError> {
        let unreadable = |_| TransportError::Unreadable("a recorded response could not be read");
        if let Some(file) = &entry.file {
            return fs::read(self.root.join(file)).map_err(unreadable);
        }
        if let Some(file) = &entry.zipped {
            let content = fs::read(self.root.join(file)).map_err(unreadable)?;
            let name = Path::new(file)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            return zipped(&name, &content).map_err(|_| {
                TransportError::Unreadable("a recorded response could not be zipped")
            });
        }
        Ok(Vec::new())
    }
}

/// `content` as the only file in a zip archive, named `name`.
fn zipped(name: &str, content: &[u8]) -> zip::result::ZipResult<Vec<u8>> {
    let mut archive = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    archive.start_file(name, options)?;
    archive.write_all(content)?;
    Ok(archive.finish()?.into_inner())
}

/// An address split into its path and its query's parts, by name.
fn parts(url: &str) -> (&str, BTreeMap<String, String>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let query = query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (name.to_owned(), value.to_owned())
        })
        .collect();
    (path, query)
}

/// An address with its key, if it holds one, replaced by `…`.
pub fn redacted(url: &str) -> String {
    let (path, query) = parts(url);
    if query.is_empty() {
        return path.to_owned();
    }
    let shown: Vec<String> = url
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default()
        .split('&')
        .map(|part| match part.split_once('=') {
            Some(("api_token", _)) => "api_token=…".to_owned(),
            _ => part.to_owned(),
        })
        .collect();
    format!("{path}?{}", shown.join("&"))
}

impl Transport for Recorded {
    fn get(&self, url: &str) -> Result<Reply, TransportError> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(redacted(url));
        let (path, query) = parts(url);
        let found = self.entries.iter().find(|entry| {
            let place = match entry.url.strip_suffix('*') {
                Some(start) => path.starts_with(start),
                None => path == entry.url,
            };
            place
                && entry
                    .query
                    .iter()
                    .all(|(name, value)| query.get(name) == Some(value))
        });
        match found {
            Some(entry) => Ok(Reply {
                status: entry.status,
                retry_after: entry.retry_after,
                body: self.body(entry)?,
            }),
            None => Ok(Reply {
                status: 404,
                retry_after: None,
                body: Vec::new(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_shown_never_holds_its_key() {
        assert_eq!(
            redacted("https://eodhd.com/api/eod/NWT.US?api_token=secret-123&fmt=json"),
            "https://eodhd.com/api/eod/NWT.US?api_token=…&fmt=json"
        );
        assert_eq!(
            redacted("https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml"),
            "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml"
        );
    }
}
