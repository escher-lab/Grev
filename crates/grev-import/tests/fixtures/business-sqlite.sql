-- The business book of business.gnucash, as GnuCash's SQLite backend keeps it.
-- Written by tools/gnucash-crosscheck/make_business_fixture.py: invented, not one
-- of GnuCash's own files.
CREATE TABLE versions (table_name text(50) PRIMARY KEY NOT NULL, table_version integer NOT NULL);
CREATE TABLE books (guid text(32) PRIMARY KEY NOT NULL, root_account_guid text(32) NOT NULL,
                    root_template_guid text(32) NOT NULL);
CREATE TABLE commodities (guid text(32) PRIMARY KEY NOT NULL, namespace text(2048) NOT NULL,
                          mnemonic text(2048) NOT NULL, fullname text(2048), cusip text(2048),
                          fraction integer NOT NULL, quote_flag integer NOT NULL,
                          quote_source text(2048), quote_tz text(2048));
CREATE TABLE accounts (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                       account_type text(2048) NOT NULL, commodity_guid text(32),
                       commodity_scu integer NOT NULL, non_std_scu integer NOT NULL,
                       parent_guid text(32), code text(2048), description text(2048),
                       hidden integer, placeholder integer);
CREATE TABLE transactions (guid text(32) PRIMARY KEY NOT NULL, currency_guid text(32) NOT NULL,
                           num text(2048) NOT NULL, post_date text(19), enter_date text(19),
                           description text(2048));
CREATE TABLE splits (guid text(32) PRIMARY KEY NOT NULL, tx_guid text(32) NOT NULL,
                     account_guid text(32) NOT NULL, memo text(2048) NOT NULL,
                     action text(2048) NOT NULL, reconcile_state text(1) NOT NULL,
                     reconcile_date text(19), value_num bigint NOT NULL,
                     value_denom bigint NOT NULL, quantity_num bigint NOT NULL,
                     quantity_denom bigint NOT NULL, lot_guid text(32));
CREATE TABLE slots (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, obj_guid text(32) NOT NULL,
                    name text(4096) NOT NULL, slot_type integer NOT NULL, int64_val bigint,
                    string_val text(4096), double_val float8, timespec_val text(19),
                    guid_val text(32), numeric_val_num bigint, numeric_val_denom bigint,
                    gdate_val text(8));
CREATE TABLE prices (guid text(32) PRIMARY KEY NOT NULL, commodity_guid text(32) NOT NULL,
                     currency_guid text(32) NOT NULL, date text(19) NOT NULL,
                     source text(2048), type text(2048), value_num bigint NOT NULL,
                     value_denom bigint NOT NULL);
CREATE TABLE lots (guid text(32) PRIMARY KEY NOT NULL, account_guid text(32),
                   is_closed integer NOT NULL);
CREATE TABLE billterms (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                        description text(2048) NOT NULL, refcount integer NOT NULL,
                        invisible integer NOT NULL, parent text(32), type text(2048) NOT NULL,
                        duedays integer, discountdays integer, discount_num bigint,
                        discount_denom bigint, cutoff integer);
CREATE TABLE taxtables (guid text(32) PRIMARY KEY NOT NULL, name text(50) NOT NULL,
                        refcount bigint NOT NULL, invisible integer NOT NULL,
                        parent text(32));
CREATE TABLE taxtable_entries (id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
                               taxtable text(32) NOT NULL, account text(32) NOT NULL,
                               amount_num bigint NOT NULL, amount_denom bigint NOT NULL,
                               type integer NOT NULL);
CREATE TABLE customers (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                        id text(2048) NOT NULL, notes text(2048) NOT NULL,
                        active integer NOT NULL, discount_num bigint NOT NULL,
                        discount_denom bigint NOT NULL, credit_num bigint NOT NULL,
                        credit_denom bigint NOT NULL, currency text(32) NOT NULL,
                        tax_override integer NOT NULL, addr_name text(1024),
                        addr_addr1 text(1024), addr_addr2 text(1024), addr_addr3 text(1024),
                        addr_addr4 text(1024), addr_phone text(128), addr_fax text(128),
                        addr_email text(256), shipaddr_name text(1024),
                        shipaddr_addr1 text(1024), shipaddr_addr2 text(1024),
                        shipaddr_addr3 text(1024), shipaddr_addr4 text(1024),
                        shipaddr_phone text(128), shipaddr_fax text(128),
                        shipaddr_email text(256), terms text(32), tax_included integer,
                        taxtable text(32));
CREATE TABLE vendors (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                      id text(2048) NOT NULL, notes text(2048) NOT NULL,
                      currency text(32) NOT NULL, active integer NOT NULL,
                      tax_override integer NOT NULL, addr_name text(1024),
                      addr_addr1 text(1024), addr_addr2 text(1024), addr_addr3 text(1024),
                      addr_addr4 text(1024), addr_phone text(128), addr_fax text(128),
                      addr_email text(256), terms text(32), tax_inc text(2048),
                      tax_table text(32));
CREATE TABLE employees (guid text(32) PRIMARY KEY NOT NULL, username text(2048) NOT NULL,
                        id text(2048) NOT NULL, language text(2048) NOT NULL,
                        acl text(2048) NOT NULL, active integer NOT NULL,
                        currency text(32) NOT NULL, ccard_guid text(32),
                        workday_num bigint NOT NULL, workday_denom bigint NOT NULL,
                        rate_num bigint NOT NULL, rate_denom bigint NOT NULL,
                        addr_name text(1024), addr_addr1 text(1024), addr_addr2 text(1024),
                        addr_addr3 text(1024), addr_addr4 text(1024), addr_phone text(128),
                        addr_fax text(128), addr_email text(256));
CREATE TABLE jobs (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                   name text(2048) NOT NULL, reference text(2048) NOT NULL,
                   active integer NOT NULL, owner_type integer, owner_guid text(32));
CREATE TABLE invoices (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                       date_opened text(19), date_posted text(19), notes text(2048) NOT NULL,
                       active integer NOT NULL, currency text(32) NOT NULL,
                       owner_type integer, owner_guid text(32), terms text(32),
                       billing_id text(2048), post_txn text(32), post_lot text(32),
                       post_acc text(32), billto_type integer, billto_guid text(32),
                       charge_amt_num bigint, charge_amt_denom bigint);
