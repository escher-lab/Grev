// The template every report is set with: its title and the lines under it, its table, then
// its notes. books-print hands it the report as JSON, with the paper, which way round the
// page goes and which columns share a page already decided. Edit this file to change how
// every report prints; a test sets it with sample reports, so a change that breaks it fails
// the build.
//
// Text is Hanken Grotesk at 12 pt, the title at 18. The colours are Nordic Light's on paper:
// ink; a muted ink for what is secondary; the negative colour for figures below nought, which
// are in brackets too, so a print in black and white still shows them; and a hairline
// between rows. Totals are strong over a thin ink line, and an ink rule heads the table.

#let report = json("/report.json")

#let ink = rgb("#000000")
#let muted = rgb("#4f4f4a")
#let negative = rgb("#a32c22")
#let hairline = rgb("#c9c9c3")

#set document(title: report.title)
#set page(
  paper: report.paper,
  flipped: report.flipped,
  margin: (x: 16mm, top: 16mm, bottom: 24mm),
  footer: context {
    let pages = counter(page).final().first()
    let current = counter(page).get().first()
    set text(fill: muted)
    report.footer.replace("{page}", str(current)).replace("{pages}", str(pages))
  },
)
#set text(font: "Hanken Grotesk", size: 12pt, fill: ink, hyphenate: false)
#set par(leading: 0.6em)

#block(below: 16pt, {
  text(size: 18pt, weight: 650, report.title)
  for line in report.lines {
    linebreak()
    text(fill: muted, line)
  }
})

// A width as books-print gives it: `auto`, or a share of the room left, such as `2.5fr`.
#let width-of(spec) = if spec == "auto" { auto } else { float(spec.trim("fr", at: end)) * 1fr }

// One cell's text: a total strong throughout, a group's name strong, a figure below nought
// in the negative colour, and a name indented by how far down the tree it is.
#let cell-content(row, cell, first) = {
  let strong = row.style == "total" or (row.style == "group" and first)
  let body = text(
    weight: if strong { 650 } else { 400 },
    fill: if cell.negative { negative } else { ink },
    cell.text,
  )
  if first and row.depth > 0 { pad(left: row.depth * 1.25em, body) } else { body }
}

#for (number, part) in report.parts.enumerate() {
  if number > 0 { pagebreak() }
  let columns = part.columns
  let figure = columns.map(index => report.columns.at(index).figure)
  let place = at => if figure.at(at) { right + horizon } else { left + horizon }
  let heads = columns
    .enumerate()
    .map(((at, index)) => table.cell(
      align: place(at),
      text(weight: 650, report.columns.at(index).head),
    ))
  let groups = part.groups.map(group => table.cell(
    colspan: group.span,
    align: center + horizon,
    if group.head != none { text(weight: 650, group.head) },
  ))
  let body = ()
  for (at-row, row) in report.rows.enumerate() {
    if row.style == "section" {
      body.push(table.cell(
        colspan: columns.len(),
        inset: (left: 0pt, right: 0pt, top: 14pt, bottom: 5pt),
        text(size: 13.5pt, weight: 650, row.cells.first().text),
      ))
    } else {
      // A line over each row; the first row's would cover the rule under the heads.
      if at-row > 0 {
        body.push(table.hline(stroke: if row.style == "total" { 0.75pt + ink } else { 0.5pt + hairline }))
      }
      for (at, index) in columns.enumerate() {
        body.push(table.cell(align: place(at), cell-content(row, row.cells.at(index), at == 0)))
      }
    }
  }
  // The outer columns' text lines up with the title and the page's margins.
  let last = columns.len() - 1
  table(
    columns: part.widths.map(width-of),
    stroke: none,
    inset: (x, y) => (
      left: if x == 0 { 0pt } else { 6pt },
      right: if x == last { 0pt } else { 6pt },
      y: 5pt,
    ),
    table.header(..groups, ..heads, table.hline(stroke: 1.5pt + ink)),
    ..body,
  )
}

#if report.notes.len() > 0 {
  v(10pt)
  for note in report.notes {
    block(above: 6pt, below: 6pt, note)
  }
}
