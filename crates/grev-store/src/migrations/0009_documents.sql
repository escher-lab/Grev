-- Schema version 9: documents.
--
-- Receipts, invoices, bank statements and other papers kept with the book. Each original is
-- a file in the book's `documents` folder, named by the BLAKE3 hash of its content, and never
-- changed. A document row records it. The row is part of the book like any other, so adding,
-- linking and deleting a document are recorded in the change history and undone as one step,
-- and the history keeps the hash that ties each record to its file.

CREATE TABLE document (
    id             TEXT    NOT NULL PRIMARY KEY,
    kind           TEXT    NOT NULL DEFAULT 'other'
                   CHECK (kind IN ('receipt', 'invoice', 'credit_note', 'statement', 'contract',
                                   'other')),
    -- waiting: to be reviewed. filed: dealt with, whether linked to anything or not.
    -- superseded: replaced by a newer version, and kept.
    state          TEXT    NOT NULL DEFAULT 'waiting'
                   CHECK (state IN ('waiting', 'filed', 'superseded')),
    title          TEXT    NOT NULL DEFAULT '',
    -- The name the file had when it was added.
    file_name      TEXT    NOT NULL,
    -- What the content was found to be, such as application/pdf. The file's extension in the
    -- documents folder follows from it.
    media_type     TEXT    NOT NULL,
    size           INTEGER NOT NULL CHECK (size >= 0),
    -- The BLAKE3 hash of the original, as 64 lower-case hex digits. The file is
    -- documents/<its first two digits>/<hash>.<extension>.
    hash           TEXT    NOT NULL UNIQUE CHECK (length(hash) = 64),
    -- What the document says, as the person typed or confirmed it.
    issued_on      TEXT    CHECK (issued_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_on         TEXT    CHECK (due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier       TEXT    NOT NULL DEFAULT '',
    number         TEXT,
    -- The currency its amounts are in, and its total and tax in that currency's smallest unit.
    currency_id    TEXT    REFERENCES commodity (id),
    total          INTEGER,
    tax            INTEGER,
    notes          TEXT    NOT NULL DEFAULT '',
    -- How it came in: added (chosen, or from the command line), dropped, pasted, from a
    -- watched folder, or with an imported statement.
    origin         TEXT    NOT NULL
                   CHECK (origin IN ('added', 'dropped', 'pasted', 'folder', 'statement')),
    added_at       TEXT    NOT NULL,
    added_by       TEXT    NOT NULL,
    -- The newer version that replaced it.
    superseded_by  TEXT    REFERENCES document (id),
    CHECK ((state = 'superseded') = (superseded_by IS NOT NULL)),
    CHECK (currency_id IS NOT NULL OR (total IS NULL AND tax IS NULL))
) STRICT;

CREATE INDEX document_by_state ON document (state, issued_on);
CREATE INDEX document_superseded_by ON document (superseded_by) WHERE superseded_by IS NOT NULL;

-- Which documents belong to which transactions. A transaction can have several (a receipt and
-- an invoice), and a document several transactions (an invoice paid in parts).
CREATE TABLE txn_document (
    id           TEXT NOT NULL PRIMARY KEY,
    txn_id       TEXT NOT NULL REFERENCES txn (id),
    document_id  TEXT NOT NULL REFERENCES document (id),
    UNIQUE (txn_id, document_id)
) STRICT;

CREATE INDEX txn_document_by_document ON txn_document (document_id);

-- A statement's own file and a reconciliation's statement are kept in the `document_id`
-- columns milestone 2 left for them. They are not foreign keys, because SQLite cannot add one
-- to a column that exists; verify checks that each points at a document.
CREATE INDEX statement_by_document ON statement (document_id) WHERE document_id IS NOT NULL;
CREATE INDEX reconciliation_by_document ON reconciliation (document_id)
    WHERE document_id IS NOT NULL;
