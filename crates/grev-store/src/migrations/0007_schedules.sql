-- Schema version 7: schedules.
--
-- A schedule is a transaction that repeats: its description and splits, how often it falls,
-- and how far it has got. Entering one of its dates makes an ordinary transaction and moves
-- the schedule on, in the same change set; skipping a date only moves it on.

CREATE TABLE schedule (
    id           TEXT    NOT NULL PRIMARY KEY,
    description  TEXT    NOT NULL DEFAULT '',
    number       TEXT,
    notes        TEXT    NOT NULL DEFAULT '',
    -- The currency its amounts are in. Every account it posts to holds it.
    currency_id  TEXT    NOT NULL REFERENCES commodity (id),
    -- How it repeats: once, or every so many days, weeks, months or years, counted from
    -- its first date.
    starts_on    TEXT    NOT NULL
                 CHECK (starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    frequency    TEXT    NOT NULL
                 CHECK (frequency IN ('once', 'daily', 'weekly', 'monthly', 'yearly')),
    interval     INTEGER NOT NULL DEFAULT 1 CHECK (interval BETWEEN 1 AND 999),
    -- For a monthly schedule, the day of the month it falls on, or NULL for the month's
    -- last day. NULL for any other.
    month_day    INTEGER CHECK (month_day BETWEEN 1 AND 31),
    -- What happens to a date on a Saturday or Sunday: it stays, or moves to the Friday
    -- before or the Monday after.
    weekend      TEXT    NOT NULL DEFAULT 'keep' CHECK (weekend IN ('keep', 'before', 'after')),
    -- It ends after so many dates in all, or with the last on or before a date, or never.
    times        INTEGER CHECK (times > 0),
    ends_on      TEXT,
    -- How many of its dates have been entered or skipped.
    done         INTEGER NOT NULL DEFAULT 0 CHECK (done >= 0),
    -- The date it next falls on, or NULL once it has ended. Kept so that what is due can be
    -- found without working through every schedule's dates.
    next_on      TEXT,
    -- automatic: entered when due, without asking. ask: waits to be entered or skipped.
    entry        TEXT    NOT NULL DEFAULT 'ask' CHECK (entry IN ('automatic', 'ask')),
    -- How many days before its date it falls due.
    days_ahead   INTEGER NOT NULL DEFAULT 0 CHECK (days_ahead BETWEEN 0 AND 366),
    enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    CHECK (frequency = 'monthly' OR month_day IS NULL),
    CHECK (times IS NULL OR ends_on IS NULL)
) STRICT;

CREATE INDEX schedule_next ON schedule (next_on) WHERE next_on IS NOT NULL;

-- The splits each of its dates' transactions is made with.
CREATE TABLE schedule_split (
    id           TEXT    NOT NULL PRIMARY KEY,
    schedule_id  TEXT    NOT NULL REFERENCES schedule (id),
    account_id   TEXT    NOT NULL REFERENCES account (id),
    position     INTEGER NOT NULL,
    -- In the schedule's currency, debits positive.
    amount       INTEGER NOT NULL,
    memo         TEXT    NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX schedule_split_by_schedule ON schedule_split (schedule_id, position);
