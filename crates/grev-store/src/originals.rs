//! The originals of a book's documents: files in its `documents` folder, each named by the
//! BLAKE3 hash of its content.
//!
//! An original is written once and never changed. The same content always lands on the same
//! file, so a second copy is caught by its name alone. Nothing here records anything in the
//! book: the document rows that refer to the files do that. They are written after the file
//! is safely in place, so a row never points at a file that is not there yet.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use jiff::Timestamp;

use crate::copies::copy_file;
use crate::error::StoreError;
use crate::unfinished::{clear_unfinished, unfinished};

/// The folder inside a book that holds the originals.
pub const DOCUMENTS_DIR: &str = "documents";

/// The extension an original is kept under, by what its content was found to be. Entries are
/// only ever added: a file already kept must be found again under the name it was given.
pub fn extension_for(media_type: &str) -> &'static str {
    match media_type {
        "application/pdf" => "pdf",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/tiff" => "tif",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/heic" => "heic",
        "application/xml" => "xml",
        "application/x-ofx" => "ofx",
        "application/x-qif" => "qif",
        "text/csv" => "csv",
        "text/x-mt940" => "sta",
        "text/plain" => "txt",
        _ => "bin",
    }
}

/// The BLAKE3 hash of some content, as 64 lower-case hex digits: the name its original is
/// kept under.
pub fn hash_of(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Whether text is a hash as [`hash_of`] writes it. A hash read from the book is data, and
/// data does not get to choose a path: anything else, such as `..`, is refused.
fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether a path within a book's folder is an original's, which is named by its hash.
pub(crate) fn is_original(path: &Path) -> bool {
    path.starts_with(DOCUMENTS_DIR)
        && path
            .file_name()
            .and_then(|name| name.to_str()?.split_once('.'))
            .is_some_and(|(hash, _extension)| is_hash(hash))
}

/// What is where an original should be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    Present,
    Missing,
    /// A file is there, but not of the size the record gives.
    OtherSize(u64),
}

/// What became of an original that was to be copied out of the book.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// It is what it was when it was added.
    Whole,
    /// It is no longer what its hash says, and was copied as it is.
    Damaged,
    /// It is not there, or cannot be read.
    Missing,
}

/// An original as found in the documents folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OriginalFile {
    pub hash: String,
    /// In bytes.
    pub size: u64,
}

/// Where a book's originals are kept. A copy refers to the same originals, so that documents
/// can be read on a thread of their own.
#[derive(Clone)]
pub enum Originals {
    /// A book on disk: its documents folder, made when the first original arrives.
    Folder(PathBuf),
    /// A book held in memory, for tests and trying things out: its originals are too.
    Memory(Arc<Mutex<HashMap<String, Vec<u8>>>>),
}

impl Originals {
    /// Those kept in a book's folder, or in any other that is laid out as one.
    pub fn in_book(dir: &Path) -> Self {
        Originals::Folder(dir.join(DOCUMENTS_DIR))
    }

    pub(crate) fn in_memory() -> Self {
        Originals::Memory(Arc::new(Mutex::new(HashMap::new())))
    }

    /// Where the original with this hash is kept, for a book on disk.
    pub fn path(&self, hash: &str, media_type: &str) -> Result<Option<PathBuf>, StoreError> {
        if !is_hash(hash) {
            return Err(StoreError::corrupt(format!(
                "`{hash}` is not the hash of an original"
            )));
        }
        Ok(match self {
            Originals::Folder(dir) => Some(
                dir.join(&hash[..2])
                    .join(format!("{hash}.{}", extension_for(media_type))),
            ),
            Originals::Memory(_) => None,
        })
    }

    /// Keeps an original. Content already kept is left as it is.
    pub fn keep(&self, hash: &str, media_type: &str, bytes: &[u8]) -> Result<(), StoreError> {
        if hash_of(bytes) != hash {
            return Err(StoreError::corrupt(format!(
                "the content given does not have the hash {hash}"
            )));
        }
        match (self, self.path(hash, media_type)?) {
            (Originals::Folder(_), Some(path)) => keep_at(&path, hash, bytes),
            (Originals::Memory(held), _) => {
                held.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .entry(hash.to_owned())
                    .or_insert_with(|| bytes.to_vec());
                Ok(())
            }
            (Originals::Folder(_), None) => unreachable!("a folder always gives a path"),
        }
    }

    /// Puts an original back where it has gone missing, or is no longer what its hash says. True if
    /// it had to be.
    pub fn put_back(&self, hash: &str, media_type: &str, bytes: &[u8]) -> Result<bool, StoreError> {
        if self.rehash(hash, media_type)? == Some(true) {
            return Ok(false);
        }
        // What is there in its place, if anything, is not the original.
        self.remove(hash)?;
        self.keep(hash, media_type, bytes)?;
        Ok(true)
    }

