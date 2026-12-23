-- Schema version 3: every account's balance, kept up to date as its splits change.
--
-- Working a balance out from the splits means reading every split the account has ever
-- had: quick for a few hundred, slow for a hundred thousand. These triggers keep each
-- balance in step with the splits, in the same database transaction as every change, so
-- reading one costs the same however long the book's history grows.
--
-- The figures are derived, not part of the book. They are not recorded in the change
-- history (undo replays the splits, and the triggers follow), and `verify` checks every
-- one against the splits.

CREATE TABLE account_balance (
    -- No foreign key: the row goes with its account, by the trigger below, and an account
    -- must be removable when an undo takes back its creation.
    account_id  TEXT    NOT NULL PRIMARY KEY,
    -- The sum of the account's split quantities, in its own commodity. Debits positive.
    quantity    INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

INSERT INTO account_balance (account_id, quantity)
SELECT account_id, SUM(quantity) FROM split GROUP BY account_id;

CREATE TRIGGER split_balance_insert AFTER INSERT ON split
BEGIN
    INSERT INTO account_balance (account_id, quantity) VALUES (NEW.account_id, NEW.quantity)
        ON CONFLICT (account_id) DO UPDATE SET quantity = quantity + excluded.quantity;
END;

CREATE TRIGGER split_balance_delete AFTER DELETE ON split
BEGIN
    UPDATE account_balance SET quantity = quantity - OLD.quantity
     WHERE account_id = OLD.account_id;
END;

CREATE TRIGGER split_balance_update AFTER UPDATE OF account_id, quantity ON split
BEGIN
    UPDATE account_balance SET quantity = quantity - OLD.quantity
     WHERE account_id = OLD.account_id;
    INSERT INTO account_balance (account_id, quantity) VALUES (NEW.account_id, NEW.quantity)
        ON CONFLICT (account_id) DO UPDATE SET quantity = quantity + excluded.quantity;
END;

CREATE TRIGGER account_balance_forget AFTER DELETE ON account
BEGIN
    DELETE FROM account_balance WHERE account_id = OLD.id;
END;
