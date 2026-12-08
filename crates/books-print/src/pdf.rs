//! A report as a PDF, set by Typst.
//!
//! The report goes to the template as JSON with how it is laid out already decided here: the
//! paper and which way round it goes, and which columns share a page. Text is 12 pt whatever
//! the table's width; a table too wide for the page even on its side is set in parts, each
//! with the names again and as many of the other columns as fit, one part after another.

use books_app::PrintFailure;
use books_app::api::{Paper, PrintedColumnKind, PrintedReport, PrintedRowStyle};
use serde::Serialize;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use crate::measure::ems;

/// The template every report is set with.
pub const TEMPLATE: &str = include_str!("../templates/report.typ");

/// Hanken Grotesk, upright and italic, each a variable font with every weight.
const FONTS: [&[u8]; 2] = [
    include_bytes!("../fonts/HankenGrotesk[wght].ttf"),
    include_bytes!("../fonts/HankenGrotesk-Italic[wght].ttf"),
];

/// Where the report's JSON is found by the template, the one file it may read.
const DATA: &str = "report.json";

/// The type's size, and the room around each cell's text, in points, as the template sets
/// them.
const SIZE: f64 = 12.0;
const CELL_SIDES: f64 = 12.0;
const INDENT: f64 = 1.25 * SIZE;
/// The page's margins at either side, 16 mm each.
const MARGINS: f64 = 2.0 * 16.0 * 72.0 / 25.4;
/// A column of words narrower than this keeps to one line; a wider one may wrap, down to it.
const NARROWEST_WRAP: f64 = 120.0;
/// The most a column of words asks for before it wraps.
const WIDEST_WANT: f64 = 280.0;

pub(crate) struct Typesetter {
    pub(crate) library: LazyHash<Library>,
    pub(crate) book: LazyHash<FontBook>,
    pub(crate) fonts: Vec<Font>,
    template: Source,
}

impl Typesetter {
    pub(crate) fn new() -> Self {
        let fonts: Vec<Font> = FONTS
            .iter()
            .flat_map(|bytes| Font::iter(Bytes::new(*bytes)))
            .collect();
        let path = VirtualPath::new("/report.typ").expect("a plain path");
        let id = FileId::new(RootedPath::new(VirtualRoot::Project, path));
        Self {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            template: Source::new(id, TEMPLATE.to_owned()),
        }
    }

    /// The report set as a PDF, and how many pages it took.
    pub(crate) fn set(&self, report: &PrintedReport) -> Result<(Vec<u8>, usize), PrintFailure> {
        let data = serde_json::to_vec(&layout(report))
            .map_err(|error| PrintFailure::new(error.to_string()))?;
        let sheet = Sheet {
            setter: self,
            data: Bytes::new(data),
        };
        let document = typst::compile::<PagedDocument>(&sheet)
            .output
            .map_err(|errors| failure(&errors))?;
        let pdf = typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default())
            .map_err(|errors| failure(&errors))?;
        let pages = document.pages().len();
        // Typst keeps what it worked out in case it is asked again; what the last few
        // reports did not use goes, so a long session does not grow without end.
        comemo::evict(8);
        Ok((pdf, pages))
    }
}

pub(crate) fn failure(errors: &[typst::diag::SourceDiagnostic]) -> PrintFailure {
    PrintFailure::new(
        errors
            .iter()
            .map(|error| error.message.to_string())
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// What Typst sees: the template, the report, and the typeface. Nothing else.
struct Sheet<'a> {
    setter: &'a Typesetter,
    data: Bytes,
}

impl World for Sheet<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.setter.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.setter.book
    }

    fn main(&self) -> FileId {
        self.setter.template.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.setter.template.id() {
            Ok(self.setter.template.clone())
        } else {
            Err(not_found(id))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.get();
        if matches!(path.root(), VirtualRoot::Project) && path.vpath().get_without_slash() == DATA {
            Ok(self.data.clone())
        } else {
            Err(not_found(id))
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.setter.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

pub(crate) fn not_found(id: FileId) -> FileError {
    FileError::NotFound(id.get().vpath().get_without_slash().into())
}

/// The report as the template takes it.
#[derive(Serialize)]
struct Laid<'a> {
    title: &'a str,
    lines: &'a [String],
    notes: &'a [String],
    footer: &'a str,
    paper: &'static str,
    flipped: bool,
    columns: Vec<LaidColumn<'a>>,
    parts: Vec<Part>,
    rows: Vec<LaidRow<'a>>,
}

#[derive(Serialize)]
struct LaidColumn<'a> {
    head: &'a str,
    figure: bool,
}

/// Columns set together, across one page.
#[derive(Serialize, Debug, PartialEq)]
struct Part {
    /// The columns, by their place among the report's.
    columns: Vec<usize>,
    /// Each one's width for Typst: `auto`, or a share of what is left, such as `2.5fr`.
    widths: Vec<String>,
    /// The heads over runs of these columns, where the report has any.
    groups: Vec<Group>,
}

#[derive(Serialize, Debug, PartialEq)]
struct Group {
    span: usize,
    head: Option<String>,
}

#[derive(Serialize)]
struct LaidRow<'a> {
    style: PrintedRowStyle,
    depth: u32,
    cells: Vec<LaidCell<'a>>,
}

