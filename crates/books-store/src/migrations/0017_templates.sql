-- Schema version 17: a book's own templates.
--
-- Books sets invoices and credit notes on paper with a Typst template it comes with. A book can
-- keep one of its own instead, for each kind of printed document, brought in from a file. Like
-- a saved report, it is part of the book: setting one, and going back to the one Books comes
-- with, are recorded and can be undone.

CREATE TABLE template (
    id         TEXT    NOT NULL PRIMARY KEY,
    -- What it sets: invoice, for every document the business issues. Later stages add
    -- statements and reminders; the engine checks the kind, so they need no new table.
    kind       TEXT    NOT NULL UNIQUE CHECK (length(kind) > 0),
    -- The name the file had when it was brought in.
    file_name  TEXT    NOT NULL,
    -- The template itself, Typst's own text.
    content    TEXT    NOT NULL,
    added_at   TEXT    NOT NULL
) STRICT;
