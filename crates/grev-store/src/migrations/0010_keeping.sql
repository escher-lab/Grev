-- Schema version 10: keeping documents.
--
-- How long each kind of document is kept, and the originals removed from the documents
-- folder for good. Both are part of the book, so setting a period is recorded and undone
-- like anything else. Removing an original cannot be undone: its record here is what the
-- history keeps of it instead.

-- How many years documents of one kind are kept. A filed document inside its period cannot
-- be deleted. A kind with no rule has no period.
CREATE TABLE retention_rule (
    id            TEXT    NOT NULL PRIMARY KEY,
    kind          TEXT    NOT NULL UNIQUE
                  CHECK (kind IN ('receipt', 'invoice', 'credit_note', 'statement', 'contract',
                                  'other')),
    years         INTEGER NOT NULL CHECK (years BETWEEN 1 AND 100),
    -- Counted from the date on the document, or from the end of the year it is dated in.
    counted_from  TEXT    NOT NULL CHECK (counted_from IN ('date', 'year_end'))
) STRICT;

-- An original taken out of the documents folder for good, with what the book last called it
-- and when and by whom it went.
CREATE TABLE removed_original (
    id          TEXT    NOT NULL PRIMARY KEY,
    hash        TEXT    NOT NULL CHECK (length(hash) = 64),
    media_type  TEXT    NOT NULL,
    size        INTEGER NOT NULL CHECK (size >= 0),
    file_name   TEXT    NOT NULL,
    removed_at  TEXT    NOT NULL,
    removed_by  TEXT    NOT NULL
) STRICT;

CREATE INDEX removed_original_by_hash ON removed_original (hash);
