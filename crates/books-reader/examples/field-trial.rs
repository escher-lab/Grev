//! How well the field rules pick out a document's date, total, supplier, number and kind, on the
//! made-up documents `books sample-documents --trial` writes, each read two ways: from the text
//! its PDF carries, and from its picture by text recognition.
//!
//!   cargo run --release -p books-reader --example field-trial -- <folder>
//!
//! Each document's JSON file says what it truly says. The trial prints, for each way of
//! reading and each look, how often each field came out exactly right, and lists the misses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use books_docs::fields::{self, Context, Fields};
use books_docs::layout;
use books_docs::reading::{PageText, Reading, TextSource};
use books_reader::ocr::Recogniser;
use books_reader::ocr::paddle::Paddle;
use books_reader::pdf;
use serde::Deserialize;

#[derive(Deserialize)]
struct Truth {
    locale: String,
    look: String,
    kind: String,
    supplier: String,
    date: String,
    total: String,
    #[serde(default)]
    number: Option<String>,
}

/// One field's result: right, wrong, or not found.
#[derive(Default)]
struct Tally {
    right: u32,
    asked: u32,
}

fn native_folder() -> Result<PathBuf, String> {
    let mut folders = books_reader::native_folders();
    if let Some(build) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent()?.parent().map(Path::to_path_buf))
    {
        folders.push(build);
    }
    folders
        .into_iter()
        .find(|folder| folder.join(books_reader::ocr::paddle::DETECTOR).is_file())
        .ok_or_else(|| {
            "the native files are not in place: run `node tools/native/fetch.mjs`".to_owned()
        })
}

fn reading_of(pages: Vec<PageText>) -> Reading {
    Reading {
        page_count: pages.len() as u32,
        pages,
        engine: None,
        invoice: None,
        pictures: Vec::new(),
    }
}

fn from_pdf(bytes: &[u8], folder: &Path) -> Result<Reading, String> {
    let pdfium = pdf::pdfium(&[folder.to_path_buf()]).map_err(|error| error.to_string())?;
    let document = pdf::open(pdfium, bytes).map_err(|error| error.to_string())?;
    let mut pages = Vec::new();
    for page in document.pages().iter() {
        let (width, height, lines) = pdf::page_text(&page).map_err(|error| error.to_string())?;
        pages.push(PageText {
            width,
            height,
            source: TextSource::Embedded,
            lines,
        });
    }
    Ok(reading_of(pages))
}

fn from_picture(path: &Path, engine: &Paddle) -> Result<Reading, String> {
    let picture = image::open(path)
        .map_err(|error| error.to_string())?
        .to_rgb8();
    let runs = engine
        .recognise(&picture)
        .map_err(|error| error.to_string())?;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    Ok(reading_of(vec![PageText {
        width,
        height,
        source: TextSource::Recognised,
        lines: layout::lines_from_runs(runs, width, height),
    }]))
}

fn found(field: &Option<fields::Found<String>>) -> String {
    field
        .as_ref()
        .map_or_else(|| "(nothing)".to_owned(), |found| found.value.clone())
}

fn main() -> ExitCode {
    let Some(folder) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("field-trial: give the folder of made-up documents");
        return ExitCode::FAILURE;
    };
    let native = match native_folder() {
        Ok(native) => native,
        Err(error) => {
            eprintln!("field-trial: {error}");
            return ExitCode::FAILURE;
        }
    };
    let engine = match Paddle::load(&native) {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("field-trial: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut documents: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    documents.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "json")
    });
    documents.sort();

    // For each way of reading and each group: each field's tally.
    let mut tallies: BTreeMap<(String, String), BTreeMap<&str, Tally>> = BTreeMap::new();
    let mut misses = Vec::new();
    let today = jiff::ZonedDateTime::now().date();
    for path in &documents {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(truth) = serde_json::from_str::<Truth>(&text) else {
            continue;
        };
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut readings = Vec::new();
        if let Ok(bytes) = std::fs::read(path.with_extension("pdf"))
            && let Ok(reading) = from_pdf(&bytes, &native)
        {
            readings.push(("PDF text".to_owned(), reading));
        }
        for extension in ["png", "jpg"] {
            let picture = path.with_extension(extension);
            if picture.is_file()
                && let Ok(reading) = from_picture(&picture, &engine)
            {
                readings.push((format!("Recognised, {}", truth.look), reading));
            }
        }
        for (way, reading) in readings {
            let fields: Fields = fields::fields(
                &reading,
                &Context {
                    locale: &truth.locale,
                    today,
                    known: &|_| None,
                    currencies: &[],
                },
            );
            let checks = [
                ("Date", truth.date.clone(), found(&fields.issued_on)),
                ("Total", truth.total.clone(), found(&fields.total)),
                ("Supplier", truth.supplier.clone(), found(&fields.supplier)),
                (
                    "Number",
                    truth.number.clone().unwrap_or_default(),
                    found(&fields.number),
                ),
                (
                    "Kind",
                    // A printed invoice and an e-invoice are both invoices.
                    if truth.kind == "receipt" {
                        "receipt".to_owned()
                    } else {
                        "invoice".to_owned()
                    },
                    found(&fields.kind),
                ),
            ];
            for group in [
                (way.clone(), "all".to_owned()),
                (way.clone(), truth.locale.clone()),
                (way.clone(), truth.kind.clone()),
            ] {
                let tally = tallies.entry(group).or_default();
                for (field, wanted, got) in &checks {
                    if wanted.is_empty() {
                        continue;
                    }
                    let entry = tally.entry(field).or_default();
                    entry.asked += 1;
                    if wanted == got {
                        entry.right += 1;
                    }
                }
            }
            for (field, wanted, got) in &checks {
                if !wanted.is_empty() && wanted != got {
                    misses.push(format!("{name} ({way}): {field} read {got}, not {wanted}"));
                }
            }
        }
        eprint!(".");
    }
    eprintln!();

    println!("| Read | Of | Documents | Date | Total | Supplier | Number | Kind |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|");
    for ((way, group), tally) in &tallies {
        let share = |field: &str| {
            tally.get(field).map_or("–".to_owned(), |tally| {
                format!(
                    "{:.0}%",
                    100.0 * f64::from(tally.right) / f64::from(tally.asked.max(1))
                )
            })
        };
        let documents = tally.get("Total").map_or(0, |tally| tally.asked);
        println!(
            "| {way} | {group} | {documents} | {} | {} | {} | {} | {} |",
            share("Date"),
            share("Total"),
            share("Supplier"),
            share("Number"),
            share("Kind")
        );
    }
    println!("\n{} misses:", misses.len());
    for miss in &misses {
        println!("- {miss}");
    }
    ExitCode::SUCCESS
}
