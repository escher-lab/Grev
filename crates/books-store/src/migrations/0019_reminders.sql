-- Schema version 19: reminders, and views of the business for other programs.
--
-- A reminder is a letter to a customer listing what is overdue: a first reminder, a second one,
-- or a final notice. Each one sent is kept, with the day it is dated, its level, what it listed
-- and its letter, filed as a document. The level due next follows from them.
--
-- The views join those of schemas 12 and 13 as the book's public face for reading, described
-- column by column in docs/views.md: the contacts, the documents, and what is still open on each
-- transaction's part in a receivable or payable account. report_transactions is made again with
-- who each transaction is with, at its end. No column of a view is renamed or removed.

CREATE TABLE reminder (
    id           TEXT    NOT NULL PRIMARY KEY,
    -- The customer it went to, for life.
    party_id     TEXT    NOT NULL REFERENCES party (id),
    -- The day the letter is dated: what it lists was overdue at the end of it.
    date         TEXT    NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- 1 for a first reminder, 2 for a second, 3 for a final notice.
    level        INTEGER NOT NULL CHECK (level BETWEEN 1 AND 3),
    -- The currency of what it lists: a customer owing in two is sent a letter for each.
    currency_id  TEXT    NOT NULL REFERENCES commodity (id),
    -- The documents it listed and what was open on each, in the currency's smallest units, as
    -- JSON: [{"invoice": "<id>", "open": 93500}].
    items        TEXT    NOT NULL CHECK (json_valid(items)),
    -- What was overdue in all.
    total        INTEGER NOT NULL,
    -- The letter as it was sent.
    document_id  TEXT    REFERENCES document (id),
    sent_at      TEXT    NOT NULL
) STRICT;

CREATE INDEX reminder_by_party ON reminder (party_id, date);

-- Every contact: a customer, a supplier, an employee, or more than one of them.
CREATE VIEW report_contacts AS
SELECT p.id                  AS id,
       p.name                AS name,
       p.customer            AS customer,
       p.supplier            AS supplier,
       p.employee            AS employee,
       p.customer_number     AS customer_number,
       p.supplier_number     AS supplier_number,
       p.employee_number     AS employee_number,
       p.contact             AS contact,
       p.email               AS email,
       p.phone               AS phone,
       p.address             AS address,
       p.postcode            AS postcode,
       p.city                AS city,
       p.region              AS region,
       p.country             AS country,
       p.vat_id              AS vat_id,
       p.tax_number          AS tax_number,
       COALESCE(c.code, (SELECT bc.code FROM book b JOIN commodity bc ON bc.id = b.base_currency))
                             AS currency,
       t.name                AS terms,
       p.active              AS active
  FROM party p
  LEFT JOIN commodity c ON c.id = p.currency_id
  LEFT JOIN terms t ON t.id = p.terms_id;

-- Every business document: invoices, credit notes, quotes and repeating invoices' templates,
-- bills, suppliers' credits and expense vouchers, drafts and all.
CREATE VIEW report_invoices AS
SELECT i.id                                              AS id,
       i.kind                                            AS kind,
       i.state                                           AS state,
       i.party_id                                        AS contact_id,
       p.name                                            AS contact,
       i.number                                          AS number,
       i.their_number                                    AS their_number,
       i.date                                            AS date,
       COALESCE(i.supply_date, i.date)                   AS tax_point,
       i.due_date                                        AS due_date,
       CAST(substr(i.date, 1, 4) AS INTEGER)             AS year,
       substr(i.date, 1, 7)                              AS month,
       c.code                                            AS currency,
       c.scale                                           AS places,
       CASE WHEN i.kind IN ('credit_note', 'supplier_credit') THEN -1 ELSE 1 END AS sign,
       i.net                                             AS net,
       i.tax                                             AS tax,
       i.rounding                                        AS rounding,
       i.total                                           AS total,
       i.total * 1.0 / CASE c.scale
           WHEN 0 THEN 1 WHEN 1 THEN 1e1 WHEN 2 THEN 1e2 WHEN 3 THEN 1e3 WHEN 4 THEN 1e4
           WHEN 5 THEN 1e5 WHEN 6 THEN 1e6 WHEN 7 THEN 1e7 WHEN 8 THEN 1e8 WHEN 9 THEN 1e9
           WHEN 10 THEN 1e10 WHEN 11 THEN 1e11 ELSE 1e12 END AS decimal_total,
       i.txn_id                                          AS transaction_id,
       i.account_id                                      AS account_id,
       i.credits_id                                      AS credits_id,
       i.job_id                                          AS job_id,
       j.name                                            AS job
  FROM invoice i
  JOIN party p ON p.id = i.party_id
  JOIN commodity c ON c.id = i.currency_id
  LEFT JOIN job j ON j.id = i.job_id;

