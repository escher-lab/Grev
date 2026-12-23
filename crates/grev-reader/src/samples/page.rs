//! A page of made-up text, laid out a row at a time and written as a PDF in the standard fonts
//! every PDF reader has, so that nothing needs to be embedded.

use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Regular,
    Bold,
    /// The fixed-width face of till printers.
    Mono,
    MonoBold,
}

impl Font {
    const ALL: [Font; 4] = [Font::Regular, Font::Bold, Font::Mono, Font::MonoBold];

    fn base_font(self) -> &'static [u8] {
        match self {
            Font::Regular => b"Helvetica",
            Font::Bold => b"Helvetica-Bold",
            Font::Mono => b"Courier",
            Font::MonoBold => b"Courier-Bold",
        }
    }

    fn resource(self) -> &'static [u8] {
        match self {
            Font::Regular => b"F1",
            Font::Bold => b"F2",
            Font::Mono => b"F3",
            Font::MonoBold => b"F4",
        }
    }

    /// How wide `text` is at `size` points, from the fonts' published widths.
    pub fn width(self, text: &str, size: f32) -> f32 {
        let thousandths: u32 = text
            .chars()
            .map(|ch| match self {
                Font::Mono | Font::MonoBold => 600,
                Font::Regular => glyph_width(ch, &HELVETICA),
                Font::Bold => glyph_width(ch, &HELVETICA_BOLD),
            })
            .sum();
        thousandths as f32 * size / 1000.0
    }
}

/// Helvetica's widths, in thousandths of the size, for the characters from space to tilde.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

const HELVETICA_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

fn glyph_width(ch: char, widths: &[u16; 95]) -> u32 {
    let ch = match ch {
        '\u{a0}' => ' ',
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'À' | 'Á' | 'Â' | 'Ä' => 'A',
        'Ç' => 'C',
        'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'Ö' | 'Ô' => 'O',
        'Ü' | 'Û' => 'U',
        other => other,
    };
    match ch {
        ' '..='~' => u32::from(widths[ch as usize - 32]),
        'ß' => 611,
        '°' => 400,
        _ => 556,
    }
}

/// Text in the Windows-1252 encoding the standard fonts use here. Characters it lacks become
/// question marks.
fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| match ch {
            ' '..='~' | '\u{a0}'..='ÿ' => ch as u8,
            '€' => 0x80,
            '‚' => 0x82,
            '„' => 0x84,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            'Œ' => 0x8C,
            'œ' => 0x9C,
            _ => b'?',
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// The text starts at the cell's place.
    Left,
    /// The text ends at the cell's place.
    Right,
    /// The text is centred on the cell's place.
    Centre,
}

/// Text placed on a row.
#[derive(Clone, Debug)]
pub struct Cell {
    text: String,
    at: f32,
    align: Align,
    font: Font,
    size: f32,
}

impl Cell {
    pub fn new(text: &str, at: f32, align: Align, font: Font, size: f32) -> Self {
        Self {
            text: text.to_owned(),
            at,
            align,
            font,
            size,
        }
    }

    fn left(&self) -> f32 {
        let width = self.font.width(&self.text, self.size);
        match self.align {
            Align::Left => self.at,
            Align::Right => self.at - width,
            Align::Centre => self.at - width / 2.0,
        }
    }
}

/// A row of cells, read from left to right.
#[derive(Clone, Debug)]
pub struct Row {
    cells: Vec<Cell>,
}

impl Row {
    pub fn new(cells: Vec<Cell>) -> Self {
        Self { cells }
    }

    pub fn single(cell: Cell) -> Self {
        Self::new(vec![cell])
    }

    pub fn pair(first: Cell, second: Cell) -> Self {
        Self::new(vec![first, second])
    }

    fn height(&self) -> f32 {
        self.cells.iter().map(|cell| cell.size).fold(0.0, f32::max) * 1.3
    }
}

enum Item {
    Row(Row),
    Gap(f32),
    Rule,
}

/// A page laid out from the top down.
pub struct Page {
    width: f32,
    top: f32,
    items: Vec<Item>,
}

/// The space above and below a ruled line.
const RULE: f32 = 8.0;

