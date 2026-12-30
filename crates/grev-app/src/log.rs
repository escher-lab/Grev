//! What goes on with Grev on this computer, written down for whoever has to mend a fault in it.
//!
//! Each line says when, in which version, and what: in codes and numbers. It says nothing of what
//! a book holds, or of whose it is, and it goes nowhere by itself. The person can read it, and copy
//! it into a report.
//!
//! That nothing else gets in is not left to care. All that can be written down is a [`Word`]: a word
//! that stands in Grev's own code, a number, or a line of the code itself. A name, an amount or a
//! file's path is known only while Grev runs, and so there is no way to hand one over.

use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use grev_domain::ErrorCode;
use jiff::Timestamp;

use crate::error::AppError;
use crate::settings::write_whole;

/// The file, beside this computer's settings.
const FILE: &str = "log.txt";

/// How large the file may get, in bytes. Then its older half goes.
const MOST: u64 = 128 * 1024;

/// How many lines go into a report. A page on GitHub takes them all.
const REPORTED: usize = 200;

/// A version: up to four numbers with dots between them. What is anything else is none.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version {
    numbers: [u32; 4],
    count: usize,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = [0; 4];
        let mut count = 0;
        for part in text.split('.') {
            // `parse` would take a sign as well.
            if count == numbers.len() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            numbers[count] = part.parse().ok()?;
            count += 1;
        }
        Some(Self { numbers, count })
    }

    /// The version that is running.
    pub fn of_this() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("Grev's own version is three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, number) in self.numbers[..self.count].iter().enumerate() {
            let dot = if at == 0 { "" } else { "." };
            write!(f, "{dot}{number}")?;
        }
        Ok(())
    }
}

/// A line of the code of Grev, or of a package that it is made with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place(String);

impl From<&Location<'_>> for Place {
    fn from(location: &Location<'_>) -> Self {
        Self(format!("{}:{}", known_as(location.file()), location.line()))
    }
}

/// What a file of code is known as: its path, without the folders that it was in on the computer
/// where Grev was made.
fn known_as(file: &str) -> String {
    let file = file.replace('\\', "/");
    // A package is in `…/registry/src/<where it came from>/<the package>/…`, and Rust's own code in
    // `…/library/…`.
    let package = file
        .split_once("/registry/src/")
        .and_then(|(_, rest)| rest.split_once('/'));
    let own = file.split_once("/library/");
    if let Some((_, known)) = package.or(own) {
        known.to_owned()
    } else if Path::new(&file).has_root() || file.contains(':') {
        file.rsplit('/').next().unwrap_or_default().to_owned()
    } else {
        file
    }
}

/// All that can be written down.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Word {
    /// A code, or another word of Grev's own.
    Own(&'static str),
    Number(i64),
    Version(Version),
    Place(Place),
}

impl From<&'static str> for Word {
    fn from(word: &'static str) -> Self {
        Word::Own(word)
    }
}

impl From<i32> for Word {
    fn from(number: i32) -> Self {
        Word::Number(number.into())
    }
}

impl From<u32> for Word {
    fn from(number: u32) -> Self {
        Word::Number(number.into())
    }
}

impl From<Version> for Word {
    fn from(version: Version) -> Self {
        Word::Version(version)
    }
}

impl From<&Location<'_>> for Word {
    fn from(location: &Location<'_>) -> Self {
        Word::Place(location.into())
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Word::Own(word) => f.write_str(word),
            Word::Number(number) => number.fmt(f),
            Word::Version(version) => version.fmt(f),
            Word::Place(Place(place)) => f.write_str(place),
        }
    }
}

impl AppError {
    /// What the log says of this: its code, what stood in the way where that is a word of Grev's
    /// own, and the number that the system or the database gave for it, if either did.
    pub fn words(&self) -> Vec<Word> {
        let (reason, number) = match self {
            AppError::BackupPlace { reason, .. }
            | AppError::MoveFailed { reason, .. }
            | AppError::ExportFailed { reason, .. } => (Some(*reason), None),
            AppError::UpdateUnreachable { reason, number } => (Some(*reason), *number),
            AppError::UpdateBusy { with } => (Some(*with), None),
            AppError::SettingsNotKept { why }
            | AppError::ReaderNotLocked { why }
            | AppError::UpdateNotStarted { why } => (None, number_in(why)),
            _ => (None, number_of(self)),
        };
        std::iter::once(Word::Own(self.code()))
            .chain(reason.map(Word::Own))
            .chain(number.map(Word::Number))
            .collect()
    }
}

