//! Watching a folder for new documents, such as the one a scanner saves into.
//!
//! A file is handed over once it has stopped growing, since a scanner or a download writes
//! slowly, and is left where it is. Anything the book holds, or has ever held, is passed
//! over by its hash, so a document deleted from the book does not come back from the folder.
//! The folder is a setting of the computer, not of the book: the desktop app keeps it with
//! the device's settings, and the development server takes it when it starts.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use books_store::hash_of;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::api::{AddDocuments, Command, DocumentFile, DocumentOrigin, Outcome};
use crate::app::App;
use crate::documents::LARGEST_DOCUMENT;
use crate::error::AppError;

/// How often files waiting to settle are looked at again.
const TICK: Duration = Duration::from_secs(1);

/// How often the whole folder is looked through, for anything its notices missed: a folder
/// on another computer may send none.
const RESCAN: Duration = Duration::from_secs(30);

/// The most one command of files found carries, as the interface's own batches do.
const BATCH_BYTES: usize = 30 * 1024 * 1024;

/// A file found in a watched folder, ready to be added.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FoundFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// Hands over files found, from the watching thread.
pub type Deliver = Box<dyn FnMut(Vec<FoundFile>) + Send>;

enum Message {
    Seen(PathBuf),
    Stop,
}

/// A folder being watched. Watching stops when this is dropped.
pub struct FolderWatch {
    folder: PathBuf,
    messages: Sender<Message>,
    worker: Option<JoinHandle<()>>,
    _watcher: RecommendedWatcher,
}

impl FolderWatch {
    /// Watches `folder`, handing what is found to `deliver`: first what is there already, then
    /// each new file as it settles.
    pub fn start(folder: &Path, deliver: Deliver) -> io::Result<Self> {
        Self::start_with(folder, TICK, deliver)
    }

