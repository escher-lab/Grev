# Books

A modern successor to GnuCash: double-entry accounting for everyday money, investments
and small-business books, as a local-first desktop app. `Books` is a working name.

**Status: milestone 0, foundations.** The engine, the command line and the first screen
exist. You can create a book, post transactions, undo and redo them, and see the chart of
accounts with balances in the app. There is no register, import or reporting yet.

## How it is built

| Layer               | Where                    | What it does                                                                                                         |
| ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Interface           | `apps/desktop/ui`        | Screens, in React and TypeScript, styled with Nordic Light. Holds no accounting rules and never touches the database |
| Shell               | `apps/desktop/src-tauri` | The desktop window (Tauri 2). Keeps track of which book is open and passes calls through                             |
| Command line        | `crates/books-cli`       | The same commands and queries from a terminal                                                                        |
| Application service | `crates/books-app`       | The one entry point: run a command, answer a query                                                                   |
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
that again before every commit.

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
cargo run -p books-cli -- accounts ./my-book
cargo run -p books-cli -- undo ./my-book
cargo run -p books-cli -- verify ./my-book
```

To run the interface in an ordinary browser, with the engine served on a local port:

```
cargo run -p books-cli -- serve ./my-book
pnpm --filter @books/ui dev
```

After changing a type in `crates/books-app/src/api.rs`, regenerate the interface's copy:

```
cargo run -p books-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts
```

### Notes

- **Keep books off cloud-synced folders.** A file-sync tool can corrupt a database that is
  being written. The app does not yet warn about this.
- **Build output.** If this repository sits in a synced folder, point Cargo's output
  elsewhere with a `.cargo/config.toml` (ignored by git) containing
  `[build] target-dir = "<a folder outside the synced one>"`.
- **GnuCash** is read as a specification of formats and behaviour. None of its code,
  templates or translations is copied here.

## Licence

Not yet chosen.
