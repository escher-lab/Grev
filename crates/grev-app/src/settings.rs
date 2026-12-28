//! What this computer keeps about books, and never in a book: whose settings are whose, which books
//! were opened here lately, and how large the words on the screen are.
//!
//! What belongs to one book, such as the folder watched for it, is kept under the book's key.
//! That is the book's id for the first book met here with that id. Two books can have one id: a
//! book brought back from a copy beside the one it was copied from is such a pair, and from then
//! on each goes its own way. The second gets a key of its own, so that the two do not share a
//! folder, or a second place for their copies.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use grev_store::{Store, moved_from};
use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::api::RecentBookView;
use crate::place::{ask, known_by};

/// The books met on this computer, by key.
const BOOKS_FILE: &str = "books.json";

/// How the interface looks on this computer, whichever book is open.
const INTERFACE_FILE: &str = "interface.json";

/// The sizes words can have, in per cent. The steps are those that browsers take.
pub const TEXT_SIZES: [u32; 5] = [100, 110, 125, 150, 175];

/// How many books opened lately are shown, and among how many of them the disks are searched.
const RECENT: usize = 5;
const MOST_LOOKED_FOR: usize = 20;

/// How long the disks have to say whether a book is there. One on a network may never answer.
const PATIENCE: Duration = Duration::from_secs(2);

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

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KnownBook {
    id: String,
    /// Where it was when it was last open, by every path that folder is known by. Nothing once
    /// another book is there.
    paths: Vec<PathBuf>,
    /// What it was called when somebody last opened it, and when that was. A book that only the
    /// command line has met has neither.
    #[serde(default)]
    name: String,
    #[serde(default)]
    opened_at: Option<Timestamp>,
    /// Whether it is to stay where it is, although that is no good place for a book.
    #[serde(default)]
    stays: bool,
}

type KnownBooks = BTreeMap<String, KnownBook>;

/// What there is to find where a book was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trace {
    Here,
    Gone,
    /// The disk it was on is not there now, or does not answer. The book is only out of reach.
    Away,
}

fn look_for_book(dir: &Path) -> Trace {
    let disk_is_here = || dir.ancestors().last().is_none_or(Path::exists);
    if dir.join(Store::DATABASE_FILE).is_file() {
        Trace::Here
    } else if disk_is_here() {
        Trace::Gone
    } else {
        Trace::Away
    }
}

impl KnownBook {
    fn was_in(&self, dir: &[PathBuf]) -> bool {
        self.paths.iter().any(|path| dir.contains(path))
    }

    fn has_gone(&self) -> bool {
        self.paths
            .first()
            .is_none_or(|dir| look_for_book(dir) == Trace::Gone)
    }
}

/// A book as somebody opens it.
pub(crate) struct Opening<'a> {
    pub name: &'a str,
    pub at: Timestamp,
    /// The folder that it was moved from just now, if it was.
    pub from: Option<&'a Path>,
}

/// The key that this computer's settings for the book in `dir`, whose id is `id`, are kept under.
///
/// A book that was moved or renamed is known by its id, and keeps its key.
pub fn book_key(config_dir: &Path, id: &str, dir: &Path) -> String {
    meet(config_dir, id, dir, None)
}

/// The same for a book that somebody opens: from now on it is among those opened lately.
pub(crate) fn note_opening(
    config_dir: &Path,
    id: &str,
    dir: &Path,
    opening: &Opening<'_>,
) -> String {
    meet(config_dir, id, dir, Some(opening))
}

fn meet(config_dir: &Path, id: &str, dir: &Path, opening: Option<&Opening<'_>>) -> String {
    let paths_of = |dir: PathBuf| known_by(&dir);
    let moved = opening.and_then(|opening| opening.from.map(known_by));
    // A move that was stopped, or whose old folder something still holds, left word of itself.
    let before = moved_from(dir).map(paths_of);
    let dir = known_by(dir);
    let mut key = id.to_owned();
    // Where nothing can be written down, the id has to do, as nothing else is known.
    let _ = change(&config_dir.join(BOOKS_FILE), |books: &mut KnownBooks| {
        let known = |wanted: &dyn Fn(&KnownBook) -> bool| {
            books
                .iter()
                .find(|(_, book)| book.id == id && wanted(book))
                .map(|(key, _)| key.clone())
        };
        let was_in = |dir: &Option<Vec<PathBuf>>| {
            let dir = dir.as_ref()?;
            known(&|book| book.was_in(dir))
        };
        key = was_in(&moved)
            .or_else(|| known(&|book| book.was_in(&dir)))
            .or_else(|| was_in(&before))
            .or_else(|| known(&KnownBook::has_gone))
            .unwrap_or_else(|| {
                std::iter::once(id.to_owned())
                    .chain((2_u32..).map(|number| format!("{id} {number}")))
                    .find(|key| !books.contains_key(key))
                    .expect("there is always another number")
            });
        for (other, book) in books.iter_mut() {
            if *other != key && book.was_in(&dir) {
                book.paths.clear();
            }
        }
        let book = books.entry(key.clone()).or_default();
        id.clone_into(&mut book.id);
        // That it is to stay was said of another place.
        book.stays &= book.was_in(&dir);
        book.paths = dir;
        if let Some(opening) = opening {
            opening.name.clone_into(&mut book.name);
            book.opened_at = Some(opening.at);
        }
    });
    key
}

