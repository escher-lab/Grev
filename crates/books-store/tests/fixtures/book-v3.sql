-- A small book written by milestone 1's engine (commit 5a1ecdf), at schema version 3,
-- for testing that later versions upgrade it. Made with the starter accounts, then: three
-- transactions posted, one edited (new figures and a third split) and then cleared, one
-- deleted and the deletion undone, redone and undone again, and one transaction posted
-- from a second device. Dumped with Python's sqlite3 `iterdump`. Never edit it by hand:
-- its change sets are sealed.
BEGIN TRANSACTION;
CREATE TABLE account (
    id            TEXT    NOT NULL PRIMARY KEY,
    parent_id     TEXT    REFERENCES account (id),
    name          TEXT    NOT NULL CHECK (length(trim(name)) > 0 AND instr(name, ':') = 0),
    code          TEXT,
    kind          TEXT    NOT NULL CHECK (kind IN ('asset', 'liability', 'equity', 'income', 'expense')),
    commodity_id  TEXT    NOT NULL REFERENCES commodity (id),
    placeholder   INTEGER NOT NULL DEFAULT 0 CHECK (placeholder IN (0, 1)),
    hidden        INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    -- Order among siblings.
    position      INTEGER NOT NULL DEFAULT 0, description TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '',
    UNIQUE (parent_id, name)
) STRICT;
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f21284a27a',NULL,'Assets',NULL,'asset','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',1,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f3554de9a2','01a1eac1-4cc2-71f9-8ddb-25f21284a27a','Checking',NULL,'asset','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f4ca943eee','01a1eac1-4cc2-71f9-8ddb-25f21284a27a','Savings',NULL,'asset','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,1,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f50c983e17','01a1eac1-4cc2-71f9-8ddb-25f21284a27a','Cash',NULL,'asset','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,2,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c',NULL,'Liabilities',NULL,'liability','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',1,0,1,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f78c8d8705','01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c','Credit card',NULL,'liability','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42',NULL,'Equity',NULL,'equity','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',1,0,2,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25f9317a33c8','01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42','Opening balances',NULL,'equity','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25fa9ee09642',NULL,'Income',NULL,'income','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',1,0,3,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d','01a1eac1-4cc2-71f9-8ddb-25fa9ee09642','Salary',NULL,'income','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25fcf68c0fb5','01a1eac1-4cc2-71f9-8ddb-25fa9ee09642','Interest',NULL,'income','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,1,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25fdc387b701','01a1eac1-4cc2-71f9-8ddb-25fa9ee09642','Other income',NULL,'income','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,2,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f',NULL,'Expenses',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',1,0,4,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Groceries',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,0,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-26001eff1416','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Housing',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,1,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-26013bb4bc8f','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Utilities',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,2,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-26026888ed32','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Transport',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,3,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-260346ad8f91','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Dining out',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,4,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-26047d5f3550','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Health',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,5,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-2605332a3dfa','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Entertainment',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,6,'','');
INSERT INTO "account" VALUES('01a1eac1-4cc2-71f9-8ddb-2606a32b2560','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','Other expenses',NULL,'expense','01a1eac1-4cc2-71f9-8ddb-25f102ff7983',0,0,7,'','');
CREATE TABLE account_balance (
    -- No foreign key: the row goes with its account, by the trigger below, and an account
    -- must be removable when an undo takes back its creation.
    account_id  TEXT    NOT NULL PRIMARY KEY,
    -- The sum of the account's split quantities, in its own commodity. Debits positive.
    quantity    INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-25f3554de9a2',244000);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-25f50c983e17',-2400);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-25f78c8d8705',-3850);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d',-250000);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c',5000);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-26026888ed32',1000);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-260346ad8f91',3850);
