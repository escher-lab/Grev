//! Copies of a book at a terminal: `grev backup` makes one, `grev backups` lists them, and
//! `grev restore` takes a book back to one, or makes a book from one.

use std::fmt::Write as _;
use std::path::Path;

use grev_app::api::{
    BackupReason, BackupView, BackupsView, BroughtBackView, FoundBook, GoneBackView,
    MissingDocument, SecondPlaceView, Session,
};
use grev_app::{
    App, Backups, CopyReason, GoneBack, Moment, bring_back, find_backups, has_book_or_copies,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::{Failure, config_dir, identity, open, print, widest};

/// The copies of the book in `dir`, which may be damaged, but not missing.
fn copies_of(dir: &Path) -> Result<Backups, Failure> {
    if !has_book_or_copies(dir) {
        // Opening it says why.
        open(dir)?;
    }
    Ok(Backups::of(dir, &config_dir()?, &identity()?))
}

/// `grev backup`: makes a copy, and brings the second place what it does not have yet. `to` is
/// the second place from now on.
pub(crate) fn backup(dir: &Path, json: bool, to: Option<&Path>) -> Result<(), Failure> {
    let backups = copies_of(dir)?;
    let now = Moment::now();
    if let Some(folder) = to {
        backups.choose_second_place(folder, &now)?;
    }
    let made = backups.make(CopyReason::Asked, &now)?.name.to_string();
    let brought = backups.bring_to_second_place(&now);
    // The copy is there, whatever became of the second place.
    let view = backups.view(&now)?;
    print(json, &view, || {
        let mut out = format!("Made the copy {made} in {}.\n", view.folder);
        if brought.is_ok()
            && let Some(place) = &view.second_place
        {
            let _ = writeln!(
                out,
                "The second place, {}, has every copy and document.",
                place.book_folder
            );
        }
        out
    });
    brought?;
    Ok(())
}

/// `grev backups`: the copies there are, latest first.
pub(crate) fn backups(dir: &Path, json: bool) -> Result<(), Failure> {
    let view = copies_of(dir)?.view(&Moment::now())?;
    print(json, &view, || render_backups(&view));
    Ok(())
}

/// `grev restore`: takes the book in `dir` back to a copy, or makes a new book there from one in
/// the folder `from`.
pub(crate) fn restore(
    dir: &Path,
    json: bool,
    copy: Option<&str>,
    from: Option<&Path>,
) -> Result<(), Failure> {
    match from {
        Some(folder) => bring(dir, json, copy, folder),
        None => {
            let copy = copy.ok_or_else(|| {
                Failure::usage("say which copy, by the name that `grev backups` gives it")
            })?;
            let gone = copies_of(dir)?.go_back(copy, identity()?, &Moment::now(), || {})?;
            let (view, _) = GoneBack::into_view(gone)?;
            print(json, &view, || render_gone_back(copy, &view));
            Ok(())
        }
    }
}

fn bring(dir: &Path, json: bool, copy: Option<&str>, folder: &Path) -> Result<(), Failure> {
    let found = find_backups(folder)?.books;
    let book = match (found.as_slice(), copy) {
        ([], _) => {
            return Err(Failure::usage(&format!(
                "there is no copy of a book in {}",
                folder.display()
            )));
        }
        ([book], _) => book,
        (books, Some(copy)) => {
            let mut having = books
                .iter()
                .filter(|book| book.copies.iter().any(|held| held.name == copy));
            match (having.next(), having.next()) {
                (Some(book), None) => book,
                _ => return Err(several(books)),
            }
        }
        (books, None) => return Err(several(books)),
    };
    let latest = book.copies.iter().find(|copy| copy.readable);
    let name = copy
        .or(latest.map(|copy| copy.name.as_str()))
        .unwrap_or_default();
    crate::check_place(dir)?;
    let brought = bring_back(Path::new(&book.folder), name, dir, &mut |_, _| {})?;
    let view = BroughtBackView {
        session: Session::with(Some(App::open(dir, identity()?)?.book_view()?)),
        folder: dir.display().to_string(),
        documents: brought.documents,
        missing: brought.missing,
    };
    print(json, &view, || {
        let mut out = format!(
            "Brought back `{}` in {}, from the copy {name}: {}, with {} document(s).\n",
            book.name,
            dir.display(),
            transactions(
                view.session
                    .book
                    .as_ref()
                    .map(|book| book.transaction_count)
            ),
            view.documents
        );
        render_missing(&mut out, &view.missing);
        out
    });
    Ok(())
}

fn several(books: &[FoundBook]) -> Failure {
    let mut out = String::from("copies of several books are there, so say which with --from:");
    for book in books {
        let _ = write!(out, "\n  `{}` in {}", book.name, book.folder);
    }
    Failure::usage(&out)
}

fn render_backups(view: &BackupsView) -> String {
    let mut out = if view.copies.is_empty() {
        format!("There are no copies in {} yet.\n", view.folder)
    } else {
        let copies = match view.copies.len() {
            1 => "1 copy".to_owned(),
            count => format!("{count} copies"),
        };
        let room = room(view.kilobytes);
        format!("{copies} in {}, {room} together.\n", view.folder)
    };
    let width = widest(view.copies.iter().map(|copy| copy.name.as_str()));
    for copy in &view.copies {
        let _ = writeln!(
            out,
            "  {:width$}  {}  {:>9}  {}",
            copy.name,
            when(&copy.made_at),
            room(copy.kilobytes),
            about(copy)
        );
    }
    if let Some(reason) = &view.failing {
        let _ = writeln!(
            out,
            "The last try to make a copy failed: {}.",
            hindrance(reason)
        );
    }
    if let Some(place) = &view.second_place {
        render_place(&mut out, place);
    }
    out
}

fn about(copy: &BackupView) -> String {
    if !copy.readable {
        return "cannot be read".to_owned();
    }
    let reason = match copy.reason {
        BackupReason::Daily => "made by itself",
        BackupReason::Upgrade => "from before an update of Grev",
        BackupReason::Asked => "asked for",
        BackupReason::GoingBack => "from before going back to an earlier copy",
    };
    let now = if copy.as_now {
        ", as the book is now"
    } else {
        ""
    };
    format!("{}, {reason}{now}", transactions(copy.transactions))
}

fn render_place(out: &mut String, place: &SecondPlaceView) {
    let had = match &place.reached_at {
        Some(at) => format!("had everything on {}", when(at)),
        None => "has not had everything yet".to_owned(),
    };
    let _ = write!(out, "The second place, {}, {had}", place.book_folder);
    let _ = match &place.trouble {
        Some(reason) => writeln!(out, ". The last try failed: {}.", hindrance(reason)),
        None => writeln!(out, "."),
    };
}

fn render_gone_back(copy: &str, view: &GoneBackView) -> String {
    let book = view.session.book.as_ref();
    let mut out = format!(
        "`{}` is as the copy {copy} has it: {}.\n",
        book.map_or("The book", |book| book.name.as_str()),
        transactions(book.map(|book| book.transaction_count))
    );
    if let Some(kept) = &view.kept {
        let _ = writeln!(out, "As it was until now, it is the copy {}.", kept.name);
    }
    if let Some(folder) = &view.aside {
        let _ = writeln!(out, "The damaged book is kept in {folder}.");
    }
    if view.loose > 0 {
        let _ = writeln!(
            out,
            "{} document(s) were added since. The book does not know them now; their files are \
             still in its folder.",
            view.loose
        );
    }
    render_missing(&mut out, &view.missing);
    out
}

fn render_missing(out: &mut String, missing: &[MissingDocument]) {
    if missing.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "{} document(s) are named in the book, and their files are not there:",
        missing.len()
    );
    for document in missing {
        let _ = match document.title.as_str() {
            "" => writeln!(out, "  {}", document.file_name),
            title => writeln!(out, "  {title} ({})", document.file_name),
        };
    }
}

fn transactions(count: Option<u32>) -> String {
    match count {
        Some(1) => "1 transaction".to_owned(),
        count => format!("{} transactions", count.unwrap_or_default()),
    }
}

/// Why something could not be done, in the engine's own word for it.
fn hindrance(reason: &str) -> &str {
    match reason {
        "full" => "there is no room left on the disk",
        "denied" => "the system does not allow it",
        "damaged" => "the book is damaged",
        "in_use" => "another program has the book open",
        "missing" => "the folder is not there",
        _ => "the disk gave an error",
    }
}

/// How much room something takes, for a terminal.
fn room(kilobytes: u32) -> String {
    if kilobytes < 1_000 {
        format!("{kilobytes} kB")
    } else {
        format!("{:.1} MB", f64::from(kilobytes) / 1_000.0)
    }
}

/// When something was, by the clock on the wall.
fn when(timestamp: &str) -> String {
    timestamp.parse::<Timestamp>().map_or_else(
        |_| timestamp.to_owned(),
        |at| {
            let there = TimeZone::system().to_datetime(at);
            format!("{} {:02}:{:02}", there.date(), there.hour(), there.minute())
        },
    )
}
