# Books

A modern successor to GnuCash: double-entry accounting for everyday money, investments
and small-business books, as a local-first desktop app. `Books` is a working name.

**Status: milestone 1, a ledger you can live in.** You can import a GnuCash book, then work
in each account's register: enter and change transactions in place, split them across
accounts, autocomplete from earlier ones, filter and search, mark them cleared, delete
them, undo and redo anything, and see the history of every transaction and of the whole
book. Statement imports, reconciliation, schedules, budgets and reports come next.

## How it is built

| Layer               | Where                    | What it does                                                                                                         |
| ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Interface           | `apps/desktop/ui`        | Screens, in React and TypeScript, styled with Nordic Light. Holds no accounting rules and never touches the database |
| Shell               | `apps/desktop/src-tauri` | The desktop window (Tauri 2). Keeps track of which book is open and passes calls through                             |
| Command line        | `crates/books-cli`       | The same commands and queries from a terminal                                                                        |
| Application service | `crates/books-app`       | The one entry point: run a command, answer a query                                                                   |
| Import              | `crates/books-import`    | Reads GnuCash books (XML, compressed XML, SQLite) and plans the new book                                             |
| Store               | `crates/books-store`     | A book on disk: the SQLite schema, migrations, change sets, undo, queries                                            |
| Domain              | `crates/books-domain`    | Pure rules: exact amounts, commodities, accounts, balanced transactions                                              |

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
  `to:2026-03-31` and `state:cleared`. The filter is kept in the address.
- **Reconciled transactions** can still be changed or deleted, after a question.

Only the rows on screen are drawn, and the engine sends them a page at a time.

### Speed, measured

On a made-up book of 100,000 transactions, all in one account, on Windows (the optimized
desktop build, WebView2):

| What                                  | Measured                                  |
| ------------------------------------- | ----------------------------------------- |
| Opening the book                      | 44 ms                                     |
| Opening the register the first time   | about 0.5 s                               |
| Any page of 200 rows                  | about 4 ms                                |
| Saving, then the register catching up | 5 ms, then 14 ms                          |
| Scrolling, steady and a fast fling    | 60 frames a second, slowest frame 17.5 ms |
| A jump to the middle                  | filled in 30 ms                           |
| A key typed, to the screen            | within two frames, at most 32 ms          |
| A filter over all 100,000             | 7 to 14 ms                                |
| Autocomplete                          | 1 to 6 ms, from the first letter          |

Not yet measured on macOS or Linux (WebKitGTK), where the scrolling target still has to
be shown. To measure again, see `tools/perf/measure-register.mjs`.

Such a book takes 220 MB on disk, about 2.2 KB a transaction, and `books sample` writes
it in about 14 s. More than half of it is the change history. To see where the bytes go,
table by table and index by index:

```
cargo run --release -p books-store --example space -- ./big-book
```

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

`import` makes a new book from a GnuCash file and only reads the file. Every account's
balance is checked against the file once written; anything adjusted or not brought across
(prices, schedules, budgets and business records, for now) is listed.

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
