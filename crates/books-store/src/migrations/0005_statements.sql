-- Schema version 5: bank statements, the inbox, rules and CSV layouts.
--
-- An imported statement's lines wait in the inbox until the person enters them as new
-- transactions, matches them to transactions already in the book, or puts them aside.
-- These rows are part of the book, recorded in the change history like any other, so an
-- import, an entry or a dismissal is undone as one step.

-- How to read one bank's CSV files.
CREATE TABLE csv_layout (
    id      TEXT NOT NULL PRIMARY KEY,
    name    TEXT NOT NULL CHECK (length(trim(name)) > 0),
    -- The header row it recognises the bank's files by: its column names in lower case,
    -- joined by U+001F. Empty for files with no header row, which are chosen by name.
    header  TEXT NOT NULL DEFAULT '',
    -- The columns and conventions, as versioned JSON that the application reads.
    layout  TEXT NOT NULL
) STRICT;

CREATE TABLE statement (
    id               TEXT    NOT NULL PRIMARY KEY,
    -- The book's account the statement belongs to.
    account_id       TEXT    NOT NULL REFERENCES account (id),
    format           TEXT    NOT NULL CHECK (format IN ('ofx', 'qif', 'csv', 'camt', 'mt940')),
    file_name        TEXT    NOT NULL,
    -- The BLAKE3 hash of the file as it was imported. The same file brought in again is
    -- known by it, and once documents arrive the original can be attached by it.
    file_hash        TEXT    NOT NULL,
    -- How the bank names the account, as the file gives it. The next file naming it is
    -- proposed for the same account.
    bank_account     TEXT,
    -- The CSV layout it was read with. Not a foreign key: a layout can be deleted while the
    -- statements read with it stay.
    layout_id        TEXT,
    starts_on        TEXT,
    ends_on          TEXT,
    -- Balances the file states, in the account's commodity, debits positive. NULL where
    -- the file gives none.
    opening_balance  INTEGER,
    closing_balance  INTEGER,
    closing_date     TEXT,
    imported_at      TEXT    NOT NULL,
    -- The original file, once documents arrive in milestone 3.
    document_id      TEXT
) STRICT;

CREATE INDEX statement_by_account ON statement (account_id, imported_at);
CREATE INDEX statement_by_hash ON statement (file_hash);
CREATE INDEX statement_by_bank_account ON statement (bank_account) WHERE bank_account IS NOT NULL;
CREATE INDEX statement_by_layout ON statement (layout_id) WHERE layout_id IS NOT NULL;

CREATE TABLE statement_line (
    id                 TEXT    NOT NULL PRIMARY KEY,
    statement_id       TEXT    NOT NULL REFERENCES statement (id),
    -- The statement's account, kept here too so the inbox is found by an index.
    account_id         TEXT    NOT NULL REFERENCES account (id),
    -- Its entry in the file, counting from 1.
    position           INTEGER NOT NULL,
    -- The bank's own id for the line, where it gives one.
    bank_id            TEXT,
    -- What the line says, apart from any id: its date, amount and words, and its place
    -- among identical lines in its file. A file without ids brought in again is known by it.
    fingerprint        TEXT    NOT NULL,
    post_date          TEXT    NOT NULL CHECK (post_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    value_date         TEXT,
    -- In the account's commodity, debits positive, so money into the account is positive.
    amount             INTEGER NOT NULL,
    payee              TEXT    NOT NULL DEFAULT '',
    memo               TEXT    NOT NULL DEFAULT '',
    number             TEXT,
    -- The bank's code for the kind of entry.
    kind               TEXT,
    -- A category the file itself gave, as QIF files do.
    hint               TEXT,
    -- What the person chose for it before entering it: the other account, and wording.
    chosen_account_id  TEXT    REFERENCES account (id),
    description        TEXT,
    -- waiting: in the inbox. entered: made into a new transaction. matched: linked to a
    -- transaction that was already in the book. dismissed: put aside.
    state              TEXT    NOT NULL DEFAULT 'waiting'
                       CHECK (state IN ('waiting', 'entered', 'matched', 'dismissed')),
    txn_id             TEXT    REFERENCES txn (id),
    CHECK ((state IN ('entered', 'matched')) = (txn_id IS NOT NULL))
) STRICT;

CREATE INDEX statement_line_by_statement ON statement_line (statement_id, position);
CREATE INDEX statement_line_waiting ON statement_line (account_id, post_date) WHERE state = 'waiting';
CREATE INDEX statement_line_by_bank_id ON statement_line (account_id, bank_id) WHERE bank_id IS NOT NULL;
CREATE INDEX statement_line_by_fingerprint ON statement_line (account_id, fingerprint);
CREATE INDEX statement_line_by_txn ON statement_line (txn_id) WHERE txn_id IS NOT NULL;

-- When a line matches, file it under an account.
CREATE TABLE rule (
    id               TEXT    NOT NULL PRIMARY KEY,
    -- Rules are tried in this order, and the first that matches wins.
    position         INTEGER NOT NULL,
    name             TEXT    NOT NULL DEFAULT '',
    -- Which lines it applies to, in the filter language.
    condition        TEXT    NOT NULL CHECK (length(trim(condition)) > 0),
    -- Only lines in this account; NULL for lines in any.
    from_account_id  TEXT    REFERENCES account (id),
    -- Where a matching line's money goes.
    account_id       TEXT    NOT NULL REFERENCES account (id),
    -- Wording for the transaction in place of the bank's; NULL to keep the bank's.
    description      TEXT,
    enabled          INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1))
) STRICT;

CREATE INDEX rule_order ON rule (position);

-- Matching a line to a transaction already in the book, and reconciling, look only at an
-- account's splits that are not reconciled. However long its history, those are few.
CREATE INDEX split_unreconciled ON split (account_id) WHERE reconcile <> 'y';
