//! Files on their way: the name a file has until it is whole, and clearing away what a program that
//! was stopped has left under such a name. A folder can be on its way too.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use jiff::Timestamp;

use crate::copies::{io_error, move_file};
use crate::error::StoreError;
use crate::moving::remove_tree;
use crate::originals::sync_folder;

const A_DAY: i64 = 24 * 60 * 60;

/// The name a file has until it is whole. It is a new one each time, so that two attempts at the
/// same file, by one program or by two, never write into each other's.
pub(crate) fn unfinished(file_name: &str) -> String {
    static ATTEMPT: AtomicU32 = AtomicU32::new(1);
    let attempt = ATTEMPT.fetch_add(1, Ordering::Relaxed);
    format!(".{file_name}.{}-{attempt}.partial", std::process::id())
}

/// What a file is to be called once it is whole, by the name it has until then. None for any other.
fn wanted(file_name: &str) -> Option<&str> {
    let (wanted, attempt) = file_name
        .strip_prefix('.')?
        .strip_suffix(".partial")?
        .rsplit_once('.')?;
    let numbered = attempt
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'-');
    (numbered && !attempt.is_empty()).then_some(wanted)
}

/// Whether a file has only the name it has until it is whole.
pub(crate) fn is_unfinished(file_name: &str) -> bool {
    wanted(file_name).is_some()
}

/// Takes away from `folder` what was on its way to a name that `is_ours` knows when a program was
/// stopped. Anything written to within a day of `now` may still be somebody's work, and stays.
pub(crate) fn clear_unfinished(folder: &Path, now: Timestamp, is_ours: impl Fn(&str) -> bool) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if !wanted(&entry.file_name().to_string_lossy()).is_some_and(&is_ours) {
            continue;
        }
        let written = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|written| written.duration_since(UNIX_EPOCH).ok())
            .and_then(|written| i64::try_from(written.as_secs()).ok());
        if written.is_some_and(|written| written < now.as_second() - A_DAY) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// A new folder on its way, for somebody to find once all is in it. Until then its name says that
/// it is not whole. Let go of before that, it is taken away again, with what is in it.
#[derive(Debug)]
pub struct NewFolder {
    /// The folder it is made in.
    within: PathBuf,
    path: PathBuf,
    whole: bool,
}

impl NewFolder {
    /// Begins one in `within`, a folder that is there. `name` is what it is likely to be called.
    pub fn begin(within: &Path, name: &str) -> Result<Self, StoreError> {
        let within = std::path::absolute(within).map_err(io_error(within))?;
        let path = within.join(unfinished(name));
        fs::create_dir(&path).map_err(io_error(&within))?;
        Ok(Self {
            within,
            path,
            whole: false,
        })
    }

    /// Where it is for now.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Gives the folder the first of `names` that nothing beside it has, now that it is whole.
    /// Returns where it is.
    pub fn finish(mut self, names: impl Iterator<Item = String>) -> Result<PathBuf, StoreError> {
        // A link that leads nowhere has a name all the same.
        let is_taken = |path: &Path| fs::symlink_metadata(path).is_ok();
        for name in names {
            let to = self.within.join(name);
            if is_taken(&to) {
                continue;
            }
            // Programs that look at every new file may take a while over so many.
            let mut tries = 5;
            loop {
                match move_file(&self.path, &to) {
                    Ok(()) => {
                        self.whole = true;
                        sync_folder(&self.within);
                        return Ok(to);
                    }
                    // Somebody else was quicker to take the name.
                    Err(_) if is_taken(&to) => break,
                    Err(error) if tries > 1 && error.kind() == io::ErrorKind::PermissionDenied => {
                        tries -= 1;
                    }
                    Err(error) => return Err(io_error(&to)(error)),
                }
            }
        }
        Err(io_error(&self.within)(io::ErrorKind::AlreadyExists.into()))
    }
}

impl Drop for NewFolder {
    fn drop(&mut self) {
        if self.whole {
            return;
        }
        // What another program has open for a moment cannot be removed until it lets go.
        for _ in 0..20 {
            remove_tree(&self.path);
            if !self.path.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn called(name: &str) -> impl Iterator<Item = String> {
        std::iter::once(name.to_owned()).chain((2..).map(move |number| format!("{name} {number}")))
    }

    #[test]
    fn a_folder_has_its_name_once_it_is_whole_and_takes_nobody_elses() {
        let place = tempfile::tempdir().unwrap();
        for taken in ["Lists", "Lists 3"] {
            fs::create_dir(place.path().join(taken)).unwrap();
        }
        for free in ["Lists 2", "Lists 4"] {
            let folder = NewFolder::begin(place.path(), "Lists").unwrap();
            assert!(wanted(&folder.path().file_name().unwrap().to_string_lossy()) == Some("Lists"));
            fs::write(folder.path().join("prices.csv"), "date,price").unwrap();
            fs::create_dir(folder.path().join("documents")).unwrap();
            let made = folder.finish(called("Lists")).unwrap();
            assert_eq!(made, place.path().join(free));
            assert_eq!(names_in(&made), ["documents", "prices.csv"]);
        }
        assert_eq!(
            names_in(place.path()),
            ["Lists", "Lists 2", "Lists 3", "Lists 4"]
        );
        assert!(names_in(&place.path().join("Lists")).is_empty());
    }

    #[test]
    fn a_folder_let_go_of_before_it_is_whole_leaves_nothing() {
        let place = tempfile::tempdir().unwrap();
        let folder = NewFolder::begin(place.path(), "Lists").unwrap();
        fs::create_dir(folder.path().join("documents")).unwrap();
        fs::write(folder.path().join("documents").join("a.pdf"), "a paper").unwrap();
        assert_eq!(names_in(place.path()).len(), 1);
        drop(folder);
        assert!(names_in(place.path()).is_empty());

        let nowhere = NewFolder::begin(&place.path().join("gone"), "Lists").unwrap_err();
        assert_eq!(nowhere.hindrance(), "missing");
    }

    #[test]
    fn a_name_on_its_way_is_never_the_same_twice_and_says_what_it_is_to_be() {
        let (one, next) = (unfinished("copies.json"), unfinished("copies.json"));
        assert_ne!(one, next);
        for name in [&one, &next, ".copies.json.4711.partial"] {
            assert_eq!(wanted(name), Some("copies.json"), "{name}");
        }
        for other in [
            "copies.json",
            ".copies.json",
            "copies.json.4711-1.partial",
            ".copies.json.4711-1",
            ".copies.json.x.partial",
            ".copies.json..partial",
            ".partial",
        ] {
            assert_eq!(wanted(other), None, "{other}");
        }
    }

    #[test]
    fn what_was_left_goes_after_a_day_and_nothing_else_does() {
        let folder = tempfile::tempdir().unwrap();
        let (ours, theirs) = (unfinished("copies.json"), unfinished("letters.txt"));
        for name in [ours.as_str(), &theirs, "copies.json"] {
            fs::write(folder.path().join(name), "half of it").unwrap();
        }
        let left = |now| {
            clear_unfinished(folder.path(), now, |name| name == "copies.json");
            fs::read_dir(folder.path()).unwrap().count()
        };
        let now = Timestamp::now();
        assert_eq!(left(now), 3, "it may still be written");
        assert_eq!(
            left(Timestamp::from_second(now.as_second() + 2 * A_DAY).unwrap()),
            2
        );
        assert!(!folder.path().join(ours).exists());
    }
}
