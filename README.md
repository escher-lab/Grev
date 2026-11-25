# Books

A modern successor to GnuCash: double-entry accounting for everyday money, investments
and small-business books, as a local-first desktop app. `Books` is a working name.

**Status: milestone 4, reports, done.** You can import a GnuCash book, then work in
each account's register: enter and change transactions in place, split them across
accounts, autocomplete from earlier ones, filter and search, mark them cleared, delete
them, undo and redo anything, and see the history of every transaction and of the whole
book. Bank statements come into one inbox, where each line waits with a proposal of where
it goes; accounts are reconciled against statements; transactions that repeat are entered
from schedules; and budgets set what you plan against what you do. Receipts, invoices and
statements are kept with the book, unchanged, and read on this computer; what each says is
picked out, and it is matched to the transaction it belongs to or one is drafted for it, to
be reviewed beside its page. They are found again by their words, kept for as long as each
kind must be, and can arrive from a watched folder. As for reports, a book opens on an
Overview of where it stands, the standard statements are in, each figure opening the
transactions behind it, an Explorer adds transactions up by whatever they are grouped by, a
reconciliation can be set out long after it was done, sales tax and the lines of a tax return
are summed from accounts you choose, any report can be saved by name, and any of them, or a
register, saves as a PDF, an Excel workbook or a CSV file. Other programs can read the ledger
through documented views. Investments are under way: securities are records of their own, a
history of prices and exchange rates is kept, typed, read from a file or brought from GnuCash,
and trades are entered through a guide, with lots and gains worked out from them.

## How it is built

| Layer               | Where                    | What it does                                                                                                         |
| ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Interface           | `apps/desktop/ui`        | Screens, in React and TypeScript, styled with Nordic Light. Holds no accounting rules and never touches the database |
| Shell               | `apps/desktop/src-tauri` | The desktop window (Tauri 2). Keeps track of which book is open and passes calls through                             |
| Command line        | `crates/books-cli`       | The same commands and queries from a terminal                                                                        |
| Application service | `crates/books-app`       | The one entry point: run a command, answer a query                                                                   |
| Import              | `crates/books-import`    | Reads GnuCash books (XML, compressed XML, SQLite) and bank statements, and plans what to write                       |
| Documents           | `crates/books-docs`      | What a file is, what reading it found, e-invoices read exactly, and the cache of it all. No native code              |
| Reading             | `crates/books-reader`    | Reads documents in a helper process of their own: PDFs through PDFium, pictures through text recognition             |
| Store               | `crates/books-store`     | A book on disk: the SQLite schema, migrations, change sets, undo, queries                                            |
| Domain              | `crates/books-domain`    | Pure rules: exact amounts, commodities, accounts, balanced transactions, repeats, budget periods                     |

Three ideas carry the design:

1. **The book is a database you query, not a file you load.** Each change is committed as
   it is made.
2. **Every change is a recorded, reversible change set.** Database triggers note every
   row altered, before and after, so anything can be undone, the history can be audited,
   and one copy of a book can later be brought up to date from another.
3. **The engine speaks in data.** Commands, queries and answers are plain JSON, with
   TypeScript definitions generated from the Rust types, so the interface cannot send
   the wrong shape. Errors are codes that the interface puts into the reader's language.

A book is a folder holding `book.db`. Amounts are whole numbers of a currency's smallest
unit, never floating point. A transaction's splits must sum to zero, and the store checks
that again before every commit. Account balances are kept up to date as splits change,
and `verify` checks every one against the splits.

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

Only the rows on screen are drawn, and the engine sends them a page at a time.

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
  (XRechnung, Peppol BIS), on their own or inside a PDF. All 86 files of the XRechnung test
  suite read with their number, date, currency, seller, total and amount due.