/// The number that the system or the database gave for an error, or for what was behind it.
pub fn number_of(error: &(dyn Error + 'static)) -> Option<i64> {
    let mut next = Some(error);
    while let Some(error) = next {
        let of_the_system = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::raw_os_error);
        let of_the_database = match error.downcast_ref::<rusqlite::Error>() {
            Some(rusqlite::Error::SqliteFailure(failure, _)) => Some(failure.extended_code),
            _ => None,
        };
        if let Some(number) = of_the_system.or(of_the_database) {
            return Some(number.into());
        }
        next = error.source();
    }
    None
}

/// The number in what Windows said, where only its words are left: `Access is denied. (os error 5)`.
pub fn number_in(said: &str) -> Option<i64> {
    let (_, after) = said.rsplit_once("(os error ")?;
    after.split_once(')')?.0.parse().ok()
}

/// This computer's log. Where it cannot be written, Grev goes on without one.
#[derive(Debug)]
pub struct Log {
    file: PathBuf,
    version: Version,
    /// Held while the file is written, so that two lines never run into each other.
    writing: Mutex<()>,
}

impl Log {
    /// The log in the folder of this computer's settings, kept by `version`.
    pub fn new(config_dir: &Path, version: Version) -> Self {
        Self {
            file: config_dir.join(FILE),
            version,
            writing: Mutex::new(()),
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Writes down what happened, now.
    pub fn note(&self, what: &'static str, more: &[Word]) {
        self.note_at(Timestamp::now(), what, more);
    }

    fn note_at(&self, now: Timestamp, what: &'static str, more: &[Word]) {
        let mut line = format!(
            "{} {} {what}",
            now.strftime("%Y-%m-%dT%H:%M:%SZ"),
            self.version
        );
        for word in more {
            line.push(' ');
            line.push_str(&word.to_string());
        }
        line.push('\n');
        let _one_at_a_time = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        // There is nowhere to say that this failed.
        let _ = self.write(&line);
    }

    fn write(&self, line: &str) -> io::Result<()> {
        if fs::metadata(&self.file).is_ok_and(|file| file.len() >= MOST) {
            self.let_older_half_go()?;
        }
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)?
            .write_all(line.as_bytes())
    }

    fn let_older_half_go(&self) -> io::Result<()> {
        let lines = self.lines()?;
        let mut newer = lines[lines.len() / 2..].join("\n");
        newer.push('\n');
        write_whole(&self.file, &newer)
    }

    /// Every line, the oldest first.
    fn lines(&self) -> io::Result<Vec<String>> {
        // Something else may have written in it, so it may hold anything.
        let bytes = fs::read(&self.file)?;
        Ok(String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect())
    }

    /// The details of a fault for whoever mends it: what this computer is, and the log's last lines.
    /// Of the log there is only what Grev itself can have written in it.
    pub fn report(&self, about: &AboutThisComputer) -> String {
        let mut report = format!("Grev {}\n", self.version);
        if let Some(system) = about.system {
            report.push_str(&format!("{} {system}\n", about.system_name));
        }
        if let Some(pages) = about.pages {
            report.push_str(&format!("WebView2 {pages}\n"));
        }
        report.push_str("Times are in UTC.\n\n");
        let lines = self.lines().unwrap_or_default();
        let own: Vec<&String> = lines.iter().filter(|line| is_own(line)).collect();
        for line in &own[own.len().saturating_sub(REPORTED)..] {
            report.push_str(line);
            report.push('\n');
        }
        report
    }
}

/// What a report says of the computer.
#[derive(Clone, Copy, Debug)]
pub struct AboutThisComputer {
    /// The system, such as `Windows`, and its version.
    pub system_name: &'static str,
    pub system: Option<Version>,
    /// The version of what shows the pages, where there is one.
    pub pages: Option<Version>,
}

/// Whether a line has the shape of those that are written here: a time, a version, and words of
/// letters, digits and a few signs. The file is only a file, and something else may have written in
/// it.
fn is_own(line: &str) -> bool {
    let mut parts = line.split(' ');
    let is_time =
        |part: &str| part.len() == 20 && part.ends_with('Z') && part.parse::<Timestamp>().is_ok();
    let is_word = |part: &str| {
        !part.is_empty()
            && part.len() <= 120
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-/:".contains(&byte))
    };
    parts.next().is_some_and(is_time)
        && parts
            .next()
            .is_some_and(|part| Version::parse(part).is_some())
        && parts.clone().next().is_some()
        && parts.all(is_word)
}

#[cfg(test)]
mod tests {
    use grev_store::StoreError;

