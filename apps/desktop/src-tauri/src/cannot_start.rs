//! What is shown when Grev cannot start: why, and what to do about it.
//!
//! There is no window of Grev's own then, and so this is one of the system's. Its words are here and
//! not with the interface's, which is not there either. The person may copy them into a report, so
//! that no path in them says whose computer it is.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use grev_app::{Version, Word, number_of};

use crate::log;

/// Whether Grev has started. What goes wrong after that is said in its own window.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Why Grev cannot start.
#[derive(Debug)]
pub(crate) enum Cause {
    /// The system does not say where settings are kept.
    NoPlace,
    /// A file of Grev's settings holds something that it cannot.
    Damaged(PathBuf),
    /// The folder of the settings cannot be read or written.
    Settings(PathBuf, io::Error),
    /// What shows the pages is missing.
    NoPages,
    /// Something that nobody thought of, in the words it came with.
    Other(String),
}

impl Cause {
    fn code(&self) -> &'static str {
        match self {
            Cause::NoPlace => "start.no_place",
            Cause::Damaged(_) => "start.damaged",
            Cause::Settings(..) => "start.settings",
            Cause::NoPages => "start.no_pages",
            Cause::Other(_) => "start.failed",
        }
    }

    fn words(&self) -> Vec<Word> {
        let number = match self {
            Cause::Settings(_, error) => number_of(error),
            _ => None,
        };
        std::iter::once(self.code().into())
            .chain(number.map(Word::Number))
            .collect()
    }

    /// What the window says.
    fn text(&self, version: Version, folders: &Folders) -> String {
        let why = match self {
            Cause::NoPlace => {
                "Windows does not say where settings are kept on this computer, and Grev has some \
                 to keep."
                    .to_owned()
            }
            Cause::Damaged(file) => format!(
                "One of the files that Grev keeps its settings in is damaged:\n{}\n\nDelete that \
                 file and start Grev again. It then makes a new one.",
                file.display()
            ),
            Cause::Settings(folder, error) => format!(
                "Grev cannot use the folder that it keeps its settings in:\n{}\n\nWindows says: \
                 {error}",
                folder.display()
            ),
            Cause::NoPages => {
                "Grev shows its pages with WebView2, which is a part of Windows. It is missing on \
                 this computer.\n\nRun Grev’s installer once more. It gets WebView2 from Microsoft."
                    .to_owned()
            }
            Cause::Other(why) => format!("Something went wrong that nobody expected:\n{why}"),
        };
        format!(
            "{}\n\nYour books are not part of Grev itself. They are in folders of their own, and \
             they are still there.\n\nGrev {version}, {}. Press Ctrl+C to copy all of this.",
            folders.leave_out_names(&why),
            self.code()
        )
    }
}

/// The folders that say in their path whose they are, and what Windows calls each.
struct Folders(Vec<(&'static str, String)>);

impl Folders {
    fn of_this_computer() -> Self {
        // The longer ones first, as they are inside the last.
        let folders = ["LOCALAPPDATA", "APPDATA", "USERPROFILE"];
        Self(
            folders
                .into_iter()
                .filter_map(|name| Some((name, std::env::var(name).ok()?)))
                .filter(|(_, folder)| !folder.is_empty())
                .collect(),
        )
    }

    fn leave_out_names(&self, text: &str) -> String {
        self.0.iter().fold(text.to_owned(), |text, (name, folder)| {
            text.replace(folder, &format!("%{name}%"))
        })
    }
}

/// Has whatever ends the start of Grev be said in a window, and every fault of the code be written
/// down, now and later.
pub(crate) fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        before(panic);
        if let Some(place) = panic.location() {
            log::note("panicked", &[place.into()]);
        }
        if !STARTED.load(Ordering::Relaxed) {
            let payload = panic.payload();
            let why = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("no reason was given");
            say(&Cause::Other(why.to_owned()));
        }
    }));
}

/// Grev has started: its own window is there.
pub(crate) fn is_over() {
    STARTED.store(true, Ordering::Relaxed);
}

/// Says why Grev cannot start, and ends it once the person has closed the window.
pub(crate) fn say(cause: &Cause) -> ! {
    log::note("not_started", &cause.words());
    show(&cause.text(Version::of_this(), &Folders::of_this_computer()));
    std::process::exit(1)
}

#[cfg(all(windows, not(test)))]
fn show(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Grev cannot start")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::OkCustom("Close".to_owned()))
        .show();
}

#[cfg(any(not(windows), test))]
fn show(text: &str) {
    eprintln!("Grev cannot start\n\n{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "C:\\Users\\Sam Quill";

    fn folders() -> Folders {
        Folders(vec![
            ("APPDATA", format!("{HOME}\\AppData\\Roaming")),
            ("USERPROFILE", HOME.to_owned()),
        ])
    }

    fn causes() -> Vec<Cause> {
        let settings = PathBuf::from(format!("{HOME}\\AppData\\Roaming\\grev"));
        vec![
            Cause::NoPlace,
            Cause::Damaged(settings.join("device.json")),
            Cause::Settings(settings, io::Error::from_raw_os_error(5)),
            Cause::NoPages,
            Cause::Other(format!("cannot open {HOME}\\Desktop\\a.txt")),
        ]
    }

    #[test]
    fn the_window_says_why_where_the_books_are_and_what_to_report() {
        let version = Version::parse("0.1.0").unwrap();
        for cause in causes() {
            let text = cause.text(version, &folders());
            assert!(text.contains("They are in folders of their own"), "{text}");
            assert!(
                text.contains(&format!("Grev 0.1.0, {}.", cause.code())),
                "{text}"
            );
        }
    }

    #[test]
    fn the_window_does_not_say_whose_computer_it_is() {
        let version = Version::parse("0.1.0").unwrap();
        for cause in causes() {
            let text = cause.text(version, &folders());
            assert!(!text.contains("Sam"), "{text}");
        }
        let damaged = causes()[1].text(version, &folders());
        assert!(damaged.contains("%APPDATA%\\grev"), "{damaged}");
    }

    #[test]
    fn the_log_is_told_the_code_and_the_number_only() {
        let words: Vec<Vec<Word>> = causes().iter().map(Cause::words).collect();
        assert_eq!(
            words,
            [
                vec!["start.no_place".into()],
                vec!["start.damaged".into()],
                vec!["start.settings".into(), 5.into()],
                vec!["start.no_pages".into()],
                vec!["start.failed".into()],
            ] as [Vec<Word>; 5]
        );
    }
}