CREATE TABLE entries (guid text(32) PRIMARY KEY NOT NULL, date text(19) NOT NULL,
                      date_entered text(19), description text(2048), action text(2048),
                      notes text(2048), quantity_num bigint, quantity_denom bigint,
                      i_acct text(32), i_price_num bigint, i_price_denom bigint,
                      i_discount_num bigint, i_discount_denom bigint, invoice text(32),
                      i_disc_type text(2048), i_disc_how text(2048), i_taxable integer,
                      i_taxincluded integer, i_taxtable text(32), b_acct text(32),
                      b_price_num bigint, b_price_denom bigint, bill text(32),
                      b_taxable integer, b_taxincluded integer, b_taxtable text(32),
                      b_paytype integer, billable integer, billto_type integer,
                      billto_guid text(32), order_guid text(32));
CREATE TABLE orders (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                     notes text(2048) NOT NULL, reference text(2048) NOT NULL,
                     active integer NOT NULL, date_opened text(19) NOT NULL,
                     date_closed text(19) NOT NULL, owner_type integer NOT NULL,
                     owner_guid text(32) NOT NULL);

INSERT INTO books VALUES ('b6000000000000000000000000000000', 'a6000000000000000000000000000000', 'a60000000000000000000000000000ff');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('b6000000000000000000000000000000', 'counter_formats', 9, '5f000000000000000000000000000001');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000001', 'counter_formats/gncInvoice', 4, 'INV-%05li');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000001', 'counter_formats/gncJob', 4, 'JOB-%03li');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('b6000000000000000000000000000000', 'counters', 9, '5f000000000000000000000000000002');
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncCustomer', 1, 4);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncVendor', 1, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncEmployee', 1, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncJob', 1, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncInvoice', 1, 7);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncBill', 1, 2);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncExpVoucher', 1, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000002', 'counters/gncOrder', 1, 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('b6000000000000000000000000000000', 'options', 9, '5f000000000000000000000000000003');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000003', 'options/Business', 9, '5f000000000000000000000000000004');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Name', 4, 'Marlow & Finch Design');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Address', 4, '22 Kestrel Row
Port Ellis, WA 98001');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Contact Person', 4, 'Sam Finch');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Phone Number', 4, '555-0100');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Fax Number', 4, '555-0101');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Email Address', 4, 'studio@marlowfinch.example');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company Website URL', 4, 'https://marlowfinch.example');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Company ID', 4, '12-3456789');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000004', 'options/Business/Default Customer TaxTable', 5, '67000000000000000000000000000001');
INSERT INTO commodities VALUES ('c6000000000000000000000000000001', 'CURRENCY', 'USD', 'US Dollar', '', 100, 0, NULL, NULL);
INSERT INTO commodities VALUES ('c6000000000000000000000000000002', 'CURRENCY', 'EUR', 'Euro', '', 100, 0, NULL, NULL);
INSERT INTO accounts VALUES ('a6000000000000000000000000000000', 'Root Account', 'ROOT', 'c6000000000000000000000000000001', 100, 0, NULL, '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000001', 'Assets', 'ASSET', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000000', '', '', 0, 1);
INSERT INTO accounts VALUES ('a6000000000000000000000000000002', 'Checking', 'BANK', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000001', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000003', 'Accounts Receivable', 'RECEIVABLE', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000001', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000004', 'Accounts Receivable in euros', 'RECEIVABLE', 'c6000000000000000000000000000002', 100, 0, 'a6000000000000000000000000000001', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000005', 'Tax paid', 'ASSET', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000001', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000006', 'Liabilities', 'LIABILITY', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000000', '', '', 0, 1);
INSERT INTO accounts VALUES ('a6000000000000000000000000000007', 'Accounts Payable', 'PAYABLE', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000006', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000008', 'Company card', 'CREDIT', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000006', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000009', 'Sales tax, state', 'LIABILITY', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000006', '', '', 0, 0);
INSERT INTO accounts VALUES ('a600000000000000000000000000000a', 'Sales tax, county', 'LIABILITY', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000006', '', '', 0, 0);
INSERT INTO accounts VALUES ('a600000000000000000000000000000b', 'Recycling fees', 'LIABILITY', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000006', '', '', 0, 0);
INSERT INTO accounts VALUES ('a600000000000000000000000000000c', 'Equity', 'EQUITY', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000000', '', '', 0, 1);
INSERT INTO accounts VALUES ('a600000000000000000000000000000d', 'Opening Balances', 'EQUITY', 'c6000000000000000000000000000001', 100, 0, 'a600000000000000000000000000000c', '', '', 0, 0);
INSERT INTO accounts VALUES ('a600000000000000000000000000000e', 'Income', 'INCOME', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000000', '', '', 0, 1);
INSERT INTO accounts VALUES ('a600000000000000000000000000000f', 'Design', 'INCOME', 'c6000000000000000000000000000001', 100, 0, 'a600000000000000000000000000000e', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000010', 'Printing', 'INCOME', 'c6000000000000000000000000000001', 100, 0, 'a600000000000000000000000000000e', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000011', 'Expenses', 'EXPENSE', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000000', '', '', 0, 1);
INSERT INTO accounts VALUES ('a6000000000000000000000000000012', 'Supplies', 'EXPENSE', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000011', '', '', 0, 0);
INSERT INTO accounts VALUES ('a6000000000000000000000000000013', 'Travel', 'EXPENSE', 'c6000000000000000000000000000001', 100, 0, 'a6000000000000000000000000000011', '', '', 0, 0);
INSERT INTO accounts VALUES ('a60000000000000000000000000000ff', 'Template Root', 'ROOT', NULL, 0, 0, NULL, '', '', 0, 0);
INSERT INTO prices VALUES ('96000000000000000000000000000001', 'c6000000000000000000000000000002', 'c6000000000000000000000000000001', '2025-03-12 10:59:00', 'user:invoice-post', 'transaction', 27, 25);
INSERT INTO lots VALUES ('d6000000000000000000000000000001', 'a6000000000000000000000000000003', 0);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000001', 'gncInvoice', 9, '5f000000000000000000000000000005');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000005', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000001');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000001', 'title', 4, 'Invoice 000001');
INSERT INTO lots VALUES ('d6000000000000000000000000000004', 'a6000000000000000000000000000003', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000004', 'gncInvoice', 9, '5f000000000000000000000000000006');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000006', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000004');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000004', 'title', 4, 'Invoice 000002');
INSERT INTO lots VALUES ('d6000000000000000000000000000005', 'a6000000000000000000000000000003', 0);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000005', 'gncOwner', 9, '5f000000000000000000000000000007');
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f000000000000000000000000000007', 'gncOwner/owner-type', 1, 2);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000007', 'gncOwner/owner-guid', 5, '61000000000000000000000000000002');
INSERT INTO lots VALUES ('d6000000000000000000000000000006', 'a6000000000000000000000000000003', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000006', 'gncInvoice', 9, '5f000000000000000000000000000008');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000008', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000005');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000006', 'title', 4, 'Credit Note 000003');
INSERT INTO lots VALUES ('d6000000000000000000000000000008', 'a6000000000000000000000000000003', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000008', 'gncInvoice', 9, '5f000000000000000000000000000009');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000009', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000007');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000008', 'title', 4, 'Invoice 000004');
INSERT INTO lots VALUES ('d6000000000000000000000000000009', 'a6000000000000000000000000000003', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000009', 'gncInvoice', 9, '5f00000000000000000000000000000a');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000a', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000008');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000009', 'title', 4, 'Invoice 000005');
INSERT INTO lots VALUES ('d600000000000000000000000000000b', 'a6000000000000000000000000000003', 0);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d600000000000000000000000000000b', 'gncOwner', 9, '5f00000000000000000000000000000b');
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f00000000000000000000000000000b', 'gncOwner/owner-type', 1, 2);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000b', 'gncOwner/owner-guid', 5, '61000000000000000000000000000001');
INSERT INTO lots VALUES ('d600000000000000000000000000000c', 'a6000000000000000000000000000003', 0);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d600000000000000000000000000000c', 'gncOwner', 9, '5f00000000000000000000000000000c');
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('5f00000000000000000000000000000c', 'gncOwner/owner-type', 1, 2);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000c', 'gncOwner/owner-guid', 5, '61000000000000000000000000000001');
INSERT INTO lots VALUES ('d600000000000000000000000000000a', 'a6000000000000000000000000000004', 0);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d600000000000000000000000000000a', 'gncInvoice', 9, '5f00000000000000000000000000000d');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000d', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000009');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d600000000000000000000000000000a', 'title', 4, 'Invoice INV-00012');
INSERT INTO lots VALUES ('d6000000000000000000000000000002', 'a6000000000000000000000000000007', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000002', 'gncInvoice', 9, '5f00000000000000000000000000000e');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000e', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000002');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000002', 'title', 4, 'Bill 000001');
INSERT INTO lots VALUES ('d6000000000000000000000000000003', 'a6000000000000000000000000000007', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000003', 'gncInvoice', 9, '5f00000000000000000000000000000f');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f00000000000000000000000000000f', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000003');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000003', 'title', 4, 'Credit Note 000002');
INSERT INTO lots VALUES ('d6000000000000000000000000000007', 'a6000000000000000000000000000007', 1);
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('d6000000000000000000000000000007', 'gncInvoice', 9, '5f000000000000000000000000000010');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000010', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000006');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('d6000000000000000000000000000007', 'title', 4, 'Expense 000001');
INSERT INTO transactions VALUES ('e6000000000000000000000000000001', 'c6000000000000000000000000000001', '', '2025-01-01 10:59:00', '2025-01-01 15:00:00', 'Opening balance');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000001', 'date-posted', 10, '20250101');
INSERT INTO splits VALUES ('f6000000000000000000000000000001', 'e6000000000000000000000000000001', 'a6000000000000000000000000000002', '', '', 'n', NULL, 5000, 1, 5000, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000002', 'e6000000000000000000000000000001', 'a600000000000000000000000000000d', '', '', 'n', NULL, -5000, 1, -5000, 1, NULL);
INSERT INTO transactions VALUES ('e6000000000000000000000000000002', 'c6000000000000000000000000000001', '000001', '2025-01-10 10:59:00', '2025-01-10 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000002', 'date-posted', 10, '20250110');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000002', 'gncInvoice', 9, '5f000000000000000000000000000011');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000011', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000001');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000002', 'trans-date-due', 6, '2025-01-24 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000002', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000002', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000003', 'e6000000000000000000000000000002', 'a600000000000000000000000000000f', '', 'Invoice', 'n', NULL, -900, 1, -900, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000004', 'e6000000000000000000000000000002', 'a6000000000000000000000000000010', '', 'Invoice', 'n', NULL, -8999, 100, -8999, 100, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000005', 'e6000000000000000000000000000002', 'a6000000000000000000000000000009', '', 'Invoice', 'n', NULL, -1287, 20, -1287, 20, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000006', 'e6000000000000000000000000000002', 'a600000000000000000000000000000a', '', 'Invoice', 'n', NULL, -99, 5, -99, 5, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000007', 'e6000000000000000000000000000002', 'a6000000000000000000000000000003', '', 'Invoice', 'n', NULL, 53707, 50, 53707, 50, 'd6000000000000000000000000000001');
INSERT INTO transactions VALUES ('e6000000000000000000000000000003', 'c6000000000000000000000000000001', '000001', '2025-01-15 10:59:00', '2025-01-15 15:00:00', 'Paper & Ink Supply');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000003', 'date-posted', 10, '20250115');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000003', 'gncInvoice', 9, '5f000000000000000000000000000012');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000012', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000002');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000003', 'trans-date-due', 6, '2025-01-29 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000003', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000003', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000008', 'e6000000000000000000000000000003', 'a6000000000000000000000000000012', 'Coated paper, 20 reams', 'Bill', 'n', NULL, 375, 1, 375, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000009', 'e6000000000000000000000000000003', 'a6000000000000000000000000000012', 'Ink cartridges', 'Bill', 'n', NULL, 622, 5, 622, 5, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000000a', 'e6000000000000000000000000000003', 'a6000000000000000000000000000012', 'Binding wire', 'Bill', 'n', NULL, 30, 1, 30, 1, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000000b', 'e6000000000000000000000000000003', 'a6000000000000000000000000000005', '', 'Bill', 'n', NULL, 75, 2, 75, 2, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000000c', 'e6000000000000000000000000000003', 'a6000000000000000000000000000007', '', 'Bill', 'n', NULL, -5669, 10, -5669, 10, 'd6000000000000000000000000000002');
INSERT INTO transactions VALUES ('e6000000000000000000000000000004', 'c6000000000000000000000000000001', '000002', '2025-01-20 10:59:00', '2025-01-20 15:00:00', 'Paper & Ink Supply');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000004', 'date-posted', 10, '20250120');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000004', 'gncInvoice', 9, '5f000000000000000000000000000013');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000013', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000003');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000004', 'trans-date-due', 6, '2025-02-03 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000004', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000004', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f600000000000000000000000000000d', 'e6000000000000000000000000000004', 'a6000000000000000000000000000012', '', 'Credit Note', 'n', NULL, -75, 2, -75, 2, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000000e', 'e6000000000000000000000000000004', 'a6000000000000000000000000000005', '', 'Credit Note', 'n', NULL, -15, 4, -15, 4, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000000f', 'e6000000000000000000000000000004', 'a6000000000000000000000000000007', '', 'Credit Note', 'n', NULL, 165, 4, 165, 4, 'd6000000000000000000000000000003');
INSERT INTO transactions VALUES ('e6000000000000000000000000000005', 'c6000000000000000000000000000001', '', '2025-01-24 10:59:00', '2025-01-24 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000005', 'date-posted', 10, '20250124');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000005', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f6000000000000000000000000000010', 'e6000000000000000000000000000005', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, 500, 1, 500, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000011', 'e6000000000000000000000000000005', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -500, 1, -500, 1, 'd6000000000000000000000000000001');
INSERT INTO transactions VALUES ('e6000000000000000000000000000006', 'c6000000000000000000000000000001', '', '2025-01-29 10:59:00', '2025-01-29 15:00:00', 'Paper & Ink Supply');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000006', 'date-posted', 10, '20250129');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000006', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f6000000000000000000000000000012', 'e6000000000000000000000000000006', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, -10513, 20, -10513, 20, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000013', 'e6000000000000000000000000000006', 'a6000000000000000000000000000007', '', 'Payment', 'n', NULL, 5669, 10, 5669, 10, 'd6000000000000000000000000000002');
INSERT INTO splits VALUES ('f6000000000000000000000000000014', 'e6000000000000000000000000000006', 'a6000000000000000000000000000007', '', 'Payment', 'n', NULL, -165, 4, -165, 4, 'd6000000000000000000000000000003');
INSERT INTO transactions VALUES ('e6000000000000000000000000000007', 'c6000000000000000000000000000001', '000002', '2025-02-03 10:59:00', '2025-02-03 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000007', 'date-posted', 10, '20250203');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000007', 'gncInvoice', 9, '5f000000000000000000000000000014');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000014', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000004');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000007', 'trans-date-due', 6, '2025-02-17 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000007', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000007', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000015', 'e6000000000000000000000000000007', 'a600000000000000000000000000000f', 'Menu layout', 'Invoice', 'n', NULL, -225, 1, -225, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000016', 'e6000000000000000000000000000007', 'a6000000000000000000000000000010', 'Flyers, 500', 'Invoice', 'n', NULL, -8747, 50, -8747, 50, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000017', 'e6000000000000000000000000000007', 'a6000000000000000000000000000009', '', 'Invoice', 'n', NULL, -2763, 100, -2763, 100, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000018', 'e6000000000000000000000000000007', 'a600000000000000000000000000000a', '', 'Invoice', 'n', NULL, -239, 25, -239, 25, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000019', 'e6000000000000000000000000000007', 'a6000000000000000000000000000003', '', 'Invoice', 'n', NULL, 43713, 100, 43713, 100, 'd6000000000000000000000000000004');
INSERT INTO transactions VALUES ('e6000000000000000000000000000008', 'c6000000000000000000000000000001', '', '2025-02-05 10:59:00', '2025-02-05 15:00:00', 'Quarry Hill Books');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000008', 'date-posted', 10, '20250205');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000008', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f600000000000000000000000000001a', 'e6000000000000000000000000000008', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, 1200, 1, 1200, 1, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000001b', 'e6000000000000000000000000000008', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -13069, 50, -13069, 50, 'd6000000000000000000000000000005');
INSERT INTO splits VALUES ('f6000000000000000000000000000029', 'e6000000000000000000000000000008', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -46931, 50, -46931, 50, 'd6000000000000000000000000000008');
INSERT INTO transactions VALUES ('e6000000000000000000000000000009', 'c6000000000000000000000000000001', '000003', '2025-02-10 10:59:00', '2025-02-10 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000009', 'date-posted', 10, '20250210');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000009', 'gncInvoice', 9, '5f000000000000000000000000000015');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000015', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000005');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000009', 'trans-date-due', 6, '2025-02-24 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000009', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000009', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f600000000000000000000000000001c', 'e6000000000000000000000000000009', 'a600000000000000000000000000000f', '', 'Credit Note', 'n', NULL, 50, 1, 50, 1, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000001d', 'e6000000000000000000000000000009', 'a6000000000000000000000000000009', '', 'Credit Note', 'n', NULL, 13, 4, 13, 4, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000001e', 'e6000000000000000000000000000009', 'a600000000000000000000000000000a', '', 'Credit Note', 'n', NULL, 113, 100, 113, 100, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000001f', 'e6000000000000000000000000000009', 'a6000000000000000000000000000003', '', 'Credit Note', 'n', NULL, -2719, 50, -2719, 50, 'd6000000000000000000000000000006');
INSERT INTO transactions VALUES ('e600000000000000000000000000000a', 'c6000000000000000000000000000001', '', '2025-02-10 10:59:00', '2025-02-10 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000a', 'date-posted', 10, '20250210');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000a', 'trans-txn-type', 4, 'L');
INSERT INTO splits VALUES ('f6000000000000000000000000000020', 'e600000000000000000000000000000a', 'a6000000000000000000000000000003', '', 'Lot Link', 'n', NULL, 2719, 50, 2719, 50, 'd6000000000000000000000000000006');
INSERT INTO splits VALUES ('f6000000000000000000000000000021', 'e600000000000000000000000000000a', 'a6000000000000000000000000000003', '', 'Lot Link', 'n', NULL, -2719, 50, -2719, 50, 'd6000000000000000000000000000004');
INSERT INTO transactions VALUES ('e600000000000000000000000000000b', 'c6000000000000000000000000000001', '000001', '2025-02-14 10:59:00', '2025-02-14 15:00:00', 'Robin Avery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000b', 'date-posted', 10, '20250214');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e600000000000000000000000000000b', 'gncInvoice', 9, '5f000000000000000000000000000016');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000016', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000006');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e600000000000000000000000000000b', 'trans-date-due', 6, '2025-02-14 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000b', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000b', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000022', 'e600000000000000000000000000000b', 'a6000000000000000000000000000008', 'Hotel, two nights', 'Expense', 'n', NULL, -240, 1, -240, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000023', 'e600000000000000000000000000000b', 'a6000000000000000000000000000013', '', 'Expense', 'n', NULL, 1632, 5, 1632, 5, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000024', 'e600000000000000000000000000000b', 'a6000000000000000000000000000007', '', 'Expense', 'n', NULL, -432, 5, -432, 5, 'd6000000000000000000000000000007');
INSERT INTO transactions VALUES ('e600000000000000000000000000000c', 'c6000000000000000000000000000001', '000004', '2025-02-20 10:59:00', '2025-02-20 15:00:00', 'Quarry Hill Books');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000c', 'date-posted', 10, '20250220');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e600000000000000000000000000000c', 'gncInvoice', 9, '5f000000000000000000000000000017');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000017', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000007');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e600000000000000000000000000000c', 'trans-date-due', 6, '2025-03-10 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000c', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000c', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000025', 'e600000000000000000000000000000c', 'a6000000000000000000000000000010', '', 'Invoice', 'n', NULL, -8631, 10, -8631, 10, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000026', 'e600000000000000000000000000000c', 'a6000000000000000000000000000009', '', 'Invoice', 'n', NULL, -561, 10, -561, 10, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000027', 'e600000000000000000000000000000c', 'a600000000000000000000000000000a', '', 'Invoice', 'n', NULL, -971, 50, -971, 50, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000028', 'e600000000000000000000000000000c', 'a6000000000000000000000000000003', '', 'Invoice', 'n', NULL, 46931, 50, 46931, 50, 'd6000000000000000000000000000008');
INSERT INTO transactions VALUES ('e600000000000000000000000000000d', 'c6000000000000000000000000000001', '', '2025-02-25 10:59:00', '2025-02-25 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000d', 'date-posted', 10, '20250225');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000d', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f600000000000000000000000000002a', 'e600000000000000000000000000000d', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, 3131, 4, 3131, 4, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000002b', 'e600000000000000000000000000000d', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -400, 1, -400, 1, 'd6000000000000000000000000000001');
INSERT INTO splits VALUES ('f600000000000000000000000000002c', 'e600000000000000000000000000000d', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -1531, 4, -1531, 4, 'd6000000000000000000000000000004');
INSERT INTO transactions VALUES ('e600000000000000000000000000000e', 'c6000000000000000000000000000001', '', '2025-02-28 10:59:00', '2025-02-28 15:00:00', 'Robin Avery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000e', 'date-posted', 10, '20250228');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000e', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f600000000000000000000000000002d', 'e600000000000000000000000000000e', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, -432, 5, -432, 5, NULL);
INSERT INTO splits VALUES ('f600000000000000000000000000002e', 'e600000000000000000000000000000e', 'a6000000000000000000000000000007', '', 'Payment', 'n', NULL, 432, 5, 432, 5, 'd6000000000000000000000000000007');
INSERT INTO transactions VALUES ('e600000000000000000000000000000f', 'c6000000000000000000000000000001', '000005', '2025-03-05 10:59:00', '2025-03-05 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e600000000000000000000000000000f', 'date-posted', 10, '20250305');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e600000000000000000000000000000f', 'gncInvoice', 9, '5f000000000000000000000000000018');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000018', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000008');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e600000000000000000000000000000f', 'trans-date-due', 6, '2025-03-19 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000f', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e600000000000000000000000000000f', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f600000000000000000000000000002f', 'e600000000000000000000000000000f', 'a6000000000000000000000000000010', 'Packaging boxes', 'Invoice', 'n', NULL, -120, 1, -120, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000030', 'e600000000000000000000000000000f', 'a6000000000000000000000000000010', 'Sticker sheets', 'Invoice', 'n', NULL, -773, 50, -773, 50, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000031', 'e600000000000000000000000000000f', 'a600000000000000000000000000000b', '', 'Invoice', 'n', NULL, -1, 2, -1, 2, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000032', 'e600000000000000000000000000000f', 'a6000000000000000000000000000009', '', 'Invoice', 'n', NULL, -101, 100, -101, 100, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000033', 'e600000000000000000000000000000f', 'a600000000000000000000000000000a', '', 'Invoice', 'n', NULL, -7, 20, -7, 20, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000034', 'e600000000000000000000000000000f', 'a6000000000000000000000000000003', '', 'Invoice', 'n', NULL, 3433, 25, 3433, 25, 'd6000000000000000000000000000009');
INSERT INTO transactions VALUES ('e6000000000000000000000000000010', 'c6000000000000000000000000000002', 'INV-00012', '2025-03-12 10:59:00', '2025-03-12 15:00:00', 'Ostwind Möbel GmbH');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000010', 'date-posted', 10, '20250312');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('e6000000000000000000000000000010', 'gncInvoice', 9, '5f000000000000000000000000000019');
INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES ('5f000000000000000000000000000019', 'gncInvoice/invoice-guid', 5, '65000000000000000000000000000009');
INSERT INTO slots (obj_guid, name, slot_type, timespec_val) VALUES ('e6000000000000000000000000000010', 'trans-date-due', 6, '2025-03-12 10:59:00');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000010', 'trans-read-only', 4, 'Generated from an invoice. Try unposting the invoice.');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000010', 'trans-txn-type', 4, 'I');
INSERT INTO splits VALUES ('f6000000000000000000000000000035', 'e6000000000000000000000000000010', 'a600000000000000000000000000000f', '', 'Invoice', 'n', NULL, -500, 1, -540, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000036', 'e6000000000000000000000000000010', 'a6000000000000000000000000000004', '', 'Invoice', 'n', NULL, 500, 1, 500, 1, 'd600000000000000000000000000000a');
INSERT INTO transactions VALUES ('e6000000000000000000000000000011', 'c6000000000000000000000000000001', '', '2025-03-20 10:59:00', '2025-03-20 15:00:00', 'Harbor Lane Bakery');
INSERT INTO slots (obj_guid, name, slot_type, gdate_val) VALUES ('e6000000000000000000000000000011', 'date-posted', 10, '20250320');
INSERT INTO slots (obj_guid, name, slot_type, string_val) VALUES ('e6000000000000000000000000000011', 'trans-txn-type', 4, 'P');
INSERT INTO splits VALUES ('f6000000000000000000000000000037', 'e6000000000000000000000000000011', 'a6000000000000000000000000000002', '', 'Payment', 'n', NULL, 150, 1, 150, 1, NULL);
INSERT INTO splits VALUES ('f6000000000000000000000000000038', 'e6000000000000000000000000000011', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -3433, 25, -3433, 25, 'd6000000000000000000000000000009');
INSERT INTO splits VALUES ('f6000000000000000000000000000039', 'e6000000000000000000000000000011', 'a6000000000000000000000000000003', '', 'Payment', 'n', NULL, -317, 25, -317, 25, 'd600000000000000000000000000000b');
INSERT INTO billterms VALUES ('68000000000000000000000000000001', 'Net 14', 'Due in 14 days, 2% off within 7', 2, 0, NULL, 'GNC_TERM_TYPE_DAYS', 14, 7, 2, 1, 0);
INSERT INTO billterms VALUES ('68000000000000000000000000000002', 'Net 14', 'Due in 14 days, 2% off within 7', 0, 1, '68000000000000000000000000000001', 'GNC_TERM_TYPE_DAYS', 14, 7, 2, 1, 0);
INSERT INTO billterms VALUES ('68000000000000000000000000000003', '10th of next month', 'Due on the 10th of the next month', 1, 0, NULL, 'GNC_TERM_TYPE_PROXIMO', 10, 0, 0, 1, 25);
INSERT INTO billterms VALUES ('68000000000000000000000000000004', '10th of next month', 'Due on the 10th of the next month', 0, 1, '68000000000000000000000000000003', 'GNC_TERM_TYPE_PROXIMO', 10, 0, 0, 1, 25);
INSERT INTO taxtables VALUES ('67000000000000000000000000000001', 'Sales tax', 2, 0, NULL);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000001', 'a6000000000000000000000000000009', 650000, 100000, 2);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000001', 'a600000000000000000000000000000a', 225000, 100000, 2);
INSERT INTO taxtables VALUES ('67000000000000000000000000000002', 'Sales tax', 0, 1, '67000000000000000000000000000001');
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000002', 'a6000000000000000000000000000009', 650000, 100000, 2);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000002', 'a600000000000000000000000000000a', 200000, 100000, 2);
INSERT INTO taxtables VALUES ('67000000000000000000000000000003', 'Sales tax', 0, 1, '67000000000000000000000000000001');
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000003', 'a6000000000000000000000000000009', 650000, 100000, 2);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000003', 'a600000000000000000000000000000a', 225000, 100000, 2);
INSERT INTO taxtables VALUES ('67000000000000000000000000000004', 'Recycling fee', 0, 0, NULL);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000004', 'a600000000000000000000000000000b', 50000, 100000, 1);
INSERT INTO taxtables VALUES ('67000000000000000000000000000005', 'Recycling fee', 0, 1, '67000000000000000000000000000004');
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000005', 'a600000000000000000000000000000b', 50000, 100000, 1);
INSERT INTO taxtables VALUES ('67000000000000000000000000000006', 'Input tax', 1, 0, NULL);
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000006', 'a6000000000000000000000000000005', 1000000, 100000, 2);
INSERT INTO taxtables VALUES ('67000000000000000000000000000007', 'Input tax', 0, 1, '67000000000000000000000000000006');
INSERT INTO taxtable_entries (taxtable, account, amount_num, amount_denom, type) VALUES ('67000000000000000000000000000007', 'a6000000000000000000000000000005', 1000000, 100000, 2);
INSERT INTO customers VALUES ('61000000000000000000000000000001', 'Harbor Lane Bakery', '000001', 'Pays by bank transfer.', 1, 0, 1, 5000, 1, 'c6000000000000000000000000000001', 1, 'Dana Whitfield', '14 Harbor Lane', 'Port Ellis, WA 98000', '', '', '555-0142', '', 'orders@harborlane.example', 'Harbor Lane Bakery', 'Loading dock, 16 Harbor Lane', 'Port Ellis, WA 98000', '', '', '', '', '', '68000000000000000000000000000001', 2, '67000000000000000000000000000001');
INSERT INTO customers VALUES ('61000000000000000000000000000002', 'Quarry Hill Books', '000002', '', 1, 5, 1, 0, 1, 'c6000000000000000000000000000001', 0, 'Lee Okafor', '3 Quarry Hill', 'Port Ellis, WA 98002', '', '', '555-0168', '555-0169', 'accounts@quarryhill.example', '', '', '', '', '', '', '', '', '68000000000000000000000000000003', 1, NULL);
INSERT INTO customers VALUES ('61000000000000000000000000000003', 'Ostwind Möbel GmbH', '000003', 'Invoices in euros.', 1, 0, 1, 0, 1, 'c6000000000000000000000000000002', 1, 'Jana Krüger', 'Lindenstraße 7', '20095 Hamburg', 'Germany', '', '', '', 'einkauf@ostwind.example', '', '', '', '', '', '', '', '', NULL, 3, NULL);
INSERT INTO customers VALUES ('61000000000000000000000000000004', 'Old Mill Café', '000002', 'Closed in 2024.', 0, 0, 1, 0, 1, 'c6000000000000000000000000000001', 0, '', '1 Mill Road', 'Port Ellis, WA 98003', '', '', '', '', '', '', '', '', '', '', '', '', '', NULL, 3, NULL);
INSERT INTO vendors VALUES ('62000000000000000000000000000001', 'Paper & Ink Supply', '000001', 'Delivers on Tuesdays.', 'c6000000000000000000000000000001', 1, 1, 'Morgan Hale', 'Unit 4, Dockside Trading Estate', 'Port Ellis, WA 98004', '', '', '555-0176', '555-0177', 'sales@paperink.example', '68000000000000000000000000000001', 'USEGLOBAL', '67000000000000000000000000000006');
INSERT INTO employees VALUES ('63000000000000000000000000000001', 'ravery', '000001', '', '', 1, 'c6000000000000000000000000000001', 'a6000000000000000000000000000008', 8, 1, 45, 1, 'Robin Avery', '9 Fern Street', 'Port Ellis, WA 98005', '', '', '555-0190', '', 'robin@marlowfinch.example');
INSERT INTO jobs VALUES ('64000000000000000000000000000001', 'JOB-001', 'Spring catalogue', 'PO 4471', 1, 2, '61000000000000000000000000000002');
INSERT INTO slots (obj_guid, name, slot_type, numeric_val_num, numeric_val_denom) VALUES ('64000000000000000000000000000001', 'job-rate', 3, 60, 1);
INSERT INTO invoices VALUES ('65000000000000000000000000000001', '000001', '2025-01-08 10:59:00', '2025-01-10 10:59:00', 'Thank you for your business.', 1, 'c6000000000000000000000000000001', 2, '61000000000000000000000000000001', '68000000000000000000000000000002', 'PO 1182', 'e6000000000000000000000000000002', 'd6000000000000000000000000000001', 'a6000000000000000000000000000003', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000001', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000002', '000001', '2025-01-14 10:59:00', '2025-01-15 10:59:00', '', 1, 'c6000000000000000000000000000001', 4, '62000000000000000000000000000001', '68000000000000000000000000000002', 'PI-20931', 'e6000000000000000000000000000003', 'd6000000000000000000000000000002', 'a6000000000000000000000000000007', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000002', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000003', '000002', '2025-01-20 10:59:00', '2025-01-20 10:59:00', '', 1, 'c6000000000000000000000000000001', 4, '62000000000000000000000000000001', '68000000000000000000000000000002', 'PI-C-0412', 'e6000000000000000000000000000004', 'd6000000000000000000000000000003', 'a6000000000000000000000000000007', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000003', 'credit-note', 1, 1);
INSERT INTO invoices VALUES ('65000000000000000000000000000004', '000002', '2025-02-03 10:59:00', '2025-02-03 10:59:00', '', 1, 'c6000000000000000000000000000001', 2, '61000000000000000000000000000001', '68000000000000000000000000000002', '', 'e6000000000000000000000000000007', 'd6000000000000000000000000000004', 'a6000000000000000000000000000003', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000004', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000005', '000003', '2025-02-10 10:59:00', '2025-02-10 10:59:00', '', 1, 'c6000000000000000000000000000001', 2, '61000000000000000000000000000001', '68000000000000000000000000000002', '', 'e6000000000000000000000000000009', 'd6000000000000000000000000000006', 'a6000000000000000000000000000003', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000005', 'credit-note', 1, 1);
INSERT INTO invoices VALUES ('65000000000000000000000000000006', '000001', '2025-02-14 10:59:00', '2025-02-14 10:59:00', 'Trade fair in Spokane', 1, 'c6000000000000000000000000000001', 5, '63000000000000000000000000000001', NULL, '', 'e600000000000000000000000000000b', 'd6000000000000000000000000000007', 'a6000000000000000000000000000007', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000006', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000007', '000004', '2025-02-18 10:59:00', '2025-02-20 10:59:00', '', 1, 'c6000000000000000000000000000001', 3, '64000000000000000000000000000001', '68000000000000000000000000000004', 'PO 4471', 'e600000000000000000000000000000c', 'd6000000000000000000000000000008', 'a6000000000000000000000000000003', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000007', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000008', '000005', '2025-03-05 10:59:00', '2025-03-05 10:59:00', '', 1, 'c6000000000000000000000000000001', 2, '61000000000000000000000000000001', '68000000000000000000000000000002', '', 'e600000000000000000000000000000f', 'd6000000000000000000000000000009', 'a6000000000000000000000000000003', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000008', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('65000000000000000000000000000009', 'INV-00012', '2025-03-12 10:59:00', '2025-03-12 10:59:00', '', 1, 'c6000000000000000000000000000002', 2, '61000000000000000000000000000003', NULL, '', 'e6000000000000000000000000000010', 'd600000000000000000000000000000a', 'a6000000000000000000000000000004', NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('65000000000000000000000000000009', 'credit-note', 1, 0);
INSERT INTO invoices VALUES ('6500000000000000000000000000000a', 'INV-00007', '2025-03-25 10:59:00', NULL, 'Waiting for the final artwork', 1, 'c6000000000000000000000000000001', 2, '61000000000000000000000000000002', NULL, '', NULL, NULL, NULL, NULL, NULL, 0, 1);
INSERT INTO slots (obj_guid, name, slot_type, int64_val) VALUES ('6500000000000000000000000000000a', 'credit-note', 1, 0);
INSERT INTO entries VALUES ('66000000000000000000000000000001', '2025-01-08 10:59:00', '2025-01-08 16:01:00', 'Logo design', 'Hours', '', 10, 1, 'a600000000000000000000000000000f', 85, 1, 0, 1, '65000000000000000000000000000001', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000002', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000002', '2025-01-08 10:59:00', '2025-01-08 16:02:00', 'Business cards, 3 boxes', '', '', 3, 1, 'a6000000000000000000000000000010', 3333, 100, 10, 1, '65000000000000000000000000000001', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000002', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000003', '2025-01-08 10:59:00', '2025-01-08 16:03:00', 'Rush fee', '', '', 1, 1, 'a600000000000000000000000000000f', 60, 1, 10, 1, '65000000000000000000000000000001', 'VALUE', 'PRETAX', 1, 0, '67000000000000000000000000000002', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000004', '2025-01-15 10:59:00', '2025-01-15 16:04:00', 'Binding wire', '', '', 2, 1, 'a6000000000000000000000000000010', 15, 1, 0, 1, '65000000000000000000000000000007', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000003', 'a6000000000000000000000000000012', 15, 1, '65000000000000000000000000000002', 1, 0, NULL, 1, 1, 2, '61000000000000000000000000000002', NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000005', '2025-01-14 10:59:00', '2025-01-14 16:05:00', 'Coated paper, 20 reams', '', '', 20, 1, NULL, 0, 1, 0, 1, NULL, 'PERCENT', 'PRETAX', 1, 0, NULL, 'a6000000000000000000000000000012', 75, 4, '65000000000000000000000000000002', 1, 0, '67000000000000000000000000000007', 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000006', '2025-01-14 10:59:00', '2025-01-14 16:06:00', 'Ink cartridges', '', '', 4, 1, NULL, 0, 1, 0, 1, NULL, 'PERCENT', 'PRETAX', 1, 0, NULL, 'a6000000000000000000000000000012', 311, 10, '65000000000000000000000000000002', 1, 0, NULL, 1, 1, 3, '64000000000000000000000000000001', NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000007', '2025-01-20 10:59:00', '2025-01-20 16:07:00', 'Returned paper, 2 reams', '', '', -2, 1, NULL, 0, 1, 0, 1, NULL, 'PERCENT', 'PRETAX', 1, 0, NULL, 'a6000000000000000000000000000012', 75, 4, '65000000000000000000000000000003', 1, 0, '67000000000000000000000000000007', 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000008', '2025-02-03 10:59:00', '2025-02-03 16:08:00', 'Menu layout', '', '', 1, 1, 'a600000000000000000000000000000f', 240, 1, 15, 1, '65000000000000000000000000000004', 'VALUE', 'SAMETIME', 1, 0, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000009', '2025-02-03 10:59:00', '2025-02-03 16:09:00', 'Flyers, 500', '', '', 500, 1, 'a6000000000000000000000000000010', 37, 100, 5, 1, '65000000000000000000000000000004', 'PERCENT', 'POSTTAX', 1, 0, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000a', '2025-02-10 10:59:00', '2025-02-10 16:10:00', 'Menu layout, second revision not needed', '', '', -1, 1, 'a600000000000000000000000000000f', 50, 1, 0, 1, '65000000000000000000000000000005', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000b', '2025-02-12 10:59:00', '2025-02-12 16:11:00', 'Train to trade fair', '', '', 1, 1, NULL, 0, 1, 0, 1, NULL, 'PERCENT', 'PRETAX', 1, 0, NULL, 'a6000000000000000000000000000013', 432, 5, '65000000000000000000000000000006', 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000c', '2025-02-12 10:59:00', '2025-02-12 16:12:00', 'Hotel, two nights', '', '', 2, 1, NULL, 0, 1, 0, 1, NULL, 'PERCENT', 'PRETAX', 1, 0, NULL, 'a6000000000000000000000000000013', 120, 1, '65000000000000000000000000000006', 1, 0, NULL, 2, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000d', '2025-02-18 10:59:00', '2025-02-18 16:13:00', 'Catalogue printing, 200 copies', '', '', 200, 1, 'a6000000000000000000000000000010', 87, 20, 0, 1, '65000000000000000000000000000007', 'PERCENT', 'PRETAX', 1, 1, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000e', '2025-02-18 10:59:00', '2025-02-18 16:14:00', 'Proof copies', '', '', 3, 1, 'a6000000000000000000000000000010', 12, 1, 0, 1, '65000000000000000000000000000007', 'PERCENT', 'PRETAX', 1, 1, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('6600000000000000000000000000000f', '2025-03-05 10:59:00', '2025-03-05 16:15:00', 'Packaging boxes', '', '', 100, 1, 'a6000000000000000000000000000010', 6, 5, 0, 1, '65000000000000000000000000000008', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000005', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000010', '2025-03-05 10:59:00', '2025-03-05 16:16:00', 'Sticker sheets', '', '', 1, 1, 'a6000000000000000000000000000010', 859, 50, 10, 1, '65000000000000000000000000000008', 'PERCENT', 'PRETAX', 1, 0, '67000000000000000000000000000003', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000011', '2025-03-12 10:59:00', '2025-03-12 16:17:00', 'Exhibition stand design', '', '', 1, 1, 'a600000000000000000000000000000f', 500, 1, 0, 1, '65000000000000000000000000000009', 'PERCENT', 'PRETAX', 0, 0, NULL, NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO entries VALUES ('66000000000000000000000000000012', '2025-03-25 10:59:00', '2025-03-25 16:18:00', 'Poster run', '', '', 50, 1, 'a6000000000000000000000000000010', 21, 10, 0, 1, '6500000000000000000000000000000a', 'PERCENT', 'PRETAX', 1, 1, '67000000000000000000000000000001', NULL, 0, 1, NULL, 1, 0, NULL, 1, 0, NULL, NULL, NULL);
INSERT INTO orders VALUES ('69000000000000000000000000000001', '000001', 'Catalogue paper, to be confirmed', 'Q-17', 1, '2025-01-05 10:59:00', '1970-01-01 00:00:00', 2, '61000000000000000000000000000002');