/// The key of the book that was last open in `dir`, where it does not open now to say which it is.
pub fn key_of_place(config_dir: &Path, dir: &Path) -> Option<String> {
    let dir = known_by(dir);
    let books: KnownBooks = read(&config_dir.join(BOOKS_FILE));
    books
        .into_iter()
        .find(|(_, book)| book.was_in(&dir))
        .map(|(key, _)| key)
}

/// Whether somebody said that the book with this key is to stay where it is.
pub(crate) fn stays(config_dir: &Path, key: &str) -> bool {
    let books: KnownBooks = read(&config_dir.join(BOOKS_FILE));
    books.get(key).is_some_and(|book| book.stays)
}

/// Notes that the book with this key is to stay where it is now. Once it is moved, that is over.
pub(crate) fn have_stay(config_dir: &Path, key: &str) -> io::Result<()> {
    change(&config_dir.join(BOOKS_FILE), |books: &mut KnownBooks| {
        if let Some(book) = books.get_mut(key) {
            book.stays = true;
        }
    })
}

/// The books that somebody opened on this computer last, the latest first. One that has gone is
/// left out, and one whose disk is not there now is said to be away.
pub(crate) fn recent_books(config_dir: &Path) -> Vec<RecentBookView> {
    let books: KnownBooks = read(&config_dir.join(BOOKS_FILE));
    let mut opened: Vec<_> = books
        .into_iter()
        .filter_map(|(key, book)| {
            let dir = book.paths.into_iter().next()?;
            Some((book.opened_at?, key, book.name, dir))
        })
        .collect();
    opened.sort_by_key(|(at, ..)| Reverse(*at));
    opened.truncate(MOST_LOOKED_FOR);

    // All disks are asked at once, so that one that does not answer costs no more than its time.
    let until = Instant::now() + PATIENCE;
    let looked: Vec<_> = opened
        .into_iter()
        .map(|(_, key, name, dir)| {
            let there = dir.clone();
            (key, name, dir, ask(move || look_for_book(&there)))
        })
        .collect();
    looked
        .into_iter()
        .filter_map(|(key, name, dir, answer)| {
            let left = until.saturating_duration_since(Instant::now());
            let trace = answer.recv_timeout(left).unwrap_or(Trace::Away);
            (trace != Trace::Gone).then(|| RecentBookView {
                key,
                name,
                folder: dir.display().to_string(),
                away: trace == Trace::Away,
            })
        })
        .take(RECENT)
        .collect()
}

/// Where the book with this key was when it was last open.
pub(crate) fn place_of_key(config_dir: &Path, key: &str) -> Option<PathBuf> {
    let mut books: KnownBooks = read(&config_dir.join(BOOKS_FILE));
    books.remove(key)?.paths.into_iter().next()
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
    safe_name(book_name).unwrap_or_else(|| "Book".to_owned())
}

/// Words as the name of a file or folder, the same on every system. None if nothing is left of
/// them, or a name that Windows keeps for itself.
pub(crate) fn safe_name(words: &str) -> Option<String> {
    const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    let replaced: String = words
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
    let is_reserved = RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(stem));
    (!tidy.is_empty() && !is_reserved).then(|| tidy.to_owned())
}

/// The names a folder for a book can have, in the order they are tried: `Household`, then
/// `Household 2`, and so on.
pub(crate) fn folder_names(book_name: &str) -> impl Iterator<Item = String> {
    let name = folder_name(book_name);
    std::iter::once(name.clone()).chain((2_u32..).map(move |number| format!("{name} {number}")))
}

