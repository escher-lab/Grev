-- Business documents: the invoices and credit notes a business issues, and the bills, supplier
-- credits and expense vouchers it enters, with their lines, the tax worked out when each was
-- issued, and who the two sides were that day. A document issued, or a bill entered, posts one
-- transaction and then holds it: what the transaction says cannot change while it does.
--
-- Who a transaction is with is a column on the transaction. An allocation pairs two of one
-- contact's items in a receivable or payable account, for an amount: a credit note with the
-- invoice it credits, and from the next stage a payment with what it pays.

ALTER TABLE txn ADD COLUMN party_id TEXT REFERENCES party (id);

CREATE INDEX txn_by_party ON txn (party_id, post_date) WHERE party_id IS NOT NULL;

-- The supplier a document came from, once a bill has been entered from it.
ALTER TABLE document ADD COLUMN party_id TEXT REFERENCES party (id);

CREATE TABLE invoice (
    id                  TEXT    NOT NULL PRIMARY KEY,
    -- invoice, credit_note, bill, supplier_credit or voucher. The engine checks it, so later
    -- stages can add quotes and templates without rebuilding the table.
    kind                TEXT    NOT NULL CHECK (length(kind) > 0),
    -- draft; issued (entered, for a bill); or cancelled, for an invoice credited in full.
    state               TEXT    NOT NULL DEFAULT 'draft' CHECK (length(state) > 0),
    party_id            TEXT    NOT NULL REFERENCES party (id),
    -- The document's date: the day it was, or is to be, issued or entered.
    date                TEXT    NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The day of supply, the tax point, where it is not the document's date.
    supply_date         TEXT,
    -- When payment is due: from the terms when issued, or typed.
    due_date            TEXT,
    currency_id         TEXT    NOT NULL REFERENCES commodity (id),
    prices_include_tax  INTEGER NOT NULL DEFAULT 0 CHECK (prices_include_tax IN (0, 1)),
    terms_id            TEXT    REFERENCES terms (id),
    -- The receivable or payable account its total was posted to, and the transaction posted.
    account_id          TEXT    REFERENCES account (id),
    txn_id              TEXT    REFERENCES txn (id),
    -- Where its number came from: the series, the year it counts in (nought for a series that
    -- never starts again), and its place there. A number, once given, is kept.
    series_id           TEXT    REFERENCES series (id),
    year                INTEGER,
    seq                 INTEGER CHECK (seq > 0),
    -- The number as written on it, such as INV-2027-0012.
    number              TEXT    NOT NULL DEFAULT '',
    -- A bill's number as the supplier wrote it.
    their_number        TEXT    NOT NULL DEFAULT '',
    -- The buyer's order, and the reference the buyer asks for.
    order_ref           TEXT    NOT NULL DEFAULT '',
    buyer_ref           TEXT    NOT NULL DEFAULT '',
    -- Words printed on it, and words kept beside it.
    notes               TEXT    NOT NULL DEFAULT '',
    memo                TEXT    NOT NULL DEFAULT '',
    -- A credit note's invoice, or a supplier credit's bill.
    credits_id          TEXT    REFERENCES invoice (id),
    -- The document a bill was entered from.
    document_id         TEXT    REFERENCES document (id),
    -- Its figures, in the currency's smallest units: kept whenever a draft is saved, and
    -- fixed once it is issued.
    net                 INTEGER NOT NULL DEFAULT 0,
    tax                 INTEGER NOT NULL DEFAULT 0,
    rounding            INTEGER NOT NULL DEFAULT 0,
    total               INTEGER NOT NULL DEFAULT 0,
    -- For a document in another currency than an account it posts to: the rate it was posted
    -- at, as so much of the account's currency for one of its own. NULL when none was needed.
    rate_num            INTEGER CHECK (rate_num > 0),
    rate_den            INTEGER CHECK (rate_den > 0),
    created_at          TEXT    NOT NULL,
    issued_at           TEXT
) STRICT;