#[derive(Serialize)]
struct LaidCell<'a> {
    text: &'a str,
    negative: bool,
}

/// How a column's width is settled: as wide as what it holds, or able to wrap.
#[derive(Clone, Copy, Debug)]
struct Width {
    /// The width it takes on one line, in points.
    natural: f64,
    /// For a column that may wrap, the narrowest it is made.
    wraps_to: Option<f64>,
}

impl Width {
    fn least(self) -> f64 {
        self.wraps_to.unwrap_or(self.natural)
    }
}

fn layout(report: &PrintedReport) -> Laid<'_> {
    let widths = column_widths(report);
    let (portrait, landscape) = match report.paper {
        Paper::A4 => (595.28 - MARGINS, 841.89 - MARGINS),
        Paper::UsLetter => (612.0 - MARGINS, 792.0 - MARGINS),
    };
    let least: f64 = widths.iter().map(|width| width.least()).sum();
    let flipped = least > portrait;
    let room = if flipped { landscape } else { portrait };
    let parts = parts(report, &widths, room);
    Laid {
        title: &report.title,
        lines: &report.lines,
        notes: &report.notes,
        footer: &report.footer,
        paper: match report.paper {
            Paper::A4 => "a4",
            Paper::UsLetter => "us-letter",
        },
        flipped,
        columns: report
            .columns
            .iter()
            .map(|column| LaidColumn {
                head: &column.head,
                figure: column.kind == PrintedColumnKind::Figure,
            })
            .collect(),
        parts,
        rows: report
            .rows
            .iter()
            .map(|row| LaidRow {
                style: row.style,
                depth: row.depth,
                cells: row
                    .cells
                    .iter()
                    .map(|cell| LaidCell {
                        text: &cell.text,
                        negative: cell.negative,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// How wide each column wants to be: its head and every cell on one line, a name indented by
/// its depth. A section's name spans the table, so it does not count.
fn column_widths(report: &PrintedReport) -> Vec<Width> {
    report
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let mut natural = ems(&column.head, true) * SIZE;
            for row in &report.rows {
                if row.style == PrintedRowStyle::Section {
                    continue;
                }
                let Some(cell) = row.cells.get(index) else {
                    continue;
                };
                let strong = matches!(row.style, PrintedRowStyle::Total | PrintedRowStyle::Group);
                let indent = if index == 0 {
                    f64::from(row.depth) * INDENT
                } else {
                    0.0
                };
                natural = natural.max(ems(&cell.text, strong) * SIZE + indent);
            }
            let natural = natural + CELL_SIDES;
            // The first column of words names each row; it takes what room is left, so the
            // figures line up at the right of the page.
            let wraps = column.kind == PrintedColumnKind::Text
                && (index == 0 || natural > NARROWEST_WRAP + CELL_SIDES);
            Width {
                natural,
                wraps_to: wraps.then(|| natural.min(NARROWEST_WRAP + CELL_SIDES)),
            }
        })
        .collect()
}

/// The columns set together on each page: all of them if they fit; otherwise the columns of
/// words before the first figure on every page, with as many of the rest as fit beside them.
fn parts(report: &PrintedReport, widths: &[Width], room: f64) -> Vec<Part> {
    let count = report.columns.len();
    let least: f64 = widths.iter().map(|width| width.least()).sum();
    if least <= room || count == 0 {
        return vec![part(report, widths, (0..count).collect())];
    }
    let kept = report
        .columns
        .iter()
        .position(|column| column.kind == PrintedColumnKind::Figure)
        .unwrap_or(1)
        .max(1);
    let kept_width: f64 = widths[..kept].iter().map(|width| width.least()).sum();
    let mut parts = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut used = kept_width;
    for index in kept..count {
        let width = widths[index].least();
        if !current.is_empty() && used + width > room {
            parts.push(part(
                report,
                widths,
                (0..kept).chain(current.drain(..)).collect(),
            ));
            used = kept_width;
        }
        current.push(index);
        used += width;
    }
    if !current.is_empty() {
        parts.push(part(report, widths, (0..kept).chain(current).collect()));
    }
    parts
}

fn part(report: &PrintedReport, widths: &[Width], columns: Vec<usize>) -> Part {
    let shares: Vec<String> = columns
        .iter()
        .map(|&index| {
            let width = widths[index];
            match width.wraps_to {
                Some(_) => format!("{:.1}fr", width.natural.min(WIDEST_WANT) / 100.0),
                None => "auto".to_owned(),
            }
        })
        .collect();
    let grouped = columns
        .iter()
        .any(|&index| report.columns[index].group.is_some());
    let mut groups: Vec<Group> = Vec::new();
    if grouped {
        for &index in &columns {
            let head = report.columns[index].group.clone();
            match groups.last_mut() {
                Some(last) if last.head.is_some() && last.head == head => last.span += 1,
                _ => groups.push(Group { span: 1, head }),
            }
        }
    }
    Part {
        columns,
        widths: shares,
        groups,
    }
}

#[cfg(test)]
mod tests {
    use books_app::api::{PrintedCell, PrintedColumn, PrintedRow};

    use super::*;

    fn report(figures: usize) -> PrintedReport {
        let mut columns = vec![PrintedColumn {
            head: "Account".to_owned(),
            group: None,
            kind: PrintedColumnKind::Text,
        }];
        columns.extend((0..figures).map(|month| PrintedColumn {
            head: format!("Month {}", month + 1),
            group: None,
            kind: PrintedColumnKind::Figure,
        }));
        let cell = |text: &str| PrintedCell {
            text: text.to_owned(),
            negative: false,
            amount: None,
            date: None,
        };
        PrintedReport {
            title: "Income statement".to_owned(),
            lines: Vec::new(),
            columns,
            rows: vec![PrintedRow {
                style: PrintedRowStyle::Plain,
                depth: 1,
                account: Some("Expenses:Groceries".to_owned()),
                cells: std::iter::once(cell("Groceries"))
                    .chain((0..figures).map(|_| cell("(12,345.67)")))
                    .collect(),
            }],
            notes: Vec::new(),
            footer: String::new(),
            paper: Paper::A4,
        }
    }

    #[test]
    fn a_narrow_table_stands_upright_with_every_column_together() {
        let printed = report(2);
        let laid = layout(&printed);
        assert!(!laid.flipped);
        assert_eq!(laid.parts.len(), 1);
        assert_eq!(laid.parts[0].columns, vec![0, 1, 2]);
        assert!(laid.parts[0].widths[0].ends_with("fr"));
        assert_eq!(laid.parts[0].widths[1], "auto");
    }

    #[test]
    fn a_wider_one_turns_on_its_side() {
        let printed = report(6);
        let laid = layout(&printed);
        assert!(laid.flipped);
        assert_eq!(laid.parts.len(), 1);
    }

    #[test]
    fn twelve_months_and_a_total_are_set_in_parts_each_with_the_names() {
        let printed = report(13);
        let laid = layout(&printed);
        assert!(laid.flipped);
        assert!(laid.parts.len() >= 2, "{:?}", laid.parts);
        for part in &laid.parts {
            assert_eq!(part.columns[0], 0);
            assert!(part.columns.len() >= 2);
        }
        let shown: Vec<usize> = laid
            .parts
            .iter()
            .flat_map(|part| part.columns[1..].iter().copied())
            .collect();
        assert_eq!(shown, (1..=13).collect::<Vec<_>>());
    }

    #[test]
    fn heads_over_runs_of_columns_are_grouped() {
        let mut printed = report(3);
        for (index, column) in printed.columns.iter_mut().enumerate().skip(1) {
            column.group = Some(if index < 3 { "January" } else { "February" }.to_owned());
        }
        let laid = layout(&printed);
        assert_eq!(
            laid.parts[0].groups,
            vec![
                Group {
                    span: 1,
                    head: None
                },
                Group {
                    span: 2,
                    head: Some("January".to_owned())
                },
                Group {
                    span: 1,
                    head: Some("February".to_owned())
                },
            ]
        );
    }
}
