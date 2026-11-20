//! The text recognition trial: Windows' own engine against PaddleOCR, on the same pictures.
//!
//!   cargo run --release -p books-reader --features windows-ocr --example ocr-trial -- <folder>...
//!
//! Without `--features windows-ocr`, or on a system other than Windows, only PaddleOCR reads.
//!
//! Each folder holds pictures (`.png` or `.jpg`) beside a JSON file of what each one says, as
//! `books sample-documents --trial` writes them, or as `tools/trial/cord.py` writes CORD v2's
//! receipts. A file of your own needs only `lines`, the text as printed a line at a time, and
//! may add `date_text`, `total_text`, `supplier` and `number`. Nothing leaves this computer.
//!
//! Each engine runs in a process of its own, so that its memory can be measured, and reads
//! every picture. The trial then compares what each read with what the picture says:
//!
//! - the character error rate: the edits that turn the text read into the true text, per true
//!   character, with lines in order from the top of the page (left out where a file holds only
//!   part of the picture's text);
//! - the share of the true words found among the words read;
//! - whether the date, total, supplier and number appear in the text read as printed, leaving
//!   spaces aside;
//! - the time each page took, and the most memory the engine's process used.
//!
//! It prints its tables in Markdown, and writes every picture's results beside the first folder
//! as `ocr-trial.json`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

use books_docs::layout;
use books_reader::ocr::Recogniser;
use books_reader::ocr::paddle::Paddle;
use serde::{Deserialize, Serialize};

/// What a picture says, as its JSON file gives it.
#[derive(Clone, Debug, Default, Deserialize)]
struct Truth {
    lines: Vec<String>,
    /// Whether `lines` hold only part of the picture's text, as CORD's do.
    #[serde(default)]
    partial: bool,
    #[serde(default)]
    locale: Option<String>,
    #[serde(default)]
    look: Option<String>,
    #[serde(default)]
    date_text: Option<String>,
    #[serde(default)]
    total_text: Option<String>,
    #[serde(default)]
    supplier: Option<String>,
    #[serde(default)]
    number: Option<String>,
}

/// A picture to read, and what it says.
struct Item {
    name: String,
    picture: PathBuf,
    truth: Truth,
}

/// What a worker says about one picture.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Loaded { ms: f64 },
    Read { name: String, ms: f64, text: String },
    Failed { name: String, error: String },
    Done { peak_bytes: Option<u64> },
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.first().map(String::as_str) {
        Some("--worker") if arguments.len() >= 3 => work(&arguments[1], &folders(&arguments[2..])),
        Some(_) => compare(&folders(&arguments)),
        None => Err("give one or more folders of pictures with what each says".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ocr-trial: {error}");
            ExitCode::FAILURE
        }
    }
}

fn folders(arguments: &[String]) -> Vec<PathBuf> {
    arguments.iter().map(PathBuf::from).collect()
}

/// The pictures with what each says, in name order.
fn items(folders: &[PathBuf]) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for folder in folders {
        let entries =
            std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !["png", "jpg", "jpeg"].contains(&extension.as_str()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(path.with_extension("json")) else {
                continue;
            };
            let truth: Truth = serde_json::from_str(&text)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            items.push(Item {
                name: path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                picture: path,
                truth,
            });
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(items)
}

/// The folder holding the text recognition models.
fn native_folder() -> Result<PathBuf, String> {
    let mut folders = books_reader::native_folders();
    // An example's program is one folder below the build's own.
    if let Some(build) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent()?.parent().map(Path::to_path_buf))
    {
        folders.push(build);
    }
    folders
        .into_iter()
        .find(|folder| folder.join(books_reader::ocr::paddle::DETECTOR).is_file())
        .ok_or_else(|| "the models are not in place: run `node tools/native/fetch.mjs`".to_owned())
}

fn say(said: &Said) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(
        out,
        "{}",
        serde_json::to_string(said).expect("what a worker says is always JSON")
    );
}