INSERT INTO "account_balance" VALUES('01a1eac1-4cc2-71f9-8ddb-2605332a3dfa',2400);
CREATE TABLE book (
    id             INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    book_id        TEXT    NOT NULL,
    name           TEXT    NOT NULL,
    base_currency  TEXT    NOT NULL REFERENCES commodity (id),
    created_at     TEXT    NOT NULL
) STRICT;
INSERT INTO "book" VALUES(1,'01a1eac1-4cc2-71f9-8ddb-2607deb6c6d4','Household','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','2026-11-17T18:24:59.074578Z');
CREATE TABLE change (
    seq            INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_id  TEXT    NOT NULL REFERENCES change_set (id),
    tbl            TEXT    NOT NULL,
    row_id         TEXT    NOT NULL,
    op             TEXT    NOT NULL CHECK (op IN ('insert', 'update', 'delete')),
    before         TEXT,
    after          TEXT, subject TEXT,
    CHECK ((op = 'insert') = (before IS NULL)),
    CHECK ((op = 'delete') = (after IS NULL))
) STRICT;
INSERT INTO "change" VALUES(1,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','commodity','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","kind":"currency","code":"USD","name":"US dollar","scale":2}','commodity:01a1eac1-4cc2-71f9-8ddb-25f102ff7983');
INSERT INTO "change" VALUES(2,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','book','1','insert',NULL,'{"id":1,"book_id":"01a1eac1-4cc2-71f9-8ddb-2607deb6c6d4","name":"Household","base_currency":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","created_at":"2026-11-17T18:24:59.074578Z"}','book');
INSERT INTO "change" VALUES(3,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f21284a27a','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f21284a27a","parent_id":null,"name":"Assets","code":null,"kind":"asset","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":1,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f21284a27a');
INSERT INTO "change" VALUES(4,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f3554de9a2','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","parent_id":"01a1eac1-4cc2-71f9-8ddb-25f21284a27a","name":"Checking","code":null,"kind":"asset","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f3554de9a2');
INSERT INTO "change" VALUES(5,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f4ca943eee','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f4ca943eee","parent_id":"01a1eac1-4cc2-71f9-8ddb-25f21284a27a","name":"Savings","code":null,"kind":"asset","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":1,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f4ca943eee');
INSERT INTO "change" VALUES(6,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f50c983e17','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f50c983e17","parent_id":"01a1eac1-4cc2-71f9-8ddb-25f21284a27a","name":"Cash","code":null,"kind":"asset","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":2,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f50c983e17');
INSERT INTO "change" VALUES(7,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c","parent_id":null,"name":"Liabilities","code":null,"kind":"liability","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":1,"hidden":0,"position":1,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c');
INSERT INTO "change" VALUES(8,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f78c8d8705','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","parent_id":"01a1eac1-4cc2-71f9-8ddb-25f6de2dba0c","name":"Credit card","code":null,"kind":"liability","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f78c8d8705');
INSERT INTO "change" VALUES(9,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42","parent_id":null,"name":"Equity","code":null,"kind":"equity","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":1,"hidden":0,"position":2,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42');
INSERT INTO "change" VALUES(10,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25f9317a33c8','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25f9317a33c8","parent_id":"01a1eac1-4cc2-71f9-8ddb-25f8a8e1cc42","name":"Opening balances","code":null,"kind":"equity","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25f9317a33c8');
INSERT INTO "change" VALUES(11,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25fa9ee09642','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25fa9ee09642","parent_id":null,"name":"Income","code":null,"kind":"income","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":1,"hidden":0,"position":3,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25fa9ee09642');
INSERT INTO "change" VALUES(12,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fa9ee09642","name":"Salary","code":null,"kind":"income","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d');
INSERT INTO "change" VALUES(13,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25fcf68c0fb5','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25fcf68c0fb5","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fa9ee09642","name":"Interest","code":null,"kind":"income","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":1,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25fcf68c0fb5');
INSERT INTO "change" VALUES(14,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25fdc387b701','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25fdc387b701","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fa9ee09642","name":"Other income","code":null,"kind":"income","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":2,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25fdc387b701');
INSERT INTO "change" VALUES(15,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","parent_id":null,"name":"Expenses","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":1,"hidden":0,"position":4,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f');
INSERT INTO "change" VALUES(16,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Groceries","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":0,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c');
INSERT INTO "change" VALUES(17,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-26001eff1416','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-26001eff1416","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Housing","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":1,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-26001eff1416');
INSERT INTO "change" VALUES(18,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-26013bb4bc8f','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-26013bb4bc8f","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Utilities","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":2,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-26013bb4bc8f');
INSERT INTO "change" VALUES(19,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-26026888ed32','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-26026888ed32","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Transport","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":3,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-26026888ed32');
INSERT INTO "change" VALUES(20,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-260346ad8f91','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Dining out","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":4,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-260346ad8f91');
INSERT INTO "change" VALUES(21,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-26047d5f3550','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-26047d5f3550","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Health","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":5,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-26047d5f3550');
INSERT INTO "change" VALUES(22,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-2605332a3dfa','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-2605332a3dfa","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Entertainment","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":6,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-2605332a3dfa');
INSERT INTO "change" VALUES(23,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','account','01a1eac1-4cc2-71f9-8ddb-2606a32b2560','insert',NULL,'{"id":"01a1eac1-4cc2-71f9-8ddb-2606a32b2560","parent_id":"01a1eac1-4cc2-71f9-8ddb-25fe7c157d9f","name":"Other expenses","code":null,"kind":"expense","commodity_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","placeholder":0,"hidden":0,"position":7,"description":"","notes":""}','account:01a1eac1-4cc2-71f9-8ddb-2606a32b2560');
INSERT INTO "change" VALUES(24,'01a1eac1-4cc6-778b-b3ea-6c3150c17e28','txn','01a1eac1-4cc6-778b-b3ea-6c3057390c33','insert',NULL,'{"id":"01a1eac1-4cc6-778b-b3ea-6c3057390c33","post_date":"2026-11-01","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"November pay","number":null,"entered_at":"2026-11-17T18:24:59.0783593Z","notes":""}','txn:01a1eac1-4cc6-778b-b3ea-6c3057390c33');
INSERT INTO "change" VALUES(25,'01a1eac1-4cc6-778b-b3ea-6c3150c17e28','split','01a1eac1-4cc6-778b-b3ea-6c2e3c849fa0','insert',NULL,'{"id":"01a1eac1-4cc6-778b-b3ea-6c2e3c849fa0","txn_id":"01a1eac1-4cc6-778b-b3ea-6c3057390c33","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":0,"value":250000,"quantity":250000,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cc6-778b-b3ea-6c3057390c33');
INSERT INTO "change" VALUES(26,'01a1eac1-4cc6-778b-b3ea-6c3150c17e28','split','01a1eac1-4cc6-778b-b3ea-6c2feb3b0764','insert',NULL,'{"id":"01a1eac1-4cc6-778b-b3ea-6c2feb3b0764","txn_id":"01a1eac1-4cc6-778b-b3ea-6c3057390c33","account_id":"01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d","position":1,"value":-250000,"quantity":-250000,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cc6-778b-b3ea-6c3057390c33');
INSERT INTO "change" VALUES(27,'01a1eac1-4cc8-72ce-91e9-626518b93c13','txn','01a1eac1-4cc8-72ce-91e9-626485d4eb7a','insert',NULL,'{"id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","post_date":"2026-11-03","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Weekly shop","number":null,"entered_at":"2026-11-17T18:24:59.0805703Z","notes":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(28,'01a1eac1-4cc8-72ce-91e9-626518b93c13','split','01a1eac1-4cc8-72ce-91e9-6262438dbf5a','insert',NULL,'{"id":"01a1eac1-4cc8-72ce-91e9-6262438dbf5a","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c","position":0,"value":5420,"quantity":5420,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(29,'01a1eac1-4cc8-72ce-91e9-626518b93c13','split','01a1eac1-4cc8-72ce-91e9-6263e8fa31c0','insert',NULL,'{"id":"01a1eac1-4cc8-72ce-91e9-6263e8fa31c0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":1,"value":-5420,"quantity":-5420,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(30,'01a1eac1-4cca-7623-a6c4-89fd8092aa00','txn','01a1eac1-4cca-7623-a6c4-89fcdb70da91','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","post_date":"2026-11-05","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Dinner","number":null,"entered_at":"2026-11-17T18:24:59.0825598Z","notes":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(31,'01a1eac1-4cca-7623-a6c4-89fd8092aa00','split','01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","position":0,"value":3850,"quantity":3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(32,'01a1eac1-4cca-7623-a6c4-89fd8092aa00','split','01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fbd21bd6fa","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","position":1,"value":-3850,"quantity":-3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(33,'01a1eac1-4ccc-7189-a0a7-c70c44a0c8f8','txn','01a1eac1-4cc8-72ce-91e9-626485d4eb7a','update','{"id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","post_date":"2026-11-03","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Weekly shop","number":null,"entered_at":"2026-11-17T18:24:59.0805703Z","notes":""}','{"id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","post_date":"2026-11-03","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Weekly shop at the market","number":"17","entered_at":"2026-11-17T18:24:59.0805703Z","notes":"market day"}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(34,'01a1eac1-4ccc-7189-a0a7-c70c44a0c8f8','split','01a1eac1-4cc8-72ce-91e9-6262438dbf5a','update','{"id":"01a1eac1-4cc8-72ce-91e9-6262438dbf5a","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c","position":0,"value":5420,"quantity":5420,"memo":"","reconcile":"n","action":""}','{"id":"01a1eac1-4cc8-72ce-91e9-6262438dbf5a","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c","position":0,"value":5000,"quantity":5000,"memo":"receipt in the drawer","reconcile":"n","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(35,'01a1eac1-4ccc-7189-a0a7-c70c44a0c8f8','split','01a1eac1-4cc8-72ce-91e9-6263e8fa31c0','update','{"id":"01a1eac1-4cc8-72ce-91e9-6263e8fa31c0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":1,"value":-5420,"quantity":-5420,"memo":"","reconcile":"n","action":""}','{"id":"01a1eac1-4cc8-72ce-91e9-6263e8fa31c0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":1,"value":-6000,"quantity":-6000,"memo":"receipt in the drawer","reconcile":"n","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(36,'01a1eac1-4ccc-7189-a0a7-c70c44a0c8f8','split','01a1eac1-4ccc-7189-a0a7-c70b1e7441d0','insert',NULL,'{"id":"01a1eac1-4ccc-7189-a0a7-c70b1e7441d0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-26026888ed32","position":2,"value":1000,"quantity":1000,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(37,'01a1eac1-4ccf-742e-ad31-60c85fc44a46','split','01a1eac1-4cc8-72ce-91e9-6263e8fa31c0','update','{"id":"01a1eac1-4cc8-72ce-91e9-6263e8fa31c0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":1,"value":-6000,"quantity":-6000,"memo":"receipt in the drawer","reconcile":"n","action":""}','{"id":"01a1eac1-4cc8-72ce-91e9-6263e8fa31c0","txn_id":"01a1eac1-4cc8-72ce-91e9-626485d4eb7a","account_id":"01a1eac1-4cc2-71f9-8ddb-25f3554de9a2","position":1,"value":-6000,"quantity":-6000,"memo":"receipt in the drawer","reconcile":"c","action":""}','txn:01a1eac1-4cc8-72ce-91e9-626485d4eb7a');
INSERT INTO "change" VALUES(38,'01a1eac1-4cd0-726c-ad17-cab07c916b62','split','01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","position":0,"value":3850,"quantity":3850,"memo":"","reconcile":"n","action":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(39,'01a1eac1-4cd0-726c-ad17-cab07c916b62','split','01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fbd21bd6fa","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","position":1,"value":-3850,"quantity":-3850,"memo":"","reconcile":"n","action":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(40,'01a1eac1-4cd0-726c-ad17-cab07c916b62','txn','01a1eac1-4cca-7623-a6c4-89fcdb70da91','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","post_date":"2026-11-05","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Dinner","number":null,"entered_at":"2026-11-17T18:24:59.0825598Z","notes":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(41,'01a1eac1-4cd2-7603-bb4d-875f1851ba3e','txn','01a1eac1-4cca-7623-a6c4-89fcdb70da91','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","post_date":"2026-11-05","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Dinner","number":null,"entered_at":"2026-11-17T18:24:59.0825598Z","notes":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(42,'01a1eac1-4cd2-7603-bb4d-875f1851ba3e','split','01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fbd21bd6fa","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","position":1,"value":-3850,"quantity":-3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(43,'01a1eac1-4cd2-7603-bb4d-875f1851ba3e','split','01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","position":0,"value":3850,"quantity":3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(44,'01a1eac1-4cd4-729f-be01-fd36cbf9dd8b','split','01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","position":0,"value":3850,"quantity":3850,"memo":"","reconcile":"n","action":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(45,'01a1eac1-4cd4-729f-be01-fd36cbf9dd8b','split','01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fbd21bd6fa","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","position":1,"value":-3850,"quantity":-3850,"memo":"","reconcile":"n","action":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(46,'01a1eac1-4cd4-729f-be01-fd36cbf9dd8b','txn','01a1eac1-4cca-7623-a6c4-89fcdb70da91','delete','{"id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","post_date":"2026-11-05","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Dinner","number":null,"entered_at":"2026-11-17T18:24:59.0825598Z","notes":""}',NULL,'txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(47,'01a1eac1-4cd6-755c-8ab4-5e800c2e7699','txn','01a1eac1-4cca-7623-a6c4-89fcdb70da91','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","post_date":"2026-11-05","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Dinner","number":null,"entered_at":"2026-11-17T18:24:59.0825598Z","notes":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(48,'01a1eac1-4cd6-755c-8ab4-5e800c2e7699','split','01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fbd21bd6fa","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-25f78c8d8705","position":1,"value":-3850,"quantity":-3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(49,'01a1eac1-4cd6-755c-8ab4-5e800c2e7699','split','01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','insert',NULL,'{"id":"01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2","txn_id":"01a1eac1-4cca-7623-a6c4-89fcdb70da91","account_id":"01a1eac1-4cc2-71f9-8ddb-260346ad8f91","position":0,"value":3850,"quantity":3850,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cca-7623-a6c4-89fcdb70da91');
INSERT INTO "change" VALUES(50,'01a1eac1-4cdc-728e-8d91-fffa459e742b','txn','01a1eac1-4cdc-728e-8d91-fff9634fa27c','insert',NULL,'{"id":"01a1eac1-4cdc-728e-8d91-fff9634fa27c","post_date":"2026-11-07","currency_id":"01a1eac1-4cc2-71f9-8ddb-25f102ff7983","description":"Cinema","number":null,"entered_at":"2026-11-17T18:24:59.1001292Z","notes":""}','txn:01a1eac1-4cdc-728e-8d91-fff9634fa27c');
INSERT INTO "change" VALUES(51,'01a1eac1-4cdc-728e-8d91-fffa459e742b','split','01a1eac1-4cdc-728e-8d91-fff7984840a0','insert',NULL,'{"id":"01a1eac1-4cdc-728e-8d91-fff7984840a0","txn_id":"01a1eac1-4cdc-728e-8d91-fff9634fa27c","account_id":"01a1eac1-4cc2-71f9-8ddb-2605332a3dfa","position":0,"value":2400,"quantity":2400,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cdc-728e-8d91-fff9634fa27c');
INSERT INTO "change" VALUES(52,'01a1eac1-4cdc-728e-8d91-fffa459e742b','split','01a1eac1-4cdc-728e-8d91-fff83e5a6412','insert',NULL,'{"id":"01a1eac1-4cdc-728e-8d91-fff83e5a6412","txn_id":"01a1eac1-4cdc-728e-8d91-fff9634fa27c","account_id":"01a1eac1-4cc2-71f9-8ddb-25f50c983e17","position":1,"value":-2400,"quantity":-2400,"memo":"","reconcile":"n","action":""}','txn:01a1eac1-4cdc-728e-8d91-fff9634fa27c');
CREATE TABLE change_context (
    id             INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    change_set_id  TEXT
) STRICT;
INSERT INTO "change_context" VALUES(1,NULL);
CREATE TABLE change_set (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    id          TEXT    NOT NULL UNIQUE,
    -- do: an action. undo: the reversal of an earlier set. redo: the reversal of an undo.
    kind        TEXT    NOT NULL CHECK (kind IN ('do', 'undo', 'redo')),
    reverts     TEXT    REFERENCES change_set (id),
    -- A stable code for the action, such as transaction.post. The interface turns it
    -- into words in the reader's language.
    command     TEXT    NOT NULL,
    -- What the action was about, in the user's own words: a description, an account name.
    detail      TEXT    NOT NULL DEFAULT '',
    actor       TEXT    NOT NULL,
    device_id   TEXT    NOT NULL,
    -- A hybrid logical clock: wall time, then a counter, then the device. It sorts
    -- change sets consistently across devices whose clocks disagree.
    hlc         TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    -- The hash of this device's previous change set, and of this one. Together they
    -- form a chain: altering any past change breaks every hash after it.
    prev_hash   TEXT,
    hash        TEXT,
    CHECK ((kind = 'do') = (reverts IS NULL))
) STRICT;
INSERT INTO "change_set" VALUES(1,'01a1eac1-4cc2-71f9-8ddb-2608943dc417','do',NULL,'book.create','Household','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899074-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.074578Z',NULL,'a728182f5df0e037549b7ffee383cacfe0016d8f9fbe0f35401530e38ad41a0e');
INSERT INTO "change_set" VALUES(2,'01a1eac1-4cc6-778b-b3ea-6c3150c17e28','do',NULL,'transaction.post','November pay','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899078-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0783593Z','a728182f5df0e037549b7ffee383cacfe0016d8f9fbe0f35401530e38ad41a0e','bb842def1629d38ed595dac2ccf99c145c72a72aed40439cfd42548f1a7a9cae');
INSERT INTO "change_set" VALUES(3,'01a1eac1-4cc8-72ce-91e9-626518b93c13','do',NULL,'transaction.post','Weekly shop','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899080-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0805703Z','bb842def1629d38ed595dac2ccf99c145c72a72aed40439cfd42548f1a7a9cae','9b209b46f7af02eba3da29483242ffe479055717cf0791424de4dc8c22889df9');
INSERT INTO "change_set" VALUES(4,'01a1eac1-4cca-7623-a6c4-89fd8092aa00','do',NULL,'transaction.post','Dinner','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899082-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0825598Z','9b209b46f7af02eba3da29483242ffe479055717cf0791424de4dc8c22889df9','14fc9af72fd2b83e0a25cb9f33a2ba50b07553dcd2744c4c9d999ae6460d11be');
INSERT INTO "change_set" VALUES(5,'01a1eac1-4ccc-7189-a0a7-c70c44a0c8f8','do',NULL,'transaction.edit','Weekly shop at the market','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899084-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0847115Z','14fc9af72fd2b83e0a25cb9f33a2ba50b07553dcd2744c4c9d999ae6460d11be','4a0608d4c0543184a48d426af56319b8fddd987d0a22ddfc7a069ce8cf03c3a2');
INSERT INTO "change_set" VALUES(6,'01a1eac1-4ccf-742e-ad31-60c85fc44a46','do',NULL,'transaction.clear','Weekly shop at the market','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899087-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0870842Z','4a0608d4c0543184a48d426af56319b8fddd987d0a22ddfc7a069ce8cf03c3a2','e332f183f50e0f5d02b0dfb6bb540084a005b392bd29f936e99ea5209747851d');
INSERT INTO "change_set" VALUES(7,'01a1eac1-4cd0-726c-ad17-cab07c916b62','do',NULL,'transaction.delete','Dinner','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899088-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0888046Z','e332f183f50e0f5d02b0dfb6bb540084a005b392bd29f936e99ea5209747851d','fb983da895933ff6ec17f8c24a3d5a0f0127d48bc61059b079c07fb237eb30cf');
INSERT INTO "change_set" VALUES(8,'01a1eac1-4cd2-7603-bb4d-875f1851ba3e','undo','01a1eac1-4cd0-726c-ad17-cab07c916b62','transaction.delete','Dinner','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899090-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0907134Z','fb983da895933ff6ec17f8c24a3d5a0f0127d48bc61059b079c07fb237eb30cf','13c08dcf0fbe6b016d391d20ff5613216e4b0ca8f5f2c54015f5cc0b44529084');
INSERT INTO "change_set" VALUES(9,'01a1eac1-4cd4-729f-be01-fd36cbf9dd8b','redo','01a1eac1-4cd2-7603-bb4d-875f1851ba3e','transaction.delete','Dinner','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899092-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.092667Z','13c08dcf0fbe6b016d391d20ff5613216e4b0ca8f5f2c54015f5cc0b44529084','cefec3ab64acb9ade3aa0880b3ce4d9aa28c2773dd060839d11a664bf76e578b');
INSERT INTO "change_set" VALUES(10,'01a1eac1-4cd6-755c-8ab4-5e800c2e7699','undo','01a1eac1-4cd4-729f-be01-fd36cbf9dd8b','transaction.delete','Dinner','owner','0193a5b2-0000-7000-8000-00000000000a','1794939899094-00000-0193a5b2-0000-7000-8000-00000000000a','2026-11-17T18:24:59.0943799Z','cefec3ab64acb9ade3aa0880b3ce4d9aa28c2773dd060839d11a664bf76e578b','7e73de73b616dee5b952956c798229c8a4e8c1607e4392cfeab12eb00c60298b');
INSERT INTO "change_set" VALUES(11,'01a1eac1-4cdc-728e-8d91-fffa459e742b','do',NULL,'transaction.post','Cinema','owner','0193a5b2-0000-7000-8000-00000000000b','1794939899100-00000-0193a5b2-0000-7000-8000-00000000000b','2026-11-17T18:24:59.1001292Z',NULL,'1947dedf642817040b15152c1e9f46fafb5e87573dfc991abad8534594dd5dee');
CREATE TABLE commodity (
    id     TEXT    NOT NULL PRIMARY KEY,
    kind   TEXT    NOT NULL CHECK (kind IN ('currency', 'security', 'other')),
    code   TEXT    NOT NULL CHECK (length(code) > 0),
    name   TEXT    NOT NULL,
    scale  INTEGER NOT NULL CHECK (scale BETWEEN 0 AND 12),
    UNIQUE (kind, code)
) STRICT;
INSERT INTO "commodity" VALUES('01a1eac1-4cc2-71f9-8ddb-25f102ff7983','currency','USD','US dollar',2);
CREATE TABLE split (
    id          TEXT    NOT NULL PRIMARY KEY,
    txn_id      TEXT    NOT NULL REFERENCES txn (id),
    account_id  TEXT    NOT NULL REFERENCES account (id),
    -- Order within the transaction.
    position    INTEGER NOT NULL,
    -- In the transaction's currency. Positive is a debit. The values of a transaction's
    -- splits sum to zero; the store checks this before every commit.
    value       INTEGER NOT NULL,
    -- In the account's commodity.
    quantity    INTEGER NOT NULL,
    memo        TEXT    NOT NULL DEFAULT '',
    -- n: unreconciled, c: cleared, y: reconciled.
    reconcile   TEXT    NOT NULL DEFAULT 'n' CHECK (reconcile IN ('n', 'c', 'y'))
, action TEXT NOT NULL DEFAULT '') STRICT;
INSERT INTO "split" VALUES('01a1eac1-4cc6-778b-b3ea-6c2e3c849fa0','01a1eac1-4cc6-778b-b3ea-6c3057390c33','01a1eac1-4cc2-71f9-8ddb-25f3554de9a2',0,250000,250000,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cc6-778b-b3ea-6c2feb3b0764','01a1eac1-4cc6-778b-b3ea-6c3057390c33','01a1eac1-4cc2-71f9-8ddb-25fbfb1fd90d',1,-250000,-250000,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cc8-72ce-91e9-6262438dbf5a','01a1eac1-4cc8-72ce-91e9-626485d4eb7a','01a1eac1-4cc2-71f9-8ddb-25ff79ecc66c',0,5000,5000,'receipt in the drawer','n','');
INSERT INTO "split" VALUES('01a1eac1-4cc8-72ce-91e9-6263e8fa31c0','01a1eac1-4cc8-72ce-91e9-626485d4eb7a','01a1eac1-4cc2-71f9-8ddb-25f3554de9a2',1,-6000,-6000,'receipt in the drawer','c','');
INSERT INTO "split" VALUES('01a1eac1-4ccc-7189-a0a7-c70b1e7441d0','01a1eac1-4cc8-72ce-91e9-626485d4eb7a','01a1eac1-4cc2-71f9-8ddb-26026888ed32',2,1000,1000,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cca-7623-a6c4-89fbd21bd6fa','01a1eac1-4cca-7623-a6c4-89fcdb70da91','01a1eac1-4cc2-71f9-8ddb-25f78c8d8705',1,-3850,-3850,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cca-7623-a6c4-89fa6a2d3ec2','01a1eac1-4cca-7623-a6c4-89fcdb70da91','01a1eac1-4cc2-71f9-8ddb-260346ad8f91',0,3850,3850,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cdc-728e-8d91-fff7984840a0','01a1eac1-4cdc-728e-8d91-fff9634fa27c','01a1eac1-4cc2-71f9-8ddb-2605332a3dfa',0,2400,2400,'','n','');
INSERT INTO "split" VALUES('01a1eac1-4cdc-728e-8d91-fff83e5a6412','01a1eac1-4cdc-728e-8d91-fff9634fa27c','01a1eac1-4cc2-71f9-8ddb-25f50c983e17',1,-2400,-2400,'','n','');
CREATE TABLE txn (
    id           TEXT NOT NULL PRIMARY KEY,
    post_date    TEXT NOT NULL CHECK (post_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The currency every split's value is counted in.
    currency_id  TEXT NOT NULL REFERENCES commodity (id),
    description  TEXT NOT NULL DEFAULT '',
    number       TEXT,
    entered_at   TEXT NOT NULL
, notes TEXT NOT NULL DEFAULT '') STRICT;
INSERT INTO "txn" VALUES('01a1eac1-4cc6-778b-b3ea-6c3057390c33','2026-11-01','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','November pay',NULL,'2026-11-17T18:24:59.0783593Z','');
INSERT INTO "txn" VALUES('01a1eac1-4cc8-72ce-91e9-626485d4eb7a','2026-11-03','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','Weekly shop at the market','17','2026-11-17T18:24:59.0805703Z','market day');
INSERT INTO "txn" VALUES('01a1eac1-4cca-7623-a6c4-89fcdb70da91','2026-11-05','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','Dinner',NULL,'2026-11-17T18:24:59.0825598Z','');
INSERT INTO "txn" VALUES('01a1eac1-4cdc-728e-8d91-fff9634fa27c','2026-11-07','01a1eac1-4cc2-71f9-8ddb-25f102ff7983','Cinema',NULL,'2026-11-17T18:24:59.1001292Z','');
CREATE UNIQUE INDEX account_top_level_name ON account (name) WHERE parent_id IS NULL;
CREATE INDEX account_parent ON account (parent_id);
CREATE INDEX split_txn ON split (txn_id, position);
CREATE INDEX split_account ON split (account_id);
CREATE UNIQUE INDEX change_set_reverts ON change_set (reverts) WHERE reverts IS NOT NULL;
CREATE INDEX change_by_set ON change (change_set_id, seq);
CREATE INDEX change_by_row ON change (tbl, row_id, seq);
CREATE INDEX txn_order ON txn (post_date, entered_at, id);
CREATE INDEX txn_description ON txn (description COLLATE NOCASE, post_date, entered_at, id);
CREATE INDEX change_by_subject ON change (subject, seq);
CREATE INDEX change_by_set_subject ON change (change_set_id, subject);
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
CREATE TRIGGER commodity_change_insert AFTER INSERT ON "commodity"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'commodity', CAST(NEW.id AS TEXT), 'insert', NULL, json_object('id', NEW."id", 'kind', NEW."kind", 'code', NEW."code", 'name', NEW."name", 'scale', NEW."scale"), 'commodity:' || NEW.id);
END;
CREATE TRIGGER commodity_change_update AFTER UPDATE ON "commodity"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    SELECT (SELECT change_set_id FROM change_context WHERE id = 1), 'commodity', CAST(NEW.id AS TEXT), 'update', json_object('id', OLD."id", 'kind', OLD."kind", 'code', OLD."code", 'name', OLD."name", 'scale', OLD."scale"), json_object('id', NEW."id", 'kind', NEW."kind", 'code', NEW."code", 'name', NEW."name", 'scale', NEW."scale"), 'commodity:' || NEW.id
     WHERE json_object('id', OLD."id", 'kind', OLD."kind", 'code', OLD."code", 'name', OLD."name", 'scale', OLD."scale") IS NOT json_object('id', NEW."id", 'kind', NEW."kind", 'code', NEW."code", 'name', NEW."name", 'scale', NEW."scale");
END;
CREATE TRIGGER commodity_change_delete AFTER DELETE ON "commodity"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'commodity', CAST(OLD.id AS TEXT), 'delete', json_object('id', OLD."id", 'kind', OLD."kind", 'code', OLD."code", 'name', OLD."name", 'scale', OLD."scale"), NULL, 'commodity:' || OLD.id);
END;
CREATE TRIGGER book_change_insert AFTER INSERT ON "book"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'book', CAST(NEW.id AS TEXT), 'insert', NULL, json_object('id', NEW."id", 'book_id', NEW."book_id", 'name', NEW."name", 'base_currency', NEW."base_currency", 'created_at', NEW."created_at"), 'book');
END;
CREATE TRIGGER book_change_update AFTER UPDATE ON "book"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    SELECT (SELECT change_set_id FROM change_context WHERE id = 1), 'book', CAST(NEW.id AS TEXT), 'update', json_object('id', OLD."id", 'book_id', OLD."book_id", 'name', OLD."name", 'base_currency', OLD."base_currency", 'created_at', OLD."created_at"), json_object('id', NEW."id", 'book_id', NEW."book_id", 'name', NEW."name", 'base_currency', NEW."base_currency", 'created_at', NEW."created_at"), 'book'
     WHERE json_object('id', OLD."id", 'book_id', OLD."book_id", 'name', OLD."name", 'base_currency', OLD."base_currency", 'created_at', OLD."created_at") IS NOT json_object('id', NEW."id", 'book_id', NEW."book_id", 'name', NEW."name", 'base_currency', NEW."base_currency", 'created_at', NEW."created_at");
END;
CREATE TRIGGER book_change_delete AFTER DELETE ON "book"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'book', CAST(OLD.id AS TEXT), 'delete', json_object('id', OLD."id", 'book_id', OLD."book_id", 'name', OLD."name", 'base_currency', OLD."base_currency", 'created_at', OLD."created_at"), NULL, 'book');
END;
CREATE TRIGGER account_change_insert AFTER INSERT ON "account"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'account', CAST(NEW.id AS TEXT), 'insert', NULL, json_object('id', NEW."id", 'parent_id', NEW."parent_id", 'name', NEW."name", 'code', NEW."code", 'kind', NEW."kind", 'commodity_id', NEW."commodity_id", 'placeholder', NEW."placeholder", 'hidden', NEW."hidden", 'position', NEW."position", 'description', NEW."description", 'notes', NEW."notes"), 'account:' || NEW.id);
END;
CREATE TRIGGER account_change_update AFTER UPDATE ON "account"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    SELECT (SELECT change_set_id FROM change_context WHERE id = 1), 'account', CAST(NEW.id AS TEXT), 'update', json_object('id', OLD."id", 'parent_id', OLD."parent_id", 'name', OLD."name", 'code', OLD."code", 'kind', OLD."kind", 'commodity_id', OLD."commodity_id", 'placeholder', OLD."placeholder", 'hidden', OLD."hidden", 'position', OLD."position", 'description', OLD."description", 'notes', OLD."notes"), json_object('id', NEW."id", 'parent_id', NEW."parent_id", 'name', NEW."name", 'code', NEW."code", 'kind', NEW."kind", 'commodity_id', NEW."commodity_id", 'placeholder', NEW."placeholder", 'hidden', NEW."hidden", 'position', NEW."position", 'description', NEW."description", 'notes', NEW."notes"), 'account:' || NEW.id
     WHERE json_object('id', OLD."id", 'parent_id', OLD."parent_id", 'name', OLD."name", 'code', OLD."code", 'kind', OLD."kind", 'commodity_id', OLD."commodity_id", 'placeholder', OLD."placeholder", 'hidden', OLD."hidden", 'position', OLD."position", 'description', OLD."description", 'notes', OLD."notes") IS NOT json_object('id', NEW."id", 'parent_id', NEW."parent_id", 'name', NEW."name", 'code', NEW."code", 'kind', NEW."kind", 'commodity_id', NEW."commodity_id", 'placeholder', NEW."placeholder", 'hidden', NEW."hidden", 'position', NEW."position", 'description', NEW."description", 'notes', NEW."notes");
END;
CREATE TRIGGER account_change_delete AFTER DELETE ON "account"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'account', CAST(OLD.id AS TEXT), 'delete', json_object('id', OLD."id", 'parent_id', OLD."parent_id", 'name', OLD."name", 'code', OLD."code", 'kind', OLD."kind", 'commodity_id', OLD."commodity_id", 'placeholder', OLD."placeholder", 'hidden', OLD."hidden", 'position', OLD."position", 'description', OLD."description", 'notes', OLD."notes"), NULL, 'account:' || OLD.id);
END;
CREATE TRIGGER txn_change_insert AFTER INSERT ON "txn"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'txn', CAST(NEW.id AS TEXT), 'insert', NULL, json_object('id', NEW."id", 'post_date', NEW."post_date", 'currency_id', NEW."currency_id", 'description', NEW."description", 'number', NEW."number", 'entered_at', NEW."entered_at", 'notes', NEW."notes"), 'txn:' || NEW.id);
END;
CREATE TRIGGER txn_change_update AFTER UPDATE ON "txn"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    SELECT (SELECT change_set_id FROM change_context WHERE id = 1), 'txn', CAST(NEW.id AS TEXT), 'update', json_object('id', OLD."id", 'post_date', OLD."post_date", 'currency_id', OLD."currency_id", 'description', OLD."description", 'number', OLD."number", 'entered_at', OLD."entered_at", 'notes', OLD."notes"), json_object('id', NEW."id", 'post_date', NEW."post_date", 'currency_id', NEW."currency_id", 'description', NEW."description", 'number', NEW."number", 'entered_at', NEW."entered_at", 'notes', NEW."notes"), 'txn:' || NEW.id
     WHERE json_object('id', OLD."id", 'post_date', OLD."post_date", 'currency_id', OLD."currency_id", 'description', OLD."description", 'number', OLD."number", 'entered_at', OLD."entered_at", 'notes', OLD."notes") IS NOT json_object('id', NEW."id", 'post_date', NEW."post_date", 'currency_id', NEW."currency_id", 'description', NEW."description", 'number', NEW."number", 'entered_at', NEW."entered_at", 'notes', NEW."notes");
END;
CREATE TRIGGER txn_change_delete AFTER DELETE ON "txn"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'txn', CAST(OLD.id AS TEXT), 'delete', json_object('id', OLD."id", 'post_date', OLD."post_date", 'currency_id', OLD."currency_id", 'description', OLD."description", 'number', OLD."number", 'entered_at', OLD."entered_at", 'notes', OLD."notes"), NULL, 'txn:' || OLD.id);
END;
CREATE TRIGGER split_change_insert AFTER INSERT ON "split"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'split', CAST(NEW.id AS TEXT), 'insert', NULL, json_object('id', NEW."id", 'txn_id', NEW."txn_id", 'account_id', NEW."account_id", 'position', NEW."position", 'value', NEW."value", 'quantity', NEW."quantity", 'memo', NEW."memo", 'reconcile', NEW."reconcile", 'action', NEW."action"), 'txn:' || NEW.txn_id);
END;
CREATE TRIGGER split_change_update AFTER UPDATE ON "split"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    SELECT RAISE(ABORT, 'books: the txn_id of a split row cannot change') WHERE OLD."txn_id" IS NOT NEW."txn_id";
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    SELECT (SELECT change_set_id FROM change_context WHERE id = 1), 'split', CAST(NEW.id AS TEXT), 'update', json_object('id', OLD."id", 'txn_id', OLD."txn_id", 'account_id', OLD."account_id", 'position', OLD."position", 'value', OLD."value", 'quantity', OLD."quantity", 'memo', OLD."memo", 'reconcile', OLD."reconcile", 'action', OLD."action"), json_object('id', NEW."id", 'txn_id', NEW."txn_id", 'account_id', NEW."account_id", 'position', NEW."position", 'value', NEW."value", 'quantity', NEW."quantity", 'memo', NEW."memo", 'reconcile', NEW."reconcile", 'action', NEW."action"), 'txn:' || NEW.txn_id
     WHERE json_object('id', OLD."id", 'txn_id', OLD."txn_id", 'account_id', OLD."account_id", 'position', OLD."position", 'value', OLD."value", 'quantity', OLD."quantity", 'memo', OLD."memo", 'reconcile', OLD."reconcile", 'action', OLD."action") IS NOT json_object('id', NEW."id", 'txn_id', NEW."txn_id", 'account_id', NEW."account_id", 'position', NEW."position", 'value', NEW."value", 'quantity', NEW."quantity", 'memo', NEW."memo", 'reconcile', NEW."reconcile", 'action', NEW."action");
END;
CREATE TRIGGER split_change_delete AFTER DELETE ON "split"
BEGIN
    SELECT RAISE(ABORT, 'books: refused a write made outside a change set') WHERE (SELECT change_set_id FROM change_context WHERE id = 1) IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
    VALUES ((SELECT change_set_id FROM change_context WHERE id = 1), 'split', CAST(OLD.id AS TEXT), 'delete', json_object('id', OLD."id", 'txn_id', OLD."txn_id", 'account_id', OLD."account_id", 'position', OLD."position", 'value', OLD."value", 'quantity', OLD."quantity", 'memo', OLD."memo", 'reconcile', OLD."reconcile", 'action', OLD."action"), NULL, 'txn:' || OLD.txn_id);
END;
DELETE FROM "sqlite_sequence";
INSERT INTO "sqlite_sequence" VALUES('change_set',11);
INSERT INTO "sqlite_sequence" VALUES('change',52);
COMMIT;
PRAGMA application_id = 1112493899;
PRAGMA user_version = 3;
