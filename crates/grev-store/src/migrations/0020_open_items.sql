-- Schema version 20: open items, kept as the book changes.
--
-- An open item is a transaction's part in a receivable or payable account: what its splits put
-- there, for the contact the transaction is with. Working every part out read each split in
-- those accounts, its transaction, and the transaction's other splits to find the account money
-- moved through: on a book of 120,000 transactions, about a sixth of a second before the first
-- answer about what anyone owes. The table below keeps each part, kept up to date by the
-- triggers after it, in the same database transaction as every change, so that reading them all
-- is one pass in the register's order, and reading one contact's is a lookup.
--
-- Like each account's balance (schema 3) and monthly totals (schema 11), the parts are worked
-- out from the book, not part of it: they are not recorded in the change history (undo replays
-- the splits, and the triggers follow), and verify checks every one against the splits. What is
-- allocated against each is not kept here: the allocations are the book's own rows.
--
-- An older trigger and a view are made again beside them. Each found a transaction's splits in
-- an account by walking every split the account has ever had: moving a transaction of a busy
-- account to another month, or reading report_open_items, took far longer than it needed.

CREATE TABLE open_item (
    -- No foreign keys: a part goes with its splits, by the triggers below, and must never stand
    -- in the way of an undo that takes back a transaction or an account.
    txn_id       TEXT    NOT NULL,
    account_id   TEXT    NOT NULL,
    -- The transaction's own, as they stand: its date and when it was entered, which order the
    -- register, then who it is with, its number and its description.
    post_date    TEXT    NOT NULL,
    entered_at   TEXT    NOT NULL,
    party_id     TEXT,
    number       TEXT,
    description  TEXT    NOT NULL,
    -- What the transaction's splits in the account add up to, in the account's own commodity,
    -- debits positive, and how many splits that is: the part goes with the last of them.
    quantity     INTEGER NOT NULL,
    splits       INTEGER NOT NULL,
    -- The account money moved through, if it did: the first of the transaction's splits, in
    -- order, in an asset or liability account that is neither receivable nor payable.
    money_id     TEXT,
    -- In the order the register lists them, so that reading them all needs no sorting.
    PRIMARY KEY (post_date, entered_at, txn_id, account_id)
) STRICT, WITHOUT ROWID;

-- In the order of the key, so that the table is written once, densely; its indexes come after.
INSERT INTO open_item (txn_id, account_id, post_date, entered_at, party_id, number, description,
                       quantity, splits, money_id)
SELECT s.txn_id, s.account_id, t.post_date, t.entered_at, t.party_id, t.number, t.description,
       SUM(s.quantity), COUNT(*),
       (SELECT m.account_id
          FROM split m
         CROSS JOIN account ma ON ma.id = m.account_id
         WHERE m.txn_id = s.txn_id
           AND ma.kind IN ('asset', 'liability')
           AND ma.role NOT IN ('receivable', 'payable')
         ORDER BY m.position
         LIMIT 1)
  FROM account a
 CROSS JOIN split s ON s.account_id = a.id
  JOIN txn t ON t.id = s.txn_id
 WHERE a.role IN ('receivable', 'payable')
 GROUP BY s.txn_id, s.account_id
 ORDER BY t.post_date, t.entered_at, s.txn_id, s.account_id;

CREATE UNIQUE INDEX open_item_by_txn ON open_item (txn_id, account_id);
CREATE INDEX open_item_by_party ON open_item (party_id) WHERE party_id IS NOT NULL;

-- A split in a receivable or payable account adds to its transaction's part there, which it
-- starts if it is the first; going, it takes its amount away, and the part with the last. Each
-- trigger reads the transaction and the account as they stand, so the parts come out right
-- whatever order an undo replays rows in. Any split may change the account money moved through,
-- so each trigger ends by finding it again for the transaction's parts, of which most
-- transactions have none.
--
-- An INSERT ... SELECT followed by ON CONFLICT needs a WHERE clause, so that SQLite does not read
-- ON as the start of a join. The CROSS JOINs keep SQLite to the transaction's own splits: left to
-- choose, it may walk every split of each asset and liability account instead.

CREATE TRIGGER split_open_item_insert AFTER INSERT ON split
BEGIN
    INSERT INTO open_item (txn_id, account_id, post_date, entered_at, party_id, number,
                           description, quantity, splits)
    SELECT NEW.txn_id, NEW.account_id, t.post_date, t.entered_at, t.party_id, t.number,
           t.description, NEW.quantity, 1
      FROM account a, txn t
     WHERE a.id = NEW.account_id AND a.role IN ('receivable', 'payable') AND t.id = NEW.txn_id
        ON CONFLICT (txn_id, account_id) DO UPDATE
       SET quantity = quantity + excluded.quantity, splits = splits + 1;
    UPDATE open_item
       SET money_id = (SELECT m.account_id
                         FROM split m
                        CROSS JOIN account ma ON ma.id = m.account_id
                        WHERE m.txn_id = NEW.txn_id
                          AND ma.kind IN ('asset', 'liability')
                          AND ma.role NOT IN ('receivable', 'payable')
                        ORDER BY m.position
                        LIMIT 1)
     WHERE txn_id = NEW.txn_id;