    /// Keeps here an original that another folder keeps, under the same name. False if it is
    /// not there, or is no longer what its hash says: then nothing is kept, so that damage does
    /// not travel.
    pub fn bring(&self, from: &Originals, hash: &str) -> Result<bool, StoreError> {
        let (Originals::Folder(dir), Some(path)) = (self, from.find(hash)?) else {
            return Ok(false);
        };
        let bytes = fs::read(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        let Some(name) = path.file_name().filter(|_| hash_of(&bytes) == hash) else {
            return Ok(false);
        };
        keep_at(&dir.join(&hash[..2]).join(name), hash, &bytes)?;
        Ok(true)
    }

    /// The file an original is kept in, under whatever extension it has. None for a book held
    /// in memory.
    fn find(&self, hash: &str) -> Result<Option<PathBuf>, StoreError> {
        if !is_hash(hash) {
            return Err(StoreError::corrupt(format!(
                "`{hash}` is not the hash of an original"
            )));
        }
        let Originals::Folder(dir) = self else {
            return Ok(None);
        };
        let folder = dir.join(&hash[..2]);
        let io_error = |source: io::Error| StoreError::Io {
            path: folder.clone(),
            source,
        };
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        for entry in entries {
            let entry = entry.map_err(io_error)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.split_once('.').map(|(stem, _)| stem) == Some(hash) && entry.path().is_file() {
                return Ok(Some(entry.path()));
            }
        }
        Ok(None)
    }

    /// An original's content.
    pub fn read(&self, hash: &str, media_type: &str) -> Result<Vec<u8>, StoreError> {
        match (self, self.path(hash, media_type)?) {
            (Originals::Folder(_), Some(path)) => {
                fs::read(&path).map_err(|source| StoreError::Io {
                    path: path.clone(),
                    source,
                })
            }
            (Originals::Memory(held), _) => held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(hash)
                .cloned()
                .ok_or_else(|| StoreError::NotFound {
                    what: "original",
                    id: hash.to_owned(),
                }),
            (Originals::Folder(_), None) => unreachable!("a folder always gives a path"),
        }
    }

    /// Copies an original to `to`, a new file, for somebody to have outside the book. The copy can
    /// be written to like any other file. Whatever is at `to` already stays, and is an error.
    pub fn take_out(&self, hash: &str, media_type: &str, to: &Path) -> Result<Taken, StoreError> {
        if fs::symlink_metadata(to).is_ok() {
            return Err(StoreError::Io {
                path: to.to_owned(),
                source: io::ErrorKind::AlreadyExists.into(),
            });
        }
        let from = match (self, self.path(hash, media_type)?) {
            (Originals::Folder(_), Some(from)) => from,
            _ => {
                let bytes = self.read(hash, media_type)?;
                return fs::write(to, bytes)
                    .map(|()| Taken::Whole)
                    .map_err(|source| StoreError::Io {
                        path: to.to_owned(),
                        source,
                    });
            }
        };
        if !from.is_file() {
            return Ok(Taken::Missing);
        }
        match copy_file(&from, to) {
            Ok(found) if found.to_hex().as_str() == hash => Ok(Taken::Whole),
            Ok(_) => Ok(Taken::Damaged),
            Err(StoreError::Io { path, .. }) if path == from => {
                let _ = fs::remove_file(to);
                Ok(Taken::Missing)
            }
            Err(error) => Err(error),
        }
    }

    /// Whether an original is there, at the size its record gives.
    pub fn check(&self, hash: &str, media_type: &str, size: u64) -> Result<Found, StoreError> {
        let found = match (self, self.path(hash, media_type)?) {
            (Originals::Folder(_), Some(path)) => match fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => Some(metadata.len()),
                Ok(_) => None,
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(source) => return Err(StoreError::Io { path, source }),
            },
            (Originals::Memory(held), _) => held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(hash)
                .map(|bytes| bytes.len() as u64),
            (Originals::Folder(_), None) => None,
        };
        Ok(match found {
            None => Found::Missing,
            Some(length) if length == size => Found::Present,
            Some(length) => Found::OtherSize(length),
        })
    }

