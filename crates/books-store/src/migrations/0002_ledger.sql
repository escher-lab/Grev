-- Schema version 2: what a ledger needs day to day, and what a GnuCash book brings with it.

-- Words that belong with an account or a transaction, kept as GnuCash keeps them.
ALTER TABLE account ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE account ADD COLUMN notes TEXT NOT NULL DEFAULT '';
ALTER TABLE txn ADD COLUMN notes TEXT NOT NULL DEFAULT '';
-- A short label for a split, such as Buy, Sell or Interest.
ALTER TABLE split ADD COLUMN action TEXT NOT NULL DEFAULT '';

-- The register lists an account's transactions in this order.
DROP INDEX txn_post_date;
CREATE INDEX txn_order ON txn (post_date, entered_at, id);

-- Autocomplete finds earlier transactions by the start of their description, and for
-- each description goes straight to the latest, however many share it.
CREATE INDEX txn_description ON txn (description COLLATE NOCASE, post_date, entered_at, id);

-- What each recorded change was about: 'txn:<id>' for a transaction and its splits,
-- 'account:<id>' for an account, and so on. It turns the history of one transaction
-- into a single indexed lookup. Changes recorded before this version are filled in here;
-- the change triggers fill it in from now on.
ALTER TABLE change ADD COLUMN subject TEXT;
UPDATE change SET subject = CASE tbl
    WHEN 'txn' THEN 'txn:' || row_id
    WHEN 'split' THEN 'txn:' || json_extract(COALESCE(after, before), '$.txn_id')
    WHEN 'account' THEN 'account:' || row_id
    WHEN 'commodity' THEN 'commodity:' || row_id
    WHEN 'book' THEN 'book'
END;
CREATE INDEX change_by_subject ON change (subject, seq);
CREATE INDEX change_by_set_subject ON change (change_set_id, subject);
