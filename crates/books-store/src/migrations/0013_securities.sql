-- Schema version 13: securities and their prices.
--
-- Until now a commodity was a code, a name and how finely it divides. A security also needs to
-- say where it is listed, how else it is known, and how its prices are found. Its code is
-- unique among its kind on one exchange rather than overall, since two exchanges can list the
-- same symbol. SQLite cannot change a table's constraints in place, so the table is made
-- again, and every row is copied across as it was.
--
-- Prices and exchange rates are kept as a history: what one whole unit of a commodity was worth
-- in a currency on a date, as an exact fraction, and where the figure came from. Like
-- everything else in the book, typing, importing and fetching prices are recorded and can be
-- undone.

CREATE TABLE commodity_new (
    id              TEXT    NOT NULL PRIMARY KEY,
    kind            TEXT    NOT NULL CHECK (kind IN ('currency', 'security', 'other')),
    code            TEXT    NOT NULL CHECK (length(code) > 0),
    name            TEXT    NOT NULL,
    scale           INTEGER NOT NULL CHECK (scale BETWEEN 0 AND 12),
    -- Where a security is listed, as GnuCash names it: NYSE, LSE, FUND. Empty for a currency.
    exchange        TEXT    NOT NULL DEFAULT '',
    -- How else it is known: an ISIN, a CUSIP.
    identifier      TEXT    NOT NULL DEFAULT '',
    -- Its symbol at the price service, such as NWT.US. Empty when it is worked out from the code
    -- and the exchange.
    quote_symbol    TEXT    NOT NULL DEFAULT '',
    -- The currency the price service quotes it in, such as GBX for pence, where the service
    -- says.
    quote_currency  TEXT    NOT NULL DEFAULT '',
    -- 1 when its prices are fetched.
    fetch           INTEGER NOT NULL DEFAULT 0 CHECK (fetch IN (0, 1)),
    UNIQUE (kind, exchange, code)
) STRICT;

INSERT INTO commodity_new (id, kind, code, name, scale)
SELECT id, kind, code, name, scale FROM commodity;

DROP TABLE commodity;

-- The ledger's tables and the views of schema 12 name `commodity`, and go on naming it. Renamed
-- the legacy way, the new table simply takes the old one's name: SQLite neither rewrites those
-- references nor checks the views while the name is briefly missing.
PRAGMA legacy_alter_table = ON;
ALTER TABLE commodity_new RENAME TO commodity;
PRAGMA legacy_alter_table = OFF;

CREATE TABLE price (
    id            TEXT    NOT NULL PRIMARY KEY,
    -- What is priced: a security, or a currency for an exchange rate.
    commodity_id  TEXT    NOT NULL REFERENCES commodity (id),
    -- What it is priced in.
    currency_id   TEXT    NOT NULL REFERENCES commodity (id),
    date          TEXT    NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The price is num/den, a fraction in its lowest terms: what one whole unit of the commodity
    -- was worth in whole units of the currency.
    num           INTEGER NOT NULL CHECK (num > 0),
    den           INTEGER NOT NULL CHECK (den > 0),
    -- Where it came from: typed, file, ecb, eodhd, gnucash. Later versions add sources, so the
    -- values are checked by the engine, not here.
    source        TEXT    NOT NULL CHECK (length(source) > 0),
    CHECK (commodity_id <> currency_id),
    -- One price a day from each source. The index this makes also finds the latest price on or
    -- before a date.
    UNIQUE (commodity_id, currency_id, date, source)
) STRICT;

-- Every price, with its commodity and currency by code, for other programs to read. Described
-- in docs/views.md.
CREATE VIEW report_prices AS
SELECT p.id                              AS id,
       p.date                            AS date,
       p.commodity_id                    AS commodity_id,
       c.code                            AS commodity,
       c.kind                            AS commodity_kind,
       c.exchange                        AS exchange,
       p.currency_id                     AS currency_id,
       cur.code                          AS currency,
       p.num                             AS numerator,
       p.den                             AS denominator,
       CAST(p.num AS REAL) / p.den       AS price,
       p.source                          AS source
  FROM price p
  JOIN commodity c ON c.id = p.commodity_id
  JOIN commodity cur ON cur.id = p.currency_id;