impl Page {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            top: 18.0,
            items: Vec::new(),
        }
    }

    pub fn top_margin(&mut self, points: f32) {
        self.top = points;
    }

    pub fn row(&mut self, row: Row) {
        self.items.push(Item::Row(row));
    }

    pub fn gap(&mut self, points: f32) {
        self.items.push(Item::Gap(points));
    }

    pub fn rule(&mut self) {
        self.items.push(Item::Rule);
    }

    /// The text as printed, a row at a time, with each row's cells joined by a space.
    pub fn lines(&self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Row(row) => Some(
                    row.cells
                        .iter()
                        .map(|cell| cell.text.replace('\u{a0}', " ").trim().to_owned())
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                _ => None,
            })
            .collect()
    }

    /// How tall the page's rows are with its margins.
    pub fn natural_height(&self) -> f32 {
        self.top
            + 18.0
            + self
                .items
                .iter()
                .map(|item| match item {
                    Item::Row(row) => row.height(),
                    Item::Gap(points) => *points,
                    Item::Rule => RULE,
                })
                .sum::<f32>()
    }

    /// The page as a one-page PDF `height` points tall, carrying the `attached` files.
    pub fn pdf(&self, height: f32, attached: &[(&str, &[u8])]) -> Vec<u8> {
        let mut pdf = Pdf::new();
        let (catalog, tree, page, content) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4));
        let font_ids = [Ref::new(5), Ref::new(6), Ref::new(7), Ref::new(8)];

        let mut specs = Vec::new();
        for (index, (name, bytes)) in attached.iter().enumerate() {
            let file = Ref::new(20 + 2 * index as i32);
            let spec = Ref::new(21 + 2 * index as i32);
            pdf.embedded_file(file, bytes);
            pdf.file_spec(spec)
                .path(Str(name.as_bytes()))
                .embedded_file(file);
            specs.push((*name, spec));
        }
        {
            let mut root = pdf.catalog(catalog);
            root.pages(tree);
            if !specs.is_empty() {
                let mut names = root.names();
                let mut files = names.embedded_files();
                let mut entries = files.names();
                for (name, spec) in &specs {
                    entries.insert(Str(name.as_bytes()), *spec);
                }
            }
        }
        pdf.pages(tree).kids([page]).count(1);
        {
            let mut sheet = pdf.page(page);
            sheet
                .media_box(Rect::new(0.0, 0.0, self.width, height))
                .parent(tree)
                .contents(content);
            let mut resources = sheet.resources();
            let mut fonts = resources.fonts();
            for (font, id) in Font::ALL.iter().zip(font_ids) {
                fonts.pair(Name(font.resource()), id);
            }
        }
        for (font, id) in Font::ALL.iter().zip(font_ids) {
            pdf.type1_font(id)
                .base_font(Name(font.base_font()))
                .encoding_predefined(Name(b"WinAnsiEncoding"));
        }

        let mut drawing = Content::new();
        let mut cursor = self.top;
        for item in &self.items {
            match item {
                Item::Row(row) => {
                    let row_height = row.height();
                    for cell in &row.cells {
                        let baseline = height - cursor - cell.size;
                        drawing.begin_text();
                        drawing.set_font(Name(cell.font.resource()), cell.size);
                        drawing.next_line(cell.left(), baseline);
                        drawing.show(Str(&win_ansi(&cell.text)));
                        drawing.end_text();
                    }
                    cursor += row_height;
                }
                Item::Gap(points) => cursor += points,
                Item::Rule => {
                    let y = height - cursor - RULE / 2.0;
                    drawing.set_line_width(0.6);
                    drawing.move_to(12.0, y);
                    drawing.line_to(self.width - 12.0, y);
                    drawing.stroke();
                    cursor += RULE;
                }
            }
        }
        pdf.stream(content, &drawing.finish());
        pdf.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_measured_with_the_fonts_own_widths() {
        // "Total" in Helvetica: 611 + 556 + 278 + 556 + 222 thousandths.
        assert!((Font::Regular.width("Total", 10.0) - 22.23).abs() < 0.01);
        assert_eq!(Font::Mono.width("84.12", 10.0), 30.0);
        assert!(Font::Bold.width("Total", 10.0) > Font::Regular.width("Total", 10.0));
    }

    #[test]
    fn text_is_encoded_for_the_standard_fonts() {
        assert_eq!(win_ansi("Café 5 €"), b"Caf\xe9 5 \x80");
        assert_eq!(win_ansi("ß→"), b"\xdf?");
    }
}