END;

CREATE TRIGGER split_open_item_delete AFTER DELETE ON split
BEGIN
    UPDATE open_item SET quantity = quantity - OLD.quantity, splits = splits - 1
     WHERE txn_id = OLD.txn_id AND account_id = OLD.account_id;
    DELETE FROM open_item
     WHERE txn_id = OLD.txn_id AND account_id = OLD.account_id AND splits = 0;
    UPDATE open_item
       SET money_id = (SELECT m.account_id
                         FROM split m
                        CROSS JOIN account ma ON ma.id = m.account_id
                        WHERE m.txn_id = OLD.txn_id
                          AND ma.kind IN ('asset', 'liability')
                          AND ma.role NOT IN ('receivable', 'payable')
                        ORDER BY m.position
                        LIMIT 1)
     WHERE txn_id = OLD.txn_id;
END;

-- A split never moves to another transaction (schema 1's triggers refuse it), but its account,
-- its amount and its place among the transaction's splits can change: it leaves its part and
-- joins the one it now belongs to, which may be the same one.
CREATE TRIGGER split_open_item_update AFTER UPDATE OF account_id, quantity, position ON split
WHEN OLD.account_id IS NOT NEW.account_id OR OLD.quantity IS NOT NEW.quantity
  OR OLD.position IS NOT NEW.position
BEGIN
    UPDATE open_item SET quantity = quantity - OLD.quantity, splits = splits - 1
     WHERE txn_id = OLD.txn_id AND account_id = OLD.account_id;
    INSERT INTO open_item (txn_id, account_id, post_date, entered_at, party_id, number,
                           description, quantity, splits)
    SELECT NEW.txn_id, NEW.account_id, t.post_date, t.entered_at, t.party_id, t.number,
           t.description, NEW.quantity, 1
      FROM account a, txn t
     WHERE a.id = NEW.account_id AND a.role IN ('receivable', 'payable') AND t.id = NEW.txn_id
        ON CONFLICT (txn_id, account_id) DO UPDATE
       SET quantity = quantity + excluded.quantity, splits = splits + 1;
    DELETE FROM open_item
     WHERE txn_id = OLD.txn_id AND account_id = OLD.account_id AND splits = 0;
    UPDATE open_item
       SET money_id = (SELECT m.account_id
                         FROM split m
                        CROSS JOIN account ma ON ma.id = m.account_id
                        WHERE m.txn_id = NEW.txn_id
                          AND ma.kind IN ('asset', 'liability')
                          AND ma.role NOT IN ('receivable', 'payable')
                        ORDER BY m.position
                        LIMIT 1)
     WHERE txn_id = NEW.txn_id;
END;

-- A transaction's parts carry its date, its contact, its number and its description with them.
CREATE TRIGGER txn_open_item_update
AFTER UPDATE OF post_date, entered_at, party_id, number, description ON txn
WHEN OLD.post_date IS NOT NEW.post_date OR OLD.entered_at IS NOT NEW.entered_at
  OR OLD.party_id IS NOT NEW.party_id OR OLD.number IS NOT NEW.number
  OR OLD.description IS NOT NEW.description
BEGIN
    UPDATE open_item
       SET post_date = NEW.post_date, entered_at = NEW.entered_at, party_id = NEW.party_id,
           number = NEW.number, description = NEW.description
     WHERE txn_id = NEW.id;
END;

-- An account made receivable or payable gains a part for each transaction with splits in it,
-- and one no longer either loses them. Then, as when an account becomes an asset or a liability
-- or stops being one, it may now be, or no longer be, where money moved for the transactions
-- with splits in it.
CREATE TRIGGER account_open_item_update AFTER UPDATE OF kind, role ON account
WHEN (OLD.role IN ('receivable', 'payable')) IS NOT (NEW.role IN ('receivable', 'payable'))
  OR (OLD.kind IN ('asset', 'liability')) IS NOT (NEW.kind IN ('asset', 'liability'))
BEGIN
    DELETE FROM open_item
     WHERE account_id = OLD.id
       AND OLD.role IN ('receivable', 'payable') AND NEW.role NOT IN ('receivable', 'payable');
    INSERT INTO open_item (txn_id, account_id, post_date, entered_at, party_id, number,
                           description, quantity, splits)
    SELECT s.txn_id, s.account_id, t.post_date, t.entered_at, t.party_id, t.number,
           t.description, SUM(s.quantity), COUNT(*)
      FROM split s
      JOIN txn t ON t.id = s.txn_id
     WHERE s.account_id = NEW.id
       AND OLD.role NOT IN ('receivable', 'payable') AND NEW.role IN ('receivable', 'payable')
     GROUP BY s.txn_id;
    UPDATE open_item
       SET money_id = (SELECT m.account_id
                         FROM split m
                        CROSS JOIN account ma ON ma.id = m.account_id
                        WHERE m.txn_id = open_item.txn_id
                          AND ma.kind IN ('asset', 'liability')
                          AND ma.role NOT IN ('receivable', 'payable')
                        ORDER BY m.position
                        LIMIT 1)
     WHERE txn_id IN (SELECT s.txn_id FROM split s WHERE s.account_id = NEW.id);
END;

-- Schema 11's trigger, made again: a transaction moved to another month, or marked or unmarked
-- as a closing entry, takes its splits' amounts with it. The `+` keeps SQLite to the
-- transaction's own splits, rather than every split of each account the transaction touches.
DROP TRIGGER txn_month_move;

CREATE TRIGGER txn_month_move AFTER UPDATE OF post_date, closing ON txn
WHEN substr(OLD.post_date, 1, 7) <> substr(NEW.post_date, 1, 7) OR OLD.closing <> NEW.closing
BEGIN
    UPDATE account_month
       SET quantity = quantity - (SELECT SUM(s.quantity) FROM split s
                                   WHERE s.txn_id = OLD.id
                                     AND +s.account_id = account_month.account_id),
           closing = closing - CASE WHEN OLD.closing = 1
                                    THEN (SELECT SUM(s.quantity) FROM split s
                                           WHERE s.txn_id = OLD.id
                                             AND +s.account_id = account_month.account_id)
                                    ELSE 0 END
     WHERE month = substr(OLD.post_date, 1, 7)
       AND account_id IN (SELECT s.account_id FROM split s WHERE s.txn_id = OLD.id);
    INSERT INTO account_month (account_id, month, quantity, closing)
    SELECT s.account_id, substr(NEW.post_date, 1, 7), SUM(s.quantity),
           CASE WHEN NEW.closing = 1 THEN SUM(s.quantity) ELSE 0 END
      FROM split s
     WHERE s.txn_id = NEW.id
     GROUP BY s.account_id
        ON CONFLICT (account_id, month) DO UPDATE
       SET quantity = quantity + excluded.quantity, closing = closing + excluded.closing;
END;

-- Schema 19's view, made again from the kept parts: the same columns, meaning the same.
DROP VIEW report_open_items;

CREATE VIEW report_open_items AS
WITH counted AS (
    SELECT o.*,
           CASE a.role WHEN 'receivable' THEN 1 ELSE -1 END AS sign,
           o.quantity
             - COALESCE((SELECT SUM(x.amount) FROM allocation x
                          WHERE x.debit_txn_id = o.txn_id AND x.account_id = o.account_id), 0)
             + COALESCE((SELECT SUM(x.amount) FROM allocation x
                          WHERE x.credit_txn_id = o.txn_id AND x.account_id = o.account_id), 0)
             AS left_over
      FROM open_item o
      JOIN account a ON a.id = o.account_id
)
SELECT k.txn_id                                          AS transaction_id,
       k.account_id                                      AS account_id,
       ra.path                                           AS account,
       CASE k.sign WHEN 1 THEN 'sales' ELSE 'purchases' END AS side,
       k.party_id                                        AS contact_id,
       p.name                                            AS contact,
       k.post_date                                       AS date,
       CASE WHEN i.kind IN ('invoice', 'bill', 'voucher') THEN COALESCE(i.due_date, k.post_date)
       END                                               AS due_date,
       CASE WHEN i.kind IS NOT NULL THEN i.kind
            WHEN k.money_id IS NOT NULL AND k.quantity * k.sign < 0 THEN 'payment'
            WHEN k.money_id IS NOT NULL THEN 'refund'
            ELSE 'other' END                             AS kind,
       i.id                                              AS document_id,
       CASE WHEN i.id IS NOT NULL THEN i.number ELSE k.number END AS number,
       k.description                                     AS description,
       ra.commodity                                      AS currency,
       ra.places                                         AS places,
       k.quantity * k.sign                               AS amount,
       k.left_over * k.sign                              AS open,
       k.left_over * k.sign * 1.0 / CASE ra.places
           WHEN 0 THEN 1 WHEN 1 THEN 1e1 WHEN 2 THEN 1e2 WHEN 3 THEN 1e3 WHEN 4 THEN 1e4
           WHEN 5 THEN 1e5 WHEN 6 THEN 1e6 WHEN 7 THEN 1e7 WHEN 8 THEN 1e8 WHEN 9 THEN 1e9
           WHEN 10 THEN 1e10 WHEN 11 THEN 1e11 ELSE 1e12 END AS decimal_open
  FROM counted k
  JOIN report_accounts ra ON ra.id = k.account_id
  LEFT JOIN party p ON p.id = k.party_id
  LEFT JOIN invoice i ON i.txn_id = k.txn_id AND i.state <> 'draft';