Each page is drawn for the viewer and the first made into a thumbnail. A page drawn from a
PDF is kept as a PNG with nothing it does not need, as grey where it is grey, which most
documents are: a receipt's page takes about 72 KB, a third of what it took kept in full
colour. What reading finds goes in `cache/` beside the book, never in the book itself:
deleting the cache costs only the time to read everything again.

Reading runs in a helper process, the program started again with a hidden argument. It is
given a file's bytes and answers with what it found; it never sees a path and never opens
the book. A file that makes it crash, hang (no page in 30 s) or hold more than 1 GiB fails
on its own, as "Could not be read" with the reason, and the next file is read by a new
helper. The helper is not yet a sandbox: running it with lowered rights comes before the
first release.

### Text recognition

Two engines were tried on the same pictures, on this computer (Ryzen 9 7945HX, optimized
build): 120 made-up receipts and invoices in US and UK English, German and French, each
clean, scanned, photographed on a table or printed on thermal paper (`books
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
cargo run --release -p books-cli -- sample-documents ./trial --trial
cargo run --release -p books-reader --features windows-ocr --example ocr-trial -- ./trial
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
cargo run --release -p books-reader --example field-trial -- ./trial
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
cargo run -p books-cli -- serve ./my-book --watch ./scans
```

## The Overview

A book opens on its Overview. Four figures lead: net worth, and how it has moved since the
financial year began; income and spending this month, against last month; and, when a budget
covers today, what is left to spend. Then what needs attention: lines waiting in the inbox,
documents to review, schedules due, and the accounts a budget plans for that are over their
plan, each a link to where it is dealt with. Then the last year in charts: net worth at the
end of each month, income and spending month by month, and this month's spending by
category, the largest eight and the rest together. Months are calendar months, this one so
far, whatever day the financial year starts on.

Every mark opens what lies behind it: a month its income statement, a day its balance sheet,
a category its register. The charts are read with the keyboard as well as the pointer: Tab
reaches a chart, the arrow keys move between its marks, and each says its figures in words.
Each chart's figures can be shown as a table instead. Figures come from the statements' own
figures, so they agree with them, and an account in another currency is left out and said to
be.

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
out of income, spending and cash flow, as GnuCash's reports leave them out. An account in
another currency shows its own figures and is not added into totals until prices come to
Books; a statement says when it has left one out.

### The Explorer

The Explorer adds up the book's entries (each account's part of each transaction, as its
register shows it) grouped down the page by one thing, or by one thing and then another, and
across it by a third: an account itself or counted at the first, second or third level of the
tree; the other account money came from or went to; the description; the year, quarter or
month; whether it is cleared or reconciled; and whether a document is linked. It shows the
total, as each account reads (income and spending both positive), money in or out, the number
of transactions, or the average per transaction, over the accounts and dates chosen and under
the register's filter. Spending, by category, month by month, is what it shows first.

Every figure opens exactly the register rows that add up to it, as a statement's do: each
grouping is one a register can be opened at, by an account with or without the accounts below
it, the filter's terms, and the other account a transaction must touch. Two terms joined the
filter for it, and work in every register: `description:"Corner shop"` keeps transactions
described just so, case aside, and `split:yes` keeps those split among several other
accounts, `split:no` those with one. Entries in another currency are counted and left out, and
the Explorer says so; closing entries are left out unless the filter asks for them. Past 200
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
`report_months` and `report_prices`, let a spreadsheet, a notebook or a query tool read a book without knowing its
tables. [docs/views.md](docs/views.md) describes them column by column, with examples; a test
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

The template every PDF is set with is `crates/books-print/templates/report.typ`; edit it to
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
10823/10000. Each says where it came from: typed, from a file, or brought from GnuCash. A day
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
position held from before the book began (with the day its shares were bought), or shares
moved to another account. Each becomes one ordinary transaction that balances, marked with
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
when it would leave that sale short. `books verify` checks that every account's lots add up to
the shares it holds.