/// Whether a folder has nothing in it.
pub(crate) fn is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::make_link;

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
    fn a_book_that_has_gone_is_known_by_every_link_that_led_to_it() {
        let (settings, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let [books, link, other] =
            ["Books", "Link", "Other link"].map(|name| home.path().join(name));
        book_in(&books.join("Household"));
        for link in [&link, &other] {
            make_link(link, &books);
        }
        let key = |place: &Path| key_of_place(settings.path(), &place.join("Household"));
        let opened = book_key(settings.path(), "id-a", &link.join("Household"));
        assert_eq!(opened, "id-a");
        fs::remove_dir_all(books.join("Household")).unwrap();
        for place in [&link, &other, &books] {
            assert_eq!(key(place), Some("id-a".into()), "{place:?}");
        }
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

    #[test]
    fn a_book_that_was_moved_keeps_its_key_while_the_old_one_is_still_there() {
        let (settings, books) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let [first, second, third] =
            ["Household", "Household 2", "Household 3"].map(|name| books.path().join(name));
        for dir in [&first, &second, &third] {
            book_in(dir);
        }
        assert_eq!(book_key(settings.path(), "id-a", &first), "id-a");
        assert_eq!(book_key(settings.path(), "id-a", &second), "id-a 2");
        have_stay(settings.path(), "id-a").unwrap();
        assert!(stays(settings.path(), "id-a") && !stays(settings.path(), "id-a 2"));
        // The first goes to where the second was, which is known from the move itself.
        let opening = |from| Opening {
            name: "Household",
            at: Timestamp::UNIX_EPOCH,
            from,
        };
        let moved = |to: &Path, from| note_opening(settings.path(), "id-a", to, &opening(from));
        assert_eq!(moved(&second, Some(&first)), "id-a");
        assert_eq!(key_of_place(settings.path(), &second), Some("id-a".into()));
        // That it was to stay was said of the old place.
        assert!(!stays(settings.path(), "id-a"));
        // The old one, met again, is taken for the second, whose place that no longer is.
        assert_eq!(moved(&first, None), "id-a 2");
        assert_eq!(moved(&second, None), "id-a");
        assert_eq!(moved(&third, Some(&second)), "id-a");
    }

    /// A disk that this computer does not have.
    #[cfg(windows)]
    fn no_disk() -> PathBuf {
        ('D'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .find(|disk| !disk.exists())
            .unwrap()
    }

    #[test]
    fn the_books_opened_last_are_known_and_those_that_have_gone_are_left_out() {
        let (settings, books) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        assert_eq!(recent_books(settings.path()), []);
        let open = |number: i64| {
            let dir = books.path().join(format!("Book {number}"));
            book_in(&dir);
            let opening = Opening {
                name: &format!("Book {number}"),
                at: Timestamp::from_second(number).unwrap(),
                from: None,
            };
            note_opening(settings.path(), &format!("id-{number}"), &dir, &opening)
        };
        for number in 1..=8 {
            open(number);
        }
        // One that the command line met was opened by nobody.
        book_in(&books.path().join("Other"));
        book_key(settings.path(), "id-o", &books.path().join("Other"));
        let names = || -> Vec<String> {
            let recent = recent_books(settings.path());
            assert!(recent.iter().all(|book| !book.away));
            recent.into_iter().map(|book| book.name).collect()
        };
        assert_eq!(names(), ["Book 8", "Book 7", "Book 6", "Book 5", "Book 4"]);
        fs::remove_dir_all(books.path().join("Book 7")).unwrap();
        open(5);
        assert_eq!(names(), ["Book 8", "Book 6", "Book 5", "Book 4", "Book 3"]);
        let first = recent_books(settings.path()).remove(0);
        assert_eq!(first.key, "id-8");
        let dir = books.path().join("Book 8");
        assert_eq!(first.folder, dir.display().to_string());
        assert_eq!(place_of_key(settings.path(), "id-8"), Some(dir));
        assert_eq!(place_of_key(settings.path(), "nobody's"), None);
    }

    /// The settings as the version before kept them.
    #[test]
    fn books_met_by_an_earlier_version_are_known_still() {
        let (settings, books) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = books.path().join("Household");
        book_in(&dir);
        let known = serde_json::json!({ "id-a 2": { "id": "id-a", "paths": [dir] } });
        fs::write(settings.path().join(BOOKS_FILE), known.to_string()).unwrap();
        assert_eq!(recent_books(settings.path()), []);
        assert_eq!(book_key(settings.path(), "id-a", &dir), "id-a 2");
    }

    #[cfg(windows)]
    #[test]
    fn a_book_on_a_disk_that_is_not_there_is_out_of_reach_and_has_not_gone() {
        let away = no_disk();
        let known = |paths| KnownBook {
            id: "id-a".into(),
            paths,
            ..KnownBook::default()
        };
        assert!(!known(vec![away.join("Household")]).has_gone());
        let settings = tempfile::tempdir().unwrap();
        let opening = Opening {
            name: "Household",
            at: Timestamp::UNIX_EPOCH,
            from: None,
        };
        note_opening(settings.path(), "id-a", &away.join("Household"), &opening);
        assert!(recent_books(settings.path())[0].away);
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