-- Each transaction's part in a receivable or payable account, and what of it is still open once
-- what is set against it is counted.
CREATE VIEW report_open_items AS
WITH part AS (
    SELECT s.txn_id AS txn_id, s.account_id AS account_id, SUM(s.quantity) AS quantity
      FROM split s
      JOIN account a ON a.id = s.account_id
     WHERE a.role IN ('receivable', 'payable')
     GROUP BY s.txn_id, s.account_id
),
counted AS (
    SELECT part.*,
           CASE a.role WHEN 'receivable' THEN 1 ELSE -1 END AS sign,
           part.quantity
             - COALESCE((SELECT SUM(x.amount) FROM allocation x
                          WHERE x.debit_txn_id = part.txn_id AND x.account_id = part.account_id), 0)
             + COALESCE((SELECT SUM(x.amount) FROM allocation x
                          WHERE x.credit_txn_id = part.txn_id AND x.account_id = part.account_id), 0)
             AS left_over,
           EXISTS (SELECT 1 FROM split m JOIN account ma ON ma.id = m.account_id
                    WHERE m.txn_id = part.txn_id AND ma.kind IN ('asset', 'liability')
                      AND ma.role NOT IN ('receivable', 'payable')) AS money
      FROM part
      JOIN account a ON a.id = part.account_id
)
SELECT k.txn_id                                          AS transaction_id,
       k.account_id                                      AS account_id,
       ra.path                                           AS account,
       CASE k.sign WHEN 1 THEN 'sales' ELSE 'purchases' END AS side,
       t.party_id                                        AS contact_id,
       p.name                                            AS contact,
       t.post_date                                       AS date,
       CASE WHEN i.kind IN ('invoice', 'bill', 'voucher') THEN COALESCE(i.due_date, t.post_date)
       END                                               AS due_date,
       CASE WHEN i.kind IS NOT NULL THEN i.kind
            WHEN k.money AND k.quantity * k.sign < 0 THEN 'payment'
            WHEN k.money THEN 'refund'
            ELSE 'other' END                             AS kind,
       i.id                                              AS document_id,
       CASE WHEN i.id IS NOT NULL THEN i.number ELSE t.number END AS number,
       t.description                                     AS description,
       ra.commodity                                      AS currency,
       ra.places                                         AS places,
       k.quantity * k.sign                               AS amount,
       k.left_over * k.sign                              AS open,
       k.left_over * k.sign * 1.0 / CASE ra.places
           WHEN 0 THEN 1 WHEN 1 THEN 1e1 WHEN 2 THEN 1e2 WHEN 3 THEN 1e3 WHEN 4 THEN 1e4
           WHEN 5 THEN 1e5 WHEN 6 THEN 1e6 WHEN 7 THEN 1e7 WHEN 8 THEN 1e8 WHEN 9 THEN 1e9
           WHEN 10 THEN 1e10 WHEN 11 THEN 1e11 ELSE 1e12 END AS decimal_open
  FROM counted k
  JOIN txn t ON t.id = k.txn_id
  JOIN report_accounts ra ON ra.id = k.account_id
  LEFT JOIN party p ON p.id = t.party_id
  LEFT JOIN invoice i ON i.txn_id = k.txn_id AND i.state <> 'draft';

-- Every transaction, as schema 12 gave it, with who it is with at its end.
DROP VIEW report_transactions;

CREATE VIEW report_transactions AS
SELECT t.id                                              AS id,
       t.post_date                                       AS date,
       CAST(substr(t.post_date, 1, 4) AS INTEGER)        AS year,
       (CAST(substr(t.post_date, 6, 2) AS INTEGER) + 2) / 3 AS quarter,
       substr(t.post_date, 1, 7)                         AS month,
       t.description                                     AS description,
       t.number                                          AS number,
       t.notes                                           AS notes,
       c.code                                            AS currency,
       t.closing                                         AS closing,
       (SELECT COUNT(*) FROM txn_document d WHERE d.txn_id = t.id) AS documents,
       t.party_id                                        AS contact_id,
       p.name                                            AS contact
  FROM txn t
  JOIN commodity c ON c.id = t.currency_id
  LEFT JOIN party p ON p.id = t.party_id;