/// A worker: one engine reading every picture, saying what it read as a line of JSON each.
fn work(engine: &str, folders: &[PathBuf]) -> Result<(), String> {
    let items = items(folders)?;
    let started = Instant::now();
    let mut engines: BTreeMap<String, Box<dyn Recogniser>> = BTreeMap::new();

    // Load the engine, and read the first picture once without timing it, so that what is
    // done only once is not counted against each page.
    if let Some(first) = items.first() {
        let reader = engine_for(&mut engines, engine, &first.truth)?;
        let picture = image::open(&first.picture)
            .map_err(|error| format!("{}: {error}", first.picture.display()))?
            .to_rgb8();
        reader
            .recognise(&picture)
            .map_err(|error| error.to_string())?;
    }
    say(&Said::Loaded {
        ms: started.elapsed().as_secs_f64() * 1000.0,
    });

    for item in &items {
        let reader = engine_for(&mut engines, engine, &item.truth)?;
        let picture = match image::open(&item.picture) {
            Ok(picture) => picture.to_rgb8(),
            Err(error) => {
                say(&Said::Failed {
                    name: item.name.clone(),
                    error: error.to_string(),
                });
                continue;
            }
        };
        let started = Instant::now();
        match reader.recognise(&picture) {
            Ok(runs) => {
                let lines =
                    layout::lines_from_runs(runs, picture.width() as f32, picture.height() as f32);
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                let text = lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                say(&Said::Read {
                    name: item.name.clone(),
                    ms,
                    text,
                });
            }
            Err(error) => say(&Said::Failed {
                name: item.name.clone(),
                error: error.to_string(),
            }),
        }
    }
    say(&Said::Done {
        peak_bytes: peak_memory(),
    });
    Ok(())
}

/// The engine for a picture, made the first time it is needed: one for PaddleOCR, and one for
/// each language Windows reads.
fn engine_for<'a>(
    engines: &'a mut BTreeMap<String, Box<dyn Recogniser>>,
    engine: &str,
    truth: &Truth,
) -> Result<&'a dyn Recogniser, String> {
    let language = match engine {
        "paddle" => "any".to_owned(),
        _ => truth.locale.clone().unwrap_or_else(|| "en-US".to_owned()),
    };
    if !engines.contains_key(&language) {
        let made: Box<dyn Recogniser> = match engine {
            "paddle" => {
                Box::new(Paddle::load(&native_folder()?).map_err(|error| error.to_string())?)
            }
            #[cfg(all(windows, feature = "windows-ocr"))]
            "windows" => Box::new(
                books_reader::ocr::windows::WindowsOcr::new(&[language.as_str(), "en-US"])
                    .map_err(|error| error.to_string())?,
            ),
            other => return Err(format!("there is no engine called {other} here")),
        };
        engines.insert(language.clone(), made);
    }
    Ok(engines[&language].as_ref())
}

#[cfg(windows)]
fn peak_memory() -> Option<u64> {
    let process = win32job::utils::get_current_process();
    win32job::utils::get_process_memory_info(process)
        .ok()
        .map(|counters| counters.peak_working_set_size as u64)
}

#[cfg(not(windows))]
fn peak_memory() -> Option<u64> {
    None
}