-- A number is given once in its series and year.
CREATE UNIQUE INDEX invoice_number ON invoice (series_id, year, seq) WHERE seq IS NOT NULL;
-- A transaction is posted by one document at most.
CREATE UNIQUE INDEX invoice_by_txn ON invoice (txn_id) WHERE txn_id IS NOT NULL;
CREATE INDEX invoice_by_party ON invoice (party_id, date);
CREATE INDEX invoice_by_state ON invoice (state, due_date);
CREATE INDEX invoice_by_credits ON invoice (credits_id) WHERE credits_id IS NOT NULL;
-- A document is entered as one bill at most, which keeps it.
CREATE UNIQUE INDEX invoice_by_document ON invoice (document_id) WHERE document_id IS NOT NULL;

CREATE TABLE invoice_line (
    id            TEXT    NOT NULL PRIMARY KEY,
    invoice_id    TEXT    NOT NULL REFERENCES invoice (id),
    position      INTEGER NOT NULL,
    description   TEXT    NOT NULL DEFAULT '',
    -- How many, and the price of one in the document's currency, each an exact fraction.
    quantity_num  INTEGER NOT NULL,
    quantity_den  INTEGER NOT NULL CHECK (quantity_den > 0),
    price_num     INTEGER NOT NULL,
    price_den     INTEGER NOT NULL CHECK (price_den > 0),
    -- What is counted: an hour, a day, a piece; empty for nothing in particular.
    unit          TEXT    NOT NULL DEFAULT '',
    -- A part off, as a fraction of one, taken before tax.
    discount_num  INTEGER NOT NULL DEFAULT 0 CHECK (discount_num >= 0),
    discount_den  INTEGER NOT NULL DEFAULT 1 CHECK (discount_den > 0),
    -- The income or expense account it posts to, and the tax code it is taxed under.
    account_id    TEXT    REFERENCES account (id),
    tax_code_id   TEXT    REFERENCES tax_code (id),
    -- The period of service, where the line is for one.
    period_from   TEXT,
    period_to     TEXT,
    -- Its amount in the currency's smallest units, kept whenever the draft is saved.
    amount        INTEGER NOT NULL DEFAULT 0,
    -- A voucher's line paid with the employee's company card.
    card          INTEGER NOT NULL DEFAULT 0 CHECK (card IN (0, 1)),
    -- The receipt a voucher's line came from.
    receipt_id    TEXT    REFERENCES document (id)
) STRICT;

CREATE INDEX invoice_line_of ON invoice_line (invoice_id, position);

-- The tax of each part of each code on an issued document, as worked out that day.
CREATE TABLE invoice_tax (
    id            TEXT    NOT NULL PRIMARY KEY,
    invoice_id    TEXT    NOT NULL REFERENCES invoice (id),
    position      INTEGER NOT NULL,
    tax_code_id   TEXT    NOT NULL REFERENCES tax_code (id),
    tax_rate_id   TEXT    NOT NULL REFERENCES tax_rate (id),
    -- The part's rate on the tax point, as a fraction of one.
    rate_num      INTEGER NOT NULL CHECK (rate_num >= 0),
    rate_den      INTEGER NOT NULL CHECK (rate_den > 0),
    base          INTEGER NOT NULL,
    amount        INTEGER NOT NULL,
    -- Where the tax was posted; NULL where it became part of a purchase's cost.
    account_id    TEXT    REFERENCES account (id)
) STRICT;

CREATE INDEX invoice_tax_of ON invoice_tax (invoice_id, position);

-- The seller's and the buyer's details as they stood when the document was issued, as JSON,
-- so that what it says never changes after.
CREATE TABLE invoice_snapshot (
    id          TEXT    NOT NULL PRIMARY KEY,
    invoice_id  TEXT    NOT NULL UNIQUE REFERENCES invoice (id),
    seller      TEXT    NOT NULL,
    buyer       TEXT    NOT NULL
) STRICT;

