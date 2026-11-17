-- Schema version 4: a leaner change history.
--
-- Each recorded change now names its change set by the set's position, a small whole
-- number, rather than by the set's 36-character id, and the history keeps two indexes
-- where it had four. `change_by_row` was read by nothing, and the lookups that
-- `change_by_set_subject` served are served by the index on the change set.
--
-- On a made-up book of 100,000 transactions, the history goes from 194 MB to 123 MB, and
-- the whole book from 291 MB to 220 MB.
--
-- Nothing recorded is altered: every change keeps its position, its row images and its
-- subject, so every change set sealed before this version still checks.
--
-- The migration runs with foreign keys off, as SQLite requires for rebuilding a table, and
-- with the change triggers taken off; they are made again afterwards.

-- The old indexes go first, so that the new table can reuse the space they held rather
-- than grow the file.
DROP INDEX IF EXISTS change_by_row;
DROP INDEX IF EXISTS change_by_set_subject;
DROP INDEX IF EXISTS change_by_set;
DROP INDEX IF EXISTS change_by_subject;

ALTER TABLE change RENAME TO change_v3;

CREATE TABLE change (
    seq             INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_seq  INTEGER NOT NULL REFERENCES change_set (seq),
    tbl             TEXT    NOT NULL,
    row_id          TEXT    NOT NULL,
    op              TEXT    NOT NULL CHECK (op IN ('insert', 'update', 'delete')),
    before          TEXT,
    after           TEXT,
    -- What the change is about: 'txn:<id>' for a transaction and its splits, and so on.
    subject         TEXT,
    CHECK ((op = 'insert') = (before IS NULL)),
    CHECK ((op = 'delete') = (after IS NULL))
) STRICT;

-- A change whose change set is missing, which only damage to the file can cause, is kept
-- with a reference that leads nowhere, so that verify still reports it.
INSERT INTO change (seq, change_set_seq, tbl, row_id, op, before, after, subject)
SELECT c.seq, COALESCE(s.seq, 0), c.tbl, c.row_id, c.op, c.before, c.after, c.subject
  FROM change_v3 c
  LEFT JOIN change_set s ON s.id = c.change_set_id
 ORDER BY c.seq;

-- Positions are never used twice, even those of changes since lost: the count carries on
-- from the old table's.
DELETE FROM sqlite_sequence WHERE name = 'change';
INSERT INTO sqlite_sequence (name, seq)
SELECT 'change', seq FROM sqlite_sequence WHERE name = 'change_v3';

DROP TABLE change_v3;

-- Every entry of an index on this table carries the change's own position, so each of
-- these lists a change set's, or a subject's, changes in the order they were made.
CREATE INDEX change_by_set ON change (change_set_seq);
CREATE INDEX change_by_subject ON change (subject);

-- The change set open in the current database transaction, by its position too. A set
-- left open by damage stays open, so that verify still reports it.
ALTER TABLE change_context ADD COLUMN change_set_seq INTEGER;
UPDATE change_context
   SET change_set_seq = CASE
        WHEN change_set_id IS NULL THEN NULL
        ELSE COALESCE((SELECT s.seq FROM change_set s WHERE s.id = change_context.change_set_id), 0)
   END;
ALTER TABLE change_context DROP COLUMN change_set_id;