    /// Every original kept, as found: by hash, with its size, in hash order. Anything else in
    /// the folder, such as a file half-written when the power went, is left out.
    pub fn list(&self) -> Result<Vec<OriginalFile>, StoreError> {
        let mut found = Vec::new();
        match self {
            Originals::Folder(dir) => {
                let io_error = |source: io::Error, at: &Path| StoreError::Io {
                    path: at.to_owned(),
                    source,
                };
                let shards = match fs::read_dir(dir) {
                    Ok(shards) => shards,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(found),
                    Err(error) => return Err(io_error(error, dir)),
                };
                for shard in shards {
                    let shard = shard.map_err(|error| io_error(error, dir))?;
                    let shard_name = shard.file_name().to_string_lossy().into_owned();
                    if shard_name.len() != 2 || !shard.path().is_dir() {
                        continue;
                    }
                    let folder = shard.path();
                    for entry in fs::read_dir(&folder).map_err(|error| io_error(error, &folder))? {
                        let entry = entry.map_err(|error| io_error(error, &folder))?;
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let Some((hash, _extension)) = name.split_once('.') else {
                            continue;
                        };
                        if !is_hash(hash) || !hash.starts_with(&shard_name) {
                            continue;
                        }
                        let metadata = entry
                            .metadata()
                            .map_err(|error| io_error(error, &entry.path()))?;
                        if metadata.is_file() {
                            found.push(OriginalFile {
                                hash: hash.to_owned(),
                                size: metadata.len(),
                            });
                        }
                    }
                }
            }
            Originals::Memory(held) => {
                for (hash, bytes) in held.lock().unwrap_or_else(PoisonError::into_inner).iter() {
                    found.push(OriginalFile {
                        hash: hash.clone(),
                        size: bytes.len() as u64,
                    });
                }
            }
        }
        found.sort_by(|a, b| a.hash.cmp(&b.hash));
        found.dedup_by(|a, b| a.hash == b.hash);
        Ok(found)
    }

    /// Takes away what is left of originals that were being kept when a program was stopped.
    /// Anything written to within a day of `now` may still be somebody's work, and stays.
    pub fn clear_unfinished(&self, now: Timestamp) {
        let Originals::Folder(dir) = self else {
            return;
        };
        for folder in fs::read_dir(dir).into_iter().flatten().flatten() {
            clear_unfinished(&folder.path(), now, is_hash);
        }
    }

