# Books

A modern successor to GnuCash: double-entry accounting for everyday money, investments
and small-business books, as a local-first desktop app. `Books` is a working name.

**Status: milestone 2, everyday money.** You can import a GnuCash book, then work in each
account's register: enter and change transactions in place, split them across accounts,
autocomplete from earlier ones, filter and search, mark them cleared, delete them, undo
and redo anything, and see the history of every transaction and of the whole book. Bank
statements come into one inbox, where each line waits with a proposal of where it goes;
accounts are reconciled against statements; transactions that repeat are entered from
schedules; and budgets set what you plan against what you do. Reports, documents and
investments come next.

## How it is built

| Layer               | Where                    | What it does                                                                                                         |
| ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Interface           | `apps/desktop/ui`        | Screens, in React and TypeScript, styled with Nordic Light. Holds no accounting rules and never touches the database |
| Shell               | `apps/desktop/src-tauri` | The desktop window (Tauri 2). Keeps track of which book is open and passes calls through                             |
| Command line        | `crates/books-cli`       | The same commands and queries from a terminal                                                                        |
| Application service | `crates/books-app`       | The one entry point: run a command, answer a query                                                                   |
| Import              | `crates/books-import`    | Reads GnuCash books (XML, compressed XML, SQLite) and bank statements, and plans what to write                       |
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

## Speed, measured

On a made-up book of 100,000 transactions, all in one account, on Windows (the optimized
desktop build, WebView2), measured again for milestone 2:

| What                                  | Measured                                  |
| ------------------------------------- | ----------------------------------------- |
| Opening the book                      | under 50 ms                               |
| Opening the register the first time   | about 0.5 s                               |
| Any page of 200 rows                  | 1 to 3 ms                                 |
| Saving, then the register catching up | 6 to 8 ms, then 10 ms                     |
| Scrolling, steady and a fast fling    | 60 frames a second, slowest frame 17.3 ms |
| A jump to the middle                  | filled in 30 ms                           |
| A key typed, to the screen            | within two frames, at most 31 ms          |
| A filter over all 100,000             | 2 to 6 ms                                 |
| Autocomplete                          | 1 to 3 ms, from the first letter          |

The engine's own answers (a page, a save, a filter, autocomplete) are timed over the
development server with `tools/perf/measure-engine.mjs`, and the rest in the desktop app
with `tools/perf/measure-register.mjs`. Not yet measured on macOS or Linux (WebKitGTK),
where the scrolling target still has to be shown.

Such a book takes 225 MB on disk, about 2.25 KB a transaction, and `books sample` writes
it in about 15 s. More than half of it is the change history. To see where the bytes go,
table by table and index by index:

```
cargo run --release -p books-store --example space -- ./big-book
```

### Everyday money

On a copy of that book with a 10,000-line statement imported and entered, 108,668
transactions in all (the optimized build, timed from the command line):

| What                                           | Measured            |
| ---------------------------------------------- | ------------------- |
| Importing a 10,000-line OFX file               | 0.6 to 0.7 s        |
| The inbox's first answer, 10,000 lines waiting | 0.42 to 0.48 s      |
| Entering 9,036 ready lines                     | 2.25 s              |
| The reconcile screen's answer                  | 16 to 18 ms         |
| Reconciling 9,036 splits, then reopening them  | 0.79 s, then 0.29 s |
| A month of a budget against what happened      | 3 to 4 ms           |
| A whole year of it                             | 13 ms               |
| A new budget from last year's figures          | 0.085 s             |

Importing those 10,000 lines adds 12 MB to the book, and entering them 31 MB more, most of
it the change history that lets each step be undone.

## Working on it

You need Rust (stable), Node, pnpm, and on Windows the Visual Studio C++ build tools.

```
pnpm install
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
(prices, lots and business records, for now, and any schedules and budgets Books cannot
yet repeat or plan by) is listed. `sample-statement` writes a made-up statement for a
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

`tools/gnucash-crosscheck` compares the importer's balances, book by book, with an
independent reading of the same GnuCash files.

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
