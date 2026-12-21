// The template Books sets its letters to contacts with: a statement of account, and a reminder
// of what is overdue. books-print hands it the letter as JSON in `/letter.json`, every word
// and figure already written out in the letter's language, and the business's logo, where it
// has one, at the path the JSON names. Nothing else can be read: no other file, no package,
// and no clock.
//
// The first page follows the window envelope its paper is sent in, as an invoice's does. On
// A4 that is DIN 5008 form B: the return line and the address 45 mm from the top, 20 mm in.
// On US Letter it is a No. 10 window envelope: the address 2 in from the top, 7/8 in in. The
// facts sit to the right of the address, ending where the table's figures do.
//
// Text is Hanken Grotesk: 11 pt for the body, 10 pt for the footer and the return line, and
// nothing smaller. The colours are Nordic Light's on paper: ink, a muted ink for labels and
// what is secondary, and a hairline between rows. Totals are strong over a thin ink line, and
// an ink rule heads the table.

#let letter = json("/letter.json")

#let ink = rgb("#000000")
#let muted = rgb("#4f4f4a")
#let hairline = rgb("#c9c9c3")

#let us = letter.paper == "us-letter"
#let page-width = if us { 215.9mm } else { 210mm }
#let left-margin = if us { 22mm } else { 25mm }
#let right-margin = if us { 19mm } else { 20mm }
#let top-margin = if us { 19mm } else { 20mm }
// Where the letterhead, the address the window shows, and the facts begin, from the page's
// top; and where the letter's own title begins.
#let head-top = if us { 12.7mm } else { 12mm }
#let address-top = if us { 50.8mm } else { 62.7mm }
#let facts-left = if us { 115mm } else { 110mm }
#let facts-top = if us { 50.8mm } else { 50mm }
#let facts-width = page-width - right-margin - facts-left
#let body-top = if us { 92mm } else { 98mm }

// Parts set one after another with a dot between them, each kept whole on its line, and each
// dot kept with the part before it, so that no line starts with one.
#let kept-whole(parts, gap) = {
  let last = parts.len() - 1
  let kept = parts.enumerate().map(((at, part)) => box(if at < last { part + "\u{a0}·" } else { part }))
  kept.join(gap)
}

#set document(title: letter.title, author: letter.seller.name)
#set text(font: "Hanken Grotesk", size: 11pt, fill: ink, lang: letter.language, hyphenate: false)
#set par(leading: 0.6em)
#set page(
  paper: letter.paper,
  margin: (left: left-margin, right: right-margin, top: top-margin, bottom: 30mm),
  footer: context {
    let pages = counter(page).final().first()
    let current = counter(page).get().first()
    set text(size: 10pt, fill: muted)
    grid(
      columns: (1fr, auto),
      column-gutter: 16pt,
      kept-whole(letter.footer.map(fact => fact.label + " " + fact.value), "   "),
      letter.page.replace("{page}", str(current)).replace("{pages}", str(pages)),
    )
  },
)

// Something placed on the first page at a point measured from the page's own edges.
#let at(x, y, body) = place(top + left, dx: x - left-margin, dy: y - top-margin, body)

// The logo, as tall as the letterhead allows and no wider than the facts beneath it.
#let logo(path) = context {
  let tall = image(path, height: 22mm)
  if measure(tall).width > facts-width { image(path, width: facts-width) } else { tall }
}

// The first page's head: the letterhead, the address in the envelope's window, and the facts.
#block(width: 100%, height: body-top - top-margin, {
  let head-width = if letter.logo == none { page-width - right-margin - left-margin } else {
    facts-left - left-margin - 8mm
  }
  at(left-margin, head-top, block(width: head-width, {
    text(size: 16pt, weight: 650, letter.seller.name)
    for line in letter.seller.address {
      linebreak()
      text(fill: muted, line)
    }
  }))
  if letter.logo != none {
    at(facts-left, head-top, block(width: facts-width, align(right + top, logo(letter.logo))))
  }
  // DIN 5008's return line, at the foot of the zone above the address.
  if not us and letter.return_address != "" {
    at(left-margin, 45mm, block(width: 80mm, height: 16mm, align(left + bottom, {
      set par(leading: 0.4em)
      text(size: 10pt, fill: muted, kept-whole(letter.return_address.split(" · "), " "))
    })))
  }
  at(left-margin, address-top, block(width: 80mm, {
    set par(leading: 0.45em)
    letter.buyer.name
    if letter.buyer.contact != "" {
      linebreak()
      letter.buyer.contact
    }
    for line in letter.buyer.address {
      linebreak()
      line
    }
  }))
  at(facts-left, facts-top, block(width: facts-width, align(right, grid(
    columns: (auto, auto),
    align: left,
    column-gutter: 12pt,
    row-gutter: 6pt,
    ..letter.facts.map(fact => (text(fill: muted, fact.label), fact.value)).flatten(),
  ))))
})

