-- Schema version 12: saved reports, and views of the ledger for other programs.
--
-- A report can be kept by name: a statement with the dates, columns and filter it was shown
-- with, or an exploration of the transactions. Like a budget, it is part of the book, and
-- saving, changing and deleting one are recorded and can be undone.
--
-- The views are the book's public face for reading: a spreadsheet, a notebook or a query tool
-- can read the ledger through them without knowing how the tables keep it. They are
-- described column by column in docs/views.md. They only read, and a later version adds
-- columns to them but never renames or removes one.

CREATE TABLE report (
    id          TEXT    NOT NULL PRIMARY KEY,
    name        TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    notes       TEXT    NOT NULL DEFAULT '',
    -- What it is: a statement or an exploration. Later versions add kinds, so the values are
    -- checked by the engine, not here.
    kind        TEXT    NOT NULL CHECK (length(kind) > 0),
    -- The edition of its kind's definition that `definition` is written in, so that a later
    -- version can read an older one, and an older version can refuse a newer one.
    format      INTEGER NOT NULL CHECK (format >= 1),
    -- What it shows, as JSON.
    definition  TEXT    NOT NULL CHECK (json_valid(definition))
) STRICT;

-- Every account, with its full path and its place in the tree.
CREATE VIEW report_accounts AS
WITH RECURSIVE tree (id, path, level, top) AS (
    SELECT id, name, 1, name FROM account WHERE parent_id IS NULL
    UNION ALL
    SELECT a.id, tree.path || ':' || a.name, tree.level + 1, tree.top
      FROM account a JOIN tree ON a.parent_id = tree.id
     -- Far deeper than any real chart: parent links that loop stop here.
     WHERE tree.level < 64
)
SELECT a.id                AS id,
       a.parent_id         AS parent_id,
       a.name              AS name,
       tree.path           AS path,
       tree.level          AS level,
       tree.top            AS top,
       a.kind              AS kind,
       CASE WHEN a.kind IN ('asset', 'expense') THEN 1 ELSE -1 END AS sign,
       a.commodity_id      AS commodity_id,
       c.code              AS commodity,
       c.scale             AS places,
       a.code              AS code,
       a.description       AS description,
       a.placeholder       AS placeholder,
       a.hidden            AS hidden
  FROM account a
  JOIN tree ON tree.id = a.id
  JOIN commodity c ON c.id = a.commodity_id;

-- Every transaction, with its date taken apart for grouping.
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
       (SELECT COUNT(*) FROM txn_document d WHERE d.txn_id = t.id) AS documents
  FROM txn t
  JOIN commodity c ON c.id = t.currency_id;

-- Every split: one account's part of a transaction, with what a report groups it by.
CREATE VIEW report_splits AS
SELECT s.id                                              AS id,
       s.txn_id                                          AS transaction_id,
       t.post_date                                       AS date,
       CAST(substr(t.post_date, 1, 4) AS INTEGER)        AS year,
       (CAST(substr(t.post_date, 6, 2) AS INTEGER) + 2) / 3 AS quarter,
       substr(t.post_date, 1, 7)                         AS month,
       t.description                                     AS description,
       t.number                                          AS number,
       s.memo                                            AS memo,
       s.account_id                                      AS account_id,
       a.path                                            AS account,
       a.kind                                            AS kind,
       a.top                                             AS top,
       a.commodity                                       AS commodity,
       a.places                                          AS places,
       s.quantity                                        AS quantity,
       s.quantity * a.sign                               AS amount,
       s.quantity * a.sign / CASE a.places
           WHEN 0 THEN 1.0 WHEN 1 THEN 1e1 WHEN 2 THEN 1e2 WHEN 3 THEN 1e3 WHEN 4 THEN 1e4
           WHEN 5 THEN 1e5 WHEN 6 THEN 1e6 WHEN 7 THEN 1e7 WHEN 8 THEN 1e8 WHEN 9 THEN 1e9
           WHEN 10 THEN 1e10 WHEN 11 THEN 1e11 ELSE 1e12 END AS decimal_amount,
       s.value                                           AS value,
       tc.code                                           AS currency,
       CASE s.reconcile WHEN 'c' THEN 'cleared' WHEN 'y' THEN 'reconciled'
            ELSE 'unreconciled' END                      AS state,
       t.closing                                         AS closing,
       (SELECT COUNT(*) FROM txn_document d WHERE d.txn_id = t.id) AS documents,
       o.id                                              AS other_account_id,
       o.path                                            AS other_account
  FROM split s
  JOIN txn t ON t.id = s.txn_id
  JOIN commodity tc ON tc.id = t.currency_id
  JOIN report_accounts a ON a.id = s.account_id
  -- The other account, where the transaction touches just one other: a transaction between
  -- exactly two accounts.
  LEFT JOIN report_accounts o ON o.id = (
      SELECT CASE WHEN COUNT(DISTINCT x.account_id) = 2
                  THEN CASE WHEN MIN(x.account_id) = s.account_id
                            THEN MAX(x.account_id) ELSE MIN(x.account_id) END
             END
        FROM split x WHERE x.txn_id = s.txn_id);

-- What each account's splits add up to in each month: the kept monthly totals of schema 11.
CREATE VIEW report_months AS
SELECT m.account_id                                      AS account_id,
       a.path                                            AS account,
       a.kind                                            AS kind,
       a.top                                             AS top,
       a.commodity                                       AS commodity,
       a.places                                          AS places,
       m.month                                           AS month,
       m.quantity                                        AS quantity,
       m.closing                                         AS closing,
       m.quantity * a.sign                               AS amount,
       m.quantity * a.sign / CASE a.places
           WHEN 0 THEN 1.0 WHEN 1 THEN 1e1 WHEN 2 THEN 1e2 WHEN 3 THEN 1e3 WHEN 4 THEN 1e4
           WHEN 5 THEN 1e5 WHEN 6 THEN 1e6 WHEN 7 THEN 1e7 WHEN 8 THEN 1e8 WHEN 9 THEN 1e9
           WHEN 10 THEN 1e10 WHEN 11 THEN 1e11 ELSE 1e12 END AS decimal_amount
  FROM account_month m
  JOIN report_accounts a ON a.id = m.account_id
 WHERE m.quantity <> 0 OR m.closing <> 0;
