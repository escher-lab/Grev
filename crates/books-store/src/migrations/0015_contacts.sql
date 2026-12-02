-- Schema version 15: the business's own details, its contacts, terms of payment, tax codes and
-- the series documents are numbered from.
--
-- A contact is anyone the business deals with: a customer, a supplier, an employee, or more
-- than one of them at once. Each role keeps a number of its own.
--
-- Tax is kept in two parts. A rate is what one authority charges, such as Washington's state
-- rate, a city's, or Germany's standard VAT rate, with the values it has had from one date to
-- the next and the accounts its tax is kept in. A tax code is what a document's line is taxed
-- under: the rates it adds up (Seattle is Washington's rate and the city's), and how the tax
-- behaves. A rate that changes is changed once, for every code that adds it up.
--
-- Numbers are given from series. An invoice's number is one more than the highest the series
-- has given that year, so no counter is kept and undoing an issue gives its number back.

-- The business's own details: one row, made when the business is first set up.
CREATE TABLE business (
    id                            INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    name                          TEXT    NOT NULL DEFAULT '',
    -- The street lines, one to a line.
    address                       TEXT    NOT NULL DEFAULT '',
    postcode                      TEXT    NOT NULL DEFAULT '',
    city                          TEXT    NOT NULL DEFAULT '',
    region                        TEXT    NOT NULL DEFAULT '',
    -- An ISO 3166 country code, such as US or DE.
    country                       TEXT    NOT NULL DEFAULT '',
    -- The person to ask, as e-invoices name one.
    contact                       TEXT    NOT NULL DEFAULT '',
    email                         TEXT    NOT NULL DEFAULT '',
    phone                         TEXT    NOT NULL DEFAULT '',
    website                       TEXT    NOT NULL DEFAULT '',
    vat_id                        TEXT    NOT NULL DEFAULT '',
    tax_number                    TEXT    NOT NULL DEFAULT '',
    -- A company registration, such as a commercial register's entry.
    registration                  TEXT    NOT NULL DEFAULT '',
    sales_tax_permit              TEXT    NOT NULL DEFAULT '',
    -- 1 where the business charges no VAT under Germany's small-business exemption.
    small_business                INTEGER NOT NULL DEFAULT 0 CHECK (small_business IN (0, 1)),
    iban                          TEXT    NOT NULL DEFAULT '',
    bic                           TEXT    NOT NULL DEFAULT '',
    -- How to pay, in words, for whoever does not pay by IBAN.
    payment_words                 TEXT    NOT NULL DEFAULT '',
    -- A picture kept with the book's documents, set at the head of each invoice.
    logo_document_id              TEXT    REFERENCES document (id),
    -- The language invoices are written in unless a contact says otherwise: en or de.
    language                      TEXT    NOT NULL DEFAULT 'en' CHECK (length(language) > 0),
    -- The terms a contact has unless it says otherwise.
    terms_id                      TEXT    REFERENCES terms (id),
    -- Where costs charged on to customers are earned, discounts given and taken, small
    -- differences written off and rounding kept, as later stages need them.
    charge_account_id             TEXT    REFERENCES account (id),
    discount_allowed_account_id   TEXT    REFERENCES account (id),
    discount_received_account_id  TEXT    REFERENCES account (id),
    write_off_account_id          TEXT    REFERENCES account (id),
    rounding_account_id           TEXT    REFERENCES account (id)
) STRICT;

