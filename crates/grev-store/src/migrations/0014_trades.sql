-- Schema version 14: trades, and the lots chosen for a sale.
--
-- A trade is an ordinary transaction: shares bought for money, sold for it, a dividend paid.
-- What kind of event it was is kept beside it, so that lots can be worked out from the book
-- alone: a split of shares and a merger move shares and cost in ways the splits by themselves
-- do not say. Lots and gains are not kept here. They are worked out from the transactions,
-- these marks and the lots a person chose for a sale, whenever they are asked for.
--
-- How each account's cost is worked out (first in first out, last in first out, average cost
-- or chosen lots), whether the account is taxed, and which income accounts gains are posted to
-- are kept with the accounts, and the book's own way and tax rules with the book.

CREATE TABLE trade (
    -- The transaction's own id: a transaction is at most one trade.
    id       TEXT NOT NULL PRIMARY KEY REFERENCES txn (id),
    -- What kind of event it was: buy, sell, dividend, reinvest, return_of_capital, opening,
    -- move, and in later stages split, merger and spin_off. Later versions add kinds, so the
    -- values are checked by the engine, not here.
    kind     TEXT NOT NULL CHECK (length(kind) > 0),
    -- What the trade was entered with, as JSON: the price, the fees, a split's ratio. Enough
    -- to show it as it was typed and to open it again.
    details  TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(details))
) STRICT;

CREATE TABLE lot_choice (
    id            TEXT    NOT NULL PRIMARY KEY,
    -- The sale's transaction, so that the choice is part of its history.
    txn_id        TEXT    NOT NULL REFERENCES txn (id),
    -- The sale's split of shares.
    split_id      TEXT    NOT NULL REFERENCES split (id),
    -- The split that bought the lot it takes from.
    lot_split_id  TEXT    NOT NULL REFERENCES split (id),
    -- How many of the security's smallest units it takes from that lot.
    quantity      INTEGER NOT NULL CHECK (quantity > 0),
    UNIQUE (split_id, lot_split_id)
) STRICT;

-- The choices that name a lot, found from the lot's split when that split goes.
CREATE INDEX lot_choice_by_lot ON lot_choice (lot_split_id);
CREATE INDEX lot_choice_by_txn ON lot_choice (txn_id);

-- How an account's cost is worked out: fifo, lifo, average or chosen. NULL takes the book's.
ALTER TABLE account ADD COLUMN cost_basis TEXT;
-- Whether gains in it are taxed: taxable, deferred (as in an IRA) or exempt (as in a Roth IRA).
ALTER TABLE account ADD COLUMN tax TEXT NOT NULL DEFAULT 'taxable';
-- What the account is for, where the engine needs to know: '' for nothing in particular, or
-- 'gains' for an income account realized gains are posted to.
ALTER TABLE account ADD COLUMN role TEXT NOT NULL DEFAULT '';

-- The book's own way of working out cost, and the tax rules it follows: '' for none, or 'us'.
ALTER TABLE book ADD COLUMN cost_basis TEXT NOT NULL DEFAULT 'fifo';
ALTER TABLE book ADD COLUMN tax_rules TEXT NOT NULL DEFAULT '';
