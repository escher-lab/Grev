//! Bringing a book back from a copy: finding the copies in a folder that somebody chose, and
//! making a book from one of them. For a computer that is lost, a disk that failed, or a book
//! that was deleted.

use std::fs;
use std::path::{Path, PathBuf};

use grev_store::{COPIES_DIR, Copies, CopyName, Originals, Store, StoreError, book_from_copy};

use crate::api::{FoundBackups, FoundBook, MissingDocument};
use crate::backups::copy_view;
use crate::error::AppError;
use crate::place::refuse_unsafe;
use crate::settings::folder_names;

/// Where a book's documents are, inside its own folder and inside one in a second place.
const DOCUMENTS_DIR: &str = "documents";

/// How many folders deep copies are looked for in the one that was chosen, and in how many.
const DEEPEST: usize = 2;
const MOST_FOLDERS: usize = 1_000;

/// A folder with copies of a book, and where the documents they name are to be found.
struct Source {
    copies: Copies,
    originals: Originals,
}

impl Source {
    /// `folder` is laid out as a book's own folder is, or is the folder of copies inside one.
    fn at(folder: &Path) -> Self {
        let inside = folder.join(COPIES_DIR);
        if inside.is_dir() {
            return Self {
                copies: Copies::in_folder(&inside),
                originals: Originals::in_book(folder),
            };
        }
        // Copies that lie loose in a folder have their documents in it, or beside it.
        let beside = folder
            .parent()
            .filter(|_| !folder.join(DOCUMENTS_DIR).is_dir());
        Self {
            copies: Copies::in_folder(folder),
            originals: Originals::in_book(beside.unwrap_or(folder)),
        }
    }

    /// The book whose copies these are, if there are any that can be read.
    fn found(&self, folder: &Path) -> Result<Option<FoundBook>, AppError> {
        let copies = self.copies.look()?;
        let Some(name) = copies
            .iter()
            .find_map(|copy| copy.facts.as_ref().map(|facts| facts.name.clone()))
        else {
            return Ok(None);
        };
        Ok(Some(FoundBook {
            folder: folder.display().to_string(),
            name,
            documents: count(self.originals.list()?.len()),
            copies: copies.iter().map(|copy| copy_view(copy, None)).collect(),
        }))
    }
}

/// The books whose copies are in `folder`. It may be a second place, with a folder for each book;
/// one of those folders, or a book's own; the folder of copies inside one; or what is around a
/// second place, such as the disk it is on.
pub fn find_backups(folder: &Path) -> Result<FoundBackups, AppError> {
    let mut books: Vec<FoundBook> = Source::at(folder).found(folder)?.into_iter().collect();
    let mut around = vec![folder.to_owned()];
    for _ in 0..DEEPEST {
        if !books.is_empty() {
            break;
        }
        let mut inside = Vec::new();
        for dir in around {
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(source) if dir == folder => {
                    return Err(StoreError::Io { path: dir, source }.into());
                }
                // One that cannot be looked into is no reason to hide the others.
                Err(_) => continue,
            };
            let folders = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir());
            for dir in folders {
                if dir.join(COPIES_DIR).is_dir()
                    && let Ok(Some(found)) = Source::at(&dir).found(&dir)
                {
                    books.push(found);
                } else if inside.len() < MOST_FOLDERS {
                    inside.push(dir);
                }
            }
        }
        around = inside;
    }
    books.sort_by(|a, b| {
        let latest = |book: &FoundBook| book.copies.first().map(|copy| copy.made_at.clone());
        a.name
            .cmp(&b.name)
            .then_with(|| latest(b).cmp(&latest(a)))
            .then_with(|| a.folder.cmp(&b.folder))
    });
    Ok(FoundBackups {
        folder: folder.display().to_string(),
        books,
    })
}

/// A book made from a copy.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BroughtBackBook {
    pub dir: PathBuf,
    /// How many documents came with it, and those whose files could not be found.
    pub documents: u32,
    pub missing: Vec<MissingDocument>,
}

/// Where a book brought back from the copy called `name` in `folder` is to go, inside `parent`: a
/// new folder named after the book. Refused where no book can be kept.
pub fn place_to_bring_back_to(
    folder: &Path,
    name: &str,
    parent: &Path,
) -> Result<PathBuf, AppError> {
    refuse_unsafe(parent)?;
    let copies = Source::at(folder).copies;
    let copy = find(&copies, name)?;
    let book_name = copies
        .look()?
        .into_iter()
        .find(|found| found.name == copy)
        .and_then(|found| found.facts)
        .map(|facts| facts.name)
        .unwrap_or_default();
    Ok(folder_names(&book_name)
        .map(|name| parent.join(name))
        .find(|dir| !dir.exists() || is_unfinished(dir))
        .expect("there is always another number"))
}

/// Makes a book in `dir`, which has none yet, from the copy called `name` in `folder`. `went`
/// hears how many documents are done, and of how many.
pub fn bring_back(
    folder: &Path,
    name: &str,
    dir: &Path,
    went: &mut dyn FnMut(u32, u32),
) -> Result<BroughtBackBook, AppError> {
    let source = Source::at(folder);
    let copy = find(&source.copies, name)?;
    let brought = book_from_copy(
        &source.copies.path(copy),
        &source.originals,
        dir,
        &mut |done, all| went(count(done), count(all)),
    )?;
    Ok(BroughtBackBook {
        dir: dir.to_owned(),
        documents: count(brought.documents),
        missing: brought
            .missing
            .into_iter()
            .map(|document| MissingDocument {
                title: document.title,
                file_name: document.file_name,
            })
            .collect(),
    })
}

/// The copy that a name given by the interface or on the command line means.
pub fn find(copies: &Copies, name: &str) -> Result<CopyName, AppError> {
    CopyName::parse(name.trim().trim_end_matches(".db"))
        .filter(|name| copies.path(*name).is_file())
        .ok_or_else(|| AppError::BackupNotFound {
            name: name.to_owned(),
        })
}

/// Whether a folder holds nothing but what a bringing back that was stopped has left: then it is
/// gone on with there.
fn is_unfinished(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().all(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name == DOCUMENTS_DIR || name.starts_with(&format!("{}.", Store::DATABASE_FILE))
        })
    })
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
