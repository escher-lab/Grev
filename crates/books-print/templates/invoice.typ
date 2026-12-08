// The template Books sets its invoices, credit notes and expense claims with. books-print
// hands it the document as JSON in `/invoice.json`, every word and figure already written out
// in the document's language, and the business's logo, where it has one, at the path the JSON
// names. Nothing else can be read: no other file, no package, and no clock.
//
// A book can keep a template of its own instead: save this one from Business settings, change
// it, and use it from a file. It is given the same JSON, so whatever this one reads, any
// template can.
//
// The first page follows the window envelope its paper is sent in. On A4 that is DIN 5008
// form B: the return line and the address 45 mm from the top, 20 mm in. On US Letter it is a
// No. 10 window envelope: the address 2 in from the top, 7/8 in in. The facts sit to the
// right of the address, ending where the lines' amounts do.
//
// Text is Hanken Grotesk: 11 pt for the body, 10 pt for the footer and the return line, and
// nothing smaller. The colours are Nordic Light's on paper: ink, a muted ink for labels and
// what is secondary, and a hairline between rows. Totals are strong over a thin ink line,
// and an ink rule heads the lines.

#let invoice = json("/invoice.json")

#let ink = rgb("#000000")
#let muted = rgb("#4f4f4a")
#let hairline = rgb("#c9c9c3")
#let mark = rgb("#ebebe6")

#let letter = invoice.paper == "us-letter"
#let page-width = if letter { 215.9mm } else { 210mm }
#let left-margin = if letter { 22mm } else { 25mm }
#let right-margin = if letter { 19mm } else { 20mm }
#let top-margin = if letter { 19mm } else { 20mm }
// Where the letterhead, the address the window shows, and the facts begin, from the page's
// top; and where the document's own title begins.
#let head-top = if letter { 12.7mm } else { 12mm }
#let address-top = if letter { 50.8mm } else { 62.7mm }
#let facts-left = if letter { 115mm } else { 110mm }
#let facts-top = if letter { 50.8mm } else { 50mm }
#let facts-width = page-width - right-margin - facts-left
#let body-top = if letter { 92mm } else { 98mm }

// Parts set one after another with a dot between them, each kept whole on its line, and each
// dot kept with the part before it, so that no line starts with one.
#let kept-whole(parts, gap) = {
  let last = parts.len() - 1
  let kept = parts.enumerate().map(((at, part)) => box(if at < last { part + "\u{a0}·" } else { part }))
  kept.join(gap)
}

#set document(
  title: if invoice.number == "" { invoice.title } else { invoice.title + " " + invoice.number },
  author: invoice.seller.name,
)
#set text(font: "Hanken Grotesk", size: 11pt, fill: ink, lang: invoice.language, hyphenate: false)
#set par(leading: 0.6em)
#set page(
  paper: invoice.paper,
  margin: (left: left-margin, right: right-margin, top: top-margin, bottom: 30mm),
  footer: context {
    let pages = counter(page).final().first()
    let current = counter(page).get().first()
    set text(size: 10pt, fill: muted)
    grid(
      columns: (1fr, auto),
      column-gutter: 16pt,
      kept-whole(invoice.footer.map(fact => fact.label + " " + fact.value), "   "),
      invoice.page.replace("{page}", str(current)).replace("{pages}", str(pages)),
    )
  },
  // A draft says so across every page, behind what it says.
  background: if invoice.draft {
    rotate(-30deg, text(size: 110pt, weight: 650, fill: mark, invoice.draft_mark))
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
  // The business's name and address, as wide as the page allows beside the logo.
  let head-width = if invoice.logo == none { page-width - right-margin - left-margin } else {
    facts-left - left-margin - 8mm
  }
  at(left-margin, head-top, block(width: head-width, {
    text(size: 16pt, weight: 650, invoice.seller.name)
    for line in invoice.seller.address {
      linebreak()
      text(fill: muted, line)
    }
  }))
  if invoice.logo != none {
    at(facts-left, head-top, block(width: facts-width, align(right + top, logo(invoice.logo))))
  }
  // DIN 5008's return line, at the foot of the zone above the address.
  if not letter and invoice.return_address != "" {
    at(left-margin, 45mm, block(width: 80mm, height: 16mm, align(left + bottom, {
      set par(leading: 0.4em)
      text(size: 10pt, fill: muted, kept-whole(invoice.return_address.split(" · "), " "))
    })))
  }
  at(left-margin, address-top, block(width: 80mm, {
    set par(leading: 0.45em)
    if invoice.buyer_label != "" {
      text(fill: muted, invoice.buyer_label)
      linebreak()
    }
    invoice.buyer.name
    if invoice.buyer.contact != "" {
      linebreak()
      invoice.buyer.contact
    }
    for line in invoice.buyer.address {
      linebreak()
      line
    }
  }))
  // The facts end where the lines' amounts do.
  at(facts-left, facts-top, block(width: facts-width, align(right, grid(
    columns: (auto, auto),
    align: left,
    column-gutter: 12pt,
    row-gutter: 6pt,
    ..invoice.facts.map(fact => (text(fill: muted, fact.label), fact.value)).flatten(),
  ))))
})