/// Text as compared: no-break spaces as spaces, each line's spaces closed up to one, and empty
/// lines left out.
fn normalise(text: &str) -> String {
    text.replace('\u{a0}', " ")
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn squash(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// The fewest single-character edits that turn one text into the other.
fn edits(read: &[char], truth: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=truth.len()).collect();
    let mut current = vec![0; truth.len() + 1];
    for (i, a) in read.iter().enumerate() {
        current[0] = i + 1;
        for (j, b) in truth.iter().enumerate() {
            let substitution = previous[j] + usize::from(a != b);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[truth.len()]
}

/// One picture's results for one engine.
#[derive(Clone, Serialize)]
struct Result1 {
    name: String,
    group: String,
    locale: String,
    error_rate: Option<f64>,
    words_found: Option<f64>,
    ms: Option<f64>,
    date: Option<bool>,
    total: Option<bool>,
    supplier: Option<bool>,
    number: Option<bool>,
    failed: Option<String>,
}

fn score(item: &Item, said: Option<&(f64, String)>, failed: Option<&String>) -> Result1 {
    let truth = &item.truth;
    let group = truth.look.clone().unwrap_or_else(|| "other".to_owned());
    let locale = truth.locale.clone().unwrap_or_else(|| "other".to_owned());
    let Some((ms, text)) = said else {
        return Result1 {
            name: item.name.clone(),
            group,
            locale,
            error_rate: None,
            words_found: None,
            ms: None,
            date: None,
            total: None,
            supplier: None,
            number: None,
            failed: Some(failed.cloned().unwrap_or_else(|| "no answer".to_owned())),
        };
    };
    let read: Vec<char> = normalise(text).chars().collect();
    let true_text: Vec<char> = normalise(&truth.lines.join("\n")).chars().collect();
    let squashed = squash(text);
    let mut words_read: BTreeMap<&str, usize> = BTreeMap::new();
    let read_text = normalise(text);
    for word in read_text.split_whitespace() {
        *words_read.entry(word).or_default() += 1;
    }
    let true_joined = normalise(&truth.lines.join("\n"));
    let true_words: Vec<&str> = true_joined.split_whitespace().collect();
    let words_found = true_words
        .iter()
        .filter(|word| match words_read.get_mut(**word) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        })
        .count();
    let found = |field: &Option<String>| {
        field
            .as_ref()
            .map(|field| squashed.contains(&squash(&field.replace('\u{a0}', " "))))
    };
    Result1 {
        name: item.name.clone(),
        group,
        locale,
        error_rate: (!truth.partial && !true_text.is_empty())
            .then(|| edits(&read, &true_text) as f64 / true_text.len() as f64),
        words_found: (!true_words.is_empty()).then(|| words_found as f64 / true_words.len() as f64),
        ms: Some(*ms),
        date: found(&truth.date_text),
        total: found(&truth.total_text),
        supplier: found(&truth.supplier),
        number: found(&truth.number),
        failed: None,
    }
}

/// Runs one engine's worker and scores what it read.
fn trial(engine: &str, folders: &[PathBuf], items: &[Item]) -> Result<Engine1, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut worker = Command::new(program)
        .arg("--worker")
        .arg(engine)
        .args(folders)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = worker.stdout.take().ok_or("the worker has no output")?;
    let mut read = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let (mut load_ms, mut peak) = (0.0, None);
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|error| error.to_string())?;
        match serde_json::from_str::<Said>(&line) {
            Ok(Said::Loaded { ms }) => load_ms = ms,
            Ok(Said::Read { name, ms, text }) => {
                eprint!(".");
                read.insert(name, (ms, text));
            }
            Ok(Said::Failed { name, error }) => {
                eprint!("x");
                failed.insert(name, error);
            }
            Ok(Said::Done { peak_bytes }) => peak = peak_bytes,
            Err(_) => {}
        }
    }
    eprintln!();
    let status = worker.wait().map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("the {engine} worker stopped: {status}"));
    }
    let results = items
        .iter()
        .map(|item| score(item, read.get(&item.name), failed.get(&item.name)))
        .collect();
    Ok(Engine1 {
        engine: engine.to_owned(),
        load_ms,
        peak_bytes: peak,
        results,
    })
}

#[derive(Serialize)]
struct Engine1 {
    engine: String,
    load_ms: f64,
    peak_bytes: Option<u64>,
    results: Vec<Result1>,
}

