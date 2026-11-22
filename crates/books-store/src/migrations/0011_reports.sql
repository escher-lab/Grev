-- Schema version 11: reports.
--
-- A report over a year adds up a year of splits; over a book's whole life, every split it
-- has. Kept monthly totals let it read a few rows per account instead: what each account's
-- splits add up to in each month, kept up to date by the triggers below, in the same database
-- transaction as every change. Like each account's balance (schema 3), the totals are worked
-- out from the book, not part of it: they are not recorded in the change history (undo
-- replays the splits, and the triggers follow), and verify checks every one against the
-- splits.
--
-- Two small additions come with them. A transaction can be marked as a closing entry: a
-- year-end transaction that moves income and expense balances into equity, as GnuCash's
-- "close book" writes. Statements of income leave those out. And the book says when its
-- financial year starts, so that "this year" in a report means the right twelve months.

-- 1 for a closing entry. Set when a GnuCash book's closing transactions come across.
ALTER TABLE txn ADD COLUMN closing INTEGER NOT NULL DEFAULT 0 CHECK (closing IN (0, 1));

-- The month and day the financial year starts on, as MM-DD.
ALTER TABLE book ADD COLUMN year_start TEXT NOT NULL DEFAULT '01-01'
    CHECK (year_start GLOB '[0-1][0-9]-[0-3][0-9]');

CREATE TABLE account_month (
    -- No foreign key: the rows go with their account, by the trigger below, and an account
    -- must be removable when an undo takes back its creation.
    account_id  TEXT    NOT NULL,
    -- YYYY-MM.
    month       TEXT    NOT NULL,
    -- The sum of the account's split quantities in transactions dated in the month, in the
    -- account's own commodity, debits positive.
    quantity    INTEGER NOT NULL DEFAULT 0,
    -- The part of that from closing entries.
    closing     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, month)
) STRICT, WITHOUT ROWID;

INSERT INTO account_month (account_id, month, quantity, closing)
SELECT s.account_id, substr(t.post_date, 1, 7), SUM(s.quantity), 0
  FROM split s JOIN txn t ON t.id = s.txn_id
 GROUP BY s.account_id, substr(t.post_date, 1, 7);

-- A split counts in its transaction's month. A split cannot outlive its transaction (the
-- foreign key sees to it), and each trigger reads the transaction's date and mark as they
-- stand, so the totals come out right whatever order an undo replays rows in.
--
-- An INSERT ... SELECT followed by ON CONFLICT needs a WHERE clause, so that SQLite does not
-- read ON as the start of a join.

CREATE TRIGGER split_month_insert AFTER INSERT ON split
BEGIN
    INSERT INTO account_month (account_id, month, quantity, closing)
    SELECT NEW.account_id, substr(t.post_date, 1, 7), NEW.quantity,
           CASE WHEN t.closing = 1 THEN NEW.quantity ELSE 0 END
      FROM txn t
     WHERE t.id = NEW.txn_id
        ON CONFLICT (account_id, month) DO UPDATE
       SET quantity = quantity + excluded.quantity, closing = closing + excluded.closing;
END;

CREATE TRIGGER split_month_delete AFTER DELETE ON split
BEGIN
    UPDATE account_month
       SET quantity = quantity - OLD.quantity,
           closing = closing - (SELECT CASE WHEN t.closing = 1 THEN OLD.quantity ELSE 0 END
                                  FROM txn t WHERE t.id = OLD.txn_id)
     WHERE account_id = OLD.account_id
       AND month = (SELECT substr(t.post_date, 1, 7) FROM txn t WHERE t.id = OLD.txn_id);
END;

-- A split never moves to another transaction (schema 1's triggers refuse it), so only its
-- account and quantity can change.
CREATE TRIGGER split_month_update AFTER UPDATE OF account_id, quantity ON split
BEGIN
    UPDATE account_month
       SET quantity = quantity - OLD.quantity,
           closing = closing - (SELECT CASE WHEN t.closing = 1 THEN OLD.quantity ELSE 0 END
                                  FROM txn t WHERE t.id = OLD.txn_id)
     WHERE account_id = OLD.account_id
       AND month = (SELECT substr(t.post_date, 1, 7) FROM txn t WHERE t.id = OLD.txn_id);
    INSERT INTO account_month (account_id, month, quantity, closing)
    SELECT NEW.account_id, substr(t.post_date, 1, 7), NEW.quantity,
           CASE WHEN t.closing = 1 THEN NEW.quantity ELSE 0 END
      FROM txn t
     WHERE t.id = NEW.txn_id
        ON CONFLICT (account_id, month) DO UPDATE
       SET quantity = quantity + excluded.quantity, closing = closing + excluded.closing;
END;

-- A transaction moved to another month, or marked or unmarked as a closing entry, takes its
-- splits' amounts with it.
CREATE TRIGGER txn_month_move AFTER UPDATE OF post_date, closing ON txn
WHEN substr(OLD.post_date, 1, 7) <> substr(NEW.post_date, 1, 7) OR OLD.closing <> NEW.closing
BEGIN
    UPDATE account_month
       SET quantity = quantity - (SELECT SUM(s.quantity) FROM split s
                                   WHERE s.txn_id = OLD.id AND s.account_id = account_month.account_id),
           closing = closing - CASE WHEN OLD.closing = 1
                                    THEN (SELECT SUM(s.quantity) FROM split s
                                           WHERE s.txn_id = OLD.id
                                             AND s.account_id = account_month.account_id)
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

CREATE TRIGGER account_month_forget AFTER DELETE ON account
BEGIN
    DELETE FROM account_month WHERE account_id = OLD.id;
END;