#block(below: 14pt, text(size: 18pt, weight: 650, invoice.title))

// The lines: what was supplied, how much, at what price, less any discount, at what rate of
// tax, and the amount. Discount and tax have columns only where some line has one. The heads
// come again at the top of every page the lines run on to.
#let heads = (invoice.heads.description, invoice.heads.quantity, invoice.heads.price)
#let widths = (1fr, auto, auto)
#if invoice.discounts {
  heads.push(invoice.heads.discount)
  widths.push(auto)
}
#if invoice.taxes {
  heads.push(invoice.heads.tax)
  widths.push(auto)
}
#heads.push(invoice.heads.amount)
#widths.push(auto)
#let last = heads.len() - 1

#let rows = ()
#for (number, line) in invoice.lines.enumerate() {
  if number > 0 { rows.push(table.hline(stroke: 0.5pt + hairline)) }
  rows.push({
    line.description
    for detail in line.detail {
      linebreak()
      text(fill: muted, detail)
    }
  })
  rows.push(line.quantity)
  rows.push(line.price)
  if invoice.discounts { rows.push(line.discount) }
  if invoice.taxes { rows.push(line.tax) }
  rows.push(line.amount)
}

#table(
  columns: widths,
  stroke: none,
  align: (x, y) => if x == 0 { left + top } else { right + top },
  inset: (x, y) => (
    left: if x == 0 { 0pt } else { 8pt },
    right: if x == last { 0pt } else { 8pt },
    y: 6pt,
  ),
  table.header(..heads.map(head => text(weight: 650, head)), table.hline(stroke: 1.5pt + ink)),
  ..rows,
)

// The totals: the net, the tax at each rate on what it was charged on, any rounding, and the
// total; then, once something is paid or credited, what is still due. Kept on one page.
#let totals = ()
#for total in invoice.totals {
  if total.strong { totals.push(table.hline(stroke: 0.75pt + ink)) }
  let weight = if total.strong { 650 } else { 400 }
  totals.push(text(weight: weight, total.label))
  totals.push(text(weight: weight, total.value))
}
#block(width: 100%, above: 10pt, breakable: false, align(right, table(
  columns: (auto, auto),
  stroke: none,
  align: (x, y) => if x == 0 { left } else { right },
  inset: (x, y) => (left: if x == 0 { 0pt } else { 24pt }, right: 0pt, y: 5pt),
  ..totals,
)))

// How to pay, and where to; or what a credit note corrects.
#if invoice.payment.len() > 0 or invoice.bank.len() > 0 {
  block(above: 20pt, breakable: false, {
    for sentence in invoice.payment {
      block(above: 0pt, below: 7pt, sentence)
    }
    if invoice.bank.len() > 0 {
      block(above: 10pt, grid(
        columns: (auto, auto),
        column-gutter: 12pt,
        row-gutter: 6pt,
        ..invoice.bank.map(fact => (text(fill: muted, fact.label), fact.value)).flatten(),
      ))
    }
  })
}

// What the tax codes ask the document to say, and the document's own notes.
#if invoice.notes.len() > 0 {
  block(above: 18pt, {
    for note in invoice.notes {
      block(above: 0pt, below: 7pt, note)
    }
  })
}