/// A row of a table: the results of one engine over some pictures.
fn row(label: &str, results: &[&Result1], peak: Option<u64>, load_ms: Option<f64>) -> String {
    let mean = |values: Vec<f64>| {
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
    };
    let share = |pick: fn(&Result1) -> Option<bool>| {
        let asked: Vec<bool> = results.iter().filter_map(|result| pick(result)).collect();
        if asked.is_empty() {
            "–".to_owned()
        } else {
            let found = asked.iter().filter(|found| **found).count();
            format!("{:.0}%", 100.0 * found as f64 / asked.len() as f64)
        }
    };
    let both = {
        let asked: Vec<bool> = results
            .iter()
            .filter_map(|result| Some(result.date? && result.total?))
            .collect();
        if asked.is_empty() {
            "–".to_owned()
        } else {
            let found = asked.iter().filter(|found| **found).count();
            format!("{:.0}%", 100.0 * found as f64 / asked.len() as f64)
        }
    };
    let error_rate = mean(
        results
            .iter()
            .filter_map(|result| result.error_rate)
            .collect(),
    );
    let times: Vec<f64> = results.iter().filter_map(|result| result.ms).collect();
    let slowest = times.iter().copied().fold(0.0, f64::max);
    let failed = results
        .iter()
        .filter(|result| result.failed.is_some())
        .count();
    format!(
        "| {label} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {slowest:.0} | {} | {} |",
        results.len(),
        error_rate.map_or("–".to_owned(), |rate| format!("{:.1}%", rate * 100.0)),
        mean(
            results
                .iter()
                .filter_map(|result| result.words_found)
                .collect()
        )
        .map_or("–".to_owned(), |share| format!("{:.1}%", share * 100.0)),
        share(|result| result.date),
        share(|result| result.total),
        both,
        share(|result| result.supplier),
        share(|result| result.number),
        mean(times).map_or("–".to_owned(), |ms| format!("{ms:.0}")),
        failed,
        match (peak, load_ms) {
            (Some(peak), Some(load)) => format!(
                "{:.0} MB, loaded in {:.1} s",
                peak as f64 / 1_048_576.0,
                load / 1000.0
            ),
            _ => String::new(),
        },
    )
}

const HEAD: &str = "| | Pictures | Character errors | Words found | Date | Total | Date and total | Supplier | Number | ms per page | Slowest ms | Not read | Peak memory |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|";

fn compare(folders: &[PathBuf]) -> Result<(), String> {
    let items = items(folders)?;
    if items.is_empty() {
        return Err("none of the folders holds a picture with a JSON file beside it".to_owned());
    }
    eprintln!("{} pictures.", items.len());
    let engines: Vec<&str> = if cfg!(all(windows, feature = "windows-ocr")) {
        vec!["windows", "paddle"]
    } else {
        vec!["paddle"]
    };
    let mut done = Vec::new();
    for engine in engines {
        eprintln!("Reading with {engine}:");
        done.push(trial(engine, folders, &items)?);
    }

    println!("## All pictures\n\n{HEAD}");
    for engine in &done {
        let all: Vec<&Result1> = engine.results.iter().collect();
        println!(
            "{}",
            row(
                &engine.engine,
                &all,
                engine.peak_bytes,
                Some(engine.load_ms)
            )
        );
    }
    for (title, key) in [("look", 0), ("locale", 1)] {
        let mut groups: Vec<String> = done[0]
            .results
            .iter()
            .map(|result| {
                if key == 0 {
                    result.group.clone()
                } else {
                    result.locale.clone()
                }
            })
            .collect();
        groups.sort();
        groups.dedup();
        println!("\n## By {title}\n\n{HEAD}");
        for group in groups {
            for engine in &done {
                let mine: Vec<&Result1> = engine
                    .results
                    .iter()
                    .filter(|result| {
                        (if key == 0 {
                            &result.group
                        } else {
                            &result.locale
                        }) == &group
                    })
                    .collect();
                println!(
                    "{}",
                    row(&format!("{group}, {}", engine.engine), &mine, None, None)
                );
            }
        }
    }

    let details = folders[0]
        .parent()
        .unwrap_or(&folders[0])
        .join("ocr-trial.json");
    std::fs::write(
        &details,
        serde_json::to_string_pretty(&done).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("{}: {error}", details.display()))?;
    eprintln!("Every picture's results are in {}.", details.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_count_insertions_deletions_and_changes() {
        let chars = |text: &str| text.chars().collect::<Vec<_>>();
        assert_eq!(edits(&chars("Total 84.12"), &chars("Total 84.12")), 0);
        assert_eq!(edits(&chars("Tota1 84.12"), &chars("Total 84.12")), 1);
        assert_eq!(edits(&chars("Total"), &chars("Total 84.12")), 6);
    }
}
