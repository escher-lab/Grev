# Grev

Grev keeps accounts on your own computer: everyday money, investments, and the books of a small
business. It is double-entry accounting in a desktop app, in the spirit of
[GnuCash](https://www.gnucash.org), and it can bring in a GnuCash book.

**The first release is not out yet.** It will be for Windows, and [installing it](#installing-it) is
described below. Until then, Grev can be [built from this code](#working-on-it) and tried on the
made-up books it can make. It is young: please do not trust it with the only copy of anything.

- **Your accounts stay with you.** A book is a folder on your computer. There is nothing to sign up
  for, and Grev sends nothing anywhere unless you say yes: to
  [looking for new versions](#new-versions), or to [fetching prices](#prices-from-the-internet). Each
  first says what it would send, and to whom.
- **Mistakes can be taken back.** Changes can be undone, and a book keeps the history of every one.
- **A book is copied by itself,** to a second place too if you choose one, and can be taken back to
  any of its copies.
- **Everything can be taken out,** as an Excel workbook, CSV files and a plain-text ledger, with your
  documents, so you are never tied to Grev.
- **Papers belong to the book.** Receipts, invoices and statements are read on your computer, and
  matched to their transactions.
- **It is free software,** under the [GNU General Public License](#licence).

Is something wrong? [Report it](https://github.com/escher-lab/Grev/issues/new/choose), but never with
a real book or statement. A security problem goes [another way](SECURITY.md). To help with the code,
start with [CONTRIBUTING.md](CONTRIBUTING.md).

Grev is not part of the GnuCash project, which has not endorsed it. It was written with the help of
an AI, Claude, as its commits show.

## Installing it

Grev is for 64-bit Windows 11. Windows 10 should do as well, but has not been tried. Download the
file whose name ends in `setup.exe` from
[the page of the newest release](https://github.com/escher-lab/Grev/releases/latest), and open it. It
installs Grev for you alone, and needs no administrator.

**Windows warns you about it,** because it does not know Grev: the installer carries no certificate
that Windows would accept. Where it says _Windows protected your PC_, press **More info** and then
**Run anyway**. Your browser may ask before that whether to keep the file.

**Some Windows 11 computers refuse it outright,** with no button to go on. They have Smart App
Control switched on, which lets no unknown program without a certificate through. It can only be
switched off for the whole computer, and that is not worth doing for Grev.

**You can check the file first.** The release's page gives its checksum, and says how to have GitHub
vouch that it was built from the code here.

### New versions

Once a book is open, Grev asks whether it may look for new versions, and it looks for none until you
say yes. Then it reads one small file on GitHub once a day. GitHub sees your computer's internet
address, as every website does. Nothing about you or your books is sent.

When a new version is out, a line above the page says so, and "See what changed" shows what is new.
Nothing is fetched until you press "Install". Then Grev checks that the makers of Grev have signed
what it fetched, closes, and opens again as the new version. Anything they have not signed is not
run. If the new version keeps books in another form, yours is [copied first](#backups).

You can change your answer in Settings, and "Look now" is there too. Or update by hand, by opening
the newer installer yourself. Your books and settings stay where they are either way.

### Removing it

Windows' own Settings remove Grev, under **Apps**. Your books are never touched. Grev's settings stay
as well, unless you tick the box that clears them.

### When something goes wrong

Grev keeps a short log on your computer: times, versions, and codes for what went wrong. No name,
amount or file name is in it, and Grev sends it nowhere. "Copy details for a report" in Settings
copies its last lines, with your versions of Grev, Windows and WebView2, for you to read and to paste
into [a report](https://github.com/escher-lab/Grev/issues/new/choose).

If Grev cannot start at all, a window says why. Starting it a second time brings the window forward
that is there already, as only one Grev runs at a time.

## What it does so far

You can start a new book with a household's accounts, a small business's or none, or import a
GnuCash book. Accounts are added, changed, moved, closed and deleted as you go. Then you work in
each account's register: enter and change transactions in place, split them across
accounts, autocomplete from earlier ones, filter and search, mark them cleared, delete
them, undo and redo anything, and see the history of every transaction and of the whole
book. A book is copied by itself on each day it changes, can be taken back to a copy, or
made again from one if the computer is lost, and is checked from the app. It can be moved to
another folder, and Grev warns about places where a book could be damaged. Everything in it
can be taken out for other programs, its documents too. Once you say yes to that, Grev looks for
new versions of itself, and installs one when you ask it to. Bank statements come into one inbox,
where each line waits with a proposal of where it goes; accounts are reconciled against
statements; transactions that repeat are entered from schedules; and budgets set what you
plan against what you do. Receipts, invoices and statements are kept
with the book, unchanged, and read on this computer; what each says is picked out, and it
is matched to the transaction it belongs to or one is drafted for it, to be reviewed
beside its page. They are found again by their words, kept for as long as each
kind must be, and can arrive from a watched folder. As for reports, a book opens on an
Overview of where it stands, the standard statements are in, each figure opening the
transactions behind it, an Explorer adds transactions up by whatever they are grouped by, a
reconciliation can be set out long after it was done, sales tax and the lines of a tax return
are summed from accounts you choose, any report can be saved by name, and any of them, or a
register, saves as a PDF, an Excel workbook or a CSV file. Other programs can read the ledger
through documented views. As for investments, securities are records of their own, a
history of prices and exchange rates is kept, typed, read from a file or brought from GnuCash,
and trades are entered through a guide, splits, mergers and spin-offs among them, with lots and
gains worked out from them under the United States' rules where asked. A GnuCash book's lots
and the gains it posted come across, and each posted gain is checked against the lots. The
Investments screen shows every holding with what it cost and is worth, the year's gains,
income and returns, time-weighted and money-weighted, and what needs attention; each security
has a page of its own with its price over time, its lots, its sales and its trades. Every
statement, the Overview, the Explorer and the Accounts screen now count accounts in other
currencies and holdings of securities in one currency, with lines for the gains that leaves.
Prices and exchange rates can be fetched from the internet once you turn it on: each day's
close from EODHD, with a key of your own kept in the system's keychain, and the European
Central Bank's euro rates. What would be sent, and to whom, is shown before anything is. The
Reports screen gains six investment reports: a portfolio, the lots, a tax year's realized
gains as Form 8949 sets them out, a price history, a holding's cost basis trade by trade, and
performance over every period and year. As for business, a book can now be set up for one: its
contacts, its tax codes and the rates they add up, from packs for US sales tax and German VAT or
typed or read from a file, its terms of payment, and the series its numbers come from. Invoices
and credit notes are written line by line and issued with the next number, which posts their
transaction and keeps it as it was issued; an invoice can be credited, or cancelled. Suppliers'
bills and credits and employees' expense vouchers are entered the same way, and a supplier's
invoice waiting in Documents can be entered as a bill. Payments received and made are set against
what they settle, with early-payment discounts, small differences written off and money in other
currencies; credits are applied; each contact has a page of their own; the inbox proposes a bank
line as the payment of what a customer owes; and what is open can be aged. Invoices, credit notes
and expense claims are set as PDFs, in English or German, with the business's logo, and the copy
sent is kept with the book. An invoice can be in any currency, and gives its VAT in the country's
own as well. Invoices and credit notes can also be sent as e-invoices, Factur-X or XRechnung, which
the official validators pass, and a supplier's e-invoice is entered as a bill line by line. Jobs
gather a customer's documents and costs, with what each earned less what it cost, and a bill's cost
can be charged on to the customer, at cost or with a markup. Quotes are issued, accepted or
declined, and made into invoices, and an invoice can repeat, issued or left as a draft on each of
its schedule's dates. A GnuCash book's contacts, documents and payments come across as well, each
document with the figures GnuCash posted and as much still open. The Reports screen gains nine
business reports: receivables and payables by age, a contact's statement, sales by customer and
purchases by supplier, sales tax by jurisdiction, tax by code, job profit and the journal of every
document, each opening the documents behind its figures. A statement can be sent as a letter, and
customers with something overdue are sent reminders, a first, a second and a final notice, each kept
with the book. The Explorer groups by contact.

## How it is built

| Layer               | Where                    | What it does                                                                                                         |
| ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Interface           | `apps/desktop/ui`        | Screens, in React and TypeScript, styled with Nordic Light. Holds no accounting rules and never touches the database |
| Shell               | `apps/desktop/src-tauri` | The desktop window (Tauri 2). Keeps track of which book is open, passes calls through, and updates the app           |
| Command line        | `crates/grev-cli`        | The same commands and queries from a terminal                                                                        |
| Application service | `crates/grev-app`        | The one entry point: run a command, answer a query                                                                   |
| Import              | `crates/grev-import`     | Reads GnuCash books (XML, compressed XML, SQLite) and bank statements, and plans what to write                       |
| Documents           | `crates/grev-docs`       | What a file is, what reading it found, e-invoices read exactly and written, and the cache of it all. No native code  |
| Reading             | `crates/grev-reader`     | Reads documents in a helper process of their own: PDFs through PDFium, pictures through text recognition             |
| Lock                | `crates/grev-sandbox`    | Locks that helper in, away from your files and the network. The engine's only crate that may use `unsafe` code       |
| Store               | `crates/grev-store`      | A book on disk: the SQLite schema, migrations, change sets, undo, queries                                            |
| Business            | `crates/grev-business`   | A document's figures and tax, when it falls due, and how its number is written. No files, no database                |
| Domain              | `crates/grev-domain`     | Pure rules: exact amounts, commodities, accounts, balanced transactions, repeats, budget periods                     |

Three ideas carry the design:

1. **The book is a database you query, not a file you load.** Each change is committed as
   it is made.
2. **Every change is a recorded, reversible change set.** Database triggers note every
   row altered, before and after, so anything can be undone, the history can be audited,
   and one copy of a book can later be brought up to date from another.
3. **The engine speaks in data.** Commands, queries and answers are plain JSON, with
   TypeScript definitions generated from the Rust types, so the interface cannot send
   the wrong shape. Errors are codes that the interface puts into the reader's language.

A book is a folder holding `book.db`, the `documents` kept with it, its `backups`, and a
`cache` that can be made again. Amounts are whole numbers of a currency's smallest unit,
never floating point. A transaction's splits must sum to zero, and the store checks that
again before every commit. Account balances are kept up to date as splits change, and
`verify` checks every one against the splits.

## Accounts

The Accounts screen lists every account with what it holds, each under the one it is inside, and
opens its register. "Add account" there, and "Edit" on each row and at the head of each register,
open the one drawer where accounts are added, changed, moved, closed and deleted. Every change is
one step, which Undo takes back.

- **A new book** starts with a household's accounts, a small business's, or none yet. The
  business's come with the accounts for what customers owe and what suppliers are owed, which
  setting the business up then finds. The lists are in `packs/accounts/`.
- **Adding one** usually takes a name and nothing more: what it is inside suggests its type and
  currency. What it holds or owes already can be given with it, on a date, and is entered against
  "Opening balances"; in another currency, the day's rate is offered.
- **Changing one.** Its name, number, description, notes and place, and what it is inside, can
  change at any time; its type and currency only while nothing uses it. Where a saved report finds
  the account by a name it is about to lose, the drawer says so first.
- **Closing one** takes it out of the lists and out of every field where an account is chosen, and
  keeps its history. It has to be empty first, unless it is an income or expense account, and
  nothing may still enter transactions in it: a schedule, a rule, a contact, a tax code or the
  business's own settings. "Show closed accounts" brings them back into view, marked, and one press
  opens one again. A closed account that still holds something, as one from GnuCash may, is always
  shown, so that the list adds up.
- **Deleting one** is for an account nothing uses. Otherwise the drawer says what does, such as
  "38 transactions and 2 rules", and offers to close it instead.
- **While entering a transaction,** or filing a line from the bank, an account that does not exist
  yet can be added from the field where its name was typed, and everything else typed is kept.

## The register

Each account has a register: its balance, cleared and reconciled figures, then every
transaction, oldest first, with a running balance and a line at the bottom for the next.

- **Keyboard.** Up and down move between transactions, Enter edits one, Space marks it
  cleared, Delete deletes it, H shows its history. In a transaction, Enter saves and
  Escape leaves. In a date, `+` and `-` step a day and `t` makes it today. A figure takes
  a sum: `12.50+3.20`.
- **Autocomplete.** Typing a description on the new line offers the latest transaction
  with it; choosing one copies its accounts and figures.
- **Splits.** A transaction with one other account is one line; "Show splits" opens every
  split, with a running check that they balance.
- **Filter.** Words, and terms such as `amount>50`, `account:groceries`, `from:2026-01`,
  `to:2026-03-31`, `state:cleared`, `money:in` and `money:out`. The filter is kept in the
  address.
- **Reconciled transactions** can still be changed or deleted, after a question.

Only the rows on screen are drawn, and the engine sends them a page at a time. A long
description, contact or account takes as many lines as it needs, there and in the inbox, a
reconciliation and the lists of documents: none is cut short.

## Statements and the inbox

Drop a bank file on the inbox, or choose one: OFX, QFX, QIF, CSV, CAMT.053 (with .052 and
.054) or MT940. The format is found from the file itself. A preview shows what the file
holds and which lines are new: a line the book already has is left out, by the bank's own
id or, without one, by its date, amount and words. A CSV file is read through a layout,
saved for its bank and recognised by its header row next time; for a file never seen, one
is proposed and can be changed column by column.

Each new line waits in the inbox with a proposal and how sure it is:

- **A match** with a transaction already in the book, typed by hand or entered by a
  schedule. Accepting it marks that transaction cleared.
- **A transfer** between two of your accounts, entered once for both lines.
- **A rule** of yours: when a line holds certain words or amounts, file it under an account.
  Rules are tried in your order, before anything learned.
- **Learned** from the book's own transactions: the account the most similar earlier ones
  went to, with how many agree.

Every ready line can be entered at once; any line can be given an account, put aside or
seen in full. Keyboard: Enter enters, A chooses an account, D puts aside, Space selects,
R makes a rule from it, I shows its details.

## Reconciliation

From an account's register, reconcile it against a statement. The statement's date and
closing balance come from the latest one imported, or are typed in. Tick what the
statement shows until nothing differs, then finish; or keep the ticks for later, or post
what still differs as an adjustment. Past reconciliations are listed with whether each
still adds up, and the latest can be reopened.

## Schedules

A schedule enters a transaction that repeats: every so many days, weeks, months or years,
on a day of the month or its last, moved off weekends if asked, until a count or a date.
Make one by hand, or with "Repeat this" on a transaction. Dates that fall due wait to be
entered, with the amount changed if need be, or skipped. Schedules set to enter without
asking are entered when the book opens, with a way to undo them.

## Budgets

A budget plans what each account should bring in or cost, for a run of months, quarters or
years. A new one can start from each account's average over the twelve months before it.
The budgets screen shows a month or a year at a time: income, spending and what is left to
spend, then each account with what was planned, what happened, and where it stands, in
words. What happened is added up from the ledger whenever it is shown.

Importing a GnuCash book brings across its schedules with fixed amounts and its budgets by
the month, quarter or year; any others are listed with why.

## Documents

Receipts, invoices and statements are kept with the book. Drop files anywhere on the
Documents screen, paste them, or choose them; each original is kept unchanged in the book's
`documents/` folder under its BLAKE3 hash, so the same file is never kept twice. A
document's details are its record in the book, with a history and undo like everything
else; a document links to transactions, and a reconciliation keeps the bank's statement.
An imported statement keeps its file as a document.

Documents are read in the background, on this computer, as soon as they arrive:

- **PDFs** give the text they carry, with where each word is. A page with none, a scan, is
  drawn at 300 dpi and read by text recognition.
- **Photos and scans** (JPEG, PNG, TIFF with every page, WebP, GIF, BMP, and HEIC where
  Windows' HEIF extension is installed) are turned the way the camera says and read by text
  recognition.
- **E-invoices** are read exactly, not guessed: CII (Factur-X, ZUGFeRD, XRechnung) and UBL
  (XRechnung, Peppol BIS), on their own or inside a PDF. They are read in full: both parties
  with their addresses, tax ids and electronic addresses, where goods went, references, terms
  and how to pay, and each line's quantity, unit, price, period, tax category and rate. All 86
  files of the XRechnung test suite read, and reading them again once the reader had learned
  all this lost and changed nothing it had read before.

Each page is drawn for the viewer and the first made into a thumbnail. A page drawn from a
PDF is kept as a PNG with nothing it does not need, as grey where it is grey, which most
documents are: a receipt's page takes about 74 KB, a third of what it took kept in full
colour. What reading finds goes in `cache/` beside the book, never in the book itself:
deleting the cache costs only the time to read everything again.

Reading runs in a helper process, the program started again with a hidden argument. It is
given a file's bytes and answers with what it found; it never sees a path and never opens
the book. A file that makes it crash, hang (no page in 30 s) or hold more than 1 GiB fails
on its own, as "Could not be read" with the reason, and the next file is read by a new
helper.

The helper is locked in, because documents come from strangers and large native libraries read
them. On Windows it runs in an AppContainer that has been granted nothing, and in a job with limits
of its own: from inside it can open none of your files, reach no network, start no other program,
and use neither your other windows nor the clipboard. Grev lets it read only what reading needs,
which is PDFium and the text recognition models. Where the lock cannot be made, nothing is read
outside it. Documents are still kept and can be filled in by hand, and the Documents screen says
that reading is off, and why. Grev has no such lock for other systems yet, so there reading is off.
[The security page](SECURITY.md#what-is-known-already) says what the lock does not do.

### Text recognition

Two engines were tried on the same pictures, on this computer (Ryzen 9 7945HX, optimized
build): 120 made-up receipts and invoices in US and UK English, German and French, each
clean, scanned, photographed on a table or printed on thermal paper (`grev
sample-documents --trial`), and the 100 photographed receipts of CORD v2's test set (CC BY
4.0), which are annotated only in part, so for them only the words found count.

| Engine                                      | Character errors | Words found | Date | Total | Date and total | Per page | Peak memory |
| ------------------------------------------- | ---------------: | ----------: | ---: | ----: | -------------: | -------: | ----------: |
| Windows OCR (built into Windows)            |             2.9% |       71.7% |  99% |   57% |            69% |    90 ms |      289 MB |
| PaddleOCR PP-OCRv5 mobile, Latin (via rten) |             0.4% |       93.1% | 100% |   96% |           100% |   565 ms |      543 MB |

Windows' engine misread every pound sign (£19.09 as "El 9.09"), and found under half the
words on CORD's smaller photos. PaddleOCR read dates and totals as well or better, so it is
the one engine everywhere; it adds 12.9 MB of models to the app. To run the trial again,
or on your own receipts (a picture and a JSON file of its `lines` each; nothing leaves the
computer):

```
cargo run --release -p grev-cli -- sample-documents ./trial --trial
cargo run --release -p grev-reader --features windows-ocr --example ocr-trial -- ./trial
```

### Reviewing

Once a document is read, rules pick out its date, due date, total, tax, currency, supplier,
number and kind. The words they look for are data, a pack each for English, German, French,
Spanish, Italian and Dutch (`packs/documents/`), and the language is found from the
document's own words. A total is the amount labelled as one, never the change, the cash
given or the subtotal, and is surer when the subtotal and tax add up to it. A date written
in numbers alone is read the way the document's other dates, its language, its currency or
else the reader's locale say. A supplier the book already knows from earlier transactions is
named as the book writes it. Each field says how sure it is and where on the page it was
found; an e-invoice's own data takes the place of all of it.

Each waiting document is then matched against the transactions already in the book: the
same amount on a split, in the same currency, dated from three days before a receipt to ten
days after, or from an invoice's date to ten days past its due date (sixty without one),
scored by the supplier's words, the document's number, and whether the transaction already
has a document like it. Where none is surely it, a transaction is drafted for it, between
the accounts that supplier's earlier transactions used. Nothing is stored: the proposals are
worked out when asked for, for every waiting document at once, so that two never surely
claim one transaction, and kept until the book changes or a document is read.

The review shows the queue, the page with a box where each field was found, and what the
document says, each field editable and saying where it came from. Link it to its
transaction, enter the draft and link it, or file it alone: one step, undone as one. "Link
the sure matches" links every sure one at once. Up and down move through the queue, Enter
confirms, F files, Delete deletes, plus and minus zoom and Page Up and Page Down turn pages.

On the trial's 120 made-up documents, each read from its PDF's text and from its picture in
its look, the rules found every date, total, supplier, number and kind. Those documents were
made by the same hands as the rules, so this shows the rules and their test data agree, not
how they fare on real receipts; every field stays editable, and nothing is entered or linked
without a person confirming it. To run it again:

```
cargo run --release -p grev-reader --example field-trial -- ./trial
```

### Finding and keeping

The documents' filter is the register's language. Words are looked for in each document's
record and in the text read from it, through a full-text index in the cache: a word is found
from its start, a "quoted phrase" whole, and every word must be found somewhere. `amount>50`,
`from:` and `to:` look at the total and the date on it, and `kind:receipt`,
`supplier:grocer`, `state:waiting` (or filed, superseded) and `linked:no` at the rest. A
document still waiting to be reviewed is found by what reading found in it, until a person
says otherwise. In a register, `document:no` keeps the transactions with no receipt or
invoice linked, and `document:yes` those with one.

Each kind of document can have a keeping period: a number of years, counted from the date on
it or from the end of its year. A filed document cannot be deleted while its period holds
it; the refusal says until when, and its details say so too. One still waiting to be
reviewed can always be deleted, since it is not yet part of the books; so one a period holds
is never sent back to review, and deleting the transaction it belongs to leaves it filed.
The Keeping tab lists the documents past their period, which go as any other does, and the
room the documents folder and the cache take.

A newer version of a document, such as a corrected invoice, takes the older one's place and
its links; the older one is kept, marked as replaced, and deleting the newer one puts it
back. Deleting a document leaves its file in the documents folder, so that Undo can bring it
back. The Keeping tab lists the files no document holds, with what the history last knew of
each, and removes them for good once asked. That alone cannot be undone, and Undo does not
go back past it: what came before could bring back a document whose file has gone.

A folder can be watched for new documents, such as the one a scanner saves into. A file is
added once it stops growing and is left where it is; anything the book holds or has ever
held is passed over. The desktop app keeps the folder for each book with this computer's
settings, not in the book; the development server takes one when it starts:

```
cargo run -p grev-cli -- serve ./my-book --watch ./scans
```

## The Overview

A book opens on its Overview. Four figures lead: net worth, and how it has moved since the
financial year began; income and spending this month, against last month; and, when a budget
covers today, what is left to spend. Then what needs attention: a book that is
[in a place where it can be damaged](#where-a-book-is-kept), lines waiting in the inbox,
documents to review, schedules due, the accounts a budget plans for that are over their
plan, and [copies](#backups) that for a week could not be made, or brought to their second
place, each with a way to deal with it. Then the last year in charts: net worth at the
end of each month, income and spending month by month, and this month's spending by
category, the largest eight and the rest together. Months are calendar months, this one so
far, whatever day the financial year starts on.

Every mark opens what lies behind it: a month its income statement, a day its balance sheet,
a category its register. The charts are read with the keyboard as well as the pointer: Tab
reaches a chart, the arrow keys move between its marks, and each says its figures in words.
Each chart's figures can be shown as a table instead. Figures come from the statements' own
figures, so they agree with them: accounts in other currencies, and investments, count in the
book's currency as the statements convert them, and one with no rate is left out and said to
be.

## Where a book is kept

A book is a folder, with everything of it inside: `book.db`, its documents, its copies, and what was
read of the documents. New books go into `Grev` in your home folder, each into a folder named after
it, and so do books imported or brought back from a copy. The form shows where, with "Choose another
place".

Not every place is safe for a book that is in use:

- **A folder kept in the cloud** gets a warning before anything is made there, as a file that is
  copied while it is being written can be damaged. Grev asks Windows which folders those are, and
  looks for those of OneDrive, Dropbox and Google Drive itself. A folder that neither finds gets no
  warning.
- **A folder on a network** is refused, as SQLite cannot keep a book safe there. So are the folders
  that hold the app's own settings, which uninstalling it can delete.

If a book is in such a place already, the Overview says so, with "Move it" and "Keep it here".
Keeping it there is remembered, and Settings goes on saying what is wrong with the place.

**Moving a book** can be done from Settings as well. Its documents and copies are copied first, each
document checked by its hash, while the book stays in use. Then the book itself goes, and is opened
and checked in its new place. Only after that does the old folder get another name, such as
`Household (moved to Grev)`, with a note inside of where the book went. Nothing is deleted. The old
folder is yours to delete once you have seen that everything is in the new one; if it is kept in the
cloud, it stays there until you do. The book keeps its settings and its second place.

A move can be stopped until it comes to the book itself. Stopped at any point, as by a power cut,
the old book or the new one is whole. If it is the old one, moving it again goes on from there. If
another program has the old folder open, the new book is good all the same: the app says so, and
gives the old folder its name later.

The first screen lists up to five **books opened lately**, and says when the disk one is on is not
connected.

## Backups

A book is copied by itself. A copy is the whole of `book.db`, which SQLite writes while the book
stays in use. It is checked, and only then given its name, in the `backups` folder beside the book.
One is made:

- once a day if the book has changed, soon after it opens or while it is open;
- before a newer version of Grev changes how the book is stored. If that copy cannot be made, the
  book is left as it is, and the app says why;
- before the book is taken back to an earlier copy;
- whenever you ask for one.

One copy is kept for each of the last 7 days, 4 weeks and 12 months, and for a year each one from
before an update or a going back. Together they take at most 2 GB, but at least three always stay.
Grev deletes only copies that it made of this very book. Documents are not copied there, as their
files are never rewritten.

**A second place** can be chosen as well: a folder on another disk, or one that a service such as
OneDrive keeps in the cloud. A finished copy is safe in such a folder, where a book in use is not.
It gets the documents too. If nothing has reached it for a week, the Overview says so. Copies are no
more encrypted than the book is, so anyone who can open that folder can read them.

**Going back to a copy** is done on the Settings page. Each is listed with its date, its size and
how many transactions it holds. The book as it is now becomes a copy first, so that going back can
itself be undone. The files of a book that is damaged are kept too, together in a folder of their
own. Stopped at any point, as by a power cut, the old book or the new one is whole. Afterwards the
app says how many documents were added since the copy was made, whose files are still there, and
names those in the copy whose files are not.

**After a lost computer,** "Bring back a book from a copy" on the first screen makes a book from the
second place alone, and names any document that is missing there. A book brought back beside the one
it was copied from has settings of its own.

**A book that does not open** is named on the first screen, with the reason. It can be tried again,
taken back to one of its copies, or brought back from its second place.

## Taking everything out

"Take everything out" in Settings puts what is in a book into a new folder, for other programs and
for reading without Grev. The folder is named after the book and the day, and holds:

- **An Excel workbook,** with a sheet for each list: accounts, currencies and shares, transactions
  and their splits, prices, budgets, schedules, rules, contacts, invoices and bills with their lines
  and tax, payments and what they settled, and documents with the transactions they belong to. The
  first sheet says what each of them holds.
- **The same lists as CSV files,** in `lists`: UTF-8, commas, plain decimals, and days as YYYY-MM-DD.
  A list too long for a sheet, which has 1,048,576 rows, is only here, and the workbook says so.
- **The ledger as plain text,** `ledger.journal`: every account, currency, share, price and
  transaction, with what is cleared and reconciled, and what each share cost.
  [hledger](https://hledger.org) reads it. It keeps to what [Ledger](https://ledger-cli.org)
  understands as well, as far as their manuals agree, but has not been tried there.
- **Its documents,** in `documents`, each named by its date and who it is from, or else by its title.
- **A note,** `Read me.txt`, on what each file holds, how to read the figures, what had to be changed,
  and what is missing.

The book is only read, and stays in use meanwhile. All the files are of one moment, so they agree
with each other. The folder gets its name once everything is in it: if the work is stopped, or fails,
nothing of it is left. Only after a power cut can a folder stay behind whose name ends in `.partial`,
which can be deleted. Nothing that is there already is written over. A second folder of the same day
gets a number.

Names and descriptions can come from other people's papers. None of them can lead a file out of the
folder, become a line of its own in the ledger, or be taken for a formula by a spreadsheet.

An account of shares can hold a gain as an amount of money with no shares. A plain-text ledger has no
way to say that, so there these amounts are in an account of their own, "Gains without shares", and
every other balance is as it is in the book.

This is no backup. The history of every change, saved reports, the lines of bank statements and the
settings, among others, are only in the book and in [its copies](#backups), and the note names them
all. Nor is it encrypted: anyone who can open the new folder can read everything in it.

## Settings

The More menu at the end of the bar holds the settings, "About Grev" and "Close book". The settings
are one page: the copies and their second place; where the book is, how much room it takes, a way
to move it, and a check of it; taking everything out; the text size; [new versions](#new-versions);
the details for a report [if something goes wrong](#when-something-goes-wrong); and links to the
settings that are kept with what they are about: the watched folder, prices, investments and
business details.

"Check this book" does what `verify --originals` does, and Grev can be used meanwhile. It says in
plain words what is wrong, where, and what to do about it.

The text size goes from 100% to 175%, also with Ctrl and + or − from anywhere, and is remembered on
this computer. Everything on the screen grows with the words, as when a browser enlarges a page.
Where the names of the sections no longer fit in two rows of the bar, they become a menu.

## Reports

The Reports screen lists the statements: a balance sheet, an income statement, cash flow, a
trial balance, and a budget set against what happened. Each is a small data file in
`packs/reports/`, worked out from the ledger whenever it is opened. A statement covers any
dates, by name (this or last month, quarter or year, the year to date, the last 12 months)
or typed; shows one column, or one for each month, quarter or year with a total; can be set
against the period before or the same dates a year before; shows every level of accounts or
the first one, two or three; and takes the register's filter. What it shows is kept in its
address, so Back returns to it as it was.

A balance sheet over several dates can be shown as a line of net worth, an income statement
over several periods as columns of income and spending, and one period as its largest
accounts, ranked; the table stays the default. Charts follow Nordic Light and the dataviz
rules: one axis, thin marks, a legend for two series, text in ink, and colours checked for
colour blindness in light and dark.

Every figure opens the transactions behind it, and they add up to it exactly. A group's
figure opens its account with every account below it, each row as that account's own
register shows it. The financial year starts on 1 January unless it is set to start on
another day, and the dates by name follow it. Closing entries brought from GnuCash are left
out of income, spending and cash flow, as GnuCash's reports leave them out. Accounts in other
currencies and investments count in the statement's currency, as the next section says.

### Totals in one currency

A statement is in the book's currency unless another is chosen. An account in another
currency, or one holding a security, is converted into it. What an account holds or owes is
converted at the price and rate on the statement's date, the latest on or before it; equity,
income and spending as they moved, each transaction on its own date. A transaction converts as
a whole. A part kept in the statement's currency is its own amount, and a transaction in that
currency already says what each part was worth; otherwise each part is converted at the rate
the transaction itself gives, from its parts in the statement's currency, or else at the price
list's rate on its date. Each part is rounded half away from nought, and the largest takes
whatever keeps the transaction balanced, so a figure still opens rows that add up to it: the
register shows each row in the statement's currency too, and, for a balance, the account's
balance at the rate on that date. Rates come from the price list: given directly, the other way
round, or through a third currency, as two rates against the euro give the rate between the
dollar and the pound.

Converting balances on one date and what moved on others leaves a gap. A balance sheet and a
trial balance show it as lines of their own: the gains on investments sold, worked out from the
lots where no account was posted with them; the unrealized gains on investments, beyond what
they cost; and the gains on other currencies, whether the money is kept or spent. An income
statement adds the gains on investments sold over its dates, and a cash flow that counts cash
in other currencies shows the effect of exchange rates on it, so its check still agrees. An
account with no rate or price on or before a date it needs is shown in its own currency and
left out of the totals, and the statement says so, with the date. A budget keeps each account
in its own currency. The Overview, the Explorer, the Accounts screen and the Investments screen
convert in the same way, the Accounts screen at today's prices and rates.

### The Explorer

The Explorer adds up the book's entries (each account's part of each transaction, as its
register shows it) grouped down the page by one thing, or by one thing and then another, and
across it by a third: an account itself or counted at the first, second or third level of the
tree; the other account money came from or went to; the description; the year, quarter or
month; whether it is cleared or reconciled; whether a document is linked; and the customer,
supplier or employee a transaction is with. It shows the
total, as each account reads (income and spending both positive), money in or out, the number
of transactions, or the average per transaction, over the accounts and dates chosen and under
the register's filter. Spending, by category, month by month, is what it shows first.

Every figure opens exactly the register rows that add up to it, as a statement's do: each
grouping is one a register can be opened at, by an account with or without the accounts below
it, the filter's terms, and the other account a transaction must touch. Two terms joined the
filter for it, and work in every register: `description:"Corner shop"` keeps transactions
described just so, case aside, and `split:yes` keeps those split among several other
accounts, `split:no` those with one. `contact:"Harbor Lane"`, which keeps the transactions with
a contact whose name holds the words, works in reports and the Explorer as in a register; a
contact's figure opens their rows unless another contact's name holds theirs whole, when the
register could not tell them apart. Entries in another currency are converted into the
figures' currency on their own dates, or, where asked, each stays in its own and only those in
the currency chosen count, and the Explorer says which; closing entries are left out unless the
filter asks for them. Past 200
rows, the smallest are put together as one; a chart shows ranked bars, or up to eight lines
over the months, quarters or years.

### Saved reports

Any statement with its dates, columns, levels and filter, or any exploration, can be saved by
name, with notes, and is then listed on the Reports screen and opened as it was saved, always
counting from the day it is opened. Changed, it can be saved again or saved as a new report;
it can be renamed and deleted; and each of these is one change, which Undo takes back. A book
holds its saved reports, so they travel with it.

### Reconciliation and tax

The reconciliation report sets out one reconciliation of an account, the latest unless
another is chosen: the balance reconciled before it and the lines the statement covered, to
the statement's balance; then what the book had on that date that the statement did not yet,
each with the later statement that covered it, so that the statement's balance comes to the
book's, and says that they agree. A reconciliation whose lines have been changed since says it
no longer adds up, and by how much. Everything reads as the account's statement reads it: money
in and out of a bank account, charges and payments on a card. Each line opens its transaction.

Sales tax, VAT or GST sets out, month by month or quarter by quarter, the sales and the tax
charged on them, the purchases and the tax paid on them, and the tax due. It counts the accounts
you choose, each with the accounts below it; left to itself, it finds the asset and liability
accounts named for sales tax, VAT or GST, and the income and expense accounts their
transactions touch. The tax on sales is what the tax accounts took in the sales' transactions,
so each figure opens exactly its rows, and a sale with no tax on it is still a sale.

Tax lines are the lines of a return: each named as the return names it, adding up the income and
expense accounts chosen for it over a year, income as earned and spending as spent. Both tax
summaries are statements, so they take any dates, the filter and export, and are kept by
saving them by name.

### Reading the book from other programs

Five views of the ledger, `report_accounts`, `report_transactions`, `report_splits`,
`report_months` and `report_prices`, and three of the business, `report_contacts`,
`report_invoices` and `report_open_items`, let a spreadsheet, a notebook or a query tool read a
book without knowing its tables. `report_transactions` also says who each transaction is with. [docs/views.md](docs/views.md) describes them column by column, with examples; a test
keeps the document and the views in step, and checks that they add up to the engine's figures.
A later version adds columns to them but never renames or removes one.

### Files

Export saves a statement, an exploration, or every row a register's filter keeps, as a file: the desktop app
asks where, and a browser downloads it. Each file says what the screen says, in its words and
the reader's way of writing dates and figures, with every row, folded or not.

- **PDF:** set by Typst in Hanken Grotesk at 12 points, on A4 or US Letter by the reader's
  country, turned on its side when the table is wide. Totals are strong over a thin ink
  line, and figures below nought are red and in brackets, so a black and white print still
  shows them. A table too wide even then is set in parts, each with the names again. A PDF
  holds at most 5,000 rows.
- **Excel workbook:** one sheet; figures are numbers with their currency's decimal places,
  negatives red in brackets, days are dates, accounts are indented by level, and the heads
  stay in view.
- **CSV:** data for other programs: UTF-8, commas, plain decimals with a minus sign, days as
  YYYY-MM-DD, and each account by its full name.

The template every PDF is set with is `crates/grev-print/templates/report.typ`; edit it to
change how every report prints. A test sets it with a report of every shape, so a change that
breaks it fails the build. Typst sees only the template, the report and the typeface, never a
file from the disk or a package from the internet. It is built into the command line and the
desktop app, which hand it to the engine as they hand it the document reader, so the engine
and its tests go without it.

## Investments

A security, such as a share or a fund's units, is a record of its own: its symbol, its name,
the exchange that lists it, how many decimal places a holding of it has, an ISIN or other code,
and its symbol at a price service. Two exchanges may list the same symbol; one may not list it
twice. A security nothing holds or prices can be deleted, and once something is held its decimal
places stay as they are.

Prices and exchange rates are kept as a history: what one whole unit of a security or currency
was worth in a currency on a day, as an exact fraction, so a rate read as `1.0823` stays
10823/10000. Each says where it came from: typed, from a file, fetched from the internet, or
brought from GnuCash. A day
keeps one price from each source, and where several give one, what was typed is taken first,
then a file's, then what was fetched, then GnuCash's. Typing a price for a day that has one
typed takes its place, and like everything else each change is one step Undo takes back.

The Investments screen lists the securities, with where each is held and its latest price, and
every security and currency with its latest price, each opening its history to add, change or
delete prices. A file of prices is read as a statement's CSV file is: the columns are proposed
from the file and can be changed, a file of one security's prices (as a quote site exports it)
needs the security chosen, and the preview says which lines would be left out and why. A close
is taken, never an adjusted close. A currency a file names that the book lacks comes in with
its prices.

### Trades and lots

A trade is entered in a drawer opened from the register of the account that holds the
security: a purchase, a sale, a dividend paid in money or reinvested, capital returned, a
position held from before the book began (with the day its shares were bought), shares moved
to another account, a split or reverse split, a merger, or a spin-off. Each becomes one ordinary transaction that balances, marked with
what it was, and the drawer shows that transaction as the figures are typed, before anything
is saved: for a sale, which lots it takes, what they cost, what they bring and the gain. Fees
add to what shares cost and come off what a sale brings. Tax withheld from a dividend goes to an
account of its own, and a dividend leaves a line of nothing in the security's account, so its
register shows it. A saved trade opens again in the drawer from its row, as it was entered, and
says so if it was changed in the register since.

Lots are not stored: they are worked out from the transactions whenever they are wanted, and
kept until the book changes. Each purchase opens a lot. A sale takes from the lots by the
account's way of working out cost: the oldest shares first unless the book or the account
says otherwise, the newest first, every share at the average cost (with each lot keeping its
date), or the lots chosen for the sale, the rest from the oldest. Moved shares keep their lots'
dates and cost. Capital returned lowers what the shares cost, and beyond that is a gain. A sale
typed by hand, or brought from GnuCash, counts the same way, and a gain posted beside it to an
account marked as receiving gains is part of what it brought. A trade that would give up more
shares than the account holds on its date is refused, and one dated before a later sale says
when it would leave that sale short. `grev verify` checks that every account's lots add up to
the shares it holds.

A split is entered by its ratio, new shares for old: 2 for 1, or 1 for 5 in a reverse split.
Each lot's shares are scaled, rounding down, and the newest takes what is left; its cost and
date stay. Cash paid for what falls short of a whole share is a small sale of that fraction,
its cost the fraction's part of the whole. A merger gives up every share for new shares of
another security, held in another account, and perhaps cash besides: each lot carries over
with its date, and the cash is a sale of a part of each lot's cost, in proportion to the cash
and the new shares' value together. A spin-off passes the percentage of the cost the company
gives to new shares of another security, each new lot keeping the date of the lot it came
from. The drawer shows the lots each carries over, in the new security's own decimal places.

A split, merger, spin-off or move typed in a register, or brought from GnuCash, reads as a sale
and a purchase until it is marked: "What it was", in the transaction's details, says which,
with the ratio or the part of the cost where it should not be worked out from the splits.
Marking changes no split, only how the lots follow them, and a transaction that does not have
the shape of what it is marked as is refused, with what it lacks. A trade entered as one keeps
its kind, and changes through its own drawer.

The register of an account holding a security shows each trade's kind in words, the shares,
the price, the value in the trade's currency and the shares held after it, below the shares
held, what they cost, what they are worth at the latest price and the gain not yet taken. A
split, spin-off, dividend or return of capital shows no price, and a merger shows the new
shares' price in their own account. The investment settings set how the book and each account
work out cost, the tax rules, which accounts are taxed later or never, and which income
accounts receive gains.

Under the United States' rules, shares held for more than a year are long term and the rest
short term, counting from the day after they were bought. A holding period carries over
through splits, moves, mergers and spin-offs; reinvested dividends start their own. A sale at
a loss with shares of the same security bought within thirty days either side, in any
account, an IRA's included, is listed as a possible wash sale with the part of the loss that
may not be allowed. It is not adjusted, and wherever it appears Grev says so.

### Lots and gains from GnuCash

GnuCash keeps lots as groups of an account's splits, and posts each gain as a transaction of
its own: a split of no shares carrying the gain in the security's account, against an income
account, linked to the sale. A book brought across keeps both. Each GnuCash lot becomes the
lots its sales chose, the oldest purchase in it first, so the gains Grev works out follow
the lots GnuCash used; accounts with lots choose theirs. Each gain posted on its own is marked
and joined to its sale, and the income accounts gains were posted to, an Orphaned Gains
account included, are marked as receiving them, so nothing is counted twice. Lot titles and
notes are counted, not kept. Every gain GnuCash posted is checked against the one the lots
give, and the import lists the sales where they differ, as when a lot was changed after its
gain was posted. GnuCash's trading accounts come across as equity and hold no lots.

### The Investments screen

The Investments screen opens on the holdings on a day, today unless another is chosen. Its
tiles give what the holdings are worth and how that has moved since the financial year began,
what they cost, the gain not yet taken, the gains taken this year, the dividends and other
income they paid this year, reinvested or not, and this year's return, time-weighted and the
person's own. Below them, each holding sits under the account it is in, such as a brokerage:
the security, the shares, the latest price on or before the day with its date, the value, the
cost, the gain and its percentage, and its part of the whole, with each group's total and the
whole's bold over a thin ink line. A price that is missing, or more than five working days old,
says so with an icon and a word. Holdings sold in full show only when asked. A holding priced in
another currency counts in the book's: its value at the rate on the day, its cost at the rate on
the day each lot came into its account, with its price shown in its own currency. One with no
rate is shown in its own currency and left out of the totals, and said to be.

What needs attention is listed under the table, each a link to where it can be dealt with:
prices missing or old, an account that gave up more shares than it held, sales this year that
may be wash sales, and gains GnuCash posted that differ from what the lots give. The Overview
gains a tile for what the holdings are worth, and says when something on the Investments screen
needs attention.

A security's page gives what every account holds of it, what that cost and is worth, the
gains taken and the income it paid; its returns over this year, one, three, five and ten years,
and since the first purchase; its price over a year, five years or all, as a chart with the same
figures as a table; each lot held with its cost a share, value, gain and term; each part of each
sale, with a possible wash sale marked; and its newest trades and income.

Returns are worked out two ways. The time-weighted return is what the investment itself did: the
time is cut wherever money came in or went out, and the growth of each piece is linked. The
money-weighted return is the person's own: the one rate at which the money put in, grown to the
end, less what was taken out, comes to the value at the end. A period longer than a year also
gives the rate per year. Money crosses into the holdings from accounts that hold money, and from
equity; a dividend paid out leaves them, one reinvested does not, and fees and tax withheld are
part of the return. Shares that arrive in kind, by a move, a merger or a spin-off, count at
their worth that day, so a merger's premium is the old company's return, not the new one's.
So do shares held from before the book began, which come in set against equity: they count at
their worth the day they come in, at that day's price or else the first after it, not at what
they cost years before, which would count all they made before the book as made in its first
days. Every figure is worked out with whole numbers to eighteen places, never floating point,
so every computer gives the same answer.

### Prices from the internet

Fetching is off for every book on every computer until it is turned on, in the Prices tab's
"Prices from the internet" drawer or with `grev fetch-prices --on`. Before anything is sent,
the drawer, and `grev fetch-prices --what`, say what would be sent and to whom, naming each
symbol and the days wanted:

- **To eodhd.com,** over HTTPS: your EODHD key, and for each security with "Fetch its prices"
  ticked, its symbol at EODHD (its own symbol and its exchange's, such as `NWT.US`, unless
  another is given) with the days since its latest price. One call per security.
- **To www.ecb.europa.eu:** a request for one of the bank's published files of euro reference
  rates: the day's, the last ninety days', or the whole history since 1999 when more is needed.
  No key, and nothing from the book.

Nothing else in the book leaves the computer. The connection is checked against the system's
own certificates, and `HTTPS_PROXY` is honoured.

EODHD gives a key to anyone who signs up with it; Grev never signs up for anything. The key is
kept in the system's keychain, under "Grev": Windows Credential Manager, the macOS Keychain, or
the Secret Service on Linux, such as GNOME Keyring or KWallet. It is never written into the book,
its history, a settings file, a log, an export or an error message, and never shown again once
saved: the drawer says where it is kept, with Replace and Forget. `grev price-key --set` reads
it from standard input into the same entry, and `--forget` removes it. On Linux without a Secret
Service the key cannot be saved, and Grev says so.

A price fetched is the day's close as traded, never the adjusted close, kept exactly as EODHD
gives it. Prices given in hundredths, such as a London share's in pence (`GBX`), are kept in
pounds. A rate is kept as the euro priced in the currency, 1 EUR = 1.0841 USD, and other pairs
cross through the euro. Every fetch is one change, "Prices fetched", which one Undo takes back,
and a price typed or read from a file for the same day still comes first. Rates are asked for
only where the book keeps more than one currency.

Each problem is said in words, for the security or currency it is about: the key refused, the
day's calls used up (EODHD's free plan allows 20 a day, counted again after midnight GMT), asked
too fast (Grev waits as long as it is told, up to a minute, and asks once more), a symbol EODHD
does not know or your plan does not cover, no connection, or a currency the bank gives no rate
for. A refused key or a day's calls used up stops the asking; what did come is stored, and
nothing is half stored. The drawer keeps the last fetch's report, whether asked for or made as
the book opened.

The choices, kept for each book on each computer in `price-fetching.json` beside the app's other
settings: the bank's rates on or off (on), and fetching when the book opens in the desktop app,
at most once a day (off). The Prices tab names the European Central Bank and EODHD beside the
prices each gave. Where fetching is on and a key is saved, a security's drawer can also find its
symbol and the currency of its prices at EODHD by its name or ISIN, for one call.

Tests and the development server never reach either service. They answer from recorded
responses in `crates/grev-fetch/tests/responses`, written by hand from each service's
documentation with made-up figures: answers, a refused key, the day's calls used up, a symbol
outside the plan, an unknown one, and a request to wait.

### Investment reports

The Reports screen's Investments group has six reports, each worked out from the same lots,
prices and money in and out as the Investments screen, so their figures agree with it. Each
keeps its choices in its address, can be saved by name, and makes a PDF, an Excel workbook or a
CSV file as the screen shows it. A period by name, such as this year, ends today.

- **Portfolio:** every holding on a day, under the account it is in, with its shares, price,
  value, cost and the gain not yet taken; and over the dates, the gains taken, income, fees,
  money in and out, what it made, and both returns. A brokerage's own cash counts in its value.
  Made is the value at the end, less the value at the start, less money in, plus money out.
- **Investment lots:** each lot with what it cost and what one share cost, each sale beneath it
  with what it brought, its gain and its term, and what is left, its worth and the gain not yet
  taken. A possible wash sale, and anything the lots could not follow, is said beside the sale.
- **Realized gains:** a tax year's gains, the year starting as the book's does, set out as Form
  8949's Part I, held a year or less, and Part II, held longer: the description, the dates
  acquired and sold, proceeds, cost, the code, and the gain or loss, with each part's totals. W
  marks a possible wash sale with the part of the loss that may be disallowed; it is listed and
  not taken from the gain. Accounts outside tax, such as an IRA, are left out unless asked for,
  and said to be. A merger's cash reads as cash for part of the shares.
- **Price history:** a security's or a currency's prices over the dates, one a day with where it
  came from, drawn as a line with the same figures as a table, the first, the last, the lowest
  and the highest, and your trades with what each share cost or brought.
- **Cost basis history:** one holding, trade by trade: the shares in, out and held, the cost
  added, removed and held, the cost a share, and what each sale brought and gained, as a
  weighted-average ledger sets it out. Dates that begin later open on what was held before them.
- **Performance:** both returns, time-weighted and your own, over every period and year by
  year, with the value at the start and the end, money in and out, income, the gains taken and
  what it made.

A security opens its page, and a sale, a trade or a step of a cost basis history opens its day in
the account's register.

## Business

A book can keep a business as well as a household. The Business screen sets the business up
first: its name and address, how to reach it, its tax ids, how it is paid, the language of its
invoices, and the accounts that hold what customers owe it and what it owes suppliers, made where
the book does not have them yet. Its numbering series are made at the same time: invoices, credit
notes, quotes, expense vouchers and bills, each written such as `INV-2027-0001` and starting again
each year, and customers, suppliers, employees and jobs, such as `C-0001`. A series' pattern
writes the number as `{number}` or `{number:4}`, padded with noughts, and the year as `{year}` or
`{yy}`; one series of each kind gives new numbers, and another can take its place.

**Contacts.** A contact is anyone the business deals with: a customer, a supplier, an employee,
or more than one at once, each role with its own number, the next in its series unless one is
typed. A contact keeps its address and where goods go, its tax ids, the address e-invoices reach
it at and the reference it asks for, its currency, terms, language and the format its documents
are sent in, the tax code its lines take, and, for a customer exempt from US sales tax, why and
its certificate. An IBAN, a contact's or the business's own, is tested by its check digits, so
that a slip in one is refused. A contact nothing names can be deleted; any other can be made
inactive. The Contacts tab finds contacts by their words and role, and keeps both in its address.

**Tax codes and rates.** A rate is what one authority charges, such as Washington's state sales
tax, Seattle's, or Germany's standard VAT rate, with the values it has had from date to date,
where each came from, and the accounts its tax is kept in. A tax code is what a document's line is
taxed under: the rates it adds up, so that Seattle is Washington's rate and the city's, and how
its tax behaves: offered on sales or purchases, reclaimed on purchases as VAT is or part of their
cost as US sales tax is, worked out by the buyer under reverse charge, its category in an
e-invoice, and what an invoice under it must say. A rate that changes is changed once, for every
code that adds it up, and a code says what it charges on any day.

Two packs come with Grev, in `packs/tax/`:

- **United States sales tax:** each state's own rate, as Tax Foundation's table of 1 July 2026
  gives it, California, Utah and Virginia with their statewide local taxes as that table counts
  them, from 1 January 2020, with the changes since then that were found and their own sources:
  Louisiana's in 2025, New Mexico's in 2022 and 2023, South Dakota's in 2023, and the District of
  Columbia's rise to 7% on 1 October 2027. South Dakota's 2023 cut is set to end in June 2027, and
  is to be checked before then. Codes for exempt and untaxed sales come with any state.
- **German VAT,** a small pack for e-invoices: the standard and reduced rates with their values
  since 2007 and 1983, 16% and 5% in the second half of 2020 among them, and the codes for nought
  percent, exempt sales, reverse charge given and received, sales to and purchases from other EU
  countries, exports and the small-business rule, each with the wording an invoice must carry,
  drafted from the law. It sets out no return's boxes.

Installing a pack asks what to install and where its tax is kept: in one account, or in one for
each rate. County, city and district rates are typed, or read from a state's published file, whose
columns are proposed and can be changed; the preview says which lines are new rates, new values or
no change, and a file read again changes only what changed. Grev never looks a rate up.

**Terms.** Terms say when payment is due: so many days after a document's date, or a day of the
next month, a month later for a document dated after the cutoff, as GnuCash's do, with an
early-payment discount where there is one. The Settings tab shows what each means for a document
dated today, beside the business's details and its numbering.

**Invoices and credit notes.** The Sales tab lists them, the latest first, each with its status and
what is still owed on it, under tiles for what customers owe, what is overdue, what was issued this
month and the drafts. The tiles count every document, however the list is narrowed. Their amounts
are in the book's currency, each saying how many documents in other currencies it leaves out, and
the overdue tile says how many invoices in other currencies are overdue too; in the list, a figure
in another currency has its code beside it. However long the list, only the rows on screen are
drawn, and the engine sends them a page at a time, as it does on the Purchases and Payments tabs.
A new invoice is a draft, written on its own page line
by line as the register is: a description, a quantity, a price, a discount, the account and the tax
code, with Enter for the next line. A line's amount is its quantity times its price, less its
discount, rounded to the cent once, half away from nought. Tax is worked out for each tax code and
each rate it adds up, on the sum of the lines it covers, and rounded once, as the European standard
for e-invoices sets out, so that an e-invoice will say exactly what the paper says. Prices can
include tax; then each code's tax is taken out of its lines, none of them a whole cent out for the
sake of adding up, and a cent left over is the document's rounding.

Issuing gives a draft the next number in its series and year, and posts one transaction: the
total the customer owes, each account's share, and each rate's tax. The drawer says beforehand
which number it will take and what it will post. The customer's and the business's details are
kept as they were that day, and neither the document nor its transaction can change again: the
register shows the transaction read only, with a link to its document, though it can still be
cleared, matched to a statement and reconciled. Numbers are given only on issue, so drafts leave
no gaps, and undoing an issue gives its number back.

"Credit" writes a draft credit note with the invoice's lines, to change, and "Cancel" issues one
for all of it and marks the invoice cancelled. Either is set against the invoice when issued, and
never credits more than is still owed on it. Either is in the invoice's currency, gives its prices
with or without tax as the invoice does, and gives tax back at the rates the invoice charged, even
where a rate has changed since, so a credit of every line comes to exactly what the invoice did.
In the tax reports the tax comes off on the credit note's own date, so a month already filed stays
as it was. Its e-invoice still gives the invoice's date of supply, as its paper does wherever the
invoice's does. A date of supply typed on a credit note stands for both. A supplier's credit follows
its bill in the same way. "Mark as sent" records that a document went out some other way; undoing
that asks first, since its number has left the building.

**In another currency.** A draft is in its contact's currency, or else the book's, until another is
chosen on its page: one the book holds, or any other Grev knows, which is then added to the book.
Its prices stay as they are typed, and nothing is converted. A cost can be charged on only in its
own currency, so a line that charges one comes off when the draft is saved, as the page says first,
and the cost waits to be charged on again. A credit keeps the currency of what it credits. Issuing
posts to a receivable account in the invoice's currency, at the price list's rate on its date or one
typed. The first invoice, bill or payment in a currency makes the account for it in the same step,
beside the book's own and named after it, such as `Accounts receivable (EUR)`. The drawer says so
beforehand, and so do a repeating invoice's page and the Schedules screen; undoing it takes the
account away again.

**VAT in the country's own currency.** In the EU and the United Kingdom, an invoice in another
currency must also give its VAT in the currency of the country where the VAT is due. The paper gives
it under the total, with the rate; an e-invoice gives it as the second total of tax that the
standard has for it; and the document's page and the drawer show it before it is issued. It is what
the invoice posts to the accounts its VAT is kept in, so paper, e-invoice and book say the same to
the cent. Where the book has no such figure the document leaves it out, and the page and the drawer
say why: the book is kept in another currency than that country's, the VAT is posted together with
something else, or Grev cannot tell which country it is. Sales tax in the United States has no part
in this.

The rate is the one the invoice is posted at: the price list's latest on or before its date, or one
typed when it is issued. The rates Grev fetches are the European Central Bank's. **The law may ask
for another.** The EU's directive has every country accept the European Central Bank's latest rate
on the day the tax falls due, but Germany's own law asks for the Finance Ministry's average for the
month, unless the tax office allows the day's rate; and the United Kingdom asks for the market's
selling rate, or the one its tax office sets for the period. Such a rate can be typed when the
invoice is issued, or entered in the price list, where a repeating invoice takes it from. A credit
note takes the rate of its own date, and one that cancels an invoice the rate of that invoice.

**For less than nothing.** A line's quantity can be less than nought, for a correction or a deposit
given back, so an invoice or a bill can come to less than nothing. The money is then owed the other
way: by the business to its customer, or by the supplier to the business. The lists, their tiles,
the contact's page and the reports take it off what is owed, its figures red and in brackets, and
never call it overdue. Its page offers a refund in place of a payment, and an invoice can be
cancelled as any other. Its paper says how much the business owes the customer, with no day to pay
by and no account to pay into, and its e-invoice gives an amount due below nought. A statement sent
as a letter names no day to pay it by either.

**The paper.** "Save as" on a document's page sets an invoice, a credit note or an expense claim
as a PDF, in the customer's language, English or German, with dates and figures written that
language's way: the business's logo and details at the head, the customer's address where a
window envelope shows it (DIN 5008 on A4, a No. 10 envelope on Letter), the lines, tax by rate, the
VAT in the country's own currency where the invoice is in another, what has been paid and what is
still due, the terms and how to pay, and what each tax code says an invoice must carry. Pages say
"page 2 of 3" and repeat the lines' headings, and no type is smaller than 10 points. An issued
document is set as PDF/A-3b, dated by its issue rather than the moment it is saved, so its file
changes only when what it says does. Its file is kept with the book as the copy sent, linked to its
transaction, and the document's page says when it went out and opens the copy; undoing that asks
first, as marking it sent does. A draft's PDF is marked as a draft, has no number, and records
nothing.

The Settings tab shows the logo, chosen in the business's details and kept with the book as a
document, and the template documents are set with: the one Grev comes with, which can be saved
to a file to start from, or a book's own Typst file, tried on a made-up invoice before the book
keeps it and refused with Typst's own message when it fails. "Use the built-in template" goes back.

**E-invoices.** "Save as" also writes an issued invoice or credit note as an e-invoice, in the
European standard's CII syntax: Factur-X, the same as ZUGFeRD, a PDF/A-3b of the paper with its
data inside, at the EN 16931 profile; or XRechnung 3.0, the data alone, as German public bodies
take it. The format a contact takes comes first. The data is the document's own, as kept when it
was issued, with tax codes of one category and rate added together as the standard asks, so it
says exactly what the paper says. The standard has no price below nothing, so a line that takes
something off has a quantity below nothing instead. Typst sets the PDF and attaches the data, and
Factur-X's own description of it, which Typst cannot write, is added to the file's metadata as an
update at its end. A draft has no number, so it is never written as an e-invoice.

What each format needs is checked, and anything missing is named: the business's contact and
phone, the customer's reference (such as a Leitweg-ID) and electronic address, how to pay, a tax
code's category or the reason for an exemption. A tax code with no category in e-invoices, such as
US sales tax, cannot be sent as one, and lines outside the scope of VAT cannot share one with any
other. The standard's amounts have two decimal places at most, so an invoice in a currency with
three, such as the Kuwaiti dinar, goes out as a PDF alone. For a contact who takes e-invoices this
is checked before the number is given, so that no number goes to an invoice that cannot be sent. An
issued document keeps the details it was issued with, so a detail given later reaches only documents
issued after it; an invoice issued without one is cancelled and issued again to go out this way.

Before a file is handed over, Grev reads it back with its own reader, and it must say all it was
given. Both formats pass the official checks, run on this computer on 70 made-up documents, each
written both ways: KoSIT's validator 1.6.3, with the XRechnung 3.0.2 configuration of 31 August
2026, accepts every XRechnung file and the data in every Factur-X file, and Mustang 2.27.0 finds
every Factur-X file valid, as PDF/A-3b and as EN 16931 data. The documents are for a public body,
firms and a private customer. They cover every sales code in the German pack and a sale outside the
scope of VAT, prices including tax, discounts, credit notes, cancellations, part payments and costs
charged on, in seven currencies; 17 of them also give their VAT in the country's own, and 24 are for
less than nothing. Neither validator is part of Grev, nor run by it.

**Bills, supplier credits and expense vouchers.** The Purchases tab keeps them, under tiles for
what you owe (and what of it is overdue), what falls due within seven days, what was entered this
month and what is to be paid back to employees, each in the book's currency and saying how many
documents in other currencies it leaves out. Beside its kinds and states, the list can show just
what is overdue, as the Sales tab's can, or what falls due within seven days as well. All three are
written as invoices are, a bill with the supplier's own number, and entered rather than issued.
Each line's account takes its amount, with any tax that is not reclaimed, as US sales tax is not,
added to it; tax that is reclaimed goes to its account, and tax the buyer works out, under reverse
charge, goes to both sides. A voucher's lines paid with the company card are taken from the card's
account rather than owed to the employee. An entered bill can be taken back to a draft and changed
while nothing is set against it. It keeps its number, so it is entered again rather than deleted.

A supplier's invoice waiting in Documents can be entered as a bill from its review. The supplier is
found by the VAT id its e-invoice gives, then by name, or made with what the e-invoice says of
them: their address, tax ids, electronic address and bank. An e-invoice's lines come across
exactly, each with the tax code of its category and its rate on the bill's date, wherever the book
has such codes and the lines come to what the document says; review lists them before the bill is
entered. Any other document is one line of its total, with its tax when a tax code is chosen.
The document then stays with the bill, a draft taken back included: it cannot be
sent back to review, unlinked, replaced or deleted, its page names the bill, and the bill's page
links back to it.

**Payments.** The Payments tab lists money received from customers and paid to suppliers and
employees, and refunds either way, the latest first, each with what it settled and what is left of
it, under tiles for what came in and went out this month and what waits to be set against anything.
The tiles count every payment, however the list is narrowed. Their amounts are in the book's
currency, each saying how many payments in other currencies it leaves out, and the last says how
many payments in other currencies wait too; in the list, a figure in another currency has its code
beside it. The list can show just the payments that are not all set against something. A refund says
which payment it pays back: by its number, or by its day where it has none, as the inbox and the
command line do. "Record a payment", there, on a contact's page or on a
document's page, opens a drawer that proposes what the money settles: the document it was opened
from first, for a part payment too; then, or where it was opened from none, one the money matches
exactly, or else the oldest due, as far as the money goes. One payment settles items in one
currency. Where a contact has something open in several, the drawer says how many are in each and
starts with the contact's own, where anything is open in it, and a click settles another's instead.
Each share can be changed, and once any is, the drawer ticks nothing that was not, as the amount or
the day is put right. What is not set against anything waits on account, as a credit; what a refund
pays back beyond a credit is money owed, and the drawer says by whom. An amount or a day that
cannot be taken is said to be, and the form stays as it is. Paid within the days its terms allow, a
document's early-payment discount is taken, and lowers the tax it was charged where its tax code
says so, as VAT does and US sales tax does not. A small difference can be written off, and settles
as the money does. Money in another currency settles what it is worth at the price list's rate on
its day, or at one typed, and the drawer proposes again as the rate or the difference is typed.
Discounts and write-offs go to accounts the business's details name.

A payment is one transaction, between the bank and what the contact owes, and can be changed
later, what it settles with it. It opens with what it was recorded with: what was written off,
which stays in the account it went to while it is as much, and a rate typed for it, which is its
own until another is typed or the field is emptied. Given another amount, it goes first to what it
settled; made a refund, or another kind of payment, it is offered what that settles instead. What
was written on its lines in the register stays on them. Nothing is cut up or moved to settle a
document: a payment and what it settles are paired, and what is open on each is what is left.
"Apply credit" pairs a credit note, or money waiting on account, with what is open with the same
contact, and no money moves. A document's page says what settled it, and "Take apart" undoes a
pairing, leaving both open again. A transaction cannot be changed so that it no longer covers what
is set against it, nor given another contact or account, until that is taken apart; deleting it
takes its pairings with it, and undo brings them back.

**A contact's page** leads with what they owe or are owed, what of it is overdue, any credit of
theirs waiting, and this year's sales or purchases; then what is open with them, their documents
and their payments. Its figures are in the contact's own currency, or else the book's. Each amount
says how many items or documents in other currencies it leaves out, and the tiles say how many
items are overdue, and how many credits wait, in others; below them, a figure in another currency
has its code beside it.

**Payments from the bank.** The inbox proposes a statement line as a payment when its amount is
what one of a contact's documents still owes, or several, or when it names a document's number or
the contact. It is ready to enter only when both the amount and a number agree, and waits to be
checked otherwise. The list names the items it would settle, up to three; of more, it names the
first two and counts the rest, and the line seen in full names them all. Entering it records the
payment with what it settles. A line that would go to a receivable or payable account without a
contact asks for one, and "Record as a payment" opens the drawer with the line's date, amount and
account, and with the items the inbox proposed, if any.

**Jobs.** A job is a piece of work for a customer, or with a supplier: its name, a number from the
job series unless one is typed, the customer's own reference, a rate and notes. A document can
name a job of its contact's, and each line can name one of its own; a line for a job typed with no
price takes the job's rate. A credit note is for the job of the invoice it credits. The Jobs tab
lists the jobs with what each has earned less what it has cost, before tax: its invoices less its
credit notes, and the lines of bills and vouchers that name it, in the book's currency, saying how
many documents in other currencies are left out. The tiles over them count every open job, and
every cost waiting to be charged on, for a job or for none, however the list is narrowed. A job's
page leads with those figures and the costs it has waiting to be charged on, then lists its
documents, and "New invoice for this job" starts a draft for it. A closed job keeps everything
that names it but takes nothing new; one that nothing names can be deleted.

**Costs charged on.** A bill's or voucher's line can be charged on to a customer, and name one of
their jobs. It then waits as a cost to charge on, and a draft invoice to that customer, in the
same currency, offers "Add costs to charge on": each cost chosen becomes a line at what it cost,
or with a markup, posted to the business's account for costs charged on, or else the customer's
income account, or else the account the cost itself was posted to, and taxed as the customer
is. The draft says how many more wait in other currencies, as each can go only on an invoice in
its own. What was given back to the supplier comes off the invoice in the same way, as a quantity
below nothing. The line names the cost it charges, so no cost is charged twice: deleting the draft,
or taking the line off it, frees the cost again, and a bill whose cost an invoice charges on cannot
be taken back to a draft.

**Quotes.** A quote is written as an invoice is, with the last day it holds, and numbered from a
series of its own when issued. It posts nothing and asks for nothing to be paid. It can be saved
as a PDF and marked as sent, then marked as accepted or declined; once its day has passed it shows
as expired, and can still be accepted if the customer agrees. "Make an invoice" copies an accepted
quote into a draft invoice that names it, and makes another only once that one is deleted or
cancelled. The Sales tab can list quotes alone, led by what waits for an answer, what has been
accepted and not yet invoiced, and how many have expired. The two amounts are in the book's
currency, and each says how many quotes in other currencies it leaves out.

**Repeating invoices.** "Repeat" on an issued invoice copies it into a repeating invoice, the
template each new one is made from, and sets its schedule as other schedules are set: from when,
how often and until when. On each date the schedule issues an invoice from the template, or
leaves one as a draft to look over, in the same step that moves the schedule on, so that Undo
takes both back. One set to be made without asking is made when the book opens, which says so,
with a way to undo it; others wait on the Schedules screen, which lists repeating invoices beside
the other schedules and opens each one's template. A template's lines are changed on its own
page, and each invoice takes them as they are on its date.

**From GnuCash.** Importing a GnuCash book brings its business with it: customers, vendors and
employees as contacts under their own numbers, jobs, payment terms, the firm's details, tax tables
as tax codes, and invoices, bills, expense vouchers and credit notes. A posted document comes
across as issued, with the lines, tax and total GnuCash posted; any other is a draft. GnuCash cuts
a payment into a piece for each lot it settles; Grev leaves the payment whole and pairs it with
what it settled, so each document is as open as it was. A payment sent back is paired with its
reversal, which leaves its invoice open again. The numbers GnuCash gave are kept in closed series
of their own, and new documents carry on from the highest.

Some of what GnuCash allows is kept for the documents that used it, and offered for nothing new: a
tax that is a fixed amount, or that takes a percentage off, and an earlier version of a tax table
since changed. Where GnuCash took a discount alongside its tax or after it, or rounded a tax
otherwise than Grev would, the document keeps GnuCash's figures. The import's report lists these,
and whatever had to change or could not be brought across: orders, which Grev does not have, a
number two contacts shared, and what GnuCash's own Check & Repair would mend. Each document's and
payment's open amount is checked against the file's lots once written, and any that differ are
listed.

**Business reports.** The Reports screen's Business group holds nine, each with its dates and
choices kept in its address, saved by name, and saved as a PDF, an Excel workbook or a CSV file:

- **Receivables ageing** and **payables ageing:** what each contact owes, or is owed, on a day,
  in buckets of days past due or since issued, with credits apart, sorted by name, by total or
  with the oldest first. A contact's name opens their statement.
- **Statement:** a customer's, supplier's or employee's account over dates: the balance before,
  each document and payment with the balance after it, the balance at the end, and how old what
  is still open is. A contact's page opens it, and "Save as a letter" sets it as a letter to send,
  in the contact's language.
- **Sales by customer** and **purchases by supplier:** how many documents, their net, tax and
  total, credit notes taken off; sales adds the costs charged on and the margin. A contact opens
  the journal of their documents.
- **Sales tax by jurisdiction:** for each rate, a state's, a county's or a city's, what was taxed
  at it and its tax, from the documents issued, by the date of supply; sales with no tax are
  listed apart, by why: the customer's exemption, the code's own reason, or no code. Each opens the
  journal of its documents, those with no tax too.
- **Tax by code:** sales and purchases under each code, net and tax, and what of the purchases'
  tax is reclaimed: what any return is filled in from, VAT's included. Each code opens the journal
  of its documents, and so does what has no code. Documents in other currencies have tables of their
  own; their VAT in the book's currency is in the accounts it is kept in.
- **Job profit:** each job's income, its costs and the margin, open or closed.
- **The invoice journal:** every document over dates, with its number, date, contact, net, tax,
  total, what was settled and what is still open. A rate, a code or the lack of one, a reason for no
  tax, a contact or a job narrows it, each shown as a choice that can be taken away, and a document
  opens its page.

**Reminders.** "Send reminders", on receivables ageing, lists each customer with something
overdue: what, by how many days, when they were last reminded, and which reminder is due next, a
first, a second or a final notice. Sending one sets the letter in the customer's language, keeps
it with the book, and records it; Undo asks before taking that back, since the letter has gone.
The reminders sent are listed below.

**Elsewhere.** A receivable or payable account's register says who each row is with and what is
still open on it, and `contact:"Harbor Lane"` in its filter keeps one contact's rows. Any
transaction can say who it is with, in its details, and its history names who it was with. The
Overview gains "Owed to you" and "You owe", each saying what of it is overdue and how many
documents in other currencies it leaves out. It points to overdue invoices, bills due within seven
days or overdue, the drafts on each of the Sales and Purchases tabs, and payments not yet all set
against something, each opening a list of just those.

`verify` checks that each issued document's figures add up and agree with its transaction, that
no number is missing from a series, and that every pairing is of one contact's debit and credit in
one account and sets no more against either than it holds.

## Speed, measured

On a made-up book of 100,000 transactions, all in one account, on Windows (the optimized
desktop build, WebView2), measured again for milestone 5:

| What                                  | Measured                                  |
| ------------------------------------- | ----------------------------------------- |
| Opening the book                      | under 50 ms                               |
| Opening the register the first time   | about 0.5 s                               |
| Any page of 200 rows                  | 1 to 3 ms                                 |
| Saving, then the register catching up | 5 to 7 ms, then 11 to 12 ms               |
| Scrolling, steady and a fast fling    | 60 frames a second, slowest frame 17.2 ms |
| A jump to the middle                  | filled in 14 to 30 ms                     |
| A key typed, to the screen            | 11 ms most often, at most 28 ms           |
| A filter over all 100,000             | 1 to 9 ms                                 |
| Autocomplete                          | 1 to 2 ms, from the first letter          |

The engine's own answers (a page, a save, a filter, autocomplete) are timed over the development
server with `tools/perf/measure-engine.mjs`, and the rest in the desktop app with
`tools/perf/measure-register.mjs`. A filter's first answer takes up to 9 ms, and the same filter
again about 1 ms; a save waits on the disk, so the odd one takes longer. Measured again at
milestone 6's end, the engine's answers are as they were: the first page 0.44 s, a page 2 to 3 ms,
a save 7 ms and catching up 12 ms, a filter 2 to 9 ms and autocomplete 1 to 2 ms. The register was
timed again too once its rows could grow to fit long words, beside the build before that: on this
book, and on a copy with one in five of its latest 6,000 rows several lines tall, it still scrolls
at 60 frames a second, slowest frame 17.6 ms, and a jump is filled in 14 to 35 ms.

The first time a milestone 5 book is opened, its upgrade to schema 19 takes 0.45 s, and schema 20
adds 0.1 s. Not yet measured on macOS or Linux (WebKitGTK), where the scrolling target still has to
be shown.

Such a book takes 225 MB on disk, about 2.25 KB a transaction, and `grev sample` writes
it in about 6 s. More than half of it is the change history. To see where the bytes go,
table by table and index by index:

```
cargo run --release -p grev-store --example space -- ./big-book
```

### Accounts

On the same book, over the development server with `tools/perf/measure-accounts.mjs`, measured for
milestone 7:

| What                                                        | Measured       |
| ----------------------------------------------------------- | -------------- |
| Adding, changing, moving, closing or deleting an account    | 1.2 to 7 ms    |
| What uses an account with all 100,000 transactions          | 39 to 46 ms    |
| The register, after a change to an account none of it shows | 11 to 12 ms    |
| The register, after another name for an account it shows    | 0.39 to 0.42 s |

Now and then a change takes 70 to 90 ms, as any save did before, when SQLite moves what was written
lately into the book's file. The register keeps its rows through a change to an account unless one
of them would read differently for it. Another name does that, since a filter looks at the names, so
the register is worked out again, as when it is first opened. A page, a save, catching up, a filter
and autocomplete take as long as they did before accounts could be managed here, timed in turn with
the build from before.

### Copies of a book

On the same book, over the development server with `tools/perf/measure-copies.mjs`, measured for
milestone 7:

| What                                         | Measured      |
| -------------------------------------------- | ------------- |
| A copy, checked and named                    | 0.95 to 1.4 s |
| A save while a copy is made                  | 2 to 12 ms    |
| The list of nine copies                      | 7 to 9 ms     |
| A check of the whole book                    | 1.7 to 1.9 s  |
| A save while the book is checked             | 3 to 8 ms     |
| Going back to a copy, until the book is open | 1.5 to 1.7 s  |

A save with nothing else going on takes 2 to 9 ms, and now and then 65 to 95 ms, when SQLite moves
its log into the file; so a copy or a check beside it does not slow it down. The copy made before an
upgrade adds about 1.05 s to it. Opening this book takes 8 ms longer than before books were copied,
42 ms in all. Saving and the register take as long as they did, timed in turn with the build from
before.

### Moving a book

On the same book, without documents, from one folder to another on the same disk, over the
development server with `tools/perf/measure-move.mjs`, measured for milestone 7:

| What                                                | Measured     |
| --------------------------------------------------- | ------------ |
| A move, until the book is open in its new place     | 5.1 to 5.3 s |
| A save while the book is moved, the middle one      | 3 ms         |
| A save or a page that comes as the book itself goes | up to 3.5 s  |
| Whether the book is in a good place, asked first    | 76 ms        |
| The same again, or where a new book goes            | 7 to 12 ms   |
| The books opened lately                             | 0.6 to 2 ms  |

Each file beside the book is written through to the disk and read back, so many small ones take
longer: in the desktop app a book of 423 MB, with 1,000 documents and 2,000 files of what was read
of them, took 19 s. Starting, saving and the register take as long as they did, timed in turn with
the build from before. `grev new` takes 65 ms longer, 145 ms in all, as it asks Windows about the
folder.

### Taking everything out

On the same book, over the development server with `tools/perf/measure-export.mjs`, measured for
milestone 7:

| What                                          | Measured     |
| --------------------------------------------- | ------------ |
| Everything, until the new folder has its name | 2.3 s        |
| The same, with saves all the while            | 2.6 to 2.7 s |
| A save meanwhile                              | 2.5 to 11 ms |
| A page of the register meanwhile              | 11 to 40 ms  |
| Stopping it, until nothing of it is left      | 9 to 29 ms   |

That makes 69 MB: 39 MB of lists, and 15 MB each for the workbook and the ledger. With nothing else
going on, a save takes about 3 ms and a page 11 to 13 ms.

From the command line it takes as long, and at most 104 MB of memory. The business with 99,877
transactions and the book of 98,606 with investments, both described further down, take 5.2 s and
3.3 s, and at most 138 MB. When Windows has not read a book lately, as after a restart, the disk
makes it longer: 3.4 to 7.5 s for the first book, 9 to 13 s for the business and 6.4 to 8.7 s for
the investments. Each document is written through to the disk, so 1,000 small ones add 3 s.
Starting, saving and the register take as long as they did, timed in turn with the build from
before.

### Everyday money

On a copy of that book with a 10,000-line statement imported and entered, 108,668
transactions in all (the optimized build, timed from the command line), measured again for
milestone 5:

| What                                           | Measured                            |
| ---------------------------------------------- | ----------------------------------- |
| Importing a 10,000-line OFX file               | 0.6 to 0.7 s                        |
| The inbox's first answer, 10,000 lines waiting | 0.42 to 0.45 s                      |
| Entering 9,036 ready lines                     | 2.5 s                               |
| The reconcile screen's answer                  | 16 to 18 ms                         |
| Reconciling 9,036 splits, then reopening them  | 0.78 to 0.87 s, then 0.32 to 0.34 s |
| A month of a budget against what happened      | 1 ms                                |
| A whole year of it                             | 1 ms                                |
| A new budget from last year's figures          | 0.065 to 0.068 s                    |

Importing those 10,000 lines adds 12 MB to the book, and entering them 31 MB more, most of
it the change history that lets each step be undone. Entering is about a tenth slower than
before reports came (2.25 s), for the monthly total each new transaction adds to; budgets
read those totals, and are quicker for them (3 to 4 ms a month and 13 ms a year before).

Since milestone 6, what SQLite sets aside while it writes, so that one row can be taken back on its
own, is kept in memory rather than in a temporary file, and large writes take less. Measured again
in the same way: importing the statement takes 0.31 to 0.44 s, entering the ready lines 1.4 to
1.5 s with the first answer, and reconciling them 0.50 to 0.53 s. `grev sample` takes about 6 s,
where just before the change it took 17 s, and once 54 s.

With the 10,000 lines waiting, the inbox's first answer takes 0.21 to 0.22 s, and entering the
ready lines with it 1.15 to 1.27 s, where just before they took 0.47 to 0.48 s and 1.39 to 1.42 s:
the transactions it learns from are read without copying each id as text, and a line's repeats
are looked for only among the lines with its amount, not among all 10,000.

### A business from GnuCash

On an invented GnuCash book of 40,853 transactions over eight years: 20,000 everyday ones, and
10,000 invoices to 300 customers, 2,000 bills and 303 credit notes, with their payments (the
optimized build, timed from the command line, five times each):

| What                                                        | Measured       |
| ----------------------------------------------------------- | -------------- |
| Importing it, from compressed XML (3.2 MB, 119 MB unpacked) | 6.9 to 7.0 s   |
| Importing it from SQLite                                    | 6.5 to 6.6 s   |
| The same transactions, without the business records         | 3.72 to 3.92 s |
| The 20,000 everyday transactions alone                      | 1.39 to 1.44 s |

So the business records take 3 s more than the transactions they post, and every document
comes across as open as GnuCash left it. It takes as long with every invoice to one customer.
The book takes 238 MB, against 119 MB without the business. Schema 20, which keeps each part in
a receivable or payable account as the transactions go in, adds 11 MB of that and 0.2 to 0.3 s
of the processor's time, about 4%; the ledger alone takes 0.1 s more. Now and then an import
took 30 to 50 s instead, twice with the build first timed here and more often before the change
above. No cause was found: nothing else was busy, and it would not happen again on purpose. While
schema 20 was timed it happened to the builds before and after it alike, and a 42.5 s import used
6.6 s of the processor, as an ordinary one does: it was waiting, not working.
`tools/perf/make_gnucash_book.py` writes these books.

### Business

On a bigger invented book of the same kind, 121,859 transactions over eight years: 80,000 everyday
ones, and 20,000 invoices to 300 customers, 4,000 bills and 606 credit notes, with their payments.
Its last year, 2024, holds 14,637 transactions, 2,132 invoices, 426 bills and 64 credit notes. The
optimized build, timed over the development server with `tools/perf/measure-business.mjs`, three
times each, each report over that last year, and the inbox on a copy with a 10,000-line statement
waiting:

| What                                                          | Measured                      |
| ------------------------------------------------------------- | ----------------------------- |
| Receivables ageing as the book opens, then again              | 104 to 130 ms, then 4 to 7 ms |
| Every contact's open items as the book opens                  | 115 to 121 ms                 |
| Every contact's open items after a change, then again         | 29 to 36 ms, then 6 to 9 ms   |
| Issuing an invoice, entering a bill, recording a payment      | 3 to 5 ms each                |
| A draft's figures, each time one of its lines changes         | 4.5 to 9 ms                   |
| A contact's page                                              | 4 to 6 ms                     |
| The Sales list's first page after a change, then again        | 23 to 31 ms, then 1 to 2 ms   |
| A page from its middle; what a customer's name finds          | 1 to 2 ms; 5 ms, then 1 ms    |
| The Purchases list's first page after a change, then again    | 8 to 15 ms, then 1 to 2 ms    |
| The Payments list: any page, or what a name finds             | 6 to 11 ms                    |
| Sales tax by jurisdiction                                     | 27 to 42 ms                   |
| Tax by code                                                   | 22 to 26 ms                   |
| Sales by customer                                             | 12 to 26 ms                   |
| Purchases by supplier                                         | 9 to 10 ms                    |
| Job profit                                                    | 16 to 27 ms                   |
| The invoice journal                                           | 17 to 19 ms                   |
| The statement of the busiest customer (25 lines)              | under 1 ms                    |
| Who is due a reminder                                         | 5 to 7 ms                     |
| The inbox's first answer after a change, 10,000 lines waiting | 53 to 55 ms, then 2 ms        |
| Upgrading the book to schema 20 (564 MB)                      | 0.5 s                         |

The book keeps each transaction's part in a receivable or payable account beside it, up to date
with its splits (schema 20: 41,858 parts here, in 21 MB), so the first answer about what is open
reads every contact's parts rather than working them out from 303,448 splits; the ageing above
pays for that. Everything after it is read from what the engine keeps, and a change catches up
only the transactions it touched. From the command line, where each run starts afresh, the three
reports over a year take 31 to 53 ms, the receivables ageing 88 to 90 ms and a statement 4 to
6 ms, as it reads only its own contact's items; the inbox's first answer takes 0.35 to 0.37 s,
against 0.21 to 0.22 s on the everyday book above. Just before, it took 0.73 to 0.85 s, as besides
learning from all 121,859 transactions it read every one of the account's 96,647 unreconciled
splits to find those in the statement's dates; when fewer transactions lie in those dates, they
are found through them instead.

Each list comes 200 at a time, with how many there are and the figures over all of them: the
first page of sales is 85 KB, where the whole list was 8.7 MB and took 168 to 184 ms. The engine
works out a side's documents once after each change, most of what the first page takes, and keeps
the last four lists it was asked for; a page of payments is worked out from the open items each
time. Straight after the engine starts, a list asked for before anything else also reads every
contact's open items, and its first page takes 0.12 to 0.16 s. On screen, the Sales, Purchases and
Payments tabs draw only the rows in view and ask for each page as its rows come near, so on this
book each opens in 34 to 69 ms (in a browser, against the development server), against 0.15 to
0.26 s when the whole list came at once.

An invoice's PDF takes 2 to 7 ms and its Factur-X 3 to 6 ms, on the sample book; the first after
the engine starts takes 21 ms, reading the typefaces. Measured again for milestone 7, in turn with
the build from before an invoice gave its VAT in a second currency, either takes 4 to 11 ms with
both builds, most often 5 to 6 and once in a while some 30, in the book's currency or another; the
first after a start takes 13 to 20 ms. `grev verify` reads the bigger book in 4.2 to 4.5 s, checking
each kept part against the splits it comes from.

Most of the room a business takes is its change history, which lets each step be undone and shows
how each record came to be as it is. The sample's ten-year book (`grev sample --spread --business
--years 10`), with 99,877 transactions and 30,782 invoices, bills and other business documents,
takes 680 MB, 402 MB of it history. The spread sample's household, whose small business has none of
those documents, takes 241 MB for 99,530 transactions, 136 MB of it history. About 330 MB of the
first book's history is the business's, some 11 KB for each document and what pays it: 215 MB for
the documents, with their lines, their tax and the details they were issued with, 98 MB for the
transactions they and their payments post, and 16 MB for what settles what. The sample drafts and
issues each document in one step; saving a draft of two lines again, with one price changed, adds
2.7 KB.

### Documents

On a copy of the 100,000-transaction book with 1,000 made-up receipts waiting: 300 for
transactions in it, 492 from shops it knows and 208 from places it has never seen (`grev
sample-documents --book`). The optimized build, timed with the `review-speed` example, again at
milestone 6's end:

| What                                             | Measured                    |
| ------------------------------------------------ | --------------------------- |
| Adding and reading the 1,000 PDFs, 100 at a time | 27 s, about 27 ms each      |
| The list's first answer, every proposal made     | 0.31 to 0.34 s              |
| Later answers                                    | 2 to 2.6 ms                 |
| After a change to the book                       | 57 to 62 ms                 |
| One document's review                            | 0.1 ms                      |
| A page with its picture                          | 0.2 to 0.5 ms               |
| Moving to a document: three answers and a page   | 19 to 36 ms (debug, served) |

All 300 receipts for a transaction in the book were surely matched to it, and none of the
other 700 was taken for one; 491 of them were ready to enter with accounts learned. The last
row is milestone 3's, timed in the browser against the unoptimized development server, from
asking to a decoded page, without drawing it.

```
cargo run --release -p grev-cli -- sample-documents ./receipts --book ./big-docs --count 1000
cargo run --release -p grev-app --example review-speed -- ./big-docs ./receipts
```

With 9,000 more made-up receipts on that book, 10,000 in all, each added and read, the
`search-speed` example times the list under a filter, after its first answer, also at milestone 6's
end:

| What                                                               | Measured                |
| ------------------------------------------------------------------ | ----------------------- |
| Adding and reading the 9,000 PDFs, 100 at a time                   | 353 s, about 39 ms each |
| The list's first answer, 10,000 waiting, every proposal            | 1.05 to 1.13 s          |
| Later answers, no filter                                           | 15 ms                   |
| A word, a word's start or a phrase, in the text read               | 18 to 27 ms             |
| Terms: `supplier:`, `kind:` with `amount>`, `from:` with `linked:` | 18 to 27 ms             |
| A register of 100,000 transactions, `document:no`                  | 3 ms                    |
| The Keeping tab's periods and the documents past them              | 13 ms                   |
| The room documents take, looking at every file, asked for apart    | 0.44 to 0.61 s          |

Each document adds about 1.1 KB to `book.db`, with its history. Its original takes what the
file takes: 2.1 KB for these receipts. The cache takes more: the pages drawn for the viewer,
about 74 KB a receipt (199 KB before milestone 3's end, in full colour; a document read then
keeps its larger page until it is read again), a 10 KB thumbnail, and its share of the cache's
own database, 58 MB for the words of all 10,000. The Keeping tab shows both.

The same answers over the development server, with `tools/perf/measure-documents.mjs`, on the book
of 1,000 receipts, measured again for milestone 5: the list's first answer 0.45 s and later ones 3
to 5 ms, a search 2 to 6 ms, a review 0.6 ms, a page 1.2 to 1.3 ms, the Keeping tab's periods
1.5 ms and the room taken 0.11 s, and adding a 2 MB file 15 to 17 ms, with the list caught up
0.11 s later. At milestone 6's end: 0.34 to 0.37 s and 4 to 5 ms, a search 2 to 8 ms, a review
1 ms, a page 1.5 ms, the Keeping tab's periods 2 ms and the room taken 0.06 to 0.09 s, and adding
a 2 MB file 17 to 24 ms, with the list caught up 0.07 s later, or 0.14 s when the file finishes
being read meanwhile, as the list is then worked out twice.

```
cargo run --release -p grev-app --example search-speed -- ./big-docs
```

### Reports

On a made-up household book of 99,530 transactions over eight years and 89 accounts
(`grev sample --spread`), the optimized build, each a whole round trip over the
development server with `tools/perf/measure-reports.mjs`, measured again for milestone 5:

| What                                                    | Measured                   |
| ------------------------------------------------------- | -------------------------- |
| The Overview, every figure and chart on it              | 5 to 7 ms                  |
| A balance sheet, income statement or trial balance      | 2 to 5 ms                  |
| Cash flow, and the budget against what happened         | 11 to 17 ms, and 3 ms      |
| By month over two years, or set against a year before   | 3 to 6 ms                  |
| With a filter, over a year                              | 14 to 32 ms                |
| With a filter, over all eight years                     | 139 to 292 ms              |
| An exploration over a year                              | 16 to 22 ms                |
| An exploration over all eight years                     | 158 to 173 ms              |
| Expenses with every account below it, in the register   | 0.56 s, then 1 to 3 ms     |
| Upgrading the 100,000-transaction book to these reports | 0.32 s, once               |
| A PDF of one page, and of six                           | 8 to 10 and 48 to 51 ms    |
| A statement as a workbook, or as a CSV file             | 1 to 4 ms, 0.4 to 1.6 ms   |
| Sales tax over a year by quarter, two years by month    | 15 to 19, 28 to 30 ms      |
| Sales tax over all eight years, by year                 | 141 to 165 ms              |
| Tax lines over a year                                   | 2 ms                       |
| The reconciliation report: the latest, the first of 95  | 33 to 34 ms, 103 to 121 ms |

The first answer after the book opens, the Overview's, takes 44 ms, or 0.32 s when the
computer has not read the book for a while. Figures come from a total for each account and
month, kept by the database as each transaction is saved; a save is no slower for it (5 to
8 ms, as before). When the computer has not read the book for a while, the first filter over
all eight years waits about 2 s for the disk, and the first register of Expenses 0.83 s.
The upgrade was timed on a copy of the documents book above, from milestone 3's schema.

A reconciliation report takes longer the more reconciliations came after the one it sets out,
since any of them may have covered a line the statement did not yet have: the first of 95
reads the lines of the 94 after it.

A PDF takes about 8 ms a page, each different from the last: nine pages of an income
statement by month over two years took 65 ms from the command line. One asked for again
comes back sooner, from what Typst kept. Typst makes each program that sets PDFs about 41 MB
larger: the optimized command line is 63 MB, against 20 MB without it.

Measured again at milestone 6's end, three times over, most are within their ranges above. A filter
over all eight years took 148 to 348 ms, as uneven as before, and an exploration over all eight
years 167 to 210 ms: each exploration now also reads who every transaction is with, so that it can
be grouped by contact.

### Investments

On a made-up book of 98,606 transactions over ten years, with 61 securities held in 62
accounts, 13,962 trades (two splits, a merger and a spin-off among them), 2,051 lots chosen for
sales and 162,323 prices (`grev sample --spread --years 10 --transactions 85000 --investments
--securities 60`), the optimized build, each a whole round trip over the development server
with `tools/perf/measure-investments.mjs`, measured again at the milestone's end:

| What                                                 | Measured                          |
| ---------------------------------------------------- | --------------------------------- |
| Every holding, its lots worked out from the book     | 128 to 135 ms, once               |
| Every holding after a trade, or after another change | 4 to 27 ms                        |
| Every holding again, until the book changes          | 1 to 1.5 ms                       |
| The Investments screen after a trade                 | 42 to 65 ms                       |
| The Investments screen after another change          | 64 to 68 ms                       |
| The Investments screen again, until the book changes | about 1 ms                        |
| A security's page                                    | 31 to 44 ms                       |
| One security's returns over every period             | 10 to 12 ms                       |
| Every holding's returns over every period            | 243 to 307 ms                     |
| A trade's preview, a purchase or a sale              | 4 to 6 ms                         |
| A split's or a merger's preview                      | 4 to 5 ms                         |
| Saving a trade, once its preview is shown            | 6 to 14 ms                        |
| A security's register, a page of 200 rows            | 2 to 5 ms                         |
| One account's lots and sales                         | 5 to 8 ms                         |
| Every lot and sale in the book                       | 131 to 161 ms                     |
| The securities, and every price list's latest        | 10 to 13 ms, 9 to 10 ms           |
| One security's prices over ten years                 | 10 to 12 ms                       |
| Upgrading the 100,000-transaction book to schema 14  | 0.2 s, once                       |
| The portfolio over this year, first and then again   | 107 to 110 ms, then 60 to 62 ms   |
| Investment lots, every holding                       | 12 to 14 ms                       |
| Last year's realized gains                           | 7 to 8 ms                         |
| Ten years of one security's prices, with its trades  | 12 to 15 ms                       |
| One holding's cost basis history                     | 24 to 25 ms                       |
| Performance over every period and year               | 317 to 320 ms, then 275 to 279 ms |

In one currency, with every holding and the euro accounts converted into dollars, each first
after a change that touches no account, then again (`tools/perf/measure-converted.mjs`):

| What                                               | Measured                      |
| -------------------------------------------------- | ----------------------------- |
| A balance sheet, or a trial balance                | 10 to 14 ms                   |
| An income statement over a year, and over ten      | 3 to 4 ms, 17 to 20 ms        |
| A cash flow over a year                            | 17 to 21 ms                   |
| The Overview, every figure converted               | 68 to 77 ms, then 23 to 26 ms |
| The Accounts screen                                | 2 to 3 ms                     |
| An exploration over a year, month by month         | 15 to 19 ms                   |
| A euro account's register with each row in dollars | 1 to 2 ms                     |

The rates are read once and kept until a price, an account or a commodity changes. The
household book's reports above, whose euro account has no rate and is left out, take as long as
they did before.

A trade's preview and its saving read only that security's own history. The lots are worked out
from the whole book once; after a change, only the transactions it touched are read again, and they
are worked out afresh from those, unless an account, a security or how the book works out cost
changed. The first answer after the book has sat unread for hours waits on the disk: the holdings'
first took 16.8 s, once, on a book just made and left for two hours, and 0.17 s when the computer
had read it lately. Such a book takes 367 MB on disk. Each price takes about 310 bytes, and about
0.7 KB with its share of the change history: the 162,323 prices about 115 MB of it. The upgrade was
timed on a copy of the 100,000-transaction book above, from milestone 4's schema. Measured again at
milestone 6's end, each answer is within a tenth of these tables.

Fetching, on a copy of the same book with all 61 securities set to be fetched and the services
stood in for (`crates/grev-fetch/tests/speed.rs`), the optimized build:

| What                                                          | Measured |
| ------------------------------------------------------------- | -------- |
| Storing a day's prices of 61 securities, in one change        | 5 ms     |
| The bank's history for three currencies over the book's years | 0.23 s   |

The second is the whole fetch of the zipped history, unzipped and read, with 5,225 rates
stored in one change; storing them took 0.22 s of it. Reaching the services is not measured:
it takes as long as they do. Fetching makes the command line 2.9 MB larger, from 65.5 MB to
68.3 MB, for HTTPS, its encryption, the keychain and reading the bank's files; the desktop app
links the same.

## Working on it

You need [rustup](https://rustup.rs), which fetches the version of Rust that `rust-toolchain.toml`
names, Node, pnpm, and on Windows the Visual Studio C++ build tools.

```
git clone https://github.com/escher-lab/Grev.git
cd Grev
pnpm install
node tools/native/fetch.mjs
cargo test --workspace
pnpm --filter @grev/ui test
pnpm --filter @grev/ui screens
pnpm --filter @grev/desktop tauri dev
```

`screens` opens every page and drawer of the app in the Edge that Windows has, without a window, and
works it by keyboard alone. [CONTRIBUTING.md](CONTRIBUTING.md#the-checks-of-the-screens) says what it
looks for, and what a change must pass. The `justfile` lists the everyday tasks if you use
[just](https://just.systems). To build an installer for Windows, with PDFium and the models inside it:

```
pnpm --filter @grev/desktop installer
```

It is built in `target/desktop`, away from the command line: Windows does not tell the desktop app's
`Grev.exe` from the command line's `grev.exe`. GitHub builds one from each upload as well, and
`tools/trial/installed.mjs` tries it there on a Windows that has never seen Grev: somebody who is no
administrator installs an older version, makes a book, has documents read, updates, and removes Grev
again.

From a terminal, without the app:

```
cargo run -p grev-cli -- new ./my-book --name Household --currency USD
cargo run -p grev-cli -- post ./my-book -d "Weekly shop" -s "Groceries=54.20" -s "Checking=-54.20"
cargo run -p grev-cli -- register ./my-book Checking --filter "amount>50"
cargo run -p grev-cli -- undo ./my-book
cargo run -p grev-cli -- history ./my-book
cargo run -p grev-cli -- verify ./my-book
cargo run -p grev-cli -- import ./household.gnucash ./imported-book
cargo run -p grev-cli -- sample ./big-book --transactions 100000
```

Accounts:

```
cargo run -p grev-cli -- new ./my-business --accounts business
cargo run -p grev-cli -- accounts ./my-book --closed
cargo run -p grev-cli -- add-account ./my-book "Rainy day" --parent Assets --opening 250 --opening-date 2026-12-01
cargo run -p grev-cli -- edit-account ./my-book Assets:Savings --name "Holiday savings" --code 1020
cargo run -p grev-cli -- move-account ./my-book "Assets:Rainy day" --place 1
cargo run -p grev-cli -- close-account ./my-book Expenses:Entertainment
cargo run -p grev-cli -- reopen-account ./my-book Expenses:Entertainment
cargo run -p grev-cli -- delete-account ./my-book Income:Interest
```

`new` takes `--accounts household`, the default, `--accounts business`, or `--empty` for none.
`move-account` takes `--into` another account, `--top` for none, and `--place` among those beside
it. Closing or deleting an account that is still needed is refused, and says what needs it.

Copies of a book:

```
cargo run -p grev-cli -- backup ./my-book --to ./second-place
cargo run -p grev-cli -- backups ./my-book
cargo run -p grev-cli -- restore ./my-book 2026-12-25T19-02-42Z-asked
cargo run -p grev-cli -- restore ./brought-back --from ./second-place/Household
```

`backup` makes a copy now, and `--to` names the second place from then on. `restore` takes a book
back to one of the copies that `backups` lists. With `--from` it makes a new book from the latest
copy in a folder, or from the one named. Like the app, `new`, `import` and `restore --from` refuse
[a place on a network](#where-a-book-is-kept) and warn about one that is kept in the cloud.

Everything in a book, for other programs:

```
cargo run -p grev-cli -- export ./my-book ./somewhere
```

`export` makes [a new folder](#taking-everything-out) in the one named, which has to be there
already, and says what it is called. Ended before it is done, as with Ctrl and C, it leaves a folder
whose name ends in `.partial`, which can be deleted.

Statements, the inbox, reconciliation, schedules and budgets:

```
cargo run -p grev-cli -- import-statement ./my-book ./statement.ofx --account Assets:Checking
cargo run -p grev-cli -- inbox ./my-book --enter-ready
cargo run -p grev-cli -- reconcile ./my-book --account Assets:Checking --finish
cargo run -p grev-cli -- schedules ./my-book --enter-due
cargo run -p grev-cli -- budgets ./my-book --create 2027 --start 2027-01 --from-last-year
cargo run -p grev-cli -- sample-statement ./big-book ./statement.ofx --lines 10000
```

`import` makes a new book from a GnuCash file and only reads the file. Every account's
balance is checked against the file once written, and so is what its lots leave open on each
business document and payment; anything adjusted or not brought across (a business's orders, and
any schedules and budgets Grev cannot yet repeat or plan by) is listed, and so is any gain
GnuCash posted that differs from the one its lots give. Prices come across with the securities'
exchanges and codes: what was typed in GnuCash's price editor as typed, everything else as
GnuCash's. `sample-statement` writes a made-up statement for a sample book: some lines the book
already has, some from shops it knows, some it has never seen.

To run the interface in an ordinary browser, with the engine served on a local port:

```
cargo run -p grev-cli -- serve ./my-book
pnpm --filter @grev/ui dev
```

`serve` has no window to choose a folder or a file in. `--pick` names one to answer with instead,
and given several times, one after the other. It makes no copies by itself. New books go into `Grev`
in your home folder, as they do in the app. To try things out, have `GREV_HOME` name another folder
for them. With `--reading-off` it reads no document, to show what the screens say where the reading
helper cannot be locked in. With `--update` it offers the new version that a file tells of, as a
release's `latest.json` does. `"fails"` in that file has something go wrong: `offline`, `missing` or
`refused`. Nothing is looked for or installed.

After changing a type in `crates/grev-app/src/api.rs`, regenerate the interface's copy:

```
cargo run -p grev-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts
```

`tools/native/fetch.mjs` downloads what reading documents needs at run time: PDFium
(chromium/8125) and PaddleOCR's two models. Each comes from a pinned release, is checked
against its SHA-256, and is placed beside the built programs. Without them the app works,
and says that documents cannot be read. Tests that need them say so and pass, unless
`GREV_REQUIRE_NATIVE` is set. Those that run the reading helper do so only on Windows, which has
the lock for it.

Two tests fill a disk to the last byte. One sees that a book and its copies come to no harm, the
other that nothing half done is left when everything is taken out. They run only where
`GREV_SMALL_DISK` names a folder on a disk of a few megabytes, as in GitHub's checks on Linux.

Documents from a terminal:

```
cargo run -p grev-cli -- add-document ./my-book ./receipt.pdf --wait
cargo run -p grev-cli -- documents ./my-book --filter "supplier:grocer linked:no"
cargo run -p grev-cli -- read-documents-again ./my-book
cargo run -p grev-cli -- verify ./my-book --originals
cargo run -p grev-cli -- sample-documents ./made-up --count 12
cargo run -p grev-cli -- sample-documents ./receipts --book ./my-book --count 12
```

Reports from a terminal:

```
cargo run -p grev-cli -- report ./my-book balance-sheet --on 2025-12-31
cargo run -p grev-cli -- report ./my-book balance-sheet --currency EUR
cargo run -p grev-cli -- report ./my-book income-statement --period last-year --by quarter --compare year --depth 2
cargo run -p grev-cli -- report ./my-book cash-flow --period this-year --filter "amount>100" --time
cargo run -p grev-cli -- year-start ./my-book 04-06
cargo run -p grev-cli -- sample ./report-book --spread --years 8
cargo run -p grev-cli -- sample ./business-de --spread --business --country de --years 3 --transactions 5000
cargo run -p grev-cli -- report ./my-book balance-sheet --format pdf --out balance.pdf --paper letter
cargo run -p grev-cli -- report ./my-book income-statement --by month --format xlsx --out income.xlsx
cargo run -p grev-cli -- explore ./my-book --account Expenses --rows account:2 --columns month --from 2025-01 --to 2025-12
cargo run -p grev-cli -- explore ./my-book --account Checking --rows other --measure money-out --period last-year
cargo run -p grev-cli -- explore ./my-book --rows account --currency EUR --own
cargo run -p grev-cli -- reports ./my-book
cargo run -p grev-cli -- report ./my-book --saved "Spending by month"
cargo run -p grev-cli -- reconciliation ./my-book --account Checking --on 2025-08-31
cargo run -p grev-cli -- report ./my-book sales-tax --period last-year --by quarter
cargo run -p grev-cli -- report ./my-book tax-lines --period last-year --line "Wages=Salary,Bonus"
```

`--format` writes the statement to `--out` as a PDF, a workbook or a CSV file, in the command
line's own words in English, with days as YYYY-MM-DD. `--currency` shows a statement in another
of the book's currencies. `explore` takes `--rows` once or twice,
`--columns`, `--measure` (total, money-in, money-out, transactions or average), `--account`
once for each account explored, `--currency`, `--own` to keep each entry in its own currency,
and the same dates, filter and `--format` as `report`;
`--from` and `--to` also take a month or a year. `reconciliation` takes `--on` a statement's
date, and `--format` too. `sales-tax` takes `--sales`, `--purchases` and `--tax` once for each
account, and finds them when left out; `tax-lines` takes `--line "Name=Account,Account"` once
for each line.

`sample --spread` makes a household with a small business: some ninety accounts, pay with
tax withheld, a mortgage, cards paid monthly, sales tax, a few transactions in euros,
budgets, and Checking reconciled against a statement each month to the end of the month
before last, the lines of a month's last days reaching the next statement, over as many years
as asked.

`sample --spread --business` puts a made-up business beside the household in place of its
small one, and makes nearly three fifths of the transactions the business's: a design studio
with its customers, suppliers and two employees; invoices paid in full, in parts, several at
once, late, early for the discount, too much or not at all; credit notes and a cancellation;
bills paid on time and late; expense vouchers with lines paid by the company card; deposits
paid ahead and bad debts written off; jobs whose costs are charged on; quotes accepted and
declined; an invoice that repeats each month; a customer who pays in the other currency; and
the business account's latest statement waiting in the inbox, its lines paying open invoices.
`--country us`, the default, charges an invented state's sales tax and its city's;
`--country de` keeps the book in euros and charges VAT from the German tax pack, sending one
customer XRechnung and another Factur-X. Each document is drafted and issued in one step, so
the history holds no drafts.

`sample-documents --book` writes made-up receipts for an account of a book: half for
spending already in it, some from shops it has paid before, some from places it has never
seen, each with a file of what it says and the transaction it is for.

`tools/gnucash-crosscheck` compares the importer's balances, book by book, with an
independent reading of the same GnuCash files, and the prices and lots brought across with
the counts that reading expects, and each account's realized gains, as Grev works them out
from the lots, with the gains GnuCash posted. Of a business it compares how many contacts and
documents came across, each posted document's total and what its lot leaves open on it, and what
is open with each contact, with what `grev open-items` gives. On GnuCash's own example and test
books, with this repository's six made-up ones beside them: 27 books, 891 transactions, every
one of 549 balances identical, every count of prices and lots as expected, all 11 posted
documents agreeing to the cent, and realized gains agreeing in every account but the one where
the made-up `investments.gnucash` posts a gain ten dollars short on purpose, which the import
reports.

`THIRD-PARTY-NOTICES.md` gives the licences of what Grev ships that others made, in full: PDFium and
everything built into it, PaddleOCR's models, the typeface, and every crate and package, those it
depends on through others included. "About Grev" shows the same. After `tools/native/fetch.mjs`, write
it again with:

```
node tools/notices/write.mjs
```

Securities and prices from a terminal:

```
cargo run -p grev-cli -- security ./my-book --add NWT --name "Northwind Tools" --exchange NYSE --places 4
cargo run -p grev-cli -- security ./my-book --edit NYSE:NWT --identifier XX0000000001
cargo run -p grev-cli -- securities ./my-book
cargo run -p grev-cli -- price ./my-book NWT 2026-11-20 187.45
cargo run -p grev-cli -- price ./my-book EUR 2026-11-20 1.0823 --currency USD
cargo run -p grev-cli -- import-prices ./my-book ./prices.csv --preview
cargo run -p grev-cli -- import-prices ./my-book ./nwt.csv --security NYSE:NWT
cargo run -p grev-cli -- prices ./my-book
cargo run -p grev-cli -- prices ./my-book NWT --from 2026-11-01
```

A security is named by its symbol, or as `EXCHANGE:SYMBOL` where two exchanges list it.
`import-prices` reads a CSV file of a date and a price on each line, with the security and the
currency where the file names them; `--security` and `--currency` say what the file does not.

Prices from the internet from a terminal:

```
cargo run -p grev-cli -- security ./my-book --edit NWT --fetch yes
cargo run -p grev-cli -- security ./my-book --edit LSE:BRLO --quote-symbol BRLO.LSE --quote-currency GBX --fetch yes
cargo run -p grev-cli -- fetch-prices ./my-book --what
cargo run -p grev-cli -- fetch-prices ./my-book --on --rates yes --on-open no
cargo run -p grev-cli -- price-key --set
cargo run -p grev-cli -- fetch-prices ./my-book
cargo run -p grev-cli -- fetch-prices ./my-book --search "Northwind Tools"
cargo run -p grev-cli -- price-key --forget
cargo run -p grev-cli -- fetch-prices ./my-book --fixtures crates/grev-fetch/tests/responses --today 2026-11-27
cargo run -p grev-cli -- serve ./my-book --fetch-fixtures crates/grev-fetch/tests/responses
```

`fetch-prices` with `--on`, `--off`, `--rates` or `--on-open` changes the book's settings on this
computer and sends nothing; `--what` says what a fetch would send, and to whom, and sends
nothing. `price-key --set` reads one line from standard input, so the key can be pasted and
Enter pressed, or piped in; it never prints the key, only whether one is saved and where.
`--fixtures`, and `serve --fetch-fixtures`, answer from recorded responses with a made-up key,
never from the services: without it, the development server offers no fetching at all.

Investment reports from a terminal, shown as columns of text or written as a file:

```
cargo run -p grev-cli -- report ./my-book portfolio --period this-year
cargo run -p grev-cli -- report ./my-book lots --account Brokerage:NWT --sold
cargo run -p grev-cli -- report ./my-book realized-gains --year 2026 --untaxed --format pdf --out gains.pdf
cargo run -p grev-cli -- report ./my-book price-history --security NWT --period last-12-months
cargo run -p grev-cli -- report ./my-book cost-basis --account Brokerage:NWT --from 2026-04-01
cargo run -p grev-cli -- report ./my-book performance --security NWT --format xlsx --out performance.xlsx
```

`report` takes an investment report's code where it takes a statement's, with `--account` (one
holding, or an account above some), `--security`, `--year` for the realized gains, `--untaxed`
to count accounts outside tax, and `--sold` for holdings sold in full and lots used up.
`--period`, `--from`, `--to` and `--on` choose the dates, and a saved investment report opens
with `--saved` as a statement does.

Trades and lots from a terminal:

```
cargo run -p grev-cli -- trade ./my-book buy --account Brokerage:NWT --shares 10 --price 150 --fees 4.95 --cash Brokerage:Cash
cargo run -p grev-cli -- trade ./my-book sell --account Brokerage:NWT --shares 4 --price 190 --cash Brokerage:Cash --preview
cargo run -p grev-cli -- trade ./my-book sell --account Brokerage:NWT --shares 4 --price 190 --cash Brokerage:Cash --lot LOT-ID=4
cargo run -p grev-cli -- trade ./my-book dividend --account Brokerage:NWT --total 12.50 --cash Brokerage:Cash --income Dividends
cargo run -p grev-cli -- trade ./my-book reinvest --account Brokerage:NWT --shares 0.065 --price 192 --income Dividends
cargo run -p grev-cli -- trade ./my-book opening --account Brokerage:NWT --shares 100 --total 5000 --cash "Opening balances" --acquired 2015-06-03
cargo run -p grev-cli -- trade ./my-book move --account Brokerage:NWT --shares 5 --to "Other broker:NWT"
cargo run -p grev-cli -- trade ./my-book split --account Brokerage:NWT --ratio 2:1
cargo run -p grev-cli -- trade ./my-book split --account Brokerage:NWT --ratio 1:5 --total 21 --cash Brokerage:Cash
cargo run -p grev-cli -- trade ./my-book merger --account Brokerage:NWT --to Brokerage:WGT --shares 30 --price 95 --total 300 --cash Brokerage:Cash
cargo run -p grev-cli -- trade ./my-book spin-off --account Brokerage:NWT --to Brokerage:WGT --shares 6 --cost-share 12.5
cargo run -p grev-cli -- mark ./my-book TRANSACTION-ID merger
cargo run -p grev-cli -- holdings ./my-book
cargo run -p grev-cli -- investments ./my-book --as-of 2026-06-30 --sold
cargo run -p grev-cli -- security ./my-book --show NWT
cargo run -p grev-cli -- performance ./my-book
cargo run -p grev-cli -- performance ./my-book --security NWT
cargo run -p grev-cli -- lots ./my-book --account Brokerage:NWT
cargo run -p grev-cli -- investing ./my-book --cost-basis fifo --tax-rules us
cargo run -p grev-cli -- investing ./my-book --account Brokerage:NWT --cost-basis chosen
cargo run -p grev-cli -- sample ./invest-book --spread --years 3 --investments --securities 8
```

`trade` takes the kind first, then what that kind needs; `--preview` shows the transaction it
would make, and for a sale the lots it takes and the gain, without saving it. `--lot` chooses
a lot by the id `lots` shows, for an account that chooses its lots. A split's `--total` is the
cash paid for a fraction of a share; a merger's is the cash paid besides the new shares, and
then `--price` is one new share's. `investments` shows the Investments screen, and `security --show` a security's page;
`performance` gives the returns over every period, of every holding, of one `--account`, or of
one `--security` in every account that holds it. `mark` says what a transaction typed or brought
in was:
`split`, `merger`, `spin-off`, `move`, or `none` to read it by its shape again. `investing` with
nothing to change shows how cost is worked out; `--account` changes one account, and `--cost-basis
book` gives it back to the book's way. `sample --investments` adds a brokerage, a second broker,
an IRA holding two funds at their average cost, and a share listed in euros, with a price for
every working day; with six securities or more, the brokerage's first company splits two for
one and spins off another, and its second splits one for five, with cash for the fractions,
and later merges into the first.

The business from a terminal:

```
cargo run -p grev-cli -- business ./my-book --name "Harbor Lane Studio" --city Seattle --region WA --country US --receivable "Assets:Accounts receivable" --payable "Liabilities:Accounts payable"
cargo run -p grev-cli -- business ./my-book
cargo run -p grev-cli -- terms ./my-book --add "Net 30, 2% in 10" --days 30 --discount 2 --discount-days 10
cargo run -p grev-cli -- terms ./my-book --add "10th of next month" --day-of-next-month 10 --cutoff 25
cargo run -p grev-cli -- contact ./my-book --add "Harbor Lane Bakery" --email orders@example.com --terms "Net 30, 2% in 10"
cargo run -p grev-cli -- contact ./my-book --add "Northmill Paper" --roles supplier
cargo run -p grev-cli -- contact ./my-book --edit C-0001 --tax-code SEA
cargo run -p grev-cli -- contact ./my-book --add "Robin Vale" --roles employee --card-account "Liabilities:Company card"
cargo run -p grev-cli -- contacts ./my-book --role customer --search bakery
cargo run -p grev-cli -- tax-pack ./my-book
cargo run -p grev-cli -- tax-pack ./my-book us --states WA,OR --sales-account "Liabilities:Sales tax payable" --per-rate
cargo run -p grev-cli -- tax-pack ./my-book de --sales-account "Liabilities:VAT payable" --purchases-account "Assets:Input VAT"
cargo run -p grev-cli -- tax-rate ./my-book WA-SEA --name Seattle --rate 3.85 --from 2027-01-01 --sales-account "Liabilities:Sales tax payable:WA"
cargo run -p grev-cli -- tax-code ./my-book SEA --name Seattle --rates WA,WA-SEA
cargo run -p grev-cli -- tax-codes ./my-book --on 2027-01-01
cargo run -p grev-cli -- import-tax-rates ./my-book ./local-rates.csv --preview
cargo run -p grev-cli -- series ./my-book
cargo run -p grev-cli -- series ./my-book --add invoice --name "Invoices" --pattern "{number:6}" --first 42
cargo run -p grev-cli -- invoice ./my-book --new --to "Harbor Lane Bakery" --date 2027-01-15 --line "Design work;10;85;Income:Services;SEA" --issue
cargo run -p grev-cli -- invoice ./my-book --new --to "Harbor Lane Bakery" --line "Deliveries;5;40;Income:Services;SEA;for 2027-01-04 to 2027-01-08"
cargo run -p grev-cli -- invoice ./my-book --new --to "Harbor Lane Bakery" --currency EUR --rate 1.0823 --line "Design work;10;85;Income:Services;SEA" --issue
cargo run -p grev-cli -- invoice ./my-book --show INV-2027-0001
cargo run -p grev-cli -- invoice ./my-book --mark-sent INV-2027-0001 --note "By email"
cargo run -p grev-cli -- invoices ./my-book --state issued --search bakery
cargo run -p grev-cli -- credit ./my-book INV-2027-0001 --date 2027-01-20
cargo run -p grev-cli -- cancel ./my-book INV-2027-0001
cargo run -p grev-cli -- bill ./my-book --new --from "Northmill Paper" --number NP-4471 --date 2027-01-12 --line "Paper stock;10;20;Expenses:Office supplies;" --enter
cargo run -p grev-cli -- bill ./my-book --reopen BILL-2027-0001
cargo run -p grev-cli -- voucher ./my-book --new --for E-001 --date 2027-01-14 --line "Train;1;40;Expenses:Travel;;card" --enter
cargo run -p grev-cli -- invoices ./my-book --purchases
cargo run -p grev-cli -- invoices ./my-book --kind bill --due
cargo run -p grev-cli -- undo ./my-book --confirm
cargo run -p grev-cli -- pay ./my-book --from "Harbor Lane Bakery" --amount 935 --account Checking --for INV-2027-0001
cargo run -p grev-cli -- pay ./my-book --to "Northmill Paper" --amount 150 --account Checking --for BILL-2027-0001:150 --number 1043
cargo run -p grev-cli -- pay ./my-book --from "Harbor Lane Bakery" --amount 50 --on-account
cargo run -p grev-cli -- allocate ./my-book CN-2027-0001 --to INV-2027-0002
cargo run -p grev-cli -- open-items ./my-book --contact "Harbor Lane Bakery"
cargo run -p grev-cli -- ageing ./my-book --on 2027-03-31
cargo run -p grev-cli -- business ./my-book --logo ./logo.png
cargo run -p grev-cli -- invoice-file ./my-book INV-2027-0001 --out INV-2027-0001.pdf
cargo run -p grev-cli -- invoice-file ./my-book INV-2027-0002 --out look.pdf --preview
cargo run -p grev-cli -- business ./my-book --contact "Robin Vale" --phone "+1 206 555 0100"
cargo run -p grev-cli -- contact ./my-book --edit C-0002 --format xrechnung --reference 991-12345-67 --endpoint 0204:991-12345-67
cargo run -p grev-cli -- invoice-file ./my-book INV-2027-0003 --format factur-x --out INV-2027-0003.pdf
cargo run -p grev-cli -- invoice-file ./my-book INV-2027-0004 --format xrechnung --out INV-2027-0004.xml
cargo run -p grev-cli -- template ./my-book --save-built-in ./invoice-template.typ
cargo run -p grev-cli -- template ./my-book --use ./invoice-template.typ
cargo run -p grev-cli -- template ./my-book --built-in
cargo run -p grev-cli -- job ./my-book --add "Shop fit-out" --for "Harbor Lane Bakery" --reference BK-77 --rate 85
cargo run -p grev-cli -- bill ./my-book --new --from "Northmill Paper" --number NP-4502 --line "Shelving;2;60;Expenses:Materials;" --job J-0001 --charge-to "Harbor Lane Bakery" --enter
cargo run -p grev-cli -- costs ./my-book --for "Harbor Lane Bakery"
cargo run -p grev-cli -- invoice ./my-book --new --to "Harbor Lane Bakery" --job J-0001 --line "Fitting;6;;Income:Services;SEA" --charge-costs --markup 10
cargo run -p grev-cli -- jobs ./my-book
cargo run -p grev-cli -- job ./my-book --show J-0001
cargo run -p grev-cli -- quote ./my-book --new --to "Harbor Lane Bakery" --valid-until 2027-02-05 --line "Shop sign;1;500;Income:Services;SEA" --issue
cargo run -p grev-cli -- quote ./my-book --accept Q-2027-0001
cargo run -p grev-cli -- quote ./my-book --invoice Q-2027-0001
cargo run -p grev-cli -- invoices ./my-book --kind quote
cargo run -p grev-cli -- invoice ./my-book --repeat INV-2027-0001 --every monthly --draft-each
cargo run -p grev-cli -- job ./my-book --close J-0001
cargo run -p grev-cli -- report ./my-book receivables-ageing --on 2027-03-31 --sort oldest
cargo run -p grev-cli -- report ./my-book contact-statement --contact "Harbor Lane Bakery" --period this-year
cargo run -p grev-cli -- report ./my-book sales-tax-by-jurisdiction --period last-quarter --format pdf --out sales-tax.pdf
cargo run -p grev-cli -- report ./my-book invoice-journal --tax-code SEA --period this-year
cargo run -p grev-cli -- report ./my-book invoice-journal --not-taxed exempt:resale --period this-year
cargo run -p grev-cli -- report ./my-book invoice-journal --no-tax-code --period this-year
cargo run -p grev-cli -- statement-letter ./my-book --contact "Harbor Lane Bakery" --period this-year --out statement.pdf
cargo run -p grev-cli -- reminders ./my-book
cargo run -p grev-cli -- remind ./my-book --contact "Harbor Lane Bakery" --out reminder.pdf
```

`contact` takes `--add` a name, or `--edit`, `--show` or `--delete` a contact by its name or any
of its numbers, with `--roles` (customer, supplier, employee, separated by commas), `--number`,
the address and contact details, `--delivery-address` and the rest of where goods go where that is
elsewhere, their tax ids and bank, `--currency`, `--terms` by name, `--tax-code`,
`--prices-include-tax`, `--exempt`, `--certificate` and `--exempt-until` for a customer exempt from
sales tax, `--income-account` and `--expense-account` for what their lines post to, `--discount`,
`--credit-limit`, `--language`, `--format` (pdf, factur-x or xrechnung), `--reference` for the
reference they ask for on every invoice, such as a Leitweg-ID, `--endpoint` for where their
e-invoices go, as a scheme and an id (`0204:991-12345-67` for a Leitweg-ID,
`EM:invoices@example.com` for an email address), `--card-account` for an employee's company card,
`--notes`, and `--active no` for one no longer dealt with. `business` sets the business's own
details in the same way, with the accounts discounts and write-offs go to; `--contact` there names
the person to ask about invoices, whom XRechnung names. In either, a detail given as nothing is
taken away, and `\n` in an address starts a new line. `tax-pack` with no pack lists
what each holds; `--states` names what to install from it. `import-tax-rates` takes `--from` for a
file that does not say when its rates take effect, `--only` to bring in some codes, and
`--sales-account` for the new rates' tax.

`invoice`, `bill` and `voucher` write a draft with `--new`, from `--to`, `--from` or `--for` (a
contact's name or number) and a `--line` for each line: its description, quantity, price,
account and tax code, separated by semicolons, with `;card` at the end of a voucher's line paid
with the company card. The days a line was for may follow its tax code: `;for 2027-01-04` for
one day, `;for 2027-01-04 to 2027-01-08`, `;from 2027-01-04` or `;until 2027-01-08`; `--show`
says them under the line in the same words. `--issue` or `--enter` posts the new draft at once, or the draft whose id it is
given; `--preview` says what posting a draft would do, `--show` shows a document by its number or
id, and `--delete` deletes a draft. `--credit-note` writes a credit note, and `bill --credit` a
supplier's credit. `--prices-include-tax` takes prices as including tax, `--currency` gives the
document's currency where it is not the contact's, and `--rate` the rate it is posted at. `credit`
writes a credit note of an invoice, or a credit of a bill, with its lines, in its currency and at
its tax rates, issued at once with `--issue`; `cancel` issues one for all of an invoice. `undo`
refuses to take back a document marked as sent until it is given `--confirm`.

`pay` records money `--from` a customer or `--to` a supplier or employee, or with `--refund` money
paid back, through `--account` (the last one used when left out), on `--date`. Each `--for` names
what it settles by number or transaction, all in one currency, whichever that is, in full or as
far as the money goes, with `:amount` and `:discount` where that is not what is meant. Left out,
it settles as the drawer proposes, and says what else is open in other currencies; `--on-account`
settles nothing yet. `--write-off` writes off a small difference and `--rate` gives the rate for
money in another currency, where the price list has none or not that one; what is proposed counts
both. `allocate` sets a credit or a payment against what it settles, or with `--release` takes a
pairing apart by the id `invoice --show` gives. `open-items` lists what is still open, everyone's
or one contact's, `--sales` or `--purchases`, `--on` a day; `ageing` puts it in buckets of days
past due, or `--by-date` since issued.

`invoice-file` sets a document as a PDF at `--out`. An issued invoice's or credit note's file is
kept with the book as the copy sent, and the send recorded, unless `--preview` says only to write
it; a draft's or an expense claim's is only written. `--format factur-x` writes an issued invoice or
credit note as Factur-X, a PDF with its data inside, and `--format xrechnung` as XRechnung's XML;
each is kept and recorded as a PDF is, and anything its format needs that is missing is named.
`template` says which template documents are
set with; `--save` writes it to a file, `--save-built-in` writes the one Grev comes with, `--use`
sets documents with a Typst file once it has set a made-up invoice, and `--built-in` goes back.
`business --logo` takes a PNG, JPEG, GIF or WebP picture for the head of each document.

`job` takes `--add` a name `--for` a customer or supplier, or `--edit`, `--close`, `--reopen`,
`--show` or `--delete` a job by its number or name, with `--number`, `--name`, `--reference`,
`--rate` and `--notes`; `jobs` lists the jobs with their figures, `--for` one contact, and
`--closed` ones too, and says how many documents in other currencies the figures leave out. `bill`
and `voucher` take `--job` and `--charge-to`, which every line they are given takes, and `costs`
lists what waits to be charged on, `--for` one customer or `--job` one job. `invoice --job` names
the job a document is for, and `--charge-costs` adds every cost waiting for the customer to a new
invoice, with `--markup` a percentage on each. `quote` writes, issues, shows, marks as sent and
deletes quotes as `invoice` does invoices, with `--valid-until` for the last day one holds;
`--accept`, `--decline` and `--invoice` take a quote's number. `invoice --repeat` makes an invoice
repeat, or changes how a repeating invoice does: `--every` daily, weekly, monthly or yearly,
`--interval`, from `--starts`, for `--times` or `--until` a date, each issued unless
`--draft-each`, and made when the book opens unless `--ask`. `invoices --kind` lists one kind,
quotes among them, `--job` one job's documents, `--overdue` what is past due with something still
to pay, and `--due` what falls due within seven days as well. The figures over the list stay those
of the whole side, or of every quote, whatever `--kind`, `--state`, `--overdue`, `--due` or
`--search` leaves out of it.

`report` also gives the business reports: `receivables-ageing` and `payables-ageing` `--on` a
day, `--by-date` to count days since issued, and `--sort` name, total or oldest;
`contact-statement` of a `--contact`, with `--side` sales or purchases where they are both a
customer and a supplier; `sales-by-customer`, `purchases-by-supplier`,
`sales-tax-by-jurisdiction`, `tax-by-code`, `job-profit` and `invoice-journal` over dates, the
journal narrowed by `--contact`, `--side`, `--tax-code`, `--jurisdiction` (a rate's code),
`--not-taxed` (sales no tax was charged on, and why: `exempt:resale`, `code:EXEMPT` or `none`),
`--no-tax-code` (what is under no code, sales and purchases alike) or `--job`. Each takes `--format`
and `--out` for a file, as the statements do. `statement-letter` sets a contact's statement as a
letter in their language at `--out`, and records nothing. `reminders` lists each customer with
something overdue `--on` a day, the reminder due next, and those sent; `remind` writes a customer's
next reminder at `--out` and records it, with the letter kept with the book, unless `--preview` says
only to write it. Undo asks, through `undo --confirm`, before taking a reminder back.

### Notes

- **Keep books off cloud-synced folders.** A file-sync tool can corrupt a database that is
  being written. The app [warns about those it knows of](#where-a-book-is-kept). A copy is finished
  once it has its name, so such a folder does well as the [second place](#backups).
- **Build output.** If this repository sits in a synced folder, point Cargo's output
  elsewhere with a `.cargo/config.toml` (ignored by git) containing
  `[build] target-dir = "<a folder outside the synced one>"`.
- **GnuCash** is read as a specification of formats and behaviour. None of its code,
  templates, translations or sample books is copied here.

## Licence

Copyright © 2026 Escher Labs.

Grev is free software. You may use it, study it, share it and change it under the terms of the GNU
General Public License, version 3 or (at your option) any later version, as the Free Software
Foundation publishes it. [LICENSE](LICENSE) holds its text, and
[GPL-EXCEPTION.md](GPL-EXCEPTION.md) a permission added to it for two sets of data inside Typst.

Grev comes with no warranty of any kind, as far as the law allows. The licence says more.

What others made keeps its own licence: see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