    use super::*;

    fn log() -> (tempfile::TempDir, Log) {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::new(folder.path(), Version::parse("0.1.0").unwrap());
        (folder, log)
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn a_version_is_numbers_with_dots_between_them_and_nothing_else() {
        for text in ["0.1.0", "159.0.4402.78", "10.0.26300", "7"] {
            assert_eq!(Version::parse(text).unwrap().to_string(), text);
        }
        for text in [
            "",
            ".",
            "1.",
            "1..2",
            "1.2.3.4.5",
            "0.2.0-beta",
            "+1.0",
            "-1",
            "v1",
            "1,2",
        ] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
        let [older, newer] = ["0.9.10", "0.10.2"].map(|text| Version::parse(text).unwrap());
        assert!(older < newer);
        assert_eq!(Version::of_this().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_line_says_when_in_which_version_and_what() {
        let (_folder, log) = log();
        log.note_at(at("2026-12-29T17:27:34.5Z"), "started", &[]);
        let offered = Version::parse("0.2.0").unwrap();
        log.note_at(
            at("2026-12-29T17:28:00Z"),
            "update.offered",
            &[offered.into()],
        );
        log.note_at(
            at("2026-12-29T17:29:01Z"),
            "refused",
            &["store.io".into(), 5.into()],
        );
        assert_eq!(
            fs::read_to_string(log.file()).unwrap(),
            "2026-12-29T17:27:34Z 0.1.0 started\n\
             2026-12-29T17:28:00Z 0.1.0 update.offered 0.2.0\n\
             2026-12-29T17:29:01Z 0.1.0 refused store.io 5\n"
        );
    }

    #[test]
    fn an_error_is_its_code_and_a_number_whatever_it_is_about() {
        let private = "C:\\Users\\Sam Quill\\Grev\\Divorce";
        let denied = AppError::Store(StoreError::Io {
            path: private.into(),
            source: io::Error::from_raw_os_error(5),
        });
        assert_eq!(denied.words(), [Word::Own("store.io"), Word::Number(5)]);
        let damaged = AppError::Store(StoreError::Sqlite(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(11),
            Some(private.to_owned()),
        )));
        assert_eq!(
            damaged.words(),
            [Word::Own("book.damaged"), Word::Number(11)]
        );
        let taken = AppError::AccountNameTaken {
            name: private.to_owned(),
        };
        assert_eq!(taken.words(), [Word::Own("account.name_taken")]);
    }

    #[test]
    fn an_error_says_what_stood_in_the_way_only_in_words_of_our_own() {
        let folder = "C:\\Users\\Sam Quill\\Grev".to_owned();
        let failed = AppError::MoveFailed {
            folder: folder.clone(),
            reason: "full",
        };
        assert_eq!(
            failed.words(),
            [Word::Own("move.failed"), Word::Own("full")]
        );
        let not_kept = AppError::SettingsNotKept {
            why: format!("{folder}: Access is denied. (os error 5)"),
        };
        assert_eq!(
            not_kept.words(),
            [Word::Own("settings.not_kept"), Word::Number(5)]
        );
        let offline = AppError::UpdateUnreachable {
            reason: "offline",
            number: Some(11001),
        };
        assert_eq!(
            offline.words(),
            [
                Word::Own("update.unreachable"),
                Word::Own("offline"),
                Word::Number(11001)
            ]
        );
    }

    #[test]
    fn a_place_in_the_code_does_not_say_where_the_code_was_built() {
        for (file, known) in [
            (
                "crates\\grev-app\\src\\log.rs",
                "crates/grev-app/src/log.rs",
            ),
            (
                "C:\\Users\\Sam\\.cargo\\registry\\src\\index.crates.io-19\\rusqlite-0.38.0\\src\\lib.rs",
                "rusqlite-0.38.0/src/lib.rs",
            ),
            (
                "/rustc/0a1b2c/library/core/src/option.rs",
                "core/src/option.rs",
            ),
            ("C:\\Users\\Sam\\grev\\main.rs", "main.rs"),
            ("/home/sam/grev/main.rs", "main.rs"),
        ] {
            assert_eq!(known_as(file), known);
        }
        let here = Word::from(Location::caller());
        assert_eq!(
            here.to_string().split(':').next(),
            Some("crates/grev-app/src/log.rs")
        );
        let (_folder, log) = log();
        log.note("panicked", &[here]);
        assert!(is_own(log.lines().unwrap()[0].as_str()));
    }

    #[test]
    fn of_what_windows_said_only_its_number_is_taken() {
        let said = "Windows would not let pdfium.dll be read: Access is denied. (os error 5)";
        assert_eq!(number_in(said), Some(5));
        for said in ["", "no number", "(os error ", "(os error Sam)"] {
            assert_eq!(number_in(said), None, "{said}");
        }
    }

    #[test]
    fn the_older_half_goes_once_the_log_is_large() {
        let (_folder, log) = log();
        let line = "2026-12-29T17:27:34Z 0.1.0 started\n";
        let many = usize::try_from(MOST).unwrap() / line.len() + 1;
        fs::write(log.file(), line.repeat(many)).unwrap();
        log.note("ended", &[]);
        let lines = log.lines().unwrap();
        assert_eq!(lines.len(), many.div_ceil(2) + 1);
        assert!(lines.last().unwrap().ends_with(" ended"));
        assert!(lines.iter().all(|line| is_own(line)));
    }

    #[test]
    fn a_report_says_what_the_computer_is_and_what_went_on_last() {
        let (_folder, log) = log();
        let about = AboutThisComputer {
            system_name: "Windows",
            system: Version::parse("10.0.26300"),
            pages: Version::parse("159.0.4402.78"),
        };
        let head = "Grev 0.1.0\nWindows 10.0.26300\nWebView2 159.0.4402.78\nTimes are in UTC.\n\n";
        assert_eq!(log.report(&about), head);

        for number in 0..250 {
            log.note("refused", &[number.into()]);
        }
        let report = log.report(&about);
        let lines: Vec<&str> = report.strip_prefix(head).unwrap().lines().collect();
        assert_eq!(lines.len(), REPORTED);
        assert!(lines[0].ends_with(" refused 50"), "{}", lines[0]);
        assert!(lines[199].ends_with(" refused 249"), "{}", lines[199]);
    }

    #[test]
    fn what_something_else_wrote_in_the_log_is_in_no_report() {
        let (_folder, log) = log();
        log.note("started", &[]);
        let mut whole = fs::read(log.file()).unwrap();
        whole.extend(b"Sam Quill owes 1,200.00\n\xff\xfe\n");
        whole.extend(b"2026-12-29T17:27:34Z 0.1.0 opened \"C:\\Users\\Sam\"\n");
        fs::write(log.file(), whole).unwrap();
        log.note("ended", &[]);
        let about = AboutThisComputer {
            system_name: "Windows",
            system: None,
            pages: None,
        };
        let report = log.report(&about);
        assert!(!report.contains("Sam"), "{report}");
        let words: Vec<&str> = report
            .lines()
            .skip_while(|line| !line.is_empty())
            .skip(1)
            .map(|line| line.rsplit(' ').next().unwrap())
            .collect();
        assert_eq!(words, ["started", "ended"]);
    }

    #[test]
    fn a_log_that_cannot_be_written_stops_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let in_the_way = folder.path().join("settings");
        fs::write(&in_the_way, "a file where the folder should be").unwrap();
        let log = Log::new(&in_the_way, Version::of_this());
        log.note("started", &[]);
        assert!(!log.file().exists());
        let about = AboutThisComputer {
            system_name: "Windows",
            system: None,
            pages: None,
        };
        assert!(log.report(&about).starts_with("Grev "));
    }
}
