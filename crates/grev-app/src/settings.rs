//! What this computer keeps about books, and never in a book: whose settings are whose, and how
//! large the words on the screen are.
//!
//! What belongs to one book, such as the folder watched for it, is kept under the book's key.
//! That is the book's id for the first book met here with that id. Two books can have one id: a
//! book brought back from a copy beside the one it was copied from is such a pair, and from then
//! on each goes its own way. The second gets a key of its own, so that the two do not share a
//! folder, or a second place for their copies.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use grev_store::Store;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The books met on this computer, by key.
const BOOKS_FILE: &str = "books.json";

/// How the interface looks on this computer, whichever book is open.
const INTERFACE_FILE: &str = "interface.json";

/// The sizes words can have, in per cent. The steps are those that browsers take.
pub const TEXT_SIZES: [u32; 5] = [100, 110, 125, 150, 175];

/// Held while a file of settings is read and written back, so that of two changes made at once
/// neither is lost.
static CHANGING: Mutex<()> = Mutex::new(());

/// Reads a file of settings. One that is missing or cannot be read says nothing.
pub(crate) fn read<T: DeserializeOwned + Default>(file: &Path) -> T {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Changes a file of settings, making it if there is none. One that is there and cannot be read now,
/// as another program has it to itself for a moment, is left as it is: what it says would be lost.
pub(crate) fn change<T: DeserializeOwned + Serialize + Default>(
    file: &Path,
    with: impl FnOnce(&mut T),
) -> io::Result<()> {
    let _one_at_a_time = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = match fs::read(file) {
        Ok(text) => serde_json::from_slice(&text).unwrap_or_default(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => T::default(),
        Err(error) => return Err(error),
    };
    with(&mut settings);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    write_whole(
        file,
        &serde_json::to_string_pretty(&settings).map_err(io::Error::other)?,
    )
}

/// Writes a small file so that it is either as it was or as it is to be, and never half of it.
pub(crate) fn write_whole(file: &Path, text: &str) -> io::Result<()> {
    // Another name each time, so that two threads never write into one file.
    static ATTEMPT: AtomicU32 = AtomicU32::new(1);
    let attempt = ATTEMPT.fetch_add(1, Ordering::Relaxed);
    let mut partial = file.as_os_str().to_owned();
    partial.push(format!(".{}-{attempt}.partial", std::process::id()));
    let partial = PathBuf::from(partial);
    let written = File::create(&partial)
        .and_then(|mut made| {
            made.write_all(text.as_bytes())?;
            // Not until it is on the disk itself does it take the other's place. A power cut could
            // leave an empty file there otherwise, and a second place forgotten.
            made.sync_all()
        })
        .and_then(|()| fs::rename(&partial, file));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct KnownBook {
    id: String,
    /// Where it was when it was last open, or nothing once another book is there. See [`paths`].
    paths: Vec<PathBuf>,
}

impl KnownBook {
    fn was_in(&self, dir: &[PathBuf]) -> bool {
        self.paths.iter().any(|path| dir.contains(path))
    }

    /// Whether the book has gone from where it was. One on a disk that is not there now has not:
    /// it is only out of reach.
    fn has_gone(&self) -> bool {
        self.paths.first().is_none_or(|path| {
            let disk_is_here = path.ancestors().last().is_none_or(Path::exists);
            disk_is_here && !path.join(Store::DATABASE_FILE).is_file()
        })
    }
}

/// The key that this computer's settings for the book in `dir`, whose id is `id`, are kept under.
///
/// A book that was moved or renamed is known by its id, and keeps its key.
pub fn book_key(config_dir: &Path, id: &str, dir: &Path) -> String {
    let dir = paths(dir);
    let mut key = id.to_owned();
    // Where nothing can be written down, the id has to do, as nothing else is known.
    let _ = change(
        &config_dir.join(BOOKS_FILE),
        |books: &mut BTreeMap<String, KnownBook>| {
            for other in books.values_mut() {
                if other.id != id && other.was_in(&dir) {
                    other.paths.clear();
                }
            }
            let known = |wanted: &dyn Fn(&KnownBook) -> bool| {
                books
                    .iter()
                    .find(|(_, book)| book.id == id && wanted(book))
                    .map(|(key, _)| key.clone())
            };
            key = known(&|book| book.was_in(&dir))
                .or_else(|| known(&KnownBook::has_gone))
                .unwrap_or_else(|| {
                    std::iter::once(id.to_owned())
                        .chain((2_u32..).map(|number| format!("{id} {number}")))
                        .find(|key| !books.contains_key(key))
                        .expect("there is always another number")
                });
            books.insert(
                key.clone(),
                KnownBook {
                    id: id.to_owned(),
                    paths: dir,
                },
            );
        },
    );
    key
}

/// The key of the book that was last open in `dir`, where it does not open now to say which it is.
pub fn key_of_place(config_dir: &Path, dir: &Path) -> Option<String> {
    let dir = paths(dir);
    let books: BTreeMap<String, KnownBook> = read(&config_dir.join(BOOKS_FILE));
    books
        .into_iter()
        .find(|(_, book)| book.was_in(&dir))
        .map(|(key, _)| key)
}

/// The paths a folder is known by: as it was given, and as the system itself has it, which is one
/// and the same for a folder that can be reached in several ways. A folder that has gone, or whose
/// disk has, is known by the first alone.
fn paths(dir: &Path) -> Vec<PathBuf> {
    let given = std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned());
    std::iter::once(given)
        .chain(fs::canonicalize(dir))
        .collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Interface {
    text_size: Option<u32>,
}

/// How large words are on this computer, in per cent.
pub fn text_size(config_dir: &Path) -> u32 {
    let kept: Interface = read(&config_dir.join(INTERFACE_FILE));
    nearest_size(kept.text_size.unwrap_or(TEXT_SIZES[0]))
}

/// Keeps how large words are to be, and returns the size that is kept: the nearest there is.
pub fn keep_text_size(config_dir: &Path, percent: u32) -> io::Result<u32> {
    let size = nearest_size(percent);
    change(
        &config_dir.join(INTERFACE_FILE),
        |interface: &mut Interface| interface.text_size = Some(size),
    )?;
    Ok(size)
}

fn nearest_size(percent: u32) -> u32 {
    TEXT_SIZES
        .into_iter()
        .min_by_key(|size| size.abs_diff(percent))
        .unwrap_or(TEXT_SIZES[0])
}

/// A folder name for a book, made from the book's name.
///
/// Windows forbids some characters and some whole names in a path, and a name that is
/// fine on one system should not stop the book being copied to another. Whatever the
/// book is called, this is safe everywhere.
pub fn folder_name(book_name: &str) -> String {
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

/// The names a folder for a book can have, in the order they are tried: `Household`, then
/// `Household 2`, and so on.
pub(crate) fn folder_names(book_name: &str) -> impl Iterator<Item = String> {
    let name = folder_name(book_name);
    std::iter::once(name.clone()).chain((2_u32..).map(move |number| format!("{name} {number}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that looks like a book to the settings, which only ask whether one is there.
    fn book_in(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(Store::DATABASE_FILE), "").unwrap();
    }

    #[test]
    fn a_book_keeps_its_key_where_it_is_and_where_it_is_moved_to() {
        let (settings, books) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let first = books.path().join("Household");
        book_in(&first);
        assert_eq!(key_of_place(settings.path(), &first), None);
        assert_eq!(book_key(settings.path(), "id-a", &first), "id-a");
        assert_eq!(book_key(settings.path(), "id-a", &first), "id-a");
        assert_eq!(key_of_place(settings.path(), &first), Some("id-a".into()));
        let roundabout = books.path().join("Household").join("..").join("Household");
        assert_eq!(book_key(settings.path(), "id-a", &roundabout), "id-a");

        // Renamed, it is the same book. Until it is met again, it is known by where it was.
        let renamed = books.path().join("Our household");
        fs::rename(&first, &renamed).unwrap();
        assert_eq!(key_of_place(settings.path(), &first), Some("id-a".into()));
        assert_eq!(book_key(settings.path(), "id-a", &renamed), "id-a");
        assert_eq!(key_of_place(settings.path(), &first), None);

        // Another book is another key, also in the folder the first one had.
        book_in(&first);
        assert_eq!(book_key(settings.path(), "id-b", &first), "id-b");
        assert_eq!(book_key(settings.path(), "id-a", &renamed), "id-a");
    }

    #[test]
    fn a_second_book_with_the_same_id_has_a_key_of_its_own() {
        let (settings, books) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let [first, second, third] =
            ["Household", "Household 2", "Household 3"].map(|name| books.path().join(name));
        for dir in [&first, &second, &third] {
            book_in(dir);
        }
        assert_eq!(book_key(settings.path(), "id-a", &first), "id-a");
        assert_eq!(book_key(settings.path(), "id-a", &second), "id-a 2");
        assert_eq!(book_key(settings.path(), "id-a", &first), "id-a");
        assert_eq!(book_key(settings.path(), "id-a", &second), "id-a 2");
        // Once the first has gone, the next one met is taken to be it, moved.
        fs::remove_dir_all(&first).unwrap();
        assert_eq!(book_key(settings.path(), "id-a", &third), "id-a");
        assert_eq!(book_key(settings.path(), "id-a", &second), "id-a 2");
    }

    #[cfg(windows)]
    #[test]
    fn a_book_on_a_disk_that_is_not_there_is_out_of_reach_and_has_not_gone() {
        let away = ('D'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .find(|disk| !disk.exists())
            .unwrap();
        let known = |paths| KnownBook {
            id: "id-a".into(),
            paths,
        };
        assert!(!known(vec![away.join("Household")]).has_gone());
        let folder = tempfile::tempdir().unwrap();
        assert!(known(vec![folder.path().join("Household")]).has_gone());
        assert!(known(Vec::new()).has_gone());
    }

    #[test]
    fn text_is_one_of_the_sizes_there_are_and_is_remembered() {
        let settings = tempfile::tempdir().unwrap();
        assert_eq!(text_size(settings.path()), 100);
        for (asked, kept) in [(150, 150), (400, 175), (0, 100), (120, 125)] {
            assert_eq!(keep_text_size(settings.path(), asked).unwrap(), kept);
            assert_eq!(text_size(settings.path()), kept);
        }
        fs::write(settings.path().join(INTERFACE_FILE), "not settings").unwrap();
        assert_eq!(text_size(settings.path()), 100);
        assert_eq!(keep_text_size(settings.path(), 110).unwrap(), 110);
    }

    #[cfg(windows)]
    #[test]
    fn settings_that_cannot_be_read_for_a_moment_are_not_written_over() {
        use std::os::windows::fs::OpenOptionsExt;

        let settings = tempfile::tempdir().unwrap();
        let file = settings.path().join("kept.json");
        let add = |word: &str| change(&file, |words: &mut Vec<String>| words.push(word.into()));
        add("first").unwrap();
        // Another program has it to itself, and lets go of it before it would be written.
        let mut held = File::options().read(true).share_mode(0).open(&file).ok();
        assert!(held.is_some());
        let changed = change(&file, |words: &mut Vec<String>| {
            held = None;
            words.push("second".into());
        });
        assert!(changed.is_err());
        drop(held);
        add("third").unwrap();
        assert_eq!(read::<Vec<String>>(&file), ["first", "third"]);
    }

    #[test]
    fn a_book_name_becomes_a_folder_name_that_is_safe_everywhere() {
        assert_eq!(folder_name("Household"), "Household");
        assert_eq!(folder_name("  Smith & Sons  "), "Smith & Sons");
        assert_eq!(folder_name("Books: 2026/27"), "Books 2026 27");
        assert_eq!(folder_name("What?*"), "What");
        assert_eq!(folder_name("Trailing dots..."), "Trailing dots");
        assert_eq!(folder_name("Tab\there"), "Tab here");
        for name in ["", "   ", "...", "///", "con", "NUL", "nul.txt", "Com1"] {
            assert_eq!(folder_name(name), "Book", "{name:?}");
        }
        // Names that only look reserved are left alone.
        assert_eq!(folder_name("Console"), "Console");
        let tried: Vec<_> = folder_names("Books: 2026/27").take(3).collect();
        assert_eq!(
            tried,
            ["Books 2026 27", "Books 2026 27 2", "Books 2026 27 3"]
        );
    }
}
