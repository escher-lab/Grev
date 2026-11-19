-- Schema version 8: budgets.
--
-- A budget plans, for each of a run of periods, how much each of some accounts is meant to
-- take in or pay out, to set against what each actually does. What actually happened is
-- never stored here: it is added up from the ledger when asked for.

CREATE TABLE budget (
    id          TEXT    NOT NULL PRIMARY KEY,
    name        TEXT    NOT NULL,
    notes       TEXT    NOT NULL DEFAULT '',
    -- How long each period is.
    period      TEXT    NOT NULL CHECK (period IN ('month', 'quarter', 'year')),
    -- The first day of its first period: always the first of a month.
    starts_on   TEXT    NOT NULL
                CHECK (starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-01'),
    -- How many periods it plans for.
    periods     INTEGER NOT NULL CHECK (periods BETWEEN 1 AND 240)
) STRICT;

-- An account a budget plans for. An account appears in a budget at most once.
CREATE TABLE budget_line (
    id          TEXT    NOT NULL PRIMARY KEY,
    budget_id   TEXT    NOT NULL REFERENCES budget (id),
    account_id  TEXT    NOT NULL REFERENCES account (id)
) STRICT;

CREATE UNIQUE INDEX budget_line_account ON budget_line (budget_id, account_id);

-- What a line plans for one period, counting periods from 0, in the account's own commodity
-- and signed as the ledger signs it: spending planned for an expense is positive, income
-- planned for an income account negative. A period with nothing planned has no row. The
-- budget is named again, so that every row of a budget shares its history.
CREATE TABLE budget_amount (
    id          TEXT    NOT NULL PRIMARY KEY,
    budget_id   TEXT    NOT NULL REFERENCES budget (id),
    line_id     TEXT    NOT NULL REFERENCES budget_line (id),
    period      INTEGER NOT NULL CHECK (period BETWEEN 0 AND 239),
    amount      INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX budget_amount_period ON budget_amount (line_id, period);
CREATE INDEX budget_amount_by_budget ON budget_amount (budget_id);
