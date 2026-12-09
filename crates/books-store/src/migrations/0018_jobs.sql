-- Schema version 18: jobs, costs charged on to customers, quotes and repeating invoices.
--
-- A job is a piece of work for one customer, or with one supplier: a kitchen refitted, a year's
-- books kept. A document, and each of its lines, can name the job it is for, so that what a job
-- earned and what it cost can be told.
--
-- A line of a bill or an expense voucher can be a cost to charge on to a customer. It then waits
-- until a line of one of that customer's invoices charges it, naming it. A posted bill's lines
-- never change, so the invoice's line names the bill's, and nothing is charged twice; deleting
-- the draft, or cancelling the invoice, frees the cost again.
--
-- A quote is a document of its own kind, numbered in a series of its own, which posts nothing.
-- One accepted becomes a draft invoice that names it.
--
-- A template is a document of its own kind, never issued, that a schedule makes invoices from:
-- issued at once, or left as drafts to look over first. The schedule table stays as it is; such
-- a schedule has no splits of its own.

CREATE TABLE job (
    id         TEXT    NOT NULL PRIMARY KEY,
    -- The customer or supplier it is for, for life.
    party_id   TEXT    NOT NULL REFERENCES party (id),
    -- From the job series, or typed. Unique when given.
    number     TEXT,
    name       TEXT    NOT NULL CHECK (length(name) > 0),
    -- The customer's own reference for it, such as their project or order number.
    reference  TEXT    NOT NULL DEFAULT '',
    -- What an hour, or whatever its lines count, is charged at, as an exact fraction of the
    -- contact's currency; NULL for no rate of its own.
    rate_num   INTEGER CHECK (rate_num >= 0),
    rate_den   INTEGER CHECK (rate_den > 0),
    notes      TEXT    NOT NULL DEFAULT '',
    -- 1 while new documents and costs may name it.
    open       INTEGER NOT NULL DEFAULT 1 CHECK (open IN (0, 1)),
    CHECK ((rate_num IS NULL) = (rate_den IS NULL))
) STRICT;

CREATE UNIQUE INDEX job_number ON job (number COLLATE NOCASE) WHERE number IS NOT NULL;
CREATE INDEX job_by_party ON job (party_id);

-- The job a document is for.
ALTER TABLE invoice ADD COLUMN job_id TEXT REFERENCES job (id);
-- The quote an invoice was made from.
ALTER TABLE invoice ADD COLUMN quote_id TEXT REFERENCES invoice (id);
-- A template's schedule, which makes invoices from it.
ALTER TABLE invoice ADD COLUMN schedule_id TEXT REFERENCES schedule (id);
-- For a template: 1 where the invoices its schedule makes are issued at once, 0 where each is
-- left as a draft to look over first.
ALTER TABLE invoice ADD COLUMN repeat_issues INTEGER NOT NULL DEFAULT 0
    CHECK (repeat_issues IN (0, 1));

CREATE INDEX invoice_by_job ON invoice (job_id) WHERE job_id IS NOT NULL;
CREATE INDEX invoice_by_quote ON invoice (quote_id) WHERE quote_id IS NOT NULL;
-- A schedule makes invoices from one template at most.
CREATE UNIQUE INDEX invoice_by_schedule ON invoice (schedule_id) WHERE schedule_id IS NOT NULL;

-- The job a line is for.
ALTER TABLE invoice_line ADD COLUMN job_id TEXT REFERENCES job (id);
-- A line of a bill or voucher to charge on: the customer it is to be charged on to.
ALTER TABLE invoice_line ADD COLUMN charge_party_id TEXT REFERENCES party (id);
-- A line of an invoice that charges a cost on: the bill's or voucher's line it charges.
ALTER TABLE invoice_line ADD COLUMN charges_line_id TEXT REFERENCES invoice_line (id);

CREATE INDEX invoice_line_by_job ON invoice_line (job_id) WHERE job_id IS NOT NULL;
CREATE INDEX invoice_line_to_charge ON invoice_line (charge_party_id)
    WHERE charge_party_id IS NOT NULL;
CREATE INDEX invoice_line_charges ON invoice_line (charges_line_id)
    WHERE charges_line_id IS NOT NULL;