-- Each time a document went out: marked as sent, or its file saved.
CREATE TABLE invoice_sent (
    id           TEXT    NOT NULL PRIMARY KEY,
    invoice_id   TEXT    NOT NULL REFERENCES invoice (id),
    sent_at      TEXT    NOT NULL,
    -- marked: sent some other way, and said so; saved: its file made.
    how          TEXT    NOT NULL CHECK (length(how) > 0),
    -- The format it went in, such as pdf; empty when marked.
    format       TEXT    NOT NULL DEFAULT '',
    -- The copy kept, a filed document.
    document_id  TEXT    REFERENCES document (id),
    note         TEXT    NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX invoice_sent_of ON invoice_sent (invoice_id);

-- Two of one contact's items in a receivable or payable account, paired for an amount: the
-- first a debit there (an invoice; a payment of a bill), the second a credit (a payment; a
-- credit note; a bill). What is open on an item is its amount less what is paired with it.
CREATE TABLE allocation (
    id             TEXT    NOT NULL PRIMARY KEY,
    party_id       TEXT    NOT NULL REFERENCES party (id),
    account_id     TEXT    NOT NULL REFERENCES account (id),
    debit_txn_id   TEXT    NOT NULL REFERENCES txn (id),
    credit_txn_id  TEXT    NOT NULL REFERENCES txn (id),
    -- In the account's own currency.
    amount         INTEGER NOT NULL CHECK (amount > 0),
    -- The later of the two items' dates, from which it counts.
    date           TEXT    NOT NULL
) STRICT;

CREATE INDEX allocation_by_debit ON allocation (debit_txn_id);
CREATE INDEX allocation_by_credit ON allocation (credit_txn_id);
CREATE INDEX allocation_by_party ON allocation (party_id);

-- A posted document holds its transaction. The engine refuses first, in words; these refuse
-- whatever gets past it. A held transaction's splits may still be cleared and reconciled, and
-- documents linked to it. Undoing the issue frees the transaction before deleting it, since
-- undo replays the document's row first.
CREATE TRIGGER txn_locked_update BEFORE UPDATE ON txn
WHEN EXISTS (SELECT 1 FROM invoice WHERE txn_id = OLD.id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: a posted document holds this transaction');
END;

CREATE TRIGGER txn_locked_delete BEFORE DELETE ON txn
WHEN EXISTS (SELECT 1 FROM invoice WHERE txn_id = OLD.id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: a posted document holds this transaction');
END;

CREATE TRIGGER split_locked_insert BEFORE INSERT ON split
WHEN EXISTS (SELECT 1 FROM invoice WHERE txn_id = NEW.txn_id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: a posted document holds this transaction');
END;

CREATE TRIGGER split_locked_update BEFORE UPDATE ON split
WHEN EXISTS (SELECT 1 FROM invoice WHERE txn_id = OLD.txn_id AND state <> 'draft')
 AND (NEW.account_id IS NOT OLD.account_id OR NEW.position IS NOT OLD.position
      OR NEW.value IS NOT OLD.value OR NEW.quantity IS NOT OLD.quantity
      OR NEW.memo IS NOT OLD.memo OR NEW.action IS NOT OLD.action)
BEGIN
    SELECT RAISE(ABORT, 'books: a posted document holds this transaction');
END;

CREATE TRIGGER split_locked_delete BEFORE DELETE ON split
WHEN EXISTS (SELECT 1 FROM invoice WHERE txn_id = OLD.txn_id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: a posted document holds this transaction');
END;

-- An issued document's lines never change.
CREATE TRIGGER invoice_line_locked_insert BEFORE INSERT ON invoice_line
WHEN EXISTS (SELECT 1 FROM invoice WHERE id = NEW.invoice_id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: an issued document''s lines cannot change');
END;

CREATE TRIGGER invoice_line_locked_update BEFORE UPDATE ON invoice_line
WHEN EXISTS (SELECT 1 FROM invoice WHERE id = OLD.invoice_id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: an issued document''s lines cannot change');
END;

CREATE TRIGGER invoice_line_locked_delete BEFORE DELETE ON invoice_line
WHEN EXISTS (SELECT 1 FROM invoice WHERE id = OLD.invoice_id AND state <> 'draft')
BEGIN
    SELECT RAISE(ABORT, 'books: an issued document''s lines cannot change');
END;