    /// Removes an original for good, under whatever extension it was kept. Returns how many
    /// bytes that gave back: none if it was not there.
    pub fn remove(&self, hash: &str) -> Result<u64, StoreError> {
        if !is_hash(hash) {
            return Err(StoreError::corrupt(format!(
                "`{hash}` is not the hash of an original"
            )));
        }
        let folder = match self {
            Originals::Folder(dir) => dir.join(&hash[..2]),
            Originals::Memory(held) => {
                return Ok(held
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(hash)
                    .map_or(0, |bytes| bytes.len() as u64));
            }
        };
        let io_error = |source: io::Error, at: &Path| StoreError::Io {
            path: at.to_owned(),
            source,
        };
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(io_error(error, &folder)),
        };
        let mut freed = 0;
        for entry in entries {
            let entry = entry.map_err(|error| io_error(error, &folder))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.split_once('.').map(|(stem, _)| stem) != Some(hash) {
                continue;
            }
            let path = entry.path();
            let metadata = fs::metadata(&path).map_err(|error| io_error(error, &path))?;
            // An original is kept read-only, so that nothing changes it by accident.
            let mut permissions = metadata.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(&path, permissions).map_err(|error| io_error(error, &path))?;
            fs::remove_file(&path).map_err(|error| io_error(error, &path))?;
            freed += metadata.len();
        }
        // The folder goes too once it holds nothing; another original may still be in it.
        let _ = fs::remove_dir(&folder);
        if let Some(parent) = folder.parent() {
            sync_folder(parent);
        }
        Ok(freed)
    }

    /// Whether an original's content still has its hash. `None` if it is not there at all.
    pub fn rehash(&self, hash: &str, media_type: &str) -> Result<Option<bool>, StoreError> {
        match self.read(hash, media_type) {
            Ok(bytes) => Ok(Some(hash_of(&bytes) == hash)),
            Err(StoreError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Ok(None)
            }
            Err(StoreError::NotFound { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Writes an original at `path`, whose content is known to have the hash given.
///
/// The file is written under a temporary name, flushed to the disk, then renamed into place and
/// marked read-only, so a power cut leaves either the whole file or none.
fn keep_at(path: &Path, hash: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let io_error = |source: io::Error, at: &Path| StoreError::Io {
        path: at.to_owned(),
        source,
    };
    if let Ok(found) = fs::metadata(path) {
        if found.len() == bytes.len() as u64 {
            return Ok(());
        }
        // Something else is in its place. The content given is the original, so it takes the
        // place back.
        let mut permissions = found.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions).map_err(|error| io_error(error, path))?;
    }

    let Some(folder) = path.parent() else {
        return Err(StoreError::corrupt(format!(
            "{} has no folder",
            path.display()
        )));
    };
    fs::create_dir_all(folder).map_err(|error| io_error(error, folder))?;
    let partial = folder.join(unfinished(hash));
    let written = (|| {
        let mut file = File::create(&partial)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&partial, path)
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&partial);
        // Another attempt at the same original may have been quicker.
        if fs::metadata(path).is_ok_and(|found| found.len() == bytes.len() as u64) {
            return Ok(());
        }
        return Err(io_error(error, path));
    }
    sync_folder(folder);

    let mut permissions = fs::metadata(path)
        .map_err(|error| io_error(error, path))?
        .permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions).map_err(|error| io_error(error, path))?;
    Ok(())
}

/// Makes a rename in `folder` survive a power cut. Windows has no such step; elsewhere a
/// failure here only leaves the rename as safe as the file system makes it by itself.
pub(crate) fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    if let Ok(handle) = File::open(folder) {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = folder;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_original_is_kept_once_under_its_hash_and_read_only() {
        let book = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(book.path());
        let content = b"%PDF-1.4 a receipt";
        let hash = hash_of(content);

        originals.keep(&hash, "application/pdf", content).unwrap();
        originals.keep(&hash, "application/pdf", content).unwrap();

        let path = originals.path(&hash, "application/pdf").unwrap().unwrap();
        assert_eq!(
            path,
            book.path()
                .join("documents")
                .join(&hash[..2])
                .join(format!("{hash}.pdf"))
        );
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        assert_eq!(originals.read(&hash, "application/pdf").unwrap(), content);
        assert_eq!(
            originals
                .check(&hash, "application/pdf", content.len() as u64)
                .unwrap(),
            Found::Present
        );
        assert_eq!(
            originals.rehash(&hash, "application/pdf").unwrap(),
            Some(true)
        );
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "no partial file is left behind");

        // A book folder holding read-only originals can still be removed whole.
        fs::remove_dir_all(book.path().join("documents")).unwrap();
    }

    #[test]
    fn content_that_does_not_have_the_hash_given_is_refused() {
        let book = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(book.path());
        let wrong = hash_of(b"something else");
        assert!(originals.keep(&wrong, "image/png", b"a photo").is_err());
        assert!(!book.path().join("documents").exists());
    }

    #[test]
    fn a_hash_that_is_not_one_cannot_name_a_path() {
        let originals = Originals::in_book(Path::new("book"));
        for text in ["../../secret", &"A".repeat(64), &"0".repeat(63), ""] {
            assert!(originals.path(text, "application/pdf").is_err(), "{text}");
        }
    }

    #[test]
    fn a_missing_or_altered_original_is_noticed() {
        let book = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(book.path());
        let content = b"GIF89a an image";
        let hash = hash_of(content);
        assert_eq!(
            originals.check(&hash, "image/gif", 15).unwrap(),
            Found::Missing
        );
        assert_eq!(originals.rehash(&hash, "image/gif").unwrap(), None);

        originals.keep(&hash, "image/gif", content).unwrap();
        let path = originals.path(&hash, "image/gif").unwrap().unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
        fs::write(&path, b"GIF89a an altered image").unwrap();

        assert_eq!(
            originals.check(&hash, "image/gif", 15).unwrap(),
            Found::OtherSize(23)
        );
        assert_eq!(originals.rehash(&hash, "image/gif").unwrap(), Some(false));

        // Keeping the original again puts it back.
        originals.keep(&hash, "image/gif", content).unwrap();
        assert_eq!(originals.rehash(&hash, "image/gif").unwrap(), Some(true));
    }

    #[test]
    fn a_copy_for_outside_the_book_is_a_file_like_any_other_and_replaces_none() {
        let dir = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(&dir.path().join("book"));
        let content = b"%PDF-1.4 a receipt".as_slice();
        let hash = hash_of(content);
        let to = dir.path().join("receipt.pdf");
        let take_out = || originals.take_out(&hash, "application/pdf", &to);
        assert_eq!(take_out().unwrap(), Taken::Missing);
        assert!(!to.exists());

        originals.keep(&hash, "application/pdf", content).unwrap();
        assert_eq!(take_out().unwrap(), Taken::Whole);
        assert_eq!(fs::read(&to).unwrap(), content);

        // It can be written to, unlike the original, and what is there is never written over.
        fs::write(&to, "somebody's own").unwrap();
        let error = take_out().unwrap_err();
        assert!(
            matches!(&error, StoreError::Io { path, source }
                if *path == to && source.kind() == io::ErrorKind::AlreadyExists),
            "{error}"
        );
        assert_eq!(fs::read(&to).unwrap(), b"somebody's own");

        // One that is no longer what it was is still copied, as it is.
        fs::remove_file(&to).unwrap();
        let kept = originals.path(&hash, "application/pdf").unwrap().unwrap();
        fs::remove_file(&kept).unwrap();
        fs::write(&kept, "half of it").unwrap();
        assert_eq!(take_out().unwrap(), Taken::Damaged);
        assert_eq!(fs::read(&to).unwrap(), b"half of it");
    }

    #[test]
    fn originals_are_listed_by_hash_and_removed_for_good() {
        let book = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(book.path());
        assert_eq!(originals.list().unwrap(), []);
        let receipt = b"%PDF-1.4 a receipt".as_slice();
        let photo = b"GIF89a a photo".as_slice();
        originals
            .keep(&hash_of(receipt), "application/pdf", receipt)
            .unwrap();
        originals.keep(&hash_of(photo), "image/gif", photo).unwrap();
        // Something that is not an original is left alone.
        let stray = book
            .path()
            .join("documents")
            .join(&hash_of(photo)[..2])
            .join("notes.txt");
        fs::write(&stray, "kept by hand").unwrap();

        let mut expected = vec![
            OriginalFile {
                hash: hash_of(receipt),
                size: receipt.len() as u64,
            },
            OriginalFile {
                hash: hash_of(photo),
                size: photo.len() as u64,
            },
        ];
        expected.sort_by(|a, b| a.hash.cmp(&b.hash));
        assert_eq!(originals.list().unwrap(), expected);

        assert_eq!(
            originals.remove(&hash_of(photo)).unwrap(),
            photo.len() as u64
        );
        assert_eq!(originals.remove(&hash_of(photo)).unwrap(), 0);
        assert!(stray.exists());
        assert_eq!(
            originals.list().unwrap(),
            [OriginalFile {
                hash: hash_of(receipt),
                size: receipt.len() as u64,
            }]
        );
        assert!(originals.remove("../escape").is_err());
    }

    #[test]
    fn an_original_is_put_back_where_it_is_missing_or_altered_and_nowhere_else() {
        let dir = tempfile::tempdir().unwrap();
        let originals = Originals::in_book(dir.path());
        let content = b"%PDF-1.4 a receipt".as_slice();
        let hash = hash_of(content);
        let put_back = || {
            originals
                .put_back(&hash, "application/pdf", content)
                .unwrap()
        };
        assert!(put_back(), "it was never there");
        assert!(!put_back(), "it is there now");

        // Altered, and still of the same size.
        let path = originals.path(&hash, "application/pdf").unwrap().unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
        fs::write(&path, b"%PDF-1.4 a rEceipt").unwrap();
        assert!(put_back());
        assert_eq!(originals.read(&hash, "application/pdf").unwrap(), content);
        assert!(!put_back());
    }

    #[test]
    fn an_original_is_brought_from_another_folder_only_while_it_is_what_its_hash_says() {
        let (book, place) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (kept, copied) = (
            Originals::in_book(book.path()),
            Originals::in_book(place.path()),
        );
        let content = b"%PDF-1.4 a receipt".as_slice();
        let hash = hash_of(content);
        assert!(!copied.bring(&kept, &hash).unwrap(), "there is none yet");

        kept.keep(&hash, "application/pdf", content).unwrap();
        assert!(copied.bring(&kept, &hash).unwrap());
        assert_eq!(copied.read(&hash, "application/pdf").unwrap(), content);
        assert_eq!(copied.list().unwrap(), kept.list().unwrap());

        // Altered where it is kept, it is not passed on.
        copied.remove(&hash).unwrap();
        let path = kept.path(&hash, "application/pdf").unwrap().unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
        fs::write(&path, b"%PDF-1.4 altered").unwrap();
        assert!(!copied.bring(&kept, &hash).unwrap());
        assert_eq!(copied.list().unwrap(), []);
        assert!(copied.bring(&kept, "../escape").is_err());
    }

    #[test]
    fn a_book_in_memory_keeps_its_originals_in_memory() {
        let originals = Originals::in_memory();
        let hash = hash_of(b"<Invoice/>");
        originals
            .keep(&hash, "application/xml", b"<Invoice/>")
            .unwrap();
        assert_eq!(
            originals.read(&hash, "application/xml").unwrap(),
            b"<Invoice/>"
        );
        assert_eq!(
            originals.check(&hash, "application/xml", 10).unwrap(),
            Found::Present
        );
    }
}