    /// As [`FolderWatch::start`], looking again every `tick`. A file has settled when two
    /// looks in a row find it the same.
    pub fn start_with(folder: &Path, tick: Duration, deliver: Deliver) -> io::Result<Self> {
        let folder = folder.to_path_buf();
        if !folder.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not a folder", folder.display()),
            ));
        }
        let (messages, received) = mpsc::channel();
        let seen = messages.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event
                    && matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
                {
                    for path in event.paths {
                        let _ = seen.send(Message::Seen(path));
                    }
                }
            })
            .map_err(io::Error::other)?;
        watcher
            .watch(&folder, RecursiveMode::NonRecursive)
            .map_err(io::Error::other)?;

        let watched = folder.clone();
        let worker = std::thread::Builder::new()
            .name("books-watch".into())
            .spawn(move || Settling::new(watched, tick, deliver).run(&received))?;
        Ok(Self {
            folder,
            messages,
            worker: Some(worker),
            _watcher: watcher,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// How a file looked when last looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Look {
    size: u64,
    modified: Option<SystemTime>,
}

fn look(path: &Path) -> Option<Look> {
    let metadata = fs::metadata(path).ok()?;
    metadata.is_file().then(|| Look {
        size: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

/// Whether a file is one a person means to keep, rather than one still being written or one
/// a program keeps for itself.
fn worth_a_look(path: &Path) -> bool {
    let Some(name) = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
    else {
        return false;
    };
    const PARTIAL: &[&str] = &[
        ".tmp",
        ".part",
        ".partial",
        ".crdownload",
        ".download",
        ".lock",
    ];
    !(name.starts_with('.')
        || name.starts_with("~$")
        || name == "desktop.ini"
        || name == "thumbs.db"
        || PARTIAL.iter().any(|ending| name.ends_with(ending)))
}

/// The watching thread's state: files waiting to settle, and those handed over already.
struct Settling {
    folder: PathBuf,
    tick: Duration,
    deliver: Deliver,
    /// Each file waiting to settle, as last looked at.
    waiting: HashMap<PathBuf, Look>,
    /// Each file handed over, as it was then. It is handed over again only if it changes.
    handed: HashMap<PathBuf, Look>,
}

impl Settling {
    fn new(folder: PathBuf, tick: Duration, deliver: Deliver) -> Self {
        Self {
            folder,
            tick,
            deliver,
            waiting: HashMap::new(),
            handed: HashMap::new(),
        }
    }

    fn run(mut self, received: &mpsc::Receiver<Message>) {
        self.scan();
        let mut scanned = Instant::now();
        let mut looked = Instant::now();
        loop {
            match received.recv_timeout(self.tick) {
                Ok(Message::Seen(path)) => self.notice(path),
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if looked.elapsed() >= self.tick {
                self.settle();
                looked = Instant::now();
            }
            if scanned.elapsed() >= RESCAN {
                self.scan();
                scanned = Instant::now();
            }
        }
    }

    /// Looks through the whole folder, for files not yet handed over as they now are.
    fn scan(&mut self) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        let paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        for path in paths {
            self.notice(path);
        }
    }

    fn notice(&mut self, path: PathBuf) {
        if path.parent() != Some(self.folder.as_path()) || !worth_a_look(&path) {
            return;
        }
        let Some(now) = look(&path) else {
            return;
        };
        if self.handed.get(&path) == Some(&now) {
            return;
        }
        // Not settled until it is seen the same on the next look.
        self.waiting.entry(path).or_insert(Look {
            size: u64::MAX,
            modified: None,
        });
    }

    /// Hands over every file that looks as it did last time, and looks at the rest again.
    fn settle(&mut self) {
        let mut settled = Vec::new();
        let paths: Vec<PathBuf> = self.waiting.keys().cloned().collect();
        for path in paths {
            let Some(now) = look(&path) else {
                // Gone again, as a program's own scratch file goes.
                self.waiting.remove(&path);
                continue;
            };
            let before = self.waiting.insert(path.clone(), now);
            if before == Some(now) && now.size > 0 {
                self.waiting.remove(&path);
                settled.push((path, now));
            }
        }
        let mut found = Vec::new();
        for (path, now) in settled {
            self.handed.insert(path.clone(), now);
            // Too large to keep: the book would refuse it, so it is not read at all.
            if now.size > LARGEST_DOCUMENT as u64 {
                continue;
            }
            // A file still held open by the program writing it cannot be read yet: look again.
            match fs::read(&path) {
                Ok(bytes) => found.push(FoundFile {
                    file_name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    bytes,
                }),
                Err(_) => {
                    self.handed.remove(&path);
                    self.waiting.insert(path, now);
                }
            }
        }
        if !found.is_empty() {
            (self.deliver)(found);
        }
    }
}

impl App {
    /// Adds files found in a watched folder, leaving out any the book holds or has ever held.
    /// Each command adds a batch of them, so there is one outcome for each.
    pub fn add_from_folder(&mut self, files: Vec<FoundFile>) -> Result<Vec<Outcome>, AppError> {
        let known = self.store.read().hashes_ever_known()?;
        let mut fresh: Vec<FoundFile> = Vec::new();
        let mut seen = HashSet::new();
        for file in files {
            let hash = hash_of(&file.bytes);
            if !known.contains(&hash) && seen.insert(hash) {
                fresh.push(file);
            }
        }
        let mut outcomes = Vec::new();
        let mut batch: Vec<DocumentFile> = Vec::new();
        let mut bytes = 0;
        for file in fresh {
            if !batch.is_empty() && bytes + file.bytes.len() > BATCH_BYTES {
                outcomes.push(self.add_found(std::mem::take(&mut batch))?);
                bytes = 0;
            }
            bytes += file.bytes.len();
            batch.push(DocumentFile {
                file_name: file.file_name,
                content: STANDARD.encode(&file.bytes),
            });
        }
        if !batch.is_empty() {
            outcomes.push(self.add_found(batch)?);
        }
        Ok(outcomes)
    }

    fn add_found(&mut self, files: Vec<DocumentFile>) -> Result<Outcome, AppError> {
        self.dispatch(Command::AddDocuments(AddDocuments {
            files,
            origin: DocumentOrigin::Folder,
            kind: None,
            link: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(folder: &Path) -> (FolderWatch, mpsc::Receiver<Vec<FoundFile>>) {
        let (found, hear) = mpsc::channel();
        let watch = FolderWatch::start_with(
            folder,
            Duration::from_millis(100),
            Box::new(move |files| {
                let _ = found.send(files);
            }),
        )
        .unwrap();
        (watch, hear)
    }

    fn names(files: &[FoundFile]) -> Vec<&str> {
        files.iter().map(|file| file.file_name.as_str()).collect()
    }

    #[test]
    fn files_there_already_and_files_that_arrive_are_handed_over_once() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("already.pdf"), b"%PDF-1.4 already").unwrap();
        fs::write(folder.path().join("~$lock.docx"), b"a program's own").unwrap();
        fs::write(folder.path().join("half.pdf.crdownload"), b"%PDF-1.4 half").unwrap();
        let (watch, hear) = watch(folder.path());

        let first = hear.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(names(&first), ["already.pdf"]);
        assert_eq!(first[0].bytes, b"%PDF-1.4 already");

        fs::write(folder.path().join("scan.jpg"), b"\xff\xd8\xff a photo").unwrap();
        let next = hear.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(names(&next), ["scan.jpg"]);

        // Nothing is handed over twice.
        assert!(hear.recv_timeout(Duration::from_millis(600)).is_err());
        assert_eq!(watch.folder(), folder.path());
        drop(watch);
    }

    #[test]
    fn a_file_still_growing_waits_until_it_stops() {
        let folder = tempfile::tempdir().unwrap();
        let (_watch, hear) = watch(folder.path());
        let path = folder.path().join("slow scan.pdf");
        let mut written = b"%PDF-1.4".to_vec();
        for _ in 0..10 {
            written.extend_from_slice(b" more");
            fs::write(&path, &written).unwrap();
            std::thread::sleep(Duration::from_millis(25));
            assert!(hear.try_recv().is_err(), "handed over while still growing");
        }
        let found = hear.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(found[0].bytes, written);
    }

    #[test]
    fn a_folder_that_is_not_there_cannot_be_watched() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("missing");
        assert!(FolderWatch::start(&missing, Box::new(|_| {})).is_err());
    }
}