#block(below: 14pt, text(size: 18pt, weight: 650, letter.title))

// What comes before the table, a paragraph each.
#for paragraph in letter.opening {
  block(above: 0pt, below: 9pt, paragraph)
}

// The table: what the letter lists, figures to the right, and one column, `wide`, taking the
// room the rest leave. A row that stands out, such as the balance brought forward, is strong.
// The heads come again at the top of every page it runs on to.
#let last = letter.heads.len() - 1
#let rows = ()
#for (number, row) in letter.rows.enumerate() {
  if number > 0 { rows.push(table.hline(stroke: 0.5pt + hairline)) }
  for cell in row.cells {
    rows.push(if row.strong { text(weight: 650, cell) } else { cell })
  }
}
#if letter.rows.len() > 0 {
  block(above: 14pt, table(
    columns: letter.heads.enumerate().map(((at, _)) => if at == letter.wide { 1fr } else { auto }),
    stroke: none,
    align: (x, y) => if letter.figures.at(x) { right + top } else { left + top },
    inset: (x, y) => (
      left: if x == 0 { 0pt } else { 8pt },
      right: if x == last { 0pt } else { 8pt },
      y: 6pt,
    ),
    table.header(..letter.heads.map(head => text(weight: 650, head)), table.hline(stroke: 1.5pt + ink)),
    ..rows,
  ))
}

// The figures under the table, such as what is owed. Kept on one page.
#let totals = ()
#for total in letter.totals {
  if total.strong { totals.push(table.hline(stroke: 0.75pt + ink)) }
  let weight = if total.strong { 650 } else { 400 }
  totals.push(text(weight: weight, total.label))
  totals.push(text(weight: weight, total.value))
}
#if totals.len() > 0 {
  block(width: 100%, above: 10pt, breakable: false, align(right, table(
    columns: (auto, auto),
    stroke: none,
    align: (x, y) => if x == 0 { left } else { right },
    inset: (x, y) => (left: if x == 0 { 0pt } else { 24pt }, right: 0pt, y: 5pt),
    ..totals,
  )))
}

// What comes after the table, then where to pay, then who it is from.
#let ending = {
  for paragraph in letter.closing {
    block(above: 0pt, below: 9pt, paragraph)
  }
  if letter.bank.len() > 0 {
    block(above: 10pt, below: 9pt, grid(
      columns: (auto, auto),
      column-gutter: 12pt,
      row-gutter: 6pt,
      ..letter.bank.map(fact => (text(fill: muted, fact.label), fact.value)).flatten(),
    ))
  }
  block(above: 16pt, below: 0pt, letter.sign_off)
  block(above: 14pt, letter.signer)
}

// How long what is owed has waited, under its heading, each bucket with its label. It stands
// beside the ending, its figures under the table's, so that a statement of a dozen lines still
// fits on its first page.
#let ageing = if letter.ageing.len() > 0 {
  block({
    block(below: 8pt, text(weight: 650, letter.ageing_title))
    grid(
      columns: (auto, auto),
      column-gutter: 24pt,
      row-gutter: 6pt,
      align: (x, y) => if x == 0 { left } else { right },
      ..letter.ageing.map(fact => (text(fill: muted, fact.label), fact.value)).flatten(),
    )
  })
}

// The ending and the ageing are kept together, on one page.
#block(above: 20pt, breakable: false, if ageing == none { ending } else {
  grid(columns: (1fr, auto), column-gutter: 12mm, ending, ageing)
})
