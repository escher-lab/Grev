-- Schema version 6: reconciliation.
--
-- Reconciling an account against a bank statement marks the transactions the statement
-- shows as reconciled, and keeps a record of it: the statement's date and closing balance,
-- the balance it started from, and which splits it covered. The record is part of the
-- book, recorded in the change history like any other, so finishing a reconciliation is
-- undone as one step, and the latest one can be reopened.

CREATE TABLE reconciliation (
    id               TEXT    NOT NULL PRIMARY KEY,
    account_id       TEXT    NOT NULL REFERENCES account (id),
    -- The date on the statement. The transactions it covers are dated up to it, or
    -- shortly after where the bank booked them later.
    statement_date   TEXT    NOT NULL
                     CHECK (statement_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The account's reconciled balance before it, and the statement's closing balance, in
    -- the account's commodity, debits positive. Their difference is what the splits it
    -- covered add up to, which is how a reconciliation changed since is noticed.
    opening_balance  INTEGER NOT NULL,
    closing_balance  INTEGER NOT NULL,
    -- How many splits it covered, so that one deleted since is noticed too.
    splits           INTEGER NOT NULL CHECK (splits >= 0),
    -- The imported statement it was done against, if there was one.
    statement_id     TEXT    REFERENCES statement (id),
    -- The statement itself, once documents arrive in milestone 3.
    document_id      TEXT,
    finished_by      TEXT    NOT NULL,
    finished_at      TEXT    NOT NULL
) STRICT;

CREATE INDEX reconciliation_by_account ON reconciliation (account_id, statement_date);
CREATE INDEX reconciliation_by_statement ON reconciliation (statement_id)
    WHERE statement_id IS NOT NULL;

-- The reconciliation that covered each split, for splits reconciled in Books. Its id is the
-- split's own. Splits reconciled before, in GnuCash say, have none.
CREATE TABLE reconciled_split (
    id                 TEXT NOT NULL PRIMARY KEY REFERENCES split (id),
    reconciliation_id  TEXT NOT NULL REFERENCES reconciliation (id)
) STRICT;

CREATE INDEX reconciled_split_by_reconciliation ON reconciled_split (reconciliation_id);