-- When payment is due: so many days after a document's date, or a day of the month after.
CREATE TABLE terms (
    id                TEXT    NOT NULL PRIMARY KEY,
    name              TEXT    NOT NULL CHECK (length(name) > 0),
    -- days: due so many days after the date. next_month: due on a day of the next month, or
    -- of the month after that for a date after the cutoff.
    kind              TEXT    NOT NULL CHECK (kind IN ('days', 'next_month')),
    -- How many days, or which day of the month.
    due               INTEGER NOT NULL CHECK (due BETWEEN 0 AND 3660),
    -- For next_month: the last day of a month whose documents are due the next month. Nought
    -- or less counts back from the month's end.
    cutoff            INTEGER NOT NULL DEFAULT 0 CHECK (cutoff BETWEEN -31 AND 31),
    -- An early-payment discount: within so many days (or by that day of the next month), this
    -- fraction off. No discount is 0 over 1.
    discount_days     INTEGER NOT NULL DEFAULT 0 CHECK (discount_days BETWEEN 0 AND 3660),
    discount_num      INTEGER NOT NULL DEFAULT 0 CHECK (discount_num >= 0),
    discount_den      INTEGER NOT NULL DEFAULT 1 CHECK (discount_den > 0),
    active            INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

-- One rate an authority charges, as a fraction of one, with its values from date to date.
CREATE TABLE tax_rate (
    id                    TEXT    NOT NULL PRIMARY KEY,
    -- A short code, such as WA, WA-SEA or DE-S.
    code                  TEXT    NOT NULL CHECK (length(code) > 0),
    name                  TEXT    NOT NULL DEFAULT '',
    -- The pack it was installed from, such as us or de; empty for one typed.
    pack                  TEXT    NOT NULL DEFAULT '',
    -- Where tax charged on sales at this rate is kept (a liability), and tax paid on purchases
    -- that is reclaimed (an asset). Either may wait to be chosen until a document needs it.
    sales_account_id      TEXT    REFERENCES account (id),
    purchases_account_id  TEXT    REFERENCES account (id),
    active                INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX tax_rate_code ON tax_rate (code COLLATE NOCASE);

-- What a rate is from one date until the next value's date.
CREATE TABLE tax_rate_value (
    id           TEXT    NOT NULL PRIMARY KEY,
    tax_rate_id  TEXT    NOT NULL REFERENCES tax_rate (id),
    from_date    TEXT    NOT NULL
                 CHECK (from_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- num/den in its lowest terms: 6.5% is 13/200.
    num          INTEGER NOT NULL CHECK (num >= 0),
    den          INTEGER NOT NULL CHECK (den > 0),
    -- Where the value came from: a pack's source, a file's name, or typed.
    source       TEXT    NOT NULL DEFAULT '',
    UNIQUE (tax_rate_id, from_date)
) STRICT;

-- What a document's line is taxed under.
CREATE TABLE tax_code (
    id                TEXT    NOT NULL PRIMARY KEY,
    code              TEXT    NOT NULL CHECK (length(code) > 0),
    name              TEXT    NOT NULL DEFAULT '',
    pack              TEXT    NOT NULL DEFAULT '',
    -- Whether it is offered on sales, on purchases, or both.
    sales             INTEGER NOT NULL DEFAULT 1 CHECK (sales IN (0, 1)),
    purchases         INTEGER NOT NULL DEFAULT 1 CHECK (purchases IN (0, 1)),
    -- 1 where tax paid on purchases is reclaimed, as VAT is; 0 where it is part of what they
    -- cost, as US sales tax is.
    recoverable       INTEGER NOT NULL DEFAULT 0 CHECK (recoverable IN (0, 1)),
    -- 1 where the buyer works the tax out and owes it, as under reverse charge and use tax.
    self_assessed     INTEGER NOT NULL DEFAULT 0 CHECK (self_assessed IN (0, 1)),
    -- Its category in an e-invoice: S, Z, E, AE, K, G or O; empty where it is not VAT.
    category          TEXT    NOT NULL DEFAULT '',
    -- Why no tax is charged, where none is: a VATEX code, and in words.
    exemption_code    TEXT    NOT NULL DEFAULT '',
    exemption_reason  TEXT    NOT NULL DEFAULT '',
    -- 1 where a discount taken for paying early lowers the tax, as it does under VAT.
    discount_lowers   INTEGER NOT NULL DEFAULT 0 CHECK (discount_lowers IN (0, 1)),
    -- What an invoice taxed under it must say, by language: {"en": "...", "de": "..."}.
    notes             TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(notes)),
    active            INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX tax_code_code ON tax_code (code COLLATE NOCASE);

-- The rates a tax code adds up, in order. A code with none charges nothing.
CREATE TABLE tax_code_part (
    id           TEXT    NOT NULL PRIMARY KEY,
    tax_code_id  TEXT    NOT NULL REFERENCES tax_code (id),
    tax_rate_id  TEXT    NOT NULL REFERENCES tax_rate (id),
    position     INTEGER NOT NULL,
    UNIQUE (tax_code_id, tax_rate_id)
) STRICT;

CREATE INDEX tax_code_part_by_rate ON tax_code_part (tax_rate_id);

-- A series numbers are given from.
CREATE TABLE series (
    id       TEXT    NOT NULL PRIMARY KEY,
    -- What it numbers: invoice, credit_note, quote, voucher, bill, customer, supplier, employee
    -- or job. Later versions add kinds, so the values are checked by the engine.
    kind     TEXT    NOT NULL CHECK (length(kind) > 0),
    name     TEXT    NOT NULL CHECK (length(name) > 0),
    -- How a number is written, such as INV-{year}-{number:4}.
    pattern  TEXT    NOT NULL CHECK (length(pattern) > 0),
    -- 1 where numbering starts again each year.
    yearly   INTEGER NOT NULL DEFAULT 0 CHECK (yearly IN (0, 1)),
    -- The number to start from, so that numbering can carry on from another program.
    first    INTEGER NOT NULL DEFAULT 1 CHECK (first >= 1),
    -- The series of its kind new numbers come from. A closed one keeps what it gave.
    active   INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX series_active ON series (kind) WHERE active = 1;

-- Anyone the business deals with.
CREATE TABLE party (
    id                  TEXT    NOT NULL PRIMARY KEY,
    name                TEXT    NOT NULL CHECK (length(name) > 0),
    customer            INTEGER NOT NULL DEFAULT 0 CHECK (customer IN (0, 1)),
    supplier            INTEGER NOT NULL DEFAULT 0 CHECK (supplier IN (0, 1)),
    employee            INTEGER NOT NULL DEFAULT 0 CHECK (employee IN (0, 1)),
    customer_number     TEXT,
    supplier_number     TEXT,
    employee_number     TEXT,
    contact             TEXT    NOT NULL DEFAULT '',
    email               TEXT    NOT NULL DEFAULT '',
    phone               TEXT    NOT NULL DEFAULT '',
    address             TEXT    NOT NULL DEFAULT '',
    postcode            TEXT    NOT NULL DEFAULT '',
    city                TEXT    NOT NULL DEFAULT '',
    region              TEXT    NOT NULL DEFAULT '',
    country             TEXT    NOT NULL DEFAULT '',
    -- Where goods go, where that differs.
    delivery_address    TEXT    NOT NULL DEFAULT '',
    delivery_postcode   TEXT    NOT NULL DEFAULT '',
    delivery_city       TEXT    NOT NULL DEFAULT '',
    delivery_region     TEXT    NOT NULL DEFAULT '',
    delivery_country    TEXT    NOT NULL DEFAULT '',
    vat_id              TEXT    NOT NULL DEFAULT '',
    tax_number          TEXT    NOT NULL DEFAULT '',
    registration        TEXT    NOT NULL DEFAULT '',
    -- Where e-invoices reach them: a scheme, such as EM for an email address or 0204 for a
    -- German public body's Leitweg-ID, and the address itself.
    endpoint_scheme     TEXT    NOT NULL DEFAULT '',
    endpoint_id         TEXT    NOT NULL DEFAULT '',
    -- The reference a customer asks for on every invoice, such as a Leitweg-ID.
    buyer_reference     TEXT    NOT NULL DEFAULT '',
    iban                TEXT    NOT NULL DEFAULT '',
    bic                 TEXT    NOT NULL DEFAULT '',
    -- The currency their documents are in, unless the book's.
    currency_id         TEXT    REFERENCES commodity (id),
    terms_id            TEXT    REFERENCES terms (id),
    -- The tax code their lines take unless a line says otherwise, such as an exempt one.
    tax_code_id         TEXT    REFERENCES tax_code (id),
    -- Why a customer is exempt from US sales tax, its certificate, and until when.
    exempt_reason       TEXT    NOT NULL DEFAULT '',
    exempt_certificate  TEXT    NOT NULL DEFAULT '',
    exempt_until        TEXT,
    -- Where their lines are posted unless a line says otherwise.
    income_account_id   TEXT    REFERENCES account (id),
    expense_account_id  TEXT    REFERENCES account (id),
    -- For an employee: the company card account their card payments are charged to.
    card_account_id     TEXT    REFERENCES account (id),
    prices_include_tax  INTEGER NOT NULL DEFAULT 0 CHECK (prices_include_tax IN (0, 1)),
    -- A discount given on every line, as a fraction of one.
    discount_num        INTEGER NOT NULL DEFAULT 0 CHECK (discount_num >= 0),
    discount_den        INTEGER NOT NULL DEFAULT 1 CHECK (discount_den > 0),
    -- The most they may owe, in their currency's smallest units.
    credit_limit        INTEGER CHECK (credit_limit >= 0),
    -- The language their documents are written in, or empty for the business's.
    language            TEXT    NOT NULL DEFAULT '',
    -- What they are sent: pdf, factur_x or xrechnung.
    document_format     TEXT    NOT NULL DEFAULT 'pdf' CHECK (length(document_format) > 0),
    notes               TEXT    NOT NULL DEFAULT '',
    active              INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    CHECK (customer + supplier + employee > 0)
) STRICT;

CREATE UNIQUE INDEX party_customer_number ON party (customer_number)
    WHERE customer_number IS NOT NULL;
CREATE UNIQUE INDEX party_supplier_number ON party (supplier_number)
    WHERE supplier_number IS NOT NULL;
CREATE UNIQUE INDEX party_employee_number ON party (employee_number)
    WHERE employee_number IS NOT NULL;
CREATE INDEX party_by_name ON party (name COLLATE NOCASE);
CREATE INDEX party_by_vat_id ON party (vat_id) WHERE vat_id <> '';

-- The tax code lines posted to an account take unless they say otherwise.
ALTER TABLE account ADD COLUMN tax_code_id TEXT REFERENCES tax_code (id);
