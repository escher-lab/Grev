//! Files on their way: the name a file has until it is whole, and clearing away what a program that
//! was stopped has left under such a name.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::UNIX_EPOCH;

use jiff::Timestamp;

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

#[cfg(test)]
mod tests {
    use super::*;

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