The register of an account holding a security shows each trade's kind in words, the shares,
the price, the value in the trade's currency and the shares held after it, below the shares
held, what they cost, what they are worth at the latest price and the gain not yet taken. The
investment settings set how the book and each account work out cost, the tax rules (the United
States': short and long term arrive in the next stage), which accounts are taxed later or never,
and which income accounts receive gains.

## Speed, measured

On a made-up book of 100,000 transactions, all in one account, on Windows (the optimized
desktop build, WebView2), measured again for milestone 4:

| What                                  | Measured                                  |
| ------------------------------------- | ----------------------------------------- |
| Opening the book                      | under 50 ms                               |
| Opening the register the first time   | about 0.5 s                               |
| Any page of 200 rows                  | 1 to 3 ms                                 |
| Saving, then the register catching up | 5 to 8 ms, then 10 ms                     |
| Scrolling, steady and a fast fling    | 60 frames a second, slowest frame 16.8 ms |
| A jump to the middle                  | filled in 13 to 26 ms                     |
| A key typed, to the screen            | 18 ms most often, at most 34 ms           |
| A filter over all 100,000             | 1 to 10 ms                                |
| Autocomplete                          | 1 to 2 ms, from the first letter          |

The engine's own answers (a page, a save, a filter, autocomplete) are timed over the
development server with `tools/perf/measure-engine.mjs`, and the rest in the desktop app
with `tools/perf/measure-register.mjs`. A filter's first answer takes up to 10 ms, and the
same filter again about 1 ms; a save waits on the disk, so the odd one takes longer. Not yet
measured on macOS or Linux (WebKitGTK), where the scrolling target still has to be shown.

Such a book takes 225 MB on disk, about 2.25 KB a transaction, and `books sample` writes
it in about 15 s. More than half of it is the change history. To see where the bytes go,
table by table and index by index:

```
cargo run --release -p books-store --example space -- ./big-book
```

### Everyday money

On a copy of that book with a 10,000-line statement imported and entered, 108,668
transactions in all (the optimized build, timed from the command line), measured again for
milestone 4:

| What                                           | Measured                    |
| ---------------------------------------------- | --------------------------- |
| Importing a 10,000-line OFX file               | 0.6 to 0.7 s                |
| The inbox's first answer, 10,000 lines waiting | 0.42 to 0.48 s              |
| Entering 9,036 ready lines                     | 2.5 s                       |
| The reconcile screen's answer                  | 19 ms                       |
| Reconciling 9,036 splits, then reopening them  | 0.83 to 0.98 s, then 0.32 s |
| A month of a budget against what happened      | 1 ms                        |
| A whole year of it                             | 1 ms                        |
| A new budget from last year's figures          | 0.064 s                     |

Importing those 10,000 lines adds 12 MB to the book, and entering them 31 MB more, most of
it the change history that lets each step be undone. Entering is about a tenth slower than
before reports came (2.25 s), for the monthly total each new transaction adds to; budgets
read those totals, and are quicker for them (3 to 4 ms a month and 13 ms a year before).

### Documents

On a copy of the 100,000-transaction book with 1,000 made-up receipts waiting: 300 for
transactions in it, 492 from shops it knows and 208 from places it has never seen (`books
sample-documents --book`). The optimized build, timed with the `review-speed` example:

| What                                             | Measured                    |
| ------------------------------------------------ | --------------------------- |
| Adding and reading the 1,000 PDFs, 100 at a time | 23 s, about 23 ms each      |
| The list's first answer, every proposal made     | 0.39 s                      |
| Later answers                                    | 2 to 2.5 ms                 |
| After a change to the book                       | 55 ms                       |
| One document's review                            | 0.1 ms                      |
| A page with its picture                          | 0.3 to 0.6 ms               |
| Moving to a document: three answers and a page   | 19 to 36 ms (debug, served) |

All 300 receipts for a transaction in the book were surely matched to it, and none of the
other 700 was taken for one; 491 of them were ready to enter with accounts learned. The last
row was timed in the browser against the unoptimized development server, from asking to a
decoded page, without drawing it.

```
cargo run --release -p books-cli -- sample-documents ./receipts --book ./big-docs --count 1000
cargo run --release -p books-app --example review-speed -- ./big-docs ./receipts
```

With 9,000 more made-up receipts on that book, 10,000 in all, each added and read, the
`search-speed` example times the list under a filter, after its first answer:

| What                                                               | Measured                |
| ------------------------------------------------------------------ | ----------------------- |
| Adding and reading the 9,000 PDFs, 100 at a time                   | 300 s, about 33 ms each |
| The list's first answer, 10,000 waiting, every proposal            | 1.1 s                   |
| Later answers, no filter                                           | 14 ms                   |
| A word, a word's start or a phrase, in the text read               | 19 to 28 ms             |
| Terms: `supplier:`, `kind:` with `amount>`, `from:` with `linked:` | 20 to 30 ms             |
| A register of 100,000 transactions, `document:no`                  | 0.6 ms                  |
| The Keeping tab's periods and the documents past them              | 13 ms                   |
| The room documents take, looking at every file                     | 0.92 s, asked for apart |

Each document adds about 1.1 KB to `book.db`, with its history. Its original takes what the
file takes: 4.5 KB for these receipts. The cache takes more: the pages drawn for the viewer,
now about 72 KB a receipt (194 KB as these 10,000 were first read, in full colour; a document
read before keeps its larger page until it is read again), a 10 KB thumbnail, and its share
of the cache's own database, 56 MB for the words of all 10,000. The Keeping tab shows both.

The same answers over the development server, with `tools/perf/measure-documents.mjs`, on
the book of 1,000 receipts: the list's first answer 0.46 s and later ones 4 to 5 ms, a search
2 to 6 ms, a review 0.9 ms, a page 1.6 ms, the Keeping tab's periods 1.8 ms and the room
taken 0.17 s, and adding a 2 MB file 17 ms, with the list caught up 0.11 s later.

```
cargo run --release -p books-app --example search-speed -- ./big-docs
```

### Reports

On a made-up household book of 99,530 transactions over eight years and 89 accounts
(`books sample --spread`), the optimized build, each a whole round trip over the
development server with `tools/perf/measure-reports.mjs`:

| What                                                    | Measured               |
| ------------------------------------------------------- | ---------------------- |
| The Overview, every figure and chart on it              | 6 to 7 ms              |
| A balance sheet, income statement or trial balance      | 2 to 4 ms              |
| Cash flow, and the budget against what happened         | 11 to 16 ms, and 3 ms  |
| By month over two years, or set against a year before   | 3 to 6 ms              |
| With a filter, over a year                              | 14 to 31 ms            |
| With a filter, over all eight years                     | 137 to 264 ms          |
| An exploration over a year                              | 16 to 21 ms            |
| An exploration over all eight years                     | 155 to 182 ms          |
| Expenses with every account below it, in the register   | 0.6 s, then 1 to 2 ms  |
| Upgrading the 100,000-transaction book to these reports | 0.32 s, once           |
| A PDF of one page, and of six                           | 8 and 49 ms            |
| A statement as a workbook, or as a CSV file             | 1 to 3 ms, 0.4 to 3 ms |
| Sales tax over a year by quarter, two years by month    | 15 to 20, 28 to 37 ms  |
| Sales tax over all eight years, by year                 | 139 to 156 ms          |
| Tax lines over a year                                   | 2 ms                   |
| The reconciliation report: the latest, the first of 95  | 34 ms, 116 to 129 ms   |

The first answer after the book opens, the Overview's, takes 40 ms, or 0.28 s when the
computer has not read the book for a while. Figures come from a total for each account and
month, kept by the database as each transaction is saved; a save is no slower for it (5 to
8 ms, as before). When the computer has not read the book for a while, the first filter over
all eight years waits about 1.1 s for the disk, and the first register of Expenses 0.82 s.
The upgrade was timed on a copy of the documents book above, from milestone 3's schema.

A reconciliation report takes longer the more reconciliations came after the one it sets out,
since any of them may have covered a line the statement did not yet have: the first of 95
reads the lines of the 94 after it.

A PDF takes about 8 ms a page, each different from the last: nine pages of an income
statement by month over two years took 65 ms from the command line. One asked for again
comes back sooner, from what Typst kept. Typst makes each program that sets PDFs about 41 MB
larger: the optimized command line is 63 MB, against 20 MB without it.

### Investments

On a made-up book of 98,592 transactions over ten years, with 60 securities held in 63
accounts, 13,948 trades, 2,038 lots chosen for sales and 161,800 prices (`books sample
--spread --years 10 --transactions 85000 --investments --securities 60`), the optimized build,
each a whole round trip over the development server with `tools/perf/measure-investments.mjs`:

| What                                                | Measured                 |
| --------------------------------------------------- | ------------------------ |
| Every holding, its lots worked out after a change   | 84 to 100 ms             |
| Every holding again, until the book changes         | 1 ms                     |
| A trade's preview, a purchase or a sale             | 4 to 5 ms                |
| Saving a trade, once its preview is shown           | 7 to 13 ms               |
| A security's register, a page of 200 rows           | 2 to 4 ms                |
| One account's lots and sales                        | 3 to 5 ms                |
| Every lot and sale in the book                      | 130 to 145 ms            |
| The securities, and every price list's latest       | 11 to 13 ms, 10 to 11 ms |
| One security's prices over ten years                | 10 to 22 ms              |
| Upgrading the 100,000-transaction book to schema 14 | 0.2 s, once              |

A trade's preview and its saving read only that security's own history. The first answer
after the book has sat unread for hours waits on the disk: the holdings' first took 16.8 s,
once, on a book just made and left for two hours, and 0.17 s when the computer had read it
lately. Such a book takes 366 MB on disk. Each price takes about 310 bytes, and about 0.7 KB
with its share of the change history: the 161,800 prices about 115 MB of it. The upgrade was
timed on a copy of the 100,000-transaction book above, from milestone 4's schema.

## Working on it

You need Rust (stable), Node, pnpm, and on Windows the Visual Studio C++ build tools.

```
pnpm install
node tools/native/fetch.mjs
cargo test --workspace
pnpm --filter @books/ui test
pnpm --filter @books/desktop tauri dev
```

The `justfile` lists the everyday tasks if you use [just](https://just.systems).

From a terminal, without the app:

```
cargo run -p books-cli -- new ./my-book --name Household --currency USD
cargo run -p books-cli -- post ./my-book -d "Weekly shop" -s "Groceries=54.20" -s "Checking=-54.20"
cargo run -p books-cli -- register ./my-book Checking --filter "amount>50"
cargo run -p books-cli -- undo ./my-book
cargo run -p books-cli -- history ./my-book
cargo run -p books-cli -- verify ./my-book
cargo run -p books-cli -- import ./household.gnucash ./imported-book
cargo run -p books-cli -- sample ./big-book --transactions 100000
```

Statements, the inbox, reconciliation, schedules and budgets:

```
cargo run -p books-cli -- import-statement ./my-book ./statement.ofx --account Assets:Checking
cargo run -p books-cli -- inbox ./my-book --enter-ready
cargo run -p books-cli -- reconcile ./my-book --account Assets:Checking --finish
cargo run -p books-cli -- schedules ./my-book --enter-due
cargo run -p books-cli -- budgets ./my-book --create 2027 --start 2027-01 --from-last-year
cargo run -p books-cli -- sample-statement ./big-book ./statement.ofx --lines 10000
```

`import` makes a new book from a GnuCash file and only reads the file. Every account's
balance is checked against the file once written; anything adjusted or not brought across
(lots and business records, for now, and any schedules and budgets Books cannot yet repeat or
plan by) is listed. Prices come across with the securities' exchanges and codes: what was typed
in GnuCash's price editor as typed, everything else as GnuCash's. `sample-statement` writes a made-up statement for a
sample book: some lines the book already has, some from shops it knows, some it has never
seen.

To run the interface in an ordinary browser, with the engine served on a local port:

```
cargo run -p books-cli -- serve ./my-book
pnpm --filter @books/ui dev
```

After changing a type in `crates/books-app/src/api.rs`, regenerate the interface's copy:

```
cargo run -p books-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts
```

`tools/native/fetch.mjs` downloads what reading documents needs at run time: PDFium
(chromium/8125) and PaddleOCR's two models. Each comes from a pinned release, is checked
against its SHA-256, and is placed beside the built programs. Without them the app works,
and says that documents cannot be read. Tests that need them say so and pass, unless
`BOOKS_REQUIRE_NATIVE` is set.

Documents from a terminal:

```
cargo run -p books-cli -- add-document ./my-book ./receipt.pdf --wait
cargo run -p books-cli -- documents ./my-book --filter "supplier:grocer linked:no"
cargo run -p books-cli -- read-documents-again ./my-book
cargo run -p books-cli -- verify ./my-book --originals
cargo run -p books-cli -- sample-documents ./made-up --count 12
cargo run -p books-cli -- sample-documents ./receipts --book ./my-book --count 12
```

Reports from a terminal:

```
cargo run -p books-cli -- report ./my-book balance-sheet --on 2025-12-31
cargo run -p books-cli -- report ./my-book income-statement --period last-year --by quarter --compare year --depth 2
cargo run -p books-cli -- report ./my-book cash-flow --period this-year --filter "amount>100" --time
cargo run -p books-cli -- year-start ./my-book 04-06
cargo run -p books-cli -- sample ./report-book --spread --years 8
cargo run -p books-cli -- report ./my-book balance-sheet --format pdf --out balance.pdf --paper letter
cargo run -p books-cli -- report ./my-book income-statement --by month --format xlsx --out income.xlsx
cargo run -p books-cli -- explore ./my-book --account Expenses --rows account:2 --columns month --from 2025-01 --to 2025-12
cargo run -p books-cli -- explore ./my-book --account Checking --rows other --measure money-out --period last-year
cargo run -p books-cli -- reports ./my-book
cargo run -p books-cli -- report ./my-book --saved "Spending by month"
cargo run -p books-cli -- reconciliation ./my-book --account Checking --on 2025-08-31
cargo run -p books-cli -- report ./my-book sales-tax --period last-year --by quarter
cargo run -p books-cli -- report ./my-book tax-lines --period last-year --line "Wages=Salary,Bonus"
```

`--format` writes the statement to `--out` as a PDF, a workbook or a CSV file, in the command
line's own words in English, with days as YYYY-MM-DD. `explore` takes `--rows` once or twice,
`--columns`, `--measure` (total, money-in, money-out, transactions or average), `--account`
once for each account explored, and the same dates, filter and `--format` as `report`;
`--from` and `--to` also take a month or a year. `reconciliation` takes `--on` a statement's
date, and `--format` too. `sales-tax` takes `--sales`, `--purchases` and `--tax` once for each
account, and finds them when left out; `tax-lines` takes `--line "Name=Account,Account"` once
for each line.

`sample --spread` makes a household with a small business: some ninety accounts, pay with
tax withheld, a mortgage, cards paid monthly, sales tax, a few transactions in euros,
budgets, and Checking reconciled against a statement each month to the end of the month
before last, the lines of a month's last days reaching the next statement, over as many years
as asked.

`sample-documents --book` writes made-up receipts for an account of a book: half for
spending already in it, some from shops it has paid before, some from places it has never
seen, each with a file of what it says and the transaction it is for.

`tools/gnucash-crosscheck` compares the importer's balances, book by book, with an
independent reading of the same GnuCash files.

`THIRD-PARTY-NOTICES.md` gives the licences of what Books ships that others made: PDFium and
everything built into it, PaddleOCR's models and the typeface, in full, and the crates and
packages it depends on directly. After `tools/native/fetch.mjs`, write it again with:

```
node tools/notices/write.mjs
```

Securities and prices from a terminal:

```
cargo run -p books-cli -- security ./my-book --add NWT --name "Northwind Tools" --exchange NYSE --places 4
cargo run -p books-cli -- security ./my-book --edit NYSE:NWT --identifier XX0000000001
cargo run -p books-cli -- securities ./my-book
cargo run -p books-cli -- price ./my-book NWT 2026-11-20 187.45
cargo run -p books-cli -- price ./my-book EUR 2026-11-20 1.0823 --currency USD
cargo run -p books-cli -- import-prices ./my-book ./prices.csv --preview
cargo run -p books-cli -- import-prices ./my-book ./nwt.csv --security NYSE:NWT
cargo run -p books-cli -- prices ./my-book
cargo run -p books-cli -- prices ./my-book NWT --from 2026-11-01
```

A security is named by its symbol, or as `EXCHANGE:SYMBOL` where two exchanges list it.
`import-prices` reads a CSV file of a date and a price on each line, with the security and the
currency where the file names them; `--security` and `--currency` say what the file does not.

Trades and lots from a terminal:

```
cargo run -p books-cli -- trade ./my-book buy --account Brokerage:NWT --shares 10 --price 150 --fees 4.95 --cash Brokerage:Cash
cargo run -p books-cli -- trade ./my-book sell --account Brokerage:NWT --shares 4 --price 190 --cash Brokerage:Cash --preview
cargo run -p books-cli -- trade ./my-book sell --account Brokerage:NWT --shares 4 --price 190 --cash Brokerage:Cash --lot LOT-ID=4
cargo run -p books-cli -- trade ./my-book dividend --account Brokerage:NWT --total 12.50 --cash Brokerage:Cash --income Dividends
cargo run -p books-cli -- trade ./my-book reinvest --account Brokerage:NWT --shares 0.065 --price 192 --income Dividends
cargo run -p books-cli -- trade ./my-book opening --account Brokerage:NWT --shares 100 --total 5000 --cash "Opening balances" --acquired 2015-06-03
cargo run -p books-cli -- trade ./my-book move --account Brokerage:NWT --shares 5 --to "Other broker:NWT"
cargo run -p books-cli -- holdings ./my-book
cargo run -p books-cli -- lots ./my-book --account Brokerage:NWT
cargo run -p books-cli -- investing ./my-book --cost-basis fifo --tax-rules us
cargo run -p books-cli -- investing ./my-book --account Brokerage:NWT --cost-basis chosen
cargo run -p books-cli -- sample ./invest-book --spread --years 3 --investments --securities 8
```

`trade` takes the kind first, then what that kind needs; `--preview` shows the transaction it
would make, and for a sale the lots it takes and the gain, without saving it. `--lot` chooses
a lot by the id `lots` shows, for an account that chooses its lots. `investing` with nothing
to change shows how cost is worked out; `--account` changes one account, and `--cost-basis
book` gives it back to the book's way. `sample --investments` adds a brokerage, a second broker,
an IRA holding two funds at their average cost, and a share listed in euros, with a price for
every working day.

### Notes

- **Keep books off cloud-synced folders.** A file-sync tool can corrupt a database that is
  being written. The app does not yet warn about this.
- **Build output.** If this repository sits in a synced folder, point Cargo's output
  elsewhere with a `.cargo/config.toml` (ignored by git) containing
  `[build] target-dir = "<a folder outside the synced one>"`.
- **GnuCash** is read as a specification of formats and behaviour. None of its code,
  templates, translations or sample books is copied here.

## Licence

Not yet chosen.
