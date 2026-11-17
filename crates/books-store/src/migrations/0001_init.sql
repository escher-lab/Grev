-- Schema version 1.
--
-- Conventions:
--   * Every table is STRICT: a column holds only the type it declares.
--   * Ids are UUIDs written as lowercase hyphenated text, so any SQLite tool can read
--     and join them. They are minted on the device (version 7, time-ordered), which is
--     what lets two devices create records without asking each other.
--   * Amounts are whole numbers of the commodity's smallest unit. Never floating point.
--   * A posting date is a calendar date (YYYY-MM-DD). A moment in time is an RFC 3339
--     timestamp in UTC.
--   * The change triggers are not in this file. They are generated from the table
--     definitions after every migration, so they can never fall out of step with them.

CREATE TABLE commodity (
    id     TEXT    NOT NULL PRIMARY KEY,
    kind   TEXT    NOT NULL CHECK (kind IN ('currency', 'security', 'other')),
    code   TEXT    NOT NULL CHECK (length(code) > 0),
    name   TEXT    NOT NULL,
    scale  INTEGER NOT NULL CHECK (scale BETWEEN 0 AND 12),
    UNIQUE (kind, code)
) STRICT;

-- One row: the book itself.
CREATE TABLE book (
    id             INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    book_id        TEXT    NOT NULL,
    name           TEXT    NOT NULL,
    base_currency  TEXT    NOT NULL REFERENCES commodity (id),
    created_at     TEXT    NOT NULL
) STRICT;

CREATE TABLE account (
    id            TEXT    NOT NULL PRIMARY KEY,
    parent_id     TEXT    REFERENCES account (id),
    name          TEXT    NOT NULL CHECK (length(trim(name)) > 0 AND instr(name, ':') = 0),
    code          TEXT,
    kind          TEXT    NOT NULL CHECK (kind IN ('asset', 'liability', 'equity', 'income', 'expense')),
    commodity_id  TEXT    NOT NULL REFERENCES commodity (id),
    placeholder   INTEGER NOT NULL DEFAULT 0 CHECK (placeholder IN (0, 1)),
    hidden        INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    -- Order among siblings.
    position      INTEGER NOT NULL DEFAULT 0,
    UNIQUE (parent_id, name)
) STRICT;

-- UNIQUE treats NULLs as distinct, so top-level names need their own rule.
CREATE UNIQUE INDEX account_top_level_name ON account (name) WHERE parent_id IS NULL;
CREATE INDEX account_parent ON account (parent_id);

CREATE TABLE txn (
    id           TEXT NOT NULL PRIMARY KEY,
    post_date    TEXT NOT NULL CHECK (post_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The currency every split's value is counted in.
    currency_id  TEXT NOT NULL REFERENCES commodity (id),
    description  TEXT NOT NULL DEFAULT '',
    number       TEXT,
    entered_at   TEXT NOT NULL
) STRICT;

CREATE INDEX txn_post_date ON txn (post_date, id);

CREATE TABLE split (
    id          TEXT    NOT NULL PRIMARY KEY,
    txn_id      TEXT    NOT NULL REFERENCES txn (id),
    account_id  TEXT    NOT NULL REFERENCES account (id),
    -- Order within the transaction.
    position    INTEGER NOT NULL,
    -- In the transaction's currency. Positive is a debit. The values of a transaction's
    -- splits sum to zero; the store checks this before every commit.
    value       INTEGER NOT NULL,
    -- In the account's commodity.
    quantity    INTEGER NOT NULL,
    memo        TEXT    NOT NULL DEFAULT '',
    -- n: unreconciled, c: cleared, y: reconciled.
    reconcile   TEXT    NOT NULL DEFAULT 'n' CHECK (reconcile IN ('n', 'c', 'y'))
) STRICT;

CREATE INDEX split_txn ON split (txn_id, position);
CREATE INDEX split_account ON split (account_id);

-- ---------------------------------------------------------------------------------
-- The change history
-- ---------------------------------------------------------------------------------

-- One row per action: a posted transaction, an import, an undo.
CREATE TABLE change_set (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    id          TEXT    NOT NULL UNIQUE,
    -- do: an action. undo: the reversal of an earlier set. redo: the reversal of an undo.
    kind        TEXT    NOT NULL CHECK (kind IN ('do', 'undo', 'redo')),
    reverts     TEXT    REFERENCES change_set (id),
    -- A stable code for the action, such as transaction.post. The interface turns it
    -- into words in the reader's language.
    command     TEXT    NOT NULL,
    -- What the action was about, in the user's own words: a description, an account name.
    detail      TEXT    NOT NULL DEFAULT '',
    actor       TEXT    NOT NULL,
    device_id   TEXT    NOT NULL,
    -- A hybrid logical clock: wall time, then a counter, then the device. It sorts
    -- change sets consistently across devices whose clocks disagree.
    hlc         TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    -- The hash of this device's previous change set, and of this one. Together they
    -- form a chain: altering any past change breaks every hash after it.
    prev_hash   TEXT,
    hash        TEXT,
    CHECK ((kind = 'do') = (reverts IS NULL))
) STRICT;

-- A change set can be reversed at most once.
CREATE UNIQUE INDEX change_set_reverts ON change_set (reverts) WHERE reverts IS NOT NULL;

-- One row per row altered, with the whole row before and after as JSON.
CREATE TABLE change (
    seq            INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_id  TEXT    NOT NULL REFERENCES change_set (id),
    tbl            TEXT    NOT NULL,
    row_id         TEXT    NOT NULL,
    op             TEXT    NOT NULL CHECK (op IN ('insert', 'update', 'delete')),
    before         TEXT,
    after          TEXT,
    CHECK ((op = 'insert') = (before IS NULL)),
    CHECK ((op = 'delete') = (after IS NULL))
) STRICT;

CREATE INDEX change_by_set ON change (change_set_id, seq);
CREATE INDEX change_by_row ON change (tbl, row_id, seq);

-- Names the change set that is open in the current database transaction, or NULL.
-- Every change trigger reads it and refuses the write when it is NULL, which is what
-- stops anything altering the book without leaving a record.
CREATE TABLE change_context (
    id             INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    change_set_id  TEXT
) STRICT;

INSERT INTO change_context (id, change_set_id) VALUES (1, NULL);
